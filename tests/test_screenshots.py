import runpy
import zlib
from pathlib import Path

api = runpy.run_path("tools/screenshots.py")
payload = Path("build/desk/test-shot.bin").read_bytes()
raw = bytes(i % 247 for i in range(300)) + bytes(api["PIXELS"] - 300)
crc = zlib.crc32(raw)
assert api["unpack"](payload, crc) == raw
for data, check in [(payload[:-1], crc), (payload, crc ^ 1), (payload + b"ab", crc)]:
    try:
        api["unpack"](data, check)
    except ValueError:
        continue
    raise AssertionError("Corruption accepted")
print("Screenshot roundtrip OK")
