"""Fresh first installation without a real device. Only temporary files.
The synthetic inode table, boot request and USB transport are not hardware."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import test_engine as fixture
import engine as e
import launcher
import test_launcher
import zipfile

class Factory(unittest.TestCase):
    def test_from_empty_stock_to_start_request(self):
        self.exercise("A")

    def test_clean_b_update_and_rollback(self):
        self.exercise("B")

    def exercise(self,choice):
        a=test_launcher.Stock()
        a.setUp()
        self.addCleanup(a.doCleanups)
        old_zip=fixture.resources.parents[2]/"ZMarkable-Installer-0.6-arm64.zip"
        if choice=="B":
            with zipfile.ZipFile(old_zip) as z:
                folder="ZMarkable Installer.app/Contents/Resources/"
                old_fit=z.read(folder+"template.fit")
                old_meta=e.json.loads(z.read(folder+"manifest.json"))
        env=fixture.Installer()
        env.setUp()
        orig=Path.cwd()
        with tempfile.TemporaryDirectory() as d:
            base=Path(d)
            b=base/'B'
            b.mkdir()
            kernel=b/'fitImage-test'
            kernel.write_bytes(b'factory kernel fixture')
            active=b/'fitImage'
            active.symlink_to(kernel.name)
            dev=base/'partition'
            with dev.open('wb') as f:f.truncate(4096*1024**2)
            launch=[]
            def inventory():
                kind='stock' if active.is_symlink() else e.sha(active.read_bytes())
                report=[kind,kernel.name,'20000 4096']
                for i,(name,_,_) in enumerate(e.FILES):
                    p=b/('zmarkable.'+name)
                    if p.exists():
                        report.extend([f'{i+1} {p.stat().st_size} 1',e.sha(p.read_bytes())])
                    else:
                        report.extend(['absent','-'])
                return '\n'.join(report)+'\n'
            def table(ids):
                for i,(name,_,_) in enumerate(e.FILES):
                    with (b/('zmarkable.'+name)).open('rb') as f:
                        for k in range(2):env.blocks[100+5000*i+k]=f.read(4096)
                with dev.open('rb') as f:
                    for j,n in enumerate((e.FIRST,e.LAST)):
                        f.seek(n*512)
                        env.guards[j]=f.read(512)
                return e.binding(ids,env.blocks.__getitem__,env.guards)
            def remote(cmd,data=None,mode=None):
                if cmd.startswith("test ! -e /run/zmarkable-return-armed"):return b""
                if cmd.startswith(launcher.PROBE):return a.r(cmd,data)
                if cmd=='cat fitImage' :return active.read_bytes()
                if mode=='ro,noload' and 'mmc extcsd write' in cmd:
                    launch.append(cmd)
                    return
                self.assertIn(mode,(None,'rw'))
                # Mac stat differs from GNU stat. Only space is simulated.
                helpers='refuse(){ exit 1; }; hash(){ sha256sum "$1" | cut -d " " -f1; }; stat(){ echo 20000; }; '
                subprocess.run(['/bin/bash','-e','-o','pipefail','-c',helpers+cmd],
                    cwd=b,input=data,check=True,env=dict(os.environ,kind=inventory().splitlines()[0],stock=kernel.name,dev=str(dev)))
            try:
                os.chdir(base)
                with patch.multiple(e,create=True,inventory=inventory,get_table=table,remote=remote,
                                    package=fixture.package,template=fixture.template,meta=fixture.meta):
                    report,kind,old,ticket=e.inspect()
                    self.assertEqual((kind,old),('install',b''))
                    self.assertEqual(e.dispatch("check",[]),f"install {ticket} clean")
                    reply=e.dispatch('install',[ticket,'clean','','','',choice])
                    result,digest,style=reply.split()
                    self.assertEqual((result,style),("ready","clean"))
                    self.assertEqual(e.dispatch("check",[]),reply)
                    self.assertFalse(active.is_symlink())
                    self.assertEqual(kernel.read_bytes(),b'factory kernel fixture')
                    self.assertEqual(e.sha(active.read_bytes()),digest)
                    report,kind,layout,_=e.inspect()
                    self.assertEqual(kind,'update')
                    self.assertEqual(e.installed(report,layout)[1],e.owner.setup())
                    settings=(b/'zmarkable.settings').read_bytes()
                    expected=bytearray(8192)
                    for i in [0,4096]:expected[i:i+40]=settings[i:i+40]
                    if choice=="B":expected[3584:3590]=b"ZMI1-B"
                    self.assertEqual(settings,bytes(expected))
                    self.assertEqual((b/'fitImage.stock-link').read_text().strip(),kernel.name)
                    self.assertEqual(launch,[])
                    e.start(digest)
                    self.assertEqual(len(launch),1)
                    self.assertIn(digest,launch[0])
                    self.assertEqual(e.dispatch("remove",[digest,"clean"]),"removed")
                    action,token,style=e.dispatch("check",[]).split()
                    self.assertEqual(action,"repair")
                    self.assertEqual(e.dispatch("install",[token,style]),reply)
                    if choice=="B":
                        # Simulate the prior release with existing opaque preferences.
                        prev=e.image(old_fit,old_meta,layout,e.owner.setup())
                        active.write_bytes(prev)
                        with (b/"zmarkable.settings").open("r+b") as f:
                            f.seek(3584);f.write(bytes(6))
                            f.seek(512);f.write(os.urandom(1536))
                        snapshot=inventory().splitlines()[3:]
                        action,token,style=e.dispatch("check",[]).split()
                        self.assertEqual(action,"update")
                        with self.assertRaises(ValueError):
                            e.dispatch("install",[token,style,"","","","A"])
                        self.assertEqual(e.dispatch("install",[token,style]),f"recoverable {digest} clean")
                        self.assertEqual(inventory().splitlines()[3:],snapshot)
                        self.assertEqual(e.dispatch("rollback",[digest,style]),"restored "+e.sha(prev)+" legacy")
                        self.assertEqual(inventory().splitlines()[3:],snapshot)
                        self.assertEqual(active.read_bytes(),prev)
                        self.assertFalse(a.service.exists())
            finally:
                os.chdir(orig)
if __name__=='__main__':unittest.main()
