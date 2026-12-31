import os, re, struct, tempfile, subprocess, unittest
from pathlib import Path
from unittest.mock import patch
import engine as e

resources = Path('build/desk/installer/ZMarkable Installer.app/Contents/Resources')
template = (resources/'template.fit').read_bytes()
meta = e.json.loads((resources/'manifest.json').read_text())
from stock_fixture import restore
template=restore(template,meta)
package = (resources/'default.zmp').read_bytes().ljust(320*1024,b'\0')
blank = 'stock\nfitImage-test\n20000 4096\n'+'absent\n-\n'*5


class Installer(unittest.TestCase):
    def setUp(self):
        self.blocks = {k:bytearray(4096) for k in (0,1,10)}
        sb=self.blocks[0]
        for pos,n in [(4,142889),(24,2),(40,1024),(56,0xef53),(88,256),(254,64)]:
            struct.pack_into('<I',sb,1024+pos,n)
        struct.pack_into('<I',self.blocks[1],8,10)
        self.report = 'a'*64+'\nfitImage-test\n12000 4096\n'
        for i,(_,n,prefix) in enumerate(e.FILES):
            raw=self.blocks[10]
            off=i*256
            struct.pack_into('<HxxI',raw,off,0x8180,n*4096)
            struct.pack_into('<H',raw,off+26,1)
            struct.pack_into('<I',raw,off+32,0x80000)
            base=100+5000*i
            struct.pack_into('<HHHHIIHHI',raw,off+40,0xf30a,1,4,0,0,0,n,0,base)
            for k in (base,base+1):
                self.blocks[k]=(prefix+b'a'*32).ljust(4096,b'\0')
            self.report+=f'{i+1} {n*4096} 1\n'+'c'*64+'\n'
        self.guards=[(b'ZMLIB01'+s+b'a'*32).ljust(512,b'\0') for s in (b'A',b'B')]

    def bind(self):
        return e.binding(list(range(1,6)),self.blocks.__getitem__,self.guards)

    def test_map_and_payload(self):
        table=self.bind()
        self.assertEqual(len(table),660)
        self.assertEqual(struct.unpack_from('<I',table,32)[0],100)
        out=e.image(template,meta,table)
        with tempfile.TemporaryDirectory() as d:
            f=Path(d)/'fit'
            f.write_bytes(out)
            binary=Path(d)/'kernel'
            subprocess.run(['dumpimage','-T','flat_dt','-p','0','-o',binary,f],check=True,stdout=subprocess.DEVNULL)
            self.assertIn(table,binary.read_bytes())
            self.assertIn(e.sha(binary.read_bytes()),subprocess.check_output(['dumpimage','-l',f],text=True))
        with self.assertRaises(ValueError): e.image(template[:-1],meta,table)

    def test_refusals(self):
        for report in [blank.replace('20000','100'), self.report.replace('8192','1234'),
                       self.report.replace('8192 1','8192 2'), blank.replace('stock','b'*64)]:
            with self.assertRaises(ValueError): e.parse(report,len(template))
        self.guards[1]=bytes(512)
        with self.assertRaises(ValueError): self.bind()
        self.setUp()
        self.blocks[101]=bytes(4096)
        with self.assertRaises(ValueError): self.bind()
        self.setUp()
        struct.pack_into('<I',self.blocks[10],316,100)
        with self.assertRaises(ValueError): self.bind()

    def test_first_install(self):
        self.assertEqual(e.parse(blank,len(template)),('install',[]))
        scripts=[]
        def local(cmd,data=None,mode=None):
            scripts.append(cmd)
            if mode=='rw':
                subprocess.run(['/bin/bash','-ec',cmd],input=data,check=True,env=dict(os.environ,kind='stock'),
                               cwd=d)
        with tempfile.TemporaryDirectory() as d, patch.object(e,'remote',local):
            e.provision(package)
            self.assertIn('count=3072',scripts[0])
            self.assertLess(scripts[0].index('sha256sum'),scripts[0].index('of="$dev"'))
            for name,count,prefix in e.FILES:
                raw=(Path(d)/('zmarkable.'+name)).read_bytes()
                self.assertEqual(len(raw),count*4096)
                self.assertTrue(raw.startswith(prefix))
                self.assertEqual(raw[:40],raw[4096:4136])
            self.assertEqual(raw[8192:8192+len(package)],package)
            with self.assertRaises(subprocess.CalledProcessError): e.provision(package)

    def test_library_on_sparse_file(self):
        with tempfile.TemporaryDirectory() as d:
            target=Path(d)/'B.img'
            with target.open('wb') as f:
                f.truncate(4096*1024**2)
            def local(cmd,data=None,mode=None):
                if mode: return
                subprocess.run(['/bin/bash','-e','-o','pipefail','-c',
                                'refuse(){ exit 1; }; '+cmd],check=True,
                               env=dict(os.environ, dev=str(target)),cwd=d)
            with patch.object(e,'remote',local):
                e.provision(package)
                with target.open('rb') as f:
                    f.seek(e.FIRST*512)
                    first=f.read(512)
                    f.seek(e.LAST*512)
                    last=f.read(512)
                self.assertEqual(first[:8],b'ZMLIB01A')
                self.assertEqual(last,b'ZMLIB01B'+first[8:])
                with self.assertRaises(subprocess.CalledProcessError): e.provision(package)

    def test_optional_owner(self):
        local = e.owner.setup()
        profile = e.owner.FORMAT.unpack(local)
        self.assertFalse(any(profile[1]+profile[5]+profile[6]))
        self.assertEqual(profile[3:5], (0,0))
        self.assertEqual(e.owner.extract(e.image(template,meta,self.bind(),local)),local)
        for args in [('', 'example.net',''),('', 'http://example.net',''),
                     ('/invalid/private-key','','')]:
            with self.assertRaises(ValueError): e.owner.setup(*args)
        with self.assertRaises(ValueError): e.owner.validate(local[:-1]+b'x')

    def test_rollback_identity(self):
        table = self.bind()
        old = e.image(template,meta,table)
        digest = e.sha(old)
        current = 'a'*64
        with tempfile.TemporaryDirectory() as d, patch.object(e,'Path',side_effect=lambda name: Path(d)/name):
            backup=Path(d)/'Backups'
            backup.mkdir()
            path=backup/(digest+'.fit')
            path.write_bytes(old)
            e.remember(table,current,digest)
            self.assertEqual(e.previous(table,current,e.owner.pack()),old)
            for args in [(table,'b'*64,e.owner.pack()),(table,current,b'other'),(table[:-1]+b'x',current,e.owner.pack())]:
                with self.assertRaises(ValueError): e.previous(*args)
            path.write_bytes(old[:-1])
            with self.assertRaises(ValueError): e.previous(table,current,e.owner.pack())

    def test_update(self):
        self.assertEqual(e.parse(self.report,len(template))[0],'update')
        with patch.object(e,'remote') as call, patch.object(e,'inventory',return_value=self.report):
            with self.assertRaises(ValueError): e.commit(self.report,b'new')
            script=call.call_args[0][0]
            self.assertNotIn('zmarkable.',script)
            self.assertLess(script.index('hash "$stage"'),script.index('mv -f'))
        with patch.object(e,'inspect',return_value=(self.report,'update',self.bind(),'different')), patch.object(e,'remote') as call:
            with self.assertRaises(ValueError): e.install('stale')
            call.assert_not_called()


if __name__ == '__main__': unittest.main()

class StockParts(unittest.TestCase):
    def test_stripped_and_reconstructed(self):
        blank=(resources/'template.fit').read_bytes()
        self.assertNotEqual(blank,template)
        self.assertEqual(e.sha(template),meta['template'])
        self.assertEqual(len(meta['parts']),6)
        for dest,length,_,_ in meta['parts']:
            self.assertEqual(blank[dest:dest+length],bytes(length))
            self.assertNotIn(template[dest:dest+length],blank)

    def test_reject_damaged_transport_and_resources(self):
        from stock_fixture import read
        blank=(resources/'template.fit').read_bytes()
        stream=read(e.stock_command(meta['parts']))
        for wrong in (b'',bytes([stream[0]^1])+stream[1:],stream[:-4096],stream+b'x'):
            with self.assertRaises(ValueError):
                e.hydrate(blank,meta,lambda _:wrong)
        with self.assertRaises(ValueError):
            e.hydrate(blank[:-1],meta,lambda _:self.fail('Unexpected USB access'))
