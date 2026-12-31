#!/bin/bash
# Package the verified app only. Backups and build trees stay on this Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
dest="$PWD/build/desk/installer"
app="ZMarkable Installer.app"
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$dest/$app/Contents/Info.plist")
zip="$dest/ZMarkable-Installer-${version}-arm64.zip"
tmp=$(mktemp -d "$dest/.release-XXXXXXXX")
codesign --verify --strict "$dest/$app"
ditto --noextattr --norsrc "$dest/$app" "$tmp/$app"
cp installer/README.txt "$tmp/README.txt"
(cd "$tmp"; COPYFILE_DISABLE=1 /usr/bin/zip -qr release.zip "$app" README.txt)
unzip -qt "$tmp/release.zip"
unzip -q "$tmp/release.zip" -d "$tmp/unpacked"
codesign --verify --strict "$tmp/unpacked/$app"
/usr/bin/python3 -I -B - "$tmp/unpacked/$app/Contents/Resources" <<'PY'
import sys,pathlib,json,hashlib
root=pathlib.Path(sys.argv[1])
sys.path.insert(0,str(root))
sys.path.insert(1,str(pathlib.Path("installer").resolve()))
import engine,launcher
meta=json.loads((root/'manifest.json').read_text())
fit=(root/'template.fit').read_bytes()
from stock_fixture import restore
fit=restore(fit,meta)
assert (root/'default.zmp').read_bytes() and engine.sha((root/'default.zmp').read_bytes())==meta['package']
assert fit.count(engine.owner.EMPTY)==fit.count(engine.owner.TAG)==1
assert fit.count(engine.MAGIC+bytes(644))==fit.count(engine.MAGIC)==1
assert b'ZMI1-B' in fit and b'ZMB1-' in fit
engine.image(fit,meta,engine.MAGIC+bytes(644))
for mode in ('clean','xovi'):
    assert launcher.script(meta['stock'],'0'*64,mode).startswith(b'#!/bin/bash')
assert set(p.name for p in root.iterdir())==set('Connect.command default.zmp engine.py launcher.py manifest.json profile_record.py send_key.py template.fit triple.py triple.sh'.split())
PY
mv "$tmp/release.zip" "$zip"
shasum -a 256 "$zip"
(cd "$dest"; shasum -a 256 "${zip##*/}" > "${zip##*/}.sha256")
