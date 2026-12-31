from pathlib import Path
import re, urllib.parse, hashlib

d = Path("build/desk")
u = urllib.parse.urlsplit((d / "origin").read_text().strip())
if (
    u.scheme != "https"
    or not re.fullmatch(r"[a-z0-9.-]+", u.hostname or "")
    or u.port not in (443, None)
    or u.username
    or u.password
    or u.path not in ("", "/")
    or u.query
    or u.fragment
):
    raise ValueError("invalid cloud origin")
ca = (d / "rmf-root.der").read_bytes()
(d / "cloud_config.h").write_text(
    (d / "cloud_map.h").read_text()
    + f"""
#define CLOUD_HOST "{u.hostname}"
#define CLOUD_BINDING "{hashlib.sha256(u.hostname.encode()).hexdigest()[:16]}"
static const unsigned char cloud_ca[] = {{{",".join(map(str, ca))}}};
"""
)
