#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
hal=zephyrproject/modules/hal/nxp/zephyr
dir="$hal/blobs/nw61x"
mkdir -p "$dir"
for file in sd_w61x.bin.se uartspi_n61x.bin.se; do
  src=$(grep -F -A6 -- "- path: nw61x/$file" "$hal/module.yml")
  url=$(echo "$src" | awk '/url: / {print $2;exit}')
  hash=$(echo "$src" | awk '/sha256: / {print $2;exit}')
  [[ "$url" == "https://github.com/NXP/wifi_nb_fw/raw/refs/tags/nxp-v4.4.3/nw61x/$file" ]]
  if [ ! -e "$dir/$file" ]; then
    tmp=$(mktemp "$dir/.download.XXXXXX")
    trap 'unlink "$tmp"' EXIT
    curl -fsSL --proto '=https' --proto-redir '=https' --max-time 80 "$url" -o "$tmp"
    echo "$hash  $tmp" | shasum -a 256 -c -
    mv -n "$tmp" "$dir/$file"
    trap - EXIT
  fi
  echo "$hash  $dir/$file" | shasum -a 256 -c -
done
