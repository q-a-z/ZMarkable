#!/usr/bin/env bash
# Host-only. No network, USB device, or account required.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build/desk
for name in emmc_wait library_span thumbnail pdf_layers cloud_scene cloud_store cloud_native cloud_index preferences settings_records radio_policy wifi_request wifi_event wifi_profile parcel draft; do
    cc -Itests/fixtures -std=c11 -O2 -Wall -Wextra -Werror "tests/$name.c" -o "build/desk/$name"
    "build/desk/$name"
    echo "$name OK"
done
python3 -I tests/web_storage.py
python3 -I tests/test_screenshots.py
python3 -I tests/test_package.py
python3 -I tests/test_sync.py
python3 -I tests/test_exchange.py
CARGO_NET_OFFLINE=true bash tools/test.sh --release
