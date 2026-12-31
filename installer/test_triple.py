import subprocess
from triple import render
s=render('a'*64,'b'*64)
subprocess.run(['bash','-n'],input=s,text=True,check=True)
def replay(presses,expected):
    seq=''.join(f'Event: time {t//1000}.{(t%1000)*1000:06d}, type 1 (EV_KEY), code 116 (KEY_POWER), value {v}\n' for start,end in presses for t,v in [(start,1),(end,0)])
    out=subprocess.check_output(['bash','-c',s,'monitor','--test-events'],text=True,input=seq)
    assert out=='switch\n'*expected,(presses,out)
press=[(100,190),(310,390),(510,590)]
for n in range(4):replay(press[:n],int(n==3))
replay(press+[(1100,1190),(1310,1390),(1510,1590)],2)
replay(press[:2]+[(1010,1100)],0)
replay(press[:2]+[(510,1900)],0)
replay([(100,190),(200,210),(240,340)],0)
print('8 power event replays passed')

# Exercise the generated handler with all device paths, the boot selector and
# reboot replaced by local fixtures. Never invoke the remote installer here.
from tempfile import TemporaryDirectory
from pathlib import Path
import hashlib
with TemporaryDirectory() as d:
    root=Path(d)
    m=root/'mnt'
    kernel=m/'boot'
    kernel.mkdir(parents=True)
    (kernel/'fitImage').write_bytes(b'test')
    (kernel/'fitImage.stock-link').write_text('fitImage-stock')
    (kernel/'fitImage-stock').touch()
    (kernel/'zmarkable.settings').write_bytes(bytes(8192))
    shell=render('a'*64,hashlib.sha256(b'test').hexdigest())
    start=shell.index('set -eu\nset -o pipefail')
    end=shell.index('test ! -L "$m/boot"')
    shell=shell[:start]+'''L=$base; m=$base/mnt
    refuse(){ exit 1; }
    stat(){ if [[ $2 == %h ]]; then echo 1; else wc -c < "$3" | tr -d " "; fi; }
    hash(){ shasum -a 256 "$1" | cut -d " " -f1; }
    boot(){ cat "$L/boot"; }
    mmc(){ echo 0x10 > "$L/boot"; }
    sync(){ :; }
    systemctl(){ echo "$1" >> "$L/results"; }
    umount(){ :; }
    rmdir(){ :; }
    '''+shell[end:]
    shell=shell.replace('/home/root/xovi-tripletap',d).replace('/run/zmarkable-',d+'/').replace('flock -n 9','true')
    shell=shell[:shell.index('if [[ ${1:-} == --test-events')]+'switch_slot "$1"'
    def reset():
        for key,value in dict(root_part='a',roota_errcnt='0',rootb_errcnt='3',swu_applied='0',swu_recovery='0',boot='0x08',results='').items():
            (root/key).write_text(value)
    def run(action,expected):
        result=subprocess.run(['bash','-c',shell,'test',action])
        assert (result.returncode==0)==expected
        return (root/'boot').read_text().strip(),(root/'results').read_text().strip()
    reset()
    assert run('resume',True)==('0x08','')
    assert run('press',True)==('0x10','reboot')
    reset()
    (kernel/'zmarkable.settings').write_bytes(bytes(3584)+b'ZMB1-'+b'a'*32+bytes(8192-3584-37))
    assert run('resume',True)==('0x10','')
    assert run('armed',True)==('0x10','reboot')
    reset()
    assert run('resume',True)==('0x08','')
    (kernel/'fitImage').write_bytes(b'different')
    assert run('press',False)==('0x08','')
print('Local selector fixtures passed')
