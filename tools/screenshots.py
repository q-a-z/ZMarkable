"""List or export explicitly saved ZMarkable screenshots via pinned SSH."""
import argparse
import ipaddress
import os
from pathlib import Path
import re
import select
import subprocess
import time
import zlib

PIXELS = 1620 * 2160

def receive(proc, pattern, seconds):
    end = time.monotonic() + seconds
    buf = b""
    while time.monotonic() < end:
        if not select.select([proc.stdout], [], [], max(0, end-time.monotonic()))[0]:
            break
        data = os.read(proc.stdout.fileno(), 4096)
        if not data:
            break
        buf = (buf + data)[-32768:]
        found = re.search(pattern, re.sub(rb"\x1b\[[0-9;?]*[a-zA-Z]", b"", buf))
        if found:
            return found
    raise RuntimeError("SSH response missing")


def unpack(data, checksum):
    raw = bytearray()
    i = 0
    while i < len(data):
        code = data[i]
        i += 1
        length = (code & 127) + 1
        size = 1 if code & 128 else length
        if i + size > len(data) or len(raw) + length > PIXELS:
            raise ValueError("Invalid pixel packet")
        if code & 128:
            raw.extend(bytes([data[i]]) * length)
        else:
            raw.extend(data[i:i+length])
        i += size
    if len(raw) != PIXELS or zlib.crc32(raw) != checksum:
        raise ValueError("Screenshot checksum mismatch")
    return bytes(raw)


def png(raw, wide, output):
    from PIL import Image
    image = Image.frombytes("P", (1620, 2160), raw)
    # Match the logical pigment selector. RGB swatches approximate the panel.
    palette = [v for i in range(256) for v in ([255]*3 if i < 128 else [0]*3)]
    palette[723:741] = [193,108,136, 131,137,69, 67,86,143, 87,148,169, 186,75,54, 220,174,55]
    image.putpalette(palette)
    if wide:
        image = image.resize((2160, 1620), Image.Resampling.NEAREST)
    with os.fdopen(os.open(output, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
        image.save(f, "PNG")


def download(proc, args):
    prefix = "zaudit " if args.action == "audit" else "zshot "

    def send(command, pattern):
        proc.stdin.write((prefix + command + "\r").encode("ascii"))
        proc.stdin.flush()
        result = receive(proc, rb"ZERR -?\d+\s|" + pattern, 25)
        if result[0].startswith(b"ZERR"):
            raise RuntimeError(result[0].decode().strip())
        return result.groups()

    count, free = map(int, send("list", rb"ZLIST (\d+) (\d+)\s"))
    print(f"{count} saved, {free} bytes free")
    if args.action == "list":
        return
    if not 1 <= args.id <= count:
        raise ValueError("Unknown screenshot ID")
    command = "get-reading" if args.reading_only else "get"
    data = bytearray()
    meta = None
    while True:
        id_, offset, size, wide, crc, lines, n = send(
            f"{command} {args.id:x} {len(data):x}",
            rb"ZSHOT (\d+) (\d+) (\d+) ([01]) ([0-9a-fA-F]{8})\s+"
            rb"((?:ZD [a-fA-F0-9]{2,128}\s+)+)ZEND (\d+)\s")
        current = int(size), int(wide), int(crc, 16)
        if meta is None:
            meta = current
        if (int(id_) != args.id or int(offset) != len(data) or meta != current
                or not 1 <= meta[0] <= 2 * PIXELS):
            raise ValueError("Unexpected screenshot metadata")
        chunk = bytes.fromhex(lines.replace(b"ZD ", b"").decode())
        if len(chunk) != int(n) or len(chunk) != min(4096, meta[0] - len(data)):
            raise ValueError("Incomplete screenshot chunk")
        data.extend(chunk)
        if len(data) == meta[0]:
            break
    raw = unpack(data, meta[2])
    png(raw, meta[1], args.output)
    print(f"Verified {len(data)} bytes, CRC32 {meta[2]:08x}, saved {args.output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("list")
    audit = actions.add_parser("audit", help="Download volatile frames from a diagnostic FIT")
    audit.add_argument("directory",type=Path)
    audit.add_argument("--first", type=int, default=1)
    audit.add_argument("--last", type=int, default=31)
    get = actions.add_parser("get")
    get.add_argument("--reading-only", action="store_true", help="Require a Settings / Reading capture on device before reading pixels")
    get.add_argument("id", type=int)
    get.add_argument("output", type=Path)
    parser.add_argument("--known-hosts",required=True,type=Path)
    parser.add_argument("--host",type=ipaddress.IPv4Address,default="169.254.11.99")
    parser.add_argument("--interface",help="macOS USB ECM interface name")
    args = parser.parse_args()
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
            receive(proc, rb"zmarkable:~\$", 20)
            if args.action == "audit":
                args.directory.mkdir(mode=0o700,parents=True,exist_ok=True)
                args.reading_only = False
                for i in range(args.first, args.last+1):
                    args.id = i
                    args.output = args.directory / f"{i:02}.png"
                    if not args.output.exists():
                        download(proc,args)
            else:
                download(proc,args)
        finally:
            proc.terminate()


if __name__=="__main__":
    try:
        main()
    except (OSError,RuntimeError,ValueError) as error:
        raise SystemExit(str(error))

