"""Public key discovery and local, physically confirmed USB enrollment."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import select
import sys
import termios
import time
import tty
sys.path.insert(0,str(Path(__file__).resolve().parent))
import profile_record

def public(path):
    if path.is_symlink() or path.suffix!='.pub':
        raise ValueError('Choose a regular .pub file.')
    text=path.read_bytes().strip()
    if not text.startswith(b'ssh-rsa ') or len(text)>8192:
        raise ValueError('Choose a single RSA public key.')
    blob=text.split()[1]
    raw=base64.b64decode(blob,validate=True)
    if len(raw) not in (279,407) or not raw.startswith(b'\0\0\0\x07ssh-rsa\0\0\0\x03\x01\0\x01'):
        raise ValueError('Choose a 2048 or 3072 bit RSA .pub with exponent 65537.')
    profile_record.public_key(path)
    return blob,base64.b64encode(hashlib.sha256(raw).digest()).decode().rstrip('=')

def candidates(folder):
    result=[]
    for p in sorted(folder.glob('*.pub')):
        try:
            if p.is_symlink() or not p.is_file() or p.stat().st_size>8192:continue
            _,fp=public(p)
            result.append(dict(path=str(p),fingerprint=fp))
        except (IndexError,OSError,ValueError):
            continue
    return result

def send(path):
    blob,fp=public(path)
    ports=list(Path('/dev').glob('cu.usbmodemferrari_os*'))
    if len(ports)!=1:
        raise ValueError('Connect one tablet by USB and wait for ZMarkable Home.')
    fd=os.open(ports[0],os.O_RDWR|os.O_NOCTTY|os.O_NONBLOCK)
    old=termios.tcgetattr(fd)
    def exchange(data):
        for i in range(0,len(data),32):
            part=data[i:i+32]
            if os.write(fd,part)!=len(part):raise OSError()
            time.sleep(.025)
        end=time.monotonic()+4
        raw=b''
        while time.monotonic()<end:
            if select.select([fd],[],[],.15)[0]:
                part=os.read(fd,4096)
                if not part:break
                raw+=part
                clean=re.sub(rb'\x1b\[[0-9;?]*[a-zA-Z]',b'',raw).replace(b'\r',b'')
                if clean.rstrip().endswith(b'ferrari:~$'):return clean
        raise OSError()
    try:
        tty.setraw(fd)
        time.sleep(.25)
        termios.tcflush(fd,termios.TCIFLUSH)
        exchange(b'\x03\r')
        for i in range(0,len(blob),96):
            piece=blob[i:i+96]
            response=exchange(b'zkey %d '%i+piece+b'\r')
            if b'ZKEY offset %d\n'%(i+len(piece)) not in response:
                raise ValueError('USB key transfer unavailable. Check the tablet firmware.')
        response=exchange(b'zkey end offer\r')
        if b'ZKEY pending '+fp.encode()+b'\n' not in response:
            raise ValueError('Check Remote access for an existing request. Do not approve a different key.')
    finally:
        termios.tcsetattr(fd,termios.TCSANOW,old)
        os.close(fd)
    return fp

if __name__=='__main__':
    try:
        if sys.argv[1]=='list':print(json.dumps(candidates(Path.home()/'.ssh')))
        else:print(send(Path(sys.argv[1])))
    except ValueError as e:
        print(str(e));sys.exit(1)
    except Exception:
        print('USB interrupted. Check Settings → Remote access before retrying.');sys.exit(1)
