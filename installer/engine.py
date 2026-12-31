"""Private backend for the ZMarkable macOS installer. USB only."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
import profile_record as owner

MAGIC = b"ZM_STORAGE_V1!!\0"
FILES = (("settings", 2, b"ZMARK01-"), ("cloud", 4096, b"ZCLOUD1-"),
         ("cloud2", 512, b"ZCLOUD1-"), ("ink", 2048, b"ZPDFINK-"),
         ("content", 162, b"ZCONTENT"))
FIRST, LAST = 768*2048, 3840*2048-1
SSH = ["/usr/bin/ssh", "-T", "-oControlPath=~/.ssh/zm-%C", "-oBatchMode=yes", "-oStrictHostKeyChecking=yes",
       "-oConnectTimeout=8", "-oServerAliveInterval=10", "-oServerAliveCountMax=3",
       "root@10.11.99.1"]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def stock_command(parts):
    # Only read matching system files. Never interpolate a path from the manifest.
    commands = []
    for i, (_, length, digest, start) in enumerate(parts):
        if i < 2:
            pattern = ('cumulus_bridge.bit', '*.eink')[i]
            commands.append(f"""
found=
for root in /usr /lib /opt /boot; do
    test -d "$root" || continue
    found=$(find "$root/" -type f -name '{pattern}' -size {length}c -print |
        while IFS= read -r candidate; do
            if test "$(hash "$candidate")" = {digest}; then printf '%s\n' "$candidate"; fi
        done)
    test -z "$found" || break
done
test -n "$found" || refuse "Compatible {pattern} missing on stock A"
cat "$(printf '%s\n' "$found" | head -n 1)"
""")
        else:
            # Read a bounded region from the verified stock kernel container.
            skip, prefix = divmod(start, 4096)
            blocks = (prefix + length + 4095) // 4096
            commands.append(f"dd if=/boot/fitImage bs=4096 skip={skip} count={blocks} 2>/dev/null")
    return "\n".join(commands)


def hydrate(blank, info, read):
    parts = info["parts"]
    require(len(parts) == 6 and sha(blank) == info["stripped"], "Damaged installer resources.")
    result = bytearray(blank)
    for i, (dest, length, digest, start) in enumerate(parts):
        require(0 < length <= 1024*1024 and 0 <= dest <= len(blank)-length and
                blank[dest:dest+length] == bytes(length) and re.fullmatch('[a-f0-9]{64}',digest) and
                (start is None if i < 2 else type(start) is int and 0 <= start < 64*1024*1024),
                "Invalid stock component map.")
    stream = read(stock_command(parts))
    for dest, length, digest, start in parts:
        prefix = 0 if start is None else start % 4096
        size = length if start is None else ((prefix + length + 4095)//4096)*4096
        data, stream = stream[prefix:prefix+length], stream[size:]
        require(len(data) == length and sha(data) == digest, "Stock component mismatch.")
        result[dest:dest+length] = data
    require(not stream and sha(result) == info["template"], "Reconstructed firmware mismatch.")
    return bytes(result)


def image(template, meta, table, profile=None):
    require(sha(template) == meta["template"] and len(table) == 660 and table.startswith(MAGIC),
            "Invalid installer image or storage map.")
    offset, size, digest = (meta[k] for k in ("offset", "size", "digest"))
    old = template[offset:offset+size]
    require(bytes.fromhex(sha(old)) == template[digest:digest+32] and
            old.count(MAGIC) == 1 and MAGIC+bytes(644) in old, "Invalid FIT payload.")
    new = old.replace(MAGIC+bytes(644), table, 1)
    require(old.count(owner.TAG)==1 and old.count(owner.EMPTY)==1, "Invalid profile slot.")
    new = new.replace(owner.EMPTY, owner.validate(profile if profile is not None else owner.pack()), 1)
    result = bytearray(template)
    result[offset:offset+size] = new
    result[digest:digest+32] = bytes.fromhex(sha(new))
    return bytes(result)


def binding(inodes, block, guards):
    """Match the firmware's ext4 checks. No inode traversal outside B's ext4."""
    sb = block(0)[1024:]
    def num(buf, pos):
        return struct.unpack_from("<I", buf, pos)[0]
    require(sb[56:58] == b"\x53\xef" and num(sb, 4) == 142889 and num(sb, 336) == 0
            and num(sb, 24) == 2 and sb[88:90] == b'\x00\x01' and sb[254:256] == b'@\0'
            and num(sb, 40) > 0 and len(inodes) == 5, "Unsupported B filesystem.")
    groups = block(1)
    records = bytearray()
    occupied = set()
    for ino, (name, blocks, prefix) in zip(inodes, FILES):
        group, idx = divmod(ino-1, num(sb, 40))
        require(0 <= group < 64 and groups[group*64+40:group*64+44] == bytes(4), "Bad inode group.")
        n = num(groups, group*64+8) + idx//16
        pos = idx%16*256
        raw = block(n)[pos:pos+256]
        magic, count, limit, depth = struct.unpack_from("<HHHH", raw, 40)
        require(raw[0]&63 == 0 and raw[1]&240 == 128 and raw[26:28] == b"\1\0" and
                num(raw, 4) == blocks*4096 and not num(raw, 108) and num(raw, 32)&0x80000
                and (magic, limit, depth) == (0xf30a, 4, 0) and 1 <= count <= 4,
                "Invalid inode or fragmented volume: "+name)
        total = 0
        for i in range(count):
            logical, length, hi, base = struct.unpack_from("<IHHI", raw, 52+i*12)
            require(logical == total and not hi and 0 < length <= blocks and
                    1 < base <= 142889-length and not occupied.intersection(range(base, base+length)),
                    "Unsafe extent: "+name)
            occupied.update(range(base, base+length))
            if not i:
                first = base
                require(length >= 2, "Fragmented markers.")
            total += length
        marker = block(first)[:40]
        require(total == blocks and re.fullmatch(prefix+b"[0-9a-f]{32}", marker) and
                marker == block(first+1)[:40], "Invalid storage marker: "+name)
        if name == "settings":
            settings = first
        records.extend(struct.pack("<II", n, pos)+marker+raw[40:100])
    a, b = guards
    require(re.fullmatch(b"ZMLIB01A[0-9a-f]{32}", a[:40]) and a[40:] == bytes(472)
            and b == b"ZMLIB01B"+a[8:], "Library guards missing or inconsistent.")
    return MAGIC + sb[104:120] + struct.pack("<I", settings) + records + a[:41]+b[:41]+bytes(2)


CHECK = r"""
set -eu
set -o pipefail
export LC_ALL=C
L=/sys/devices/platform/lpgpr
dev=/dev/mmcblk0p3
refuse(){ echo "$*" >&2; exit 1; }
test "$(tr -d '\000' </sys/firmware/devicetree/base/model)" = 'reMarkable Ferrari' || refuse "Unsupported model"
test "$(cat $L/root_part)" = a && test "$(cat $L/roota_errcnt)" = 0 &&
test "$(cat $L/secboot)" = unlocked && test "$(cat $L/swu_applied)" = 0 &&
test "$(cat $L/swu_recovery)" = 0 || refuse "Wait for a confirmed, unlocked A boot"
if grep -q RESCUE=1 /proc/cmdline; then refuse "Rescue mode"; fi
test "$(cat /sys/class/power_supply/max1726x_battery/capacity)" -ge 30 || refuse "Charge tablet to 30% first"
boot(){ mmc extcsd read /dev/mmcblk0 | sed -n 's/^Boot configuration bytes \[PARTITION_CONFIG: \(0x[0-9a-f]*\)\]$/\1/p'; }
test "$(boot)" = 0x08 || refuse "Unexpected boot selector"
test "$(cat /sys/class/block/mmcblk0p3/start)" = 8593442 &&
test "$(cat /sys/class/block/mmcblk0p3/size)" = 8388608 &&
test "$(cat /sys/class/block/mmcblk0p3/ro)" = 0 || refuse "Unsupported layout"
hash(){ sha256sum "$1" | cut -d ' ' -f1; }
test "$(hash /boot/fitImage)" = STOCK || refuse "Stock version mismatch"
if grep -q mmcblk0p3 /proc/mounts; then refuse "B already mounted"; fi
hdr=$(dumpe2fs -h "$dev" 2>/dev/null)
echo "$hdr" | grep -Eq '^Filesystem state: +clean *$' &&
echo "$hdr" | grep -Eq '^Block count: +142889 *$' &&
echo "$hdr" | grep -Eq '^Block size: +4096 *$' || refuse "Unexpected B filesystem"
"""
MOUNT = r"""
m=$(mktemp -d /tmp/zm-install.XXXXXX)
mount -t ext4 -o MODE "$dev" "$m"
trap 'cd /; umount "$m"; rmdir "$m"' EXIT
test ! -L "$m/boot" && test -d "$m/boot" || refuse "Invalid B boot directory"
cd "$m/boot"
test ! -L fitImage.stock-link
if test -L fitImage; then
 stock=$(readlink fitImage)
 kind=stock
else
 test -f fitImage && test -f fitImage.stock-link && test "$(stat -c %h fitImage)" = 1 || refuse "Unknown B kernel"
 stock=$(cat fitImage.stock-link)
 kind=$(hash fitImage)
fi
case "$stock" in fitImage-*) ;; *) refuse "Invalid stock link";; esac
case "$stock" in *[!A-Za-z0-9._+-]*) refuse "Unsafe stock path";; esac
test -f "$stock" && test ! -L "$stock" || refuse "Original B kernel missing"
"""
REPORT = r"""
echo "$kind"
echo "$stock"
stat -f -c '%f %S' .
for file in settings cloud cloud2 ink content; do
 p=zmarkable.$file
 test ! -L "$p"
 if test -f "$p"; then stat -c '%i %s %h' "$p"; hash "$p"
 elif test ! -e "$p"; then echo absent; echo -
 else refuse "Unexpected B file"; fi
done
"""


def parse(report, size, provisioned=False):
    kind, stock, space, *rows = report.splitlines()
    require(len(rows) == 10 and re.fullmatch(r"fitImage-[a-zA-Z0-9._+-]+", stock),
            "Invalid B inventory.")
    free, unit = map(int, space.split())
    fresh = all(v == 'absent' for v in rows[::2])
    require(unit == 4096 and free*unit >= size + 4*1024**2 +
            (sum(f[1]*4096 for f in FILES) if fresh else 0), "Not enough space to stage safely.")
    if fresh:
        require(kind == 'stock', "Missing volumes on an existing installation.")
        return "install", []
    require((provisioned and kind == "stock") or re.fullmatch("[a-f0-9]{64}", kind), "Incomplete installation. Existing data kept.")
    ids = []
    for row, (name, n, _) in zip(rows[::2], FILES):
        require(row.endswith(" %d 1" % (n*4096)), "Incomplete storage: "+name)
        ids.append(int(row.split()[0]))
    return "update", ids


def remote(cmd, data=None, mode=None):
    if mode:
        cmd = MOUNT.replace("MODE", mode)+cmd
    # A running as a guest of default B may have pre-armed the next boot.
    check = CHECK.replace("STOCK", meta["stock"])
    # Accept only the explicit paired state, never a generic pending update.
    check = check.replace('test "$(cat $L/swu_applied)" = 0',
        'test "$(cat $L/swu_applied)" = "$expected_swu"')
    check = check.replace('test "$(boot)" = 0x08', 'test "$(boot)" = "$expected_boot"')
    check = """set -eu
expected_boot=0x08
expected_swu=0
if test -f /run/zmarkable-return-armed; then
 test "$(cat /sys/devices/platform/lpgpr/rootb_errcnt)" = 0 || exit 1
 expected_boot=0x10
 expected_swu=1
fi
""" + check
    proc = subprocess.run(SSH+[check+cmd],
                          input=data or b"", stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if proc.returncode:
        if proc.returncode==255 and (b"Permission denied" in proc.stderr or b"Host key verification failed" in proc.stderr):
            raise ValueError("Stock SSH is not ready. Open First connection in the installer. Keep the Terminal session open during installation.")
        raise ValueError(proc.stderr.decode(errors="replace").strip()[-320:] or "USB check failed. Check B before retrying.")
    return proc.stdout


def inventory():
    return remote(REPORT, mode="ro,noload").decode()


def get_table(ids):
    cache = {}
    def block(n):
        require(0 <= n < 142889, "Invalid block.")
        if n not in cache:
            cache[n] = remote(f'dd if="$dev" bs=4096 skip={n} count=1 2>/dev/null')
            require(len(cache[n]) == 4096, "Short read.")
        return cache[n]
    guards = remote(''.join(f'dd if="$dev" bs=512 skip={n} count=1 2>/dev/null\n' for n in (FIRST,LAST)))
    return binding(ids, block, (guards[:512], guards[512:]))


def stamp(report, table):
    return sha(report.encode()+table+meta["template"].encode())


def inspect():
    report = inventory()
    kind, ids = parse(report, len(template))
    table = get_table(ids) if ids else b""
    return report, kind, table, stamp(report, table)


def provision(package, default="A"):
    require(default in ("A","B"), "Invalid default OS.")
    # No creation until the complete area, including both guards, is blank.
    h = hashlib.sha256()
    for _ in range(3072):
        h.update(bytes(1048576))
    check = 'test "$(dd if="$dev" bs=1048576 skip=768 count=3072 2>/dev/null | sha256sum | cut -d " " -f1)" = '+h.hexdigest()+' || refuse "B extension is occupied"\n'
    key = secrets.token_hex(16)
    for sector, side in [(LAST, 'B'), (FIRST, 'A')]:
        mark = "ZMLIB01"+side+key
        check += f'''printf %s {mark} | dd of="$dev" bs=512 seek={sector} count=1 conv=sync,notrunc 2>/dev/null
sync
test "$(dd if="$dev" bs=512 skip={sector} count=1 2>/dev/null | sha256sum | cut -d " " -f1)" = {sha(mark.encode().ljust(512,bytes(1)))}
'''
    remote(check)
    script = 'test "$kind" = stock\numask 077\nset -C\n'
    for name, count, prefix in FILES:
        mark = prefix.decode()+secrets.token_hex(16)
        script += f'''p=zmarkable.{name}
test ! -e "$p" && test ! -L "$p" || exit 1
for i in 1 2; do
 printf %s {mark}
 dd if=/dev/zero bs=4056 count=1 2>/dev/null
done > "$p"
'''
        if name == "settings" and default == "B":
            script += 'printf ZMI1-B | dd of="$p" bs=1 seek=3584 conv=notrunc 2>/dev/null\n'
        if count > 2:
            script += f'dd if=/dev/zero bs=4096 count={count-2} 2>/dev/null >> "$p"\n'
    script += f'''dd of=zmarkable.content bs=4096 seek=2 conv=notrunc 2>/dev/null
sync
test "$(dd if=zmarkable.content bs=4096 skip=2 count=80 2>/dev/null | sha256sum | cut -d " " -f1)" = {sha(package)}
'''
    remote(script, package, mode="rw")


def verified_profile(data, digest, table):
    require(sha(data) == digest and b"ferrari-os probe radio" in data and
            data.count(MAGIC) == 1 and table in data, "Firmware or storage binding mismatch.")
    return owner.extract(data)


def installed(report, table):
    data = remote("cat fitImage", mode="ro,noload")
    return data, verified_profile(data, report.splitlines()[0], table)


def history(table, current):
    require(re.fullmatch("[0-9a-f]{64}", current), "Invalid version.")
    return Path("Backups")/(sha(table)+"-"+current+".previous")


def remember(table, current, previous):
    require(re.fullmatch("[0-9a-f]{64}", previous), "Invalid prior version.")
    path = history(table, current)
    tmp = path.with_suffix("."+secrets.token_hex(8))
    with tmp.open("x") as f:
        f.write(previous)
        f.flush()
        os.fsync(f.fileno())
    tmp.replace(path)


def previous(table, current, profile):
    path = history(table, current)
    require(path.is_file() and not path.is_symlink(), "No matching backup on this Mac.")
    digest = path.read_text()
    require(re.fullmatch("[0-9a-f]{64}", digest) and digest != current, "Invalid rollback record.")
    backup = path.parent/(digest+".fit")
    require(backup.is_file() and not backup.is_symlink(), "Backup not found.")
    data = backup.read_bytes()
    require(verified_profile(data, digest, table) == profile, "Backup belongs to another owner.")
    return data


def rollback(expected):
    report, kind, table, _ = inspect()
    require(kind == "update" and report.splitlines()[0] == expected, "B changed. Check again.")
    data, profile = installed(report, table)
    payload = previous(table, expected, profile)
    preserve(report, data)
    require(inventory() == report, "Tablet state changed.")
    print("Restoring verified previous firmware", flush=True)
    return commit(report, payload)


def preserve(report, data):
    old = report.splitlines()[0]
    folder = Path.cwd()/"Backups"
    folder.mkdir(mode=0o700, exist_ok=True)
    if old != "stock":
        require(sha(data) == old and b"ferrari-os probe radio" in data, "Unknown installed image.")
    path = folder/(sha(data)+".fit")
    if not path.exists():
        with path.open("xb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
    require(sha(path.read_bytes()) == sha(data), "Backup verification failed.")


def commit(report, payload):
    kind, stock = report.splitlines()[:2]
    require(kind == 'stock' or re.fullmatch('[a-f0-9]{64}', kind), "Invalid image ID.")
    require(re.fullmatch(r"fitImage-[a-zA-Z0-9._+-]+", stock), "Invalid stock name.")
    digest = sha(payload)
    script = f'''
test "$kind" = "{kind}" && test "$stock" = "{stock}" || refuse "B changed"
test "$(stat -f -c %f .)" -ge {(len(payload)+4095)//4096+1024} || refuse "Insufficient staging space"
stage=$(mktemp ./fitImage.zm.XXXXXX)
cat > "$stage"
sync
test "$(hash "$stage")" = {digest} || refuse "Staged image damaged"
if test "$kind" = stock; then
 test ! -e fitImage.stock-link
 printf '%s\\n' "$stock" > fitImage.stock-link
 sync
fi
mv -f "$stage" fitImage
sync
test "$(hash fitImage)" = {digest} || refuse "Readback failed"
'''
    remote(script, payload, mode="rw")
    after = inventory().splitlines()
    before = report.splitlines()
    require(after[0] == digest and after[1] == before[1] and after[3:] == before[3:],
            "Unexpected change during installation. Leave A running.")
    return digest


def install(expected, *options):
    print("Checking storage again", flush=True)
    report, kind, table, current = inspect()
    require(current == expected, "Tablet state changed. Check again.")
    print("Saving previous boot image on Mac", flush=True)
    if kind == "install":
        default = options[3] if len(options)==4 else "A"
        require(len(options)<=4 and default in ("A","B"), "Invalid first setup.")
        profile = owner.setup(*options[:3])
        preserve(report, remote("cat fitImage", mode="ro,noload"))
        print("Checking 3 GiB and preparing new storage", flush=True)
        provision(package,default)
        report = inventory()
        rows = report.splitlines()
        require(rows[0] == 'stock', "B changed during provisioning.")
        _, ids = parse(report, len(template), provisioned=True)
        require(ids, 'Missing new volumes.')
        table = get_table(ids)
    else:
        require(not options, "Cannot change owner during an update.")
        data, profile = installed(report, table)
        preserve(report, data)
    print("Verifying personalized firmware", flush=True)
    payload = image(template, meta, table, profile)
    if kind == "update":
        old = report.splitlines()[0]
        if sha(payload) == old:
            return old
        remember(table, sha(payload), old)
    require(inventory() == report, "B changed before staging.")
    print("Writing B and verifying five storage files", flush=True)
    return commit(report, payload)


def start(expected):
    require(re.fullmatch("[a-f0-9]{64}", expected), "No verified installation.")
    report, kind, table, _ = inspect()
    require(kind == "update" and expected == report.splitlines()[0], "B changed.")
    data, profile = installed(report, table)
    if sha(image(template, meta, table, profile)) != expected:
        # A previous release can start only if its exact backup was verified.
        backup = Path("Backups")/(expected+".fit")
        require(backup.is_file() and not backup.is_symlink() and backup.read_bytes() == data,
                "No verified backup for the restored image.")
    remote(f'''
test "$kind" = {expected}
cd /
umount "$m"
trap - EXIT
rmdir "$m"
if test "$(boot)" = 0x10 && test -f /run/zmarkable-return-armed; then
 sync
 (sleep 2; reboot) </dev/null >/dev/null 2>&1 &
 exit 0
fi
test "$(boot)" = 0x08 && test "$(cat $L/roota_errcnt)" = 0 || exit 1
echo 0 > "$L/rootb_errcnt"
echo 1 > "$L/swu_applied"
mmc extcsd write 179 16 /dev/mmcblk0
test "$(boot)" = 0x10
sync
(sleep 2; reboot) </dev/null >/dev/null 2>&1 &
''', mode="ro,noload")


def main():
    global template, package, meta
    os.umask(0o077)
    os.chdir(sys.argv.pop(1))
    lock = open("installer.lock", "a")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    meta = json.loads((ROOT/"manifest.json").read_text())
    template = (ROOT/"template.fit").read_bytes()
    package = (ROOT/"default.zmp").read_bytes()
    require(sha(package) == meta["package"] and 16 < len(package) <= 320*1024,
            "Invalid UI package.")
    package = package.ljust(320*1024, bytes(1))
    action, *params = sys.argv[1:]
    if action not in ("remove", "rollback"):
        template = hydrate(template, meta, remote)
        image(template, meta, MAGIC+bytes(644))
    print(dispatch(action,params))


def dispatch(action,params):
    import launcher
    stock=meta["stock"]
    if action == "start":
        start(*params)
        return "started"
    state=launcher.probe(remote,stock)
    style,current,_=state
    if action=="check":
        report,kind,table,ticket=inspect()
        if not table:
            return f"install {ticket} {style}"
        digest=report.splitlines()[0]
        _,profile=installed(report,table)
        if sha(image(template,meta,table,profile))!=digest:
            return f"update {ticket} {style}"
        if not launcher.matches(state,stock,digest):
            return f"repair {ticket} {style}"
        result="recoverable" if history(table,digest).is_file() else "ready"
        return f"{result} {digest} {style}"
    require(len(params)>=2 and params[1]==style,"Power button configuration changed. Check again.")
    expected=params[0]
    if action=="remove":
        remote('test ! -e /run/zmarkable-return-armed || refuse "Choose reMarkable OS in Launcher first, then switch to A again."')
        require(inventory().splitlines()[0]==expected,"B changed.")
        launcher.apply(remote,stock,state)
        return "removed"
    if action=="rollback":
        digest=rollback(expected)
        data=remote("cat fitImage",mode="ro,noload")
        require(sha(data)==digest,"Restored image mismatch.")
        supports=b'ZMB1-' in data and b'3 times to switch OS' in data
        launcher.apply(remote,stock,state,digest if supports else None)
        return f"restored {digest} {style if supports else 'legacy'}"
    require(action=="install","Invalid installer action.")
    digest=install(expected,*params[2:])
    print("Verifying power button switching",flush=True)
    try:
        launcher.apply(remote,stock,state,digest)
    except Exception as exc:
        raise ValueError(f"B verified. Keep A running and use Check tablet to repair switching. {exc}") from exc
    report,_,layout,_=inspect()
    require(report.splitlines()[0]==digest,"Firmware changed during switch setup.")
    result="recoverable" if history(layout,digest).is_file() else "ready"
    return f"{result} {digest} {style}"


if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        print(str(e), file=sys.stderr)
        sys.exit(1)
