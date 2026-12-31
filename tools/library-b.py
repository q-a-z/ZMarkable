"""Bind an empty, verified interval in THIS inactive slot B. No resizing."""
import argparse
import hashlib
from pathlib import Path
import re
import secrets
import subprocess
import uuid

desk = Path(__file__).resolve().parents[1] / "build/desk"
parser = argparse.ArgumentParser()
parser.add_argument("--provision", action="store_true", help="create both guards only in a blank interval")
parser.add_argument("--snapshot", choices=("before", "after"))
args = parser.parse_args()
identity = re.search(r"b_uuid\[16\]\s*=\s*\{([^}]+)", (desk/"settings_map.h").read_text())
fs = uuid.UUID(bytes=bytes(int(v,0) for v in identity[1].split(",") if v.strip()))
guard = f"""set -eu
set -o pipefail
dev=/dev/mmcblk0p3
guard() {{
 test "$(cat /sys/devices/platform/lpgpr/root_part)" = a
 test "$(cat /sys/class/block/mmcblk0p3/start)" = 8593442
 test "$(cat /sys/class/block/mmcblk0p3/size)" = 8388608
 test "$(cat /sys/class/block/mmcblk0p3/ro)" = 0
 if grep -q mmcblk0p3 /proc/mounts; then exit 1;fi
 hdr=$(dumpe2fs -h "$dev" 2>/dev/null)
 echo "$hdr" |grep -Eq "^Filesystem state: +clean *$"
 echo "$hdr" |grep -Eq "^Filesystem UUID: +{fs} *$"
 echo "$hdr" |grep -Eq "^Block size: +4096 *$"
 echo "$hdr" |grep -Eq "^Block count: +142889 *$"
}}
guard
"""
def remote(script):
    return subprocess.check_output(["ssh","-o","BatchMode=yes","-o","ConnectTimeout=6",
                                  "root@10.11.99.1",guard+script],text=True).strip()

if args.snapshot:
    sums = remote("""m=$(mktemp -d /tmp/bspace.XXXXXX)
mount -t ext4 -o ro,noload "$dev" "$m"
trap 'cd /; umount "$m"; rmdir "$m"' EXIT
cd "$m/boot"
for f in zmarkable.cloud zmarkable.cloud2 zmarkable.content zmarkable.ink zmarkable.settings; do
 test ! -L "$f";test -f "$f";sha256sum "$f"
done
""")
    if len(sums.splitlines()) != 5:
        raise SystemExit("Incomplete snapshot")
    baseline = desk/"library-before.sha256"
    if args.snapshot=="before":
        with baseline.open("x") as f:
            f.write(sums+"\n")
        print("Five B file fingerprints recorded")
    else:
        previous=dict(reversed(r.split()) for r in baseline.read_text().splitlines())
        for line in sums.splitlines():
            digest,name=line.split()
            print(name, "unchanged" if previous[name]==digest else "changed")
    raise SystemExit()

def digest(b):
    return hashlib.sha256(b).hexdigest()

first,last = 768*2048,3840*2048-1
header = desk/"library_map.h"
if header.exists():
    key = re.fullmatch(r'#define LIBRARY_KEY "([0-9a-f]{32})"\n',header.read_text())[1]
elif args.provision:
    key = secrets.token_hex(16)
    with header.open("x") as f:
        f.write(f'#define LIBRARY_KEY "{key}"\n')
else:
    raise SystemExit("No local binding")
def marker(side):
    return f"ZMLIB01{side}{key}"
def expected(side):
    return digest(marker(side).encode().ljust(512,b"\0"))

check = """hash() { dd if="$dev" bs=512 skip="$1" count=1 2>/dev/null |sha256sum |cut -d " " -f1; }
"""
def status():
    return remote(check+f"hash {first}\nhash {last}").splitlines()
wanted = [expected("A"),expected("B")]
current = status()
if current == wanted:
    print("Both guards match, no writes")
    raise SystemExit()
zero=digest(bytes(512))
if not args.provision or current != [zero,zero]:
    raise SystemExit("Unprovisioned, occupied or incomplete interval. No writes.")
# Use a single read-only sweep. A short read, read error or a single non-zero
# byte changes the digest. Never clear or resume a partially provisioned area.
h=hashlib.sha256()
chunk=bytes(1<<20)
for _ in range(3072):
    h.update(chunk)
script = check+f"""
got=$(dd if="$dev" bs=1048576 skip=768 count=3072 2>/dev/null |sha256sum |cut -d " " -f1)
test "$got" = {h.hexdigest()}
guard
test "$(hash {first})" = {zero}
test "$(hash {last})" = {zero}
"""
for sector,side in [(last,"B"),(first,"A")]:
    script+=f"""
printf %s {marker(side)} | dd of="$dev" bs=512 seek={sector} count=1 conv=sync,notrunc
sync
test "$(hash {sector})" = {expected(side)}
"""
remote(script)
if status()!=wanted:
    raise SystemExit("Read-back failed")
print("Provisioned and verified two guard sectors in inactive B")
