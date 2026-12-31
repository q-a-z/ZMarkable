"""Release checks only. Run the stock extraction script on local build inputs."""
from pathlib import Path
import subprocess
import engine

def read(cmd):
    stock = Path('../stock').resolve()
    script = cmd.replace('/usr /lib /opt /boot', 'firmware waveforms').replace('if=/boot/', 'if=boot/')
    helpers = 'hash(){ sha256sum "$1" | cut -d " " -f1; }; refuse(){ exit 1; }; '
    return subprocess.check_output(['/bin/bash','-e','-o','pipefail','-c',helpers+script],cwd=stock)

def metadata_stock():
    return engine.sha(Path('../stock/boot/fitImage').read_bytes())

def restore(blank, info):
    assert metadata_stock() == info['stock']
    full = engine.hydrate(blank, info, read)
    assert full == Path('build/desk/installer/fitImage').read_bytes()
    for dest,length,_,_ in info['parts']:
        assert full[dest:dest+length] not in blank
    return full
