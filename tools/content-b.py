"""Provision a separate two-bank UI content file only on the inactive B partition. Generate local binding."""

import pathlib, secrets, struct, subprocess


def remote(command):
    return subprocess.check_output(
        ["ssh", "-o", "BatchMode=yes", "root@10.11.99.1", command]
    )


token = secrets.token_hex(16)
ino = int(
    remote(
        """set -eu
test "$(cat /sys/devices/platform/lpgpr/root_part)" = a
test "$(cat /sys/class/block/mmcblk0p3/size)" = 8388608
test "$(cat /sys/class/block/mmcblk0p3/start)" = 8593442
m=/tmp/slot-b
! grep -q "^/dev/mmcblk0p3 " /proc/mounts || exit 1
mkdir -p "$m"
mount -o rw /dev/mmcblk0p3 "$m"
trap 'cd /; umount "$m"; rmdir "$m"' EXIT
cd "$m"
test -d boot && test ! -L boot || exit 1
p=boot/zmarkable.content
test ! -L "$p"
if [ ! -e "$p" ]; then
  umask 077
  set -C
  test "$(df -k "$m" | tail -n 1 | awk '{print $4}')" -ge 960
  for i in 0 1; do
    printf ZCONTENT%s TOKEN
    dd if=/dev/zero bs=4056 count=1 2>/dev/null
  done > "$p"
  dd if=/dev/zero bs=4096 count=160 >> "$p" 2>/dev/null
  sync
fi
test -f "$p"
test "$(stat -c %s "$p")" = 663552
stat -c %i "$p"
cd /
""".replace("TOKEN", token)
    )
)


def block(n):
    if not 0 <= n < 1048576:
        raise ValueError(n)
    data = remote(f"dd if=/dev/mmcblk0p3 bs=4096 count=1 skip={n} 2>/dev/null")
    if len(data) != 4096:
        raise IOError("short read")
    return data


def check(ok):
    if not ok:
        raise ValueError("Unexpected ext4 layout or missing content marker")


sb = block(0)[1024:]
check(
    sb[56:58] == b"\x53\xef"
    and struct.unpack_from("<I", sb, 24)[0] == 2
    and struct.unpack_from("<H", sb, 88)[0] == 256
    and struct.unpack_from("<H", sb, 254)[0] == 64
)
group, idx = divmod(ino - 1, struct.unpack_from("<I", sb, 40)[0])
check(group < 64)
table = struct.unpack_from("<I", block(1), group * 64 + 8)[0]
inode_block = table + idx // 16
pos = idx % 16 * 256
inode = block(inode_block)[pos : pos + 256]
check(
    inode[0] & 0o77 == 0
    and struct.unpack_from("<H", inode, 26)[0] == 1
    and struct.unpack_from("<I", inode, 4)[0] == 663552
    and struct.unpack_from("<H", inode, 40)[0] == 0xF30A
)
entries, maximum, depth = struct.unpack_from("<HHH", inode, 42)
check(1 <= entries <= 4 and maximum == 4 and depth == 0)
total = 0
for i in range(entries):
    logical, count, hi, data = struct.unpack_from("<IHHI", inode, 52 + i * 12)
    check(
        logical == total
        and 0 < count <= 162
        and not hi
        and data > 0
        and data + count <= 1048576
    )
    if i == 0:
        first = data
        check(count >= 2)
    total += count
check(total == 162)
marker = block(first)[:40]
check(marker.startswith(b"ZCONTENT") and marker == block(first + 1)[:40])
int(marker[8:], 16)
out = pathlib.Path("build/desk/content_map.h")
out.write_text(f"""#define CONTENT_INODE_BLOCK {inode_block}u
#define CONTENT_INODE_OFFSET {pos}u
#define CONTENT_MARKER "{marker.decode()}"
static const unsigned char content_extent[60] = {{{",".join(map(str, inode[40:100]))}}};
""")
print("Content file in B verified, extents", entries)
