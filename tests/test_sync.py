import io
import zipfile
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rmf_sync import Library, sha, tree_hash, encode, decode, DOC, FILE, Api

ID = "e50ec01b-bd46-4076-add3-3d6087c390b8"


def bundle(body):
    return {
        ID + ".metadata": b'{"visibleName":"Test"}',
        ID + ".content": b"{}",
        ID + "/page.rm": body,
    }


class Store:
    def __init__(self):
        self.items = {}
        self.generation = 1
        self.commits = 0
        self.data = {}
        self.race = False

    def root(self):
        h = tree_hash(self.items)
        self.data[h] = encode(self.items, 4)
        return h, self.generation

    def fetch(self, h):
        return self.data[h]

    def store(self, h, data):
        self.data[h] = data

    def commit(self, h, gen):
        if self.race or self.generation != gen:
            raise RuntimeError("412")
        _, self.items = decode(self.data[h], h, DOC)
        self.generation += 1
        self.commits += 1


class TestSync(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.a = Library(Path(t.name) / "a")
        self.b = Library(Path(t.name) / "b")
        self.s = Store()
        self.a.stage(ID, bundle(b"first"))
        self.a.sync(self.s, True)
        self.b.sync(self.s)

    def test_roundtrip(self):
        self.assertEqual(self.b.blob(sha(b"first")), b"first")
        self.b.stage(ID, bundle(b"edit"))
        self.b.sync(self.s, True)
        self.a.sync(self.s)
        self.a.sync(self.s, True)
        self.assertEqual(self.a.blob(sha(b"edit")), b"edit")
        self.assertEqual(self.s.commits, 2)

    def test_conflict(self):
        self.b.stage(ID, bundle(b"b"))
        self.a.stage(ID, bundle(b"a"))
        self.a.sync(self.s, True)
        self.b.sync(self.s, True)
        self.assertIn(ID, self.b.state["conflicts"])
        self.assertEqual(self.s.commits, 2)
        with self.assertRaises(RuntimeError):
            Library(self.b.path).sync(self.s, True)
        self.b.resolve(ID, "local")
        self.b.sync(self.s, True)
        self.assertEqual(self.s.commits, 3)
        for value in (b"b", b"a", b"first"):
            self.assertEqual(self.b.blob(sha(value)), value)

    def test_disjoint_pages(self):
        def pages(a, b):
            return {
                **bundle(a),
                ID + "/second.rm": b,
                ID + ".content": b'{"fileType":"notebook"}',
            }

        self.a.stage(ID, pages(b"1", b"2"))
        self.a.sync(self.s, True)
        self.b.sync(self.s)
        self.a.stage(ID, pages(b"A", b"2"))
        self.b.stage(ID, pages(b"1", b"B"))
        self.a.sync(self.s, True)
        self.b.sync(self.s, True)
        self.assertFalse(self.b.state["conflicts"])
        self.a.sync(self.s)
        with zipfile.ZipFile(io.BytesIO(self.a.export(ID))) as z:
            self.assertEqual(z.read(ID + "/page.rm"), b"A")
            self.assertEqual(z.read(ID + "/second.rm"), b"B")

    def test_conflict_export_after_restart(self):
        self.b.stage(ID, bundle(b"local"))
        self.a.stage(ID, bundle(b"remote"))
        self.a.sync(self.s, True)
        self.b.sync(self.s, True)
        client = Library(self.b.path)
        for side in ("local", "remote", "base"):
            with zipfile.ZipFile(io.BytesIO(client.export(ID, side))) as z:
                self.assertEqual(
                    z.read(ID + "/page.rm"),
                    b"first" if side == "base" else side.encode(),
                )
        client.resolve(ID, "remote")
        client.sync(self.s, True)
        self.assertEqual(self.s.commits, 2)
        with zipfile.ZipFile(
            io.BytesIO(Library(self.b.path).export(ID, "local", 0))
        ) as z:
            self.assertEqual(z.read(ID + "/page.rm"), b"local")

    def test_unrelated_doc_sync_does_not_clear_conflict(self):
        self.b.stage(ID, bundle(b"local"))
        self.a.stage(ID, bundle(b"remote"))
        self.a.sync(self.s, True)
        self.b.sync(self.s)
        other = "bbdb2134-dabe-4603-a8c0-6a987b853129"
        self.a.stage(other, {other + ".metadata": b"{}", other + ".content": b"{}"})
        self.a.sync(self.s, True)
        self.b.sync(self.s)
        self.assertIn(other, self.b.state["local"])
        self.assertIn(ID, self.b.state["conflicts"])
        with self.assertRaises(RuntimeError):
            self.b.sync(self.s, True)

    def test_edit_while_reviewing(self):
        self.b.stage(ID, bundle(b"local"))
        self.a.stage(ID, bundle(b"old remote"))
        self.a.sync(self.s, True)
        self.b.sync(self.s)
        reviewed = self.b.state["conflicts"][ID].copy()
        self.a.stage(ID, bundle(b"new remote"))
        self.a.sync(self.s, True)
        self.b.sync(self.s)
        self.assertEqual(self.b.state["conflicts"][ID], reviewed)
        self.b.resolve(ID, "local")
        self.b.sync(self.s, True)
        self.assertEqual(self.s.commits, 3)
        self.assertEqual(self.b.state["conflicts"][ID]["remote"], self.s.items[ID])

    def test_withdrawn_remote(self):
        self.s.items = {}
        self.b.sync(self.s)
        self.b.resolve(ID, "remote")
        self.b.sync(self.s, True)
        self.assertNotIn(ID, self.b.state["local"])
        self.assertEqual(self.s.commits, 1)
        with zipfile.ZipFile(io.BytesIO(self.b.export(ID, "local", 0))) as z:
            self.assertEqual(z.read(ID + "/page.rm"), b"first")

    def test_no_unverified_commit(self):
        self.b.stage(ID, bundle(b"offline"))
        self.s.commit = lambda *_: None
        with self.assertRaises(RuntimeError):
            self.b.sync(self.s, True)
        state = Library(self.b.path).state
        self.assertNotEqual(state["base"], state["local"])

    def test_stale_writer(self):
        stale = Library(self.b.path)
        self.b.stage(ID, bundle(b"new"))
        with self.assertRaises(RuntimeError):
            stale.stage(ID, bundle(b"stale"))
        self.assertEqual(Library(self.b.path).state, self.b.state)

    def test_corrupt(self):
        before = self.b.file.read_bytes()
        self.a.stage(ID, bundle(b"third"))
        self.a.sync(self.s, True)
        self.s.data[sha(b"third")] = b"other"
        with self.assertRaises(ValueError):
            self.b.sync(self.s)
        self.assertEqual(self.b.file.read_bytes(), before)

    def test_race(self):
        self.b.stage(ID, bundle(b"local"))
        self.s.race = True
        with self.assertRaises(RuntimeError):
            self.b.sync(self.s, True)
        self.assertNotEqual(self.b.state["local"], self.b.state["base"])
        self.assertEqual(self.s.commits, 1)

    def test_no_deletion(self):
        self.s.items = {}
        self.b.sync(self.s, True)
        self.assertIn(ID, self.b.state["conflicts"])
        self.assertEqual(self.s.commits, 1)

    def test_wire_index(self):
        raw = b"3\n" + sha(b"one").encode() + b":0:page.rm:0:3\n"
        _, entries = decode(raw, sha(bytes.fromhex(sha(b"one"))), FILE)
        self.assertEqual(encode(entries), raw)
        with self.assertRaises(ValueError):
            decode(raw + raw[2:], tree_hash(entries), FILE)

    def test_https_only(self):
        for url in [
            "http://cloud.invalid",
            "https://user@cloud.invalid",
            "https://cloud.invalid/other",
        ]:
            with self.assertRaises(ValueError):
                Api(url)


if __name__ == "__main__":
    unittest.main()
