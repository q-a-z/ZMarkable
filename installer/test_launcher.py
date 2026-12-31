"""Run generated stock scripts in an isolated file tree. No SSH or real systemctl."""
from pathlib import Path
import tempfile,unittest,subprocess
from unittest.mock import patch
import launcher as l

class Stock(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root=Path(tmp.name)
        self.stock='f'*64
        self.service=self.root/'usr/local/lib/systemd/system/zmarkable-launcher.service'
        self.orig=b'#!/bin/bash\necho fixture\n'
        self.x=self.root/'home/root/xovi-tripletap'
        self.a=self.root/'home/root/.zmarkable-launcher'
        for key in ['PROBE','PUT','REMOVE']:
            change=patch.object(l,key,getattr(l,key).replace(l.ORIGINAL,l.sha(self.orig)))
            change.start()
            self.addCleanup(change.stop)
        change=patch.object(l,'ORIGINAL',l.sha(self.orig))
        change.start()
        self.addCleanup(change.stop)
        self.r('mkdir -p home/root usr/bin sys/class/input/event0/device; touch usr/bin/evtest; chmod +x usr/bin/evtest; echo snvs-powerkey >sys/class/input/event0/device/name')
    def r(self,s,data=None):
        s=s.replace(l.UNIT,"__UNIT_CONTENT__")
        for prefix in ('/home/root','/etc/systemd','/usr/lib/systemd','/usr/local','/usr/bin/evtest','/sys/class/input'):
            s=s.replace(prefix,str(self.root)+prefix)
        s=s.replace("__UNIT_CONTENT__",l.UNIT)
        s=s.replace('/proc/mounts' ,'mounts')
        helpers=r'''
set -eu
set -o pipefail
echo "root / ext4 ro,relatime" > mounts
mount(){ echo "$*" >> mounts.log; }
sync(){ :; }
sleep(){ :; }
refuse(){ echo "$*" >&2; exit 1; }
hash(){ shasum -a 256 "$1" | cut -d " " -f1; }
stat(){ if test "$2" = %u; then echo 0; else wc -c < "$3"; fi; }
evtest(){ :; }
flock(){ :; }
mmc(){ exit 99; }
systemctl(){
 case "$1" in
 show) if test "$style" = clean; then echo "$dir/$unit"; else echo "path=$base/main.sh "; fi;;
 is-enabled) test "$style" = xovi || test -L "$link";;
 is-active) test -f active;;
 stop) unlink active;;
 restart) test -x "$path" && touch active;;
 daemon-reload) :;;
 *) exit 98;;
 esac
}
'''
        return subprocess.run(['bash','-c',helpers+s],cwd=self.root,input=data,stdout=subprocess.PIPE,check=True).stdout
    def state(self):
        return l.probe(self.r,self.stock)
    def xovi(self):
        self.x.mkdir()
        (self.x/'main.sh').write_bytes(self.orig)
        (self.x/'main.sh').chmod(0o755)
        (self.x/'evtest').touch(mode=0o755)
    def exercise(self,style):
        state=self.state()
        self.assertEqual(state[0],style)
        for pin in ('a'*64,'b'*64,'a'*64):
            l.apply(self.r,self.stock,state,pin)
            state=self.state()
            self.assertTrue(l.matches(state,self.stock,pin))
            self.assertFalse(l.matches(state,self.stock,'c'*64))
        l.apply(self.r,self.stock,state)
    def test_clean(self):
        self.exercise('clean')
        self.assertFalse(self.service.exists())
        self.assertFalse((self.a/'main.sh').exists())
        self.assertEqual((self.root/'mounts.log').read_text().splitlines(),['-o remount,rw /','-o remount,ro /']*2)
    def test_xovi(self):
        self.xovi()
        self.exercise('xovi')
        self.assertEqual((self.x/'main.sh').read_bytes(),self.orig)
        self.assertEqual((self.x/'main.sh.pre-zmarkable').read_bytes(),self.orig)
        self.assertFalse((self.root/'mounts.log').exists())
    def test_custom(self):
        self.xovi()
        (self.x/'main.sh').write_bytes(b'local edits')
        with self.assertRaises((ValueError,subprocess.CalledProcessError)):self.state()
        self.assertEqual((self.x/'main.sh').read_bytes(),b'local edits')
    def test_interrupted(self):
        state=self.state()
        self.a.mkdir()
        (self.a/'main.sh').write_bytes(l.script(self.stock,'b'*64,'clean'))
        with self.assertRaises(subprocess.CalledProcessError):l.apply(self.r,self.stock,state,'a'*64)
        self.assertFalse(l.matches(self.state(),self.stock,'b'*64))
        l.apply(self.r,self.stock,self.state(),'b'*64)
        self.assertTrue(l.matches(self.state(),self.stock,'b'*64))

if __name__=='__main__':unittest.main()
