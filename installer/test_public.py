from pathlib import Path
import tempfile,unittest,subprocess
from send_key import candidates,public

class Keys(unittest.TestCase):
    def test_scan(self):
        with tempfile.TemporaryDirectory() as d:
            base=Path(d)
            self.assertEqual(candidates(base),[])
            for i,bits in enumerate((2048,3072),1):
                k=base/str(i)
                subprocess.run(['/usr/bin/ssh-keygen','-q','-t','rsa','-b',str(bits),'-N','','-f',str(k)],check=True)
                pub=k.with_suffix('.pub')
                fp=subprocess.check_output(['/usr/bin/ssh-keygen','-lf',str(pub)]).decode().split()[1]
                self.assertEqual('SHA256:'+public(pub)[1],fp)
                self.assertEqual(len(candidates(base)),i)
            (base/'link.pub').symlink_to(pub)
            (base/'bad.pub').write_text('ssh-rsa ###')
            self.assertEqual(len(candidates(base)),2)
if __name__=="__main__":unittest.main()
