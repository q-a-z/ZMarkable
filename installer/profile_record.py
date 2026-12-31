"""Public owner configuration only. No passwords, tokens or private keys."""
import hashlib
from pathlib import Path
import re
import struct
import subprocess
import tempfile

TAG = b"ZM_PROFILE_V1!!\0"
FORMAT = struct.Struct("<16s96s16sII1024s4096s")
EMPTY = TAG + bytes(FORMAT.size - len(TAG))
PEM = rb"-----BEGIN PUBLIC KEY-----[\na-zA-Z0-9+/=]+-----END PUBLIC KEY-----\n"
DNS = rb"(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def public_key(path):
    if not path:
        return b""
    p = Path(path)
    check(p.suffix == ".pub" and p.is_file() and p.stat().st_size <= 8192, "Select an OpenSSH .pub file.")
    key = p.read_bytes().strip()
    check(key.startswith(b"ssh-rsa ") and b"\n" not in key and b"\r" not in key,
          "Expected one RSA public key.")
    with tempfile.NamedTemporaryFile() as f:
        f.write(key+b"\n")
        f.flush()
        def convert(*args):
            result = subprocess.run(["/usr/bin/ssh-keygen", *args, "-f", f.name],
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL)
            check(result.returncode == 0, "Invalid SSH public key.")
            return result.stdout
        check(convert("-l").split()[0] in (b"2048", b"3072"), "Use a 2048 or 3072 bit RSA key.")
        return convert("-e", "-m", "PKCS8")


def certificate(data):
    check(0 < len(data) <= 4096, "Select one root CA certificate in DER format.")
    def x509(*args):
        p = subprocess.run(["/usr/bin/openssl", "x509", "-inform", "DER", *args],
                           input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        check(p.returncode == 0, "Cannot parse CA certificate.")
        return p.stdout
    check(x509("-outform","DER") == data and b"CA:TRUE" in x509("-noout","-text"),
          "Expected a single CA certificate.")
    return data


def pack(pem=b"", host=b"", ca=b"", allow_pair=False):
    check(len(pem) < 1024 and (not pem or re.fullmatch(PEM,pem)), "Invalid RSA public key.")
    check(len(host) < 96 and (not host or re.fullmatch(DNS,host)) and bool(host) == bool(ca),
          "Supply a DNS name and a DER root together, or leave both blank.")
    if ca:
        certificate(ca)
    binding = hashlib.sha256(host).hexdigest()[:16].encode() if host else b"local-only-v0001"
    check(allow_pair in (0,1) and (not allow_pair or host), "Invalid registration flag.")
    return FORMAT.pack(TAG, host, binding, len(ca), allow_pair, pem, ca)


def setup(key="", host="", root=""):
    host = host.strip().lower().removeprefix("https://").removesuffix("/")
    if root:
        check(Path(root).suffix.lower() in (".der", ".cer") and Path(root).stat().st_size <= 4096,
              "Select a DER root certificate.")
    return pack(public_key(key),host.encode("ascii"), Path(root).read_bytes() if root else b"", bool(host))


def validate(record):
    _, host, _, n, allow_pair, pem, ca = FORMAT.unpack(record)
    check(record == pack(pem.rstrip(b"\0"), host.rstrip(b"\0"), ca[:n], allow_pair), "Malformed owner profile.")
    return record


def extract(fit):
    if TAG in fit:
        check(fit.count(TAG) == 1, "Ambiguous owner record.")
        at = fit.index(TAG)
        return validate(fit[at:at+FORMAT.size])
    # Installer 0.1 stored these three public values as separate C constants.
    # Require exactly one match, including its legacy catalog binding.
    keys = set(re.findall(PEM, fit))
    hosts = {m[:-1] for m in re.findall(rb"[a-z0-9.-]{3,95}\.[a-z]{2,24}\x00",fit)
             if hashlib.sha256(m[:-1]).hexdigest()[:16].encode() in fit}
    roots = set()
    for match in re.finditer(rb"\x30\x82..\x30\x82..\xa0\x03\x02\x01\x02",fit,re.S):
        start = match.start()
        end = start+4+int.from_bytes(fit[start+2:start+4],"big")
        try:
            roots.add(certificate(fit[start:end]))
        except ValueError:
            pass
    check(len(keys)==len(hosts)==len(roots)==1, "Cannot uniquely migrate the previous owner. B unchanged.")
    return pack(keys.pop(),hosts.pop(),roots.pop())
