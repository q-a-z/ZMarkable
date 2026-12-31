"""Offline-first rmfakecloud sync v3. Blobs are never interpreted as filenames.
The immutable local store retains both sides of any conflict. Only explicit
'push' may change the server. No token, key, or document from A is imported.
"""

import argparse
import fcntl
from functools import wraps
import io
import zipfile
import getpass
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import ssl
import tempfile
from urllib.parse import urlsplit
import uuid

DOC = "80000000"
FILE = "0"
MAX = 256 << 20


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked(h):
    if not isinstance(h, str) or not re.fullmatch("[0-9a-f]{64}", h):
        raise ValueError("invalid digest")
    return h


def tree_hash(items):
    return sha(b"".join(bytes.fromhex(checked(items[k][0])) for k in sorted(items)))


def encode(items, version=3):
    lines = [str(version)]
    if version == 4:
        lines.append(f"0:.:{len(items)}:{sum(v[3] for v in items.values())}")
    for name, (h, kind, n, size) in sorted(items.items()):
        lines.append(f"{h}:{kind}:{name}:{n}:{size}")
    return ("\n".join(lines) + "\n").encode()


def decode(data, digest, kind):
    lines = data.decode().splitlines()
    version = int(lines.pop(0))
    if version not in (3, 4):
        raise ValueError("unknown index schema")
    if version == 4:
        summary = lines.pop(0)
    items = {}
    for line in lines:
        h, typ, name, count, size = line.split(":")
        if not name or name in items or typ != kind or int(count) < 0 or int(size) < 0:
            raise ValueError("invalid index")
        items[name] = [checked(h), typ, int(count), int(size)]
    if (
        version == 4
        and summary != f"0:.:{len(items)}:{sum(v[3] for v in items.values())}"
    ):
        raise ValueError("invalid index summary")
    if tree_hash(items) != checked(digest):
        raise ValueError("index digest mismatch")
    return version, items


class Api:
    def __init__(self, base):
        u = urlsplit(base)
        if (
            u.scheme != "https"
            or not u.hostname
            or u.username
            or u.password
            or u.path not in ("", "/")
            or u.query
            or u.fragment
        ):
            raise ValueError("expected an HTTPS origin")
        self.host, self.port = u.hostname, u.port
        self.token = None

    def request(self, method, path, body=None):
        headers = {}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        if isinstance(body, dict):
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        elif body is not None:
            headers["Content-Type"] = "application/octet-stream"
        con = http.client.HTTPSConnection(
            self.host, self.port, timeout=40, context=ssl.create_default_context()
        )
        try:
            con.request(method, path, body, headers)
            res = con.getresponse()
            if res.status == 412:
                raise RuntimeError("root changed during sync; pull before publishing")
            if res.status != 200:
                err = RuntimeError(f"{method} {path}: HTTP {res.status}")
                err.status = res.status
                err.operation = path.split("/")[1]
                raise err
            data = res.read(MAX + 1)
            if len(data) > MAX:
                raise ValueError("blob exceeds client limit")
            return data
        finally:
            con.close()

    def login(self, device):
        self.token = device
        self.token = (
            self.request("POST", "/token/json/2/user/new", b"").decode().strip()
        )

    def root(self):
        obj = json.loads(self.request("GET", "/sync/v3/root"))
        return checked(obj["hash"]), int(obj["generation"])

    def fetch(self, h):
        return self.request("GET", "/sync/v3/files/" + checked(h))

    def store(self, h, data):
        self.request("PUT", "/sync/v3/files/" + checked(h), data)

    def commit(self, h, generation):
        result = json.loads(
            self.request(
                "PUT",
                "/sync/v3/root",
                {"hash": h, "generation": generation, "broadcast": True},
            )
        )
        if result.get("hash") != h or int(result["generation"]) <= generation:
            raise RuntimeError("unconfirmed root")


def save(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    os.replace(f.name, path)


def merge(base, local, remote):
    """No implicit deletes. A missing side is a conflict if previously present."""
    result, conflicts = {}, {}
    for name in sorted(set(base) | set(local) | set(remote)):
        ancestor, ours, theirs = (s.get(name) for s in (base, local, remote))
        if ours == theirs:
            chosen = ours
        elif (
            ancestor
            and (not ours or not theirs)
            or (ours != ancestor and theirs != ancestor)
        ):
            conflicts[name] = dict(base=ancestor, local=ours, remote=theirs)
            chosen = ours or theirs
        else:
            chosen = theirs if ours == ancestor else ours
        if chosen:
            result[name] = chosen
    return result, conflicts


def valid_member(doc, name):
    return (
        str(uuid.UUID(doc)) == doc
        and ".." not in name
        and "//" not in name
        and re.fullmatch(re.escape(doc) + r"[./][A-Za-z0-9_./-]+", name)
    )


def serialized(method):
    """Protect publication as well as local writes across CLI processes."""

    @wraps(method)
    def run(self, *args, **kwargs):
        if self._locked:
            return method(self, *args, **kwargs)
        with (self.path / ".sync.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            if self._snapshot != self.snapshot():
                raise RuntimeError("local library changed; reopen before writing")
            self._locked = True
            try:
                return method(self, *args, **kwargs)
            finally:
                self._locked = False

    return run


class Library:
    def __init__(self, path):
        self.path = Path(path)
        self.path.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.file = self.path / "library.json"
        self._locked = False
        self._snapshot = self.snapshot()
        self.state = (
            json.loads(self._snapshot)
            if self._snapshot is not None
            else dict(base={}, local={}, conflicts={})
        )

    def snapshot(self):
        return self.file.read_bytes() if self.file.exists() else None

    @serialized
    def persist(self):
        raw = json.dumps(self.state, ensure_ascii=False, sort_keys=True).encode()
        save(self.file, raw)
        self._snapshot = raw

    def blob(self, h, data=None):
        p = self.path / checked(h)
        if data is not None and not p.exists():
            save(p, data)
        result = p.read_bytes()
        if data is not None and data != result:
            raise ValueError("content-address collision")
        return result

    @serialized
    def stage(self, doc, files, *, from_tablet=False, ancestor=None):
        if doc in self.state["conflicts"]:
            raise ValueError("resolve pending conflict first")
        if (
            str(uuid.UUID(doc)) != doc
            or doc + ".metadata" not in files
            or doc + ".content" not in files
        ):
            raise ValueError("expected native document bundle")
        entries = {}
        for name, data in files.items():
            if not valid_member(doc, name):
                raise ValueError("invalid bundle path")
            h = sha(data)
            self.blob(h, data)
            entries[name] = [h, FILE, 0, len(data)]
        h = tree_hash(entries)
        if (self.path / h).exists():
            _, existing = decode(self.blob(h), h, FILE)
            if existing != entries:
                raise ValueError("document index collision")
        else:
            self.blob(h, encode(entries))
        incoming = [h, DOC, len(files), sum(len(b) for b in files.values())]
        current = self.state["local"].get(doc)
        if from_tablet and current and current[0] != h and current[0] != ancestor:
            # A newer version was pulled while the tablet was offline. The
            # same rule covers unversioned imports over an existing document.
            if h == ancestor:
                return
            self.state["conflicts"][doc] = dict(
                base=self.state["base"].get(doc), local=incoming, remote=current
            )
        else:
            self.state["local"][doc] = incoming
        self.persist()

    def merge_pages(self, doc, versions):
        """Combine only independent overwrites in an unchanged notebook."""
        if not all(versions.values()):
            return None
        indexes = []
        for side in ("base", "local", "remote"):
            h = versions[side][0]
            schema, index = decode(self.blob(h), h, FILE)
            indexes.append(index)
        base, local, remote = indexes
        if not (base.keys() == local.keys() == remote.keys()):
            return None
        parts, collisions = merge(base, local, remote)
        if collisions:
            return None
        for name, part in parts.items():
            if not valid_member(doc, name):
                return None
            if part != base[name] and not re.fullmatch(
                re.escape(doc) + r"/[A-Za-z0-9_-]+[.]rm", name
            ):
                return None
        content = parts.get(doc + ".content")
        if not content:
            return None
        try:
            meta = json.loads(self.blob(content[0]))
        except (ValueError, UnicodeError):
            return None
        if not isinstance(meta, dict) or meta.get("fileType") != "notebook":
            return None
        digest = tree_hash(parts)
        self.blob(digest, encode(parts, schema))
        return [digest, DOC, len(parts), sum(part[3] for part in parts.values())]

    def export(self, doc, side=None, archive=None):
        if archive is not None:
            if archive < 0:
                raise ValueError("invalid archive number")
            conflict = self.state["archive"][archive]
            if conflict.get("doc") != doc:
                raise ValueError("archive belongs to another document")
        else:
            conflict = self.state["conflicts"].get(doc)
        if conflict:
            if side not in ("base", "local", "remote") or not conflict[side]:
                raise ValueError("choose an existing conflict version")
            entry = conflict[side]
        elif side is not None:
            raise ValueError("no conflict for this document")
        else:
            entry = self.state["local"][doc]
        _, parts = decode(self.blob(entry[0]), entry[0], FILE)
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
            z.comment = b"ZMarkable:" + checked(entry[0]).encode("ascii")
            for name, (h, _, _, n) in parts.items():
                if not valid_member(doc, name):
                    raise ValueError("unsafe document member")
                data = self.blob(h)
                if len(data) != n or sha(data) != h:
                    raise ValueError("local blob corrupt")
                z.writestr(name, data)
        return out.getvalue()

    def ingest(self, doc, data):
        files = {}
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            ancestor = None
            if z.comment.startswith(b"ZMarkable:"):
                ancestor = checked(z.comment[10:].decode("ascii"))
            members = z.infolist()
            if len(members) > 8000 or sum(f.file_size for f in members) > MAX:
                raise ValueError("bundle too large")
            for f in members:
                if f.filename in files or not valid_member(doc, f.filename):
                    raise ValueError("invalid or duplicate member")
                files[f.filename] = z.read(f)
        self.stage(doc, files, from_tablet=True, ancestor=ancestor)

    @serialized
    def sync(self, api, push=False):
        pending = self.state["conflicts"]
        if push and pending:
            raise RuntimeError("resolve pending conflicts first")
        h, gen = api.root()
        v, remote = decode(api.fetch(h), h, DOC)
        for doc, entry in remote.items():
            dh = entry[0]
            idx = self.blob(dh) if (self.path / dh).exists() else api.fetch(dh)
            _, parts = decode(idx, dh, FILE)
            if len(parts) != entry[2]:
                raise ValueError("document count mismatch")
            for part, _, _, size in parts.values():
                content = (
                    self.blob(part) if (self.path / part).exists() else api.fetch(part)
                )
                if sha(content) != part or len(content) != size:
                    raise ValueError("file verification failed")
                self.blob(part, content)
            self.blob(dh, idx)
        merged, conflicts = merge(self.state["base"], self.state["local"], remote)
        if api.root() != (h, gen):
            raise RuntimeError("root moved during download")
        for doc in list(conflicts):
            if doc not in pending:
                combined = self.merge_pages(doc, conflicts[doc])
                if combined:
                    merged[doc] = combined
                    del conflicts[doc]
        # Pin the reviewed versions. Later upstream edits must be compared
        # against the reviewed remote version after the user resolves it.
        for doc, conflict in pending.items():
            conflicts[doc] = conflict
            for old, new in (
                (self.state["base"], remote),
                (self.state["local"], merged),
            ):
                if doc in old:
                    new[doc] = old[doc]
                else:
                    new.pop(doc, None)
        self.state.update(base=remote, local=merged, conflicts=conflicts)
        self.persist()
        if conflicts or not push or merged == remote:
            return
        if not remote.keys() <= merged.keys():
            raise ValueError("refusing deletion")
        for doc, entry in merged.items():
            if remote.get(doc) == entry:
                continue
            idx = self.blob(entry[0])
            _, parts = decode(idx, entry[0], FILE)
            for part, _, _, size in parts.values():
                data = self.blob(part)
                if sha(data) != part or len(data) != size:
                    raise ValueError("local blob corrupt")
                api.store(part, data)
            api.store(entry[0], idx)
        new = tree_hash(merged)
        api.store(new, encode(merged, v))
        api.commit(new, gen)
        observed, revision = api.root()
        if observed != new or revision <= gen:
            raise RuntimeError("published root not confirmed; inspect before retrying")
        self.state["base"] = merged.copy()
        self.persist()

    @serialized
    def resolve(self, doc, side):
        if side not in ("local", "remote"):
            raise ValueError("select local or remote")
        conflict = self.state["conflicts"][doc]
        choice = conflict[side]
        if choice is None and (side != "remote" or doc in self.state["base"]):
            raise ValueError("refusing to delete a server document")
        self.state.setdefault("archive", []).append(
            dict(conflict, doc=doc, selected=side)
        )
        if choice is None:
            self.state["local"].pop(doc, None)
        else:
            self.state["local"][doc] = choice
        del self.state["conflicts"][doc]
        self.persist()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "action",
        choices=(
            "pair",
            "pull",
            "push",
            "resolve",
            "stage",
            "list",
            "history",
            "export",
            "import",
        ),
    )
    parser.add_argument("--origin", default=os.getenv("ZMARKABLE_ORIGIN"))
    parser.add_argument("--id")
    parser.add_argument("--bundle", type=Path)
    parser.add_argument("--side", choices=("local", "remote", "base"))
    parser.add_argument("--archive", type=int)
    args = parser.parse_args()
    lib = Library(args.directory)
    if args.action == "history":
        for i, record in enumerate(lib.state.get("archive", [])):
            print(i, record.get("doc", "legacy"), record.get("selected", "unknown"))
        return
    if args.action == "export":
        data = lib.export(args.id, args.side, args.archive)
        with args.bundle.open("xb") as f:
            f.write(data)
    elif args.action == "import":
        lib.ingest(args.id, args.bundle.read_bytes())
    elif args.action == "resolve":
        lib.resolve(args.id, args.side)
    elif args.action == "stage":
        lib.stage(
            args.id,
            {
                p.relative_to(args.bundle).as_posix(): p.read_bytes()
                for p in args.bundle.rglob("*")
                if p.is_file() and not p.is_symlink()
            },
        )
    elif args.action != "list":
        if not args.origin or lib.state.get("origin", args.origin) != args.origin:
            parser.error("specify the paired HTTPS origin")
        api = Api(args.origin)
        token = lib.path / "device.token"
        if args.action == "pair":
            if token.exists():
                raise RuntimeError("already paired")
            device = api.request(
                "POST",
                "/token/json/2/device/new",
                dict(
                    code=getpass.getpass("Pairing code: "),
                    deviceDesc="ZMarkable",
                    deviceID=str(uuid.uuid4()),
                ),
            )
            save(token, device)
            lib.state["origin"] = args.origin
            lib.persist()
            return
        if lib.state.get("origin") != args.origin:
            raise ValueError("origin is not paired")
        api.login(token.read_text().strip())
        lib.sync(api, push=args.action == "push")
    for doc in lib.state["local"]:
        print(
            doc,
            "conflict"
            if doc in lib.state["conflicts"]
            else "local"
            if lib.state["base"].get(doc) != lib.state["local"][doc]
            else "synced",
        )


if __name__ == "__main__":
    main()
