"""Provision two 4K records only on the inactive B partition. Generate local binding."""
import pathlib, secrets, struct, subprocess

def remote(command):
    return subprocess.check_output(['ssh','-o','BatchMode=yes','root@10.11.99.1',command])

token = secrets.token_hex(16)
ino = int(remote("""set -eu
test "$(cat /sys/devices/platform/lpgpr/root_part)" = a
test "$(cat /sys/class/block/mmcblk0p3/size)" = 8388608
test "$(cat /sys/class/block/mmcblk0p3/start)" = 8593442
m=/tmp/slot-b
mkdir -p "$m"
mount -o rw /dev/mmcblk0p3 "$m"
trap 'umount "$m"; rmdir "$m"' EXIT
cd "$m"
test ! -L boot
p=boot/zmarkable.settings
test ! -L "$p"
if [ ! -e "$p" ]; then
  umask 077
  set -C
  for i in 0 1; do
    printf ZMARK01-%s TOKEN
    dd if=/dev/zero bs=4056 count=1 2>/dev/null
  done > "$p"
  sync
fi
test -f "$p"
test "$(stat -c %s "$p")" = 8192
stat -c %i "$p"
cd /
""".replace('TOKEN',token)))
def block(n):
    if not 0 <= n < 1048576: raise ValueError(n)
    data = remote(f'dd if=/dev/mmcblk0p3 bs=4096 count=1 skip={n} 2>/dev/null')
    if len(data)!=4096: raise IOError("short read")
    return data

def check(ok):
    if not ok: raise ValueError('Unexpected ext4 layout or missing settings marker')
sb=block(0)[1024:]
check(sb[56:58]==b'\x53\xef' and struct.unpack_from('<I',sb,24)[0]==2 and
      struct.unpack_from('<H',sb,88)[0]==256 and struct.unpack_from('<H',sb,254)[0]==64)
group,idx=divmod(ino-1,struct.unpack_from('<I',sb,40)[0])
check(group<64)
table=struct.unpack_from('<I',block(1),group*64+8)[0]
inode_block=table+idx//16
pos=idx%16*256
inode=block(inode_block)[pos:pos+256]
check(inode[0]&0o77==0 and struct.unpack_from('<H',inode,26)[0]==1 and
      struct.unpack_from('<I',inode,4)[0]==8192 and struct.unpack_from('<HHHH',inode,40)==(0xf30a,1,4,0))
logical,count,hi,data=struct.unpack_from('<IHHI',inode,52)
check((logical,count,hi)==(0,2,0))
marker=block(data)[:40]
check(marker.startswith(b'ZMARK01-') and marker==block(data+1)[:40])
int(marker[8:],16)
out=pathlib.Path("build/desk/settings_map.h")
out.parent.mkdir(parents=True,exist_ok=True)
out.write_text(f"""#define B_START 8593442u
#define B_COUNT 8388608u
#define FILE_BLOCK {data}u
#define INODE_BLOCK {inode_block}u
#define INODE_OFFSET {pos}u
#define FILE_MARKER "{marker.decode()}"
static const unsigned char b_uuid[16] = {{{','.join(map(str,sb[104:120]))}}};
""")
print('B settings file verified, inode',ino,'blocks',data,data+1)
