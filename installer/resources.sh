#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
dest="$1"
mkdir -p "$dest"
python3 -I tools/package.py --stdout > "$dest/default.zmp"
python3 installer/prepare.py "$dest"
cp installer/launcher.py installer/triple.py installer/triple.sh installer/Connect.command installer/engine.py installer/send_key.py installer/profile_record.py "$dest/"
