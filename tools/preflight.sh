#!/usr/bin/env bash
# Read-only check of the tablet, to run before anything is written to it.
#
# Usage: tools/preflight.sh
#
# Environment (all optional):
#   TABLET      ssh destination of the tablet     (default: root@10.11.99.1)
#   STOCK_BOOT  directory with the stock fitImage (default: <repo>/../stock/boot)

set -euo pipefail

TOOLS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$TOOLS_DIR")"

TABLET="${TABLET:-root@10.11.99.1}"
STOCK_BOOT="${STOCK_BOOT:-$REPO/../stock/boot}"

if [ ! -f "$STOCK_BOOT/fitImage" ]; then
	echo "missing $STOCK_BOOT/fitImage (set STOCK_BOOT)" >&2
	exit 1
fi

# Every command on the tablet only reads.
report="$(ssh -o BatchMode=yes -o ConnectTimeout=15 "$TABLET" '
L=/sys/devices/platform/lpgpr

echo "--- slot state"
for attr in root_part roota_errcnt rootb_errcnt swu_applied swu_recovery secboot shutdown_state; do
	printf "%-14s %s\n" "$attr" "$(cat $L/$attr)"
done
printf "%-14s %s\n" rescue "$(grep -q RESCUE=1 /proc/cmdline && echo set || echo clear)"

echo "--- boot partition"
mmc extcsd read /dev/mmcblk0 | grep -i -E "boot partition|partition config"

echo "--- stock image"
sha256sum /boot/fitImage
df -k /boot | tail -n 1 | awk "{ print \"free on /boot, KiB:\", \$4 }"

echo "--- battery"
for supply in /sys/class/power_supply/*; do
	[ -f "$supply/capacity" ] && printf "%s %s%%\n" "$(basename $supply)" "$(cat $supply/capacity)"
done

echo "--- tools"
for tool in mmc sha256sum cp dd sync; do
	printf "%s: %s\n" "$tool" "$(command -v $tool > /dev/null && echo present || echo missing)"
done
')"
echo "$report"

echo "--- stock image against the local copy"
tablet_hash="$(sed -n 's/^\([0-9a-f]\{64\}\)  \/boot\/fitImage$/\1/p' <<< "$report")"
if command -v sha256sum > /dev/null; then
	local_hash="$(sha256sum "$STOCK_BOOT/fitImage" | cut -d' ' -f1)"
else
	local_hash="$(shasum -a 256 "$STOCK_BOOT/fitImage" | cut -d' ' -f1)"
fi
if [ -z "$tablet_hash" ]; then
	echo "could not read the hash of /boot/fitImage" >&2
	exit 1
fi
if [ "$tablet_hash" != "$local_hash" ]; then
	echo "the stock fitImage on the tablet differs from $STOCK_BOOT/fitImage" >&2
	exit 1
fi
echo "identical: $local_hash"
