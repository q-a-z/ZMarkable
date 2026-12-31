"""Send a single declarative UI entry through the authenticated Zephyr shell."""
import argparse
import importlib.util
import ipaddress
import json
import os
from pathlib import Path
import re
import select
import subprocess
import time
import zlib

spec = importlib.util.spec_from_file_location("zmp", Path(__file__).with_name("package.py"))
zmp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(zmp)


def encode(path, key, title):
    ui = json.loads(path.read_text())
    # Use the same ID, layout and size checks as a full offline installation.
    blank = [dict(id=i, name="Blank", kind="tile", categories=15, landscape=bool(i)) for i in range(2)]
    return zmp.compile_data(blank, [dict(id=key, name=title, ui=ui)])[68:]


def receive(proc, pattern, seconds):
    end = time.monotonic() + seconds
    buf = b""
    while time.monotonic() < end:
        if not select.select([proc.stdout], [], [], max(0, end-time.monotonic()))[0]:
            break
        data = os.read(proc.stdout.fileno(), 4096)
        if not data:
            break
        buf = (buf + data)[-8192:]
        found = re.search(pattern, re.sub(rb"\x1b\[[0-9;?]*[a-zA-Z]", b"", buf))
        if found:
            return found
    raise RuntimeError("SSH response missing")


def upload(proc, entry):
    receive(proc, rb"zmarkable:~\$", 20)

    def send(command, offset, final=False):
        proc.stdin.write(("zpkg " + command + "\r").encode("ascii"))
        proc.stdin.flush()
        result = receive(proc, rb"ZPKG (-?\d+) (\d+) (\d+)\s", 30 if final else 10)
        rc, count, revision = map(int, result.groups())
        if rc < 0:
            reason = {-16:"busy, close Note or resolve pending update", -22:"invalid layout or offset",
                      -28:"catalog full", -114:"already installed", -74:"incomplete or corrupt upload"}
            raise ValueError(f"Device returned {rc}: {reason.get(rc,'check device state before retrying')}")
        if count != offset or rc not in ((0,1) if final else (2,)):
            raise RuntimeError("unexpected acknowledgement")
        return rc, revision

    send(f"begin {len(entry):x} {zlib.crc32(entry):x}", 0)
    for pos in range(0, len(entry), 80):
        part = entry[pos:pos+80]
        send(f"part {pos:x} {part.hex()}", pos+len(part))
    try:
        rc, rev = send("commit", len(entry), True)
    except (OSError, RuntimeError) as err:
        raise RuntimeError("Commit outcome unknown. Check Settings and vault before retrying.") from err
    print("Pending Apply" if rc else "Installed", "active revision", rev, "bytes", len(entry))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file",type=Path)
    parser.add_argument("--id",required=True)
    parser.add_argument("--name",required=True)
    parser.add_argument("--known-hosts",required=True,type=Path)
    parser.add_argument("--host",type=ipaddress.IPv4Address,default="169.254.11.99")
    parser.add_argument("--interface",help="macOS USB ECM interface name")
    args = parser.parse_args()
    entry = encode(args.file,args.id,args.name)
    cmd = ["ssh","-F","/dev/null","-tt","-e","none","-o","StrictHostKeyChecking=yes",
           "-o",f'UserKnownHostsFile="{args.known_hosts.resolve()}"',"-o","GlobalKnownHostsFile=/dev/null",
           "-o","UpdateHostKeys=no","-o","BatchMode=yes","-o","ConnectTimeout=10",
           "-o","PreferredAuthentications=publickey","-o","ForwardAgent=no"]
    if args.interface:
        if not re.fullmatch("en[0-9]+",args.interface):
            parser.error("USB interface must be enN")
        cmd += ["-o",f"ProxyCommand=/usr/bin/nc -b {args.interface} %h %p"]
    with subprocess.Popen(cmd+[f"zmarkable@{args.host}"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as proc:
        try:
            upload(proc,entry)
        finally:
            proc.terminate()


if __name__=="__main__":
    try:
        main()
    except (OSError,RuntimeError,ValueError) as error:
        raise SystemExit(str(error))

