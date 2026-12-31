#!/usr/bin/env bash
# Build the application image and pack it into a FIT for the stock U-Boot.
#
# Usage: tools/build.sh [extra west build arguments]
#
# Environment (all optional):
#   ZEPHYR_WORKSPACE  west workspace root        (default: <repo>/../zephyrproject)
#   STOCK_BOOT        directory with ferrari-rev-{c,d,e,f}.dtb
#                                                       (default: <repo>/../stock/boot)
#   OUT               output directory            (default: <repo>/build)
#   LOAD_ADDR         kernel load and entry address (default: 0x40600000)
#   PROBE             diagnostic probe to build, see app/src/probe.c; the
#                     output then goes to <repo>/build/probe-<name>

set -euo pipefail

TOOLS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$TOOLS_DIR")"

ZEPHYR_WORKSPACE="${ZEPHYR_WORKSPACE:-$REPO/../zephyrproject}"
STOCK_BOOT="${STOCK_BOOT:-$REPO/../stock/boot}"
PROBE="${PROBE:-}"
if [ -n "$PROBE" ]; then
	OUT="${OUT:-$REPO/build/probe-$PROBE}"
fi
OUT="${OUT:-$REPO/build}"
LOAD_ADDR="${LOAD_ADDR:-0x40600000}"

if [ -f "$ZEPHYR_WORKSPACE/.venv/bin/activate" ]; then
	. "$ZEPHYR_WORKSPACE/.venv/bin/activate"
fi
export ZEPHYR_BASE="$ZEPHYR_WORKSPACE/zephyr"
if [ -z "${ZEPHYR_SDK_INSTALL_DIR:-}" ]; then
	for dir in "$ZEPHYR_WORKSPACE"/zephyr-sdk-*; do
		if [ -d "$dir" ]; then
			export ZEPHYR_SDK_INSTALL_DIR="$dir"
		fi
	done
fi

for rev in c d e f; do
	if [ ! -f "$STOCK_BOOT/ferrari-rev-$rev.dtb" ]; then
		echo "missing $STOCK_BOOT/ferrari-rev-$rev.dtb (set STOCK_BOOT)" >&2
		exit 1
	fi
done

# The Rust part is built as a static library and linked into the application.
RUST_DIR="$OUT/rust/aarch64-unknown-none/release"
if [ "${ZM_AUDIT:-}" = 1 ]; then
	set -- "$@" -DFERRARI_UI_AUDIT=ON
	(cd "$REPO/rust" && cargo build --release --features "${ZM_AUDIT_FEATURE:-ui-audit}" --target-dir "$OUT/rust")
else
	set -- "$@" -DFERRARI_UI_AUDIT=OFF
	(cd "$REPO/rust" && cargo build --release --target-dir "$OUT/rust")
fi
RUST_LIB="$OUT/libferrari_os.a"
BINUTILS="$ZEPHYR_SDK_INSTALL_DIR/gnu/aarch64-zephyr-elf/bin"

# The C names the Rust part exports to the application.
RUST_EXPORTS="rust_first_boot_b rust_offline_notices rust_ui_package rust_content_revision rust_main rust_idle_change rust_prefs_load ferrari_return_to_stock rust_logo_frame rust_ui rust_pen_run rust_ui_transfers"

# Besides the names above, the archive exports weak libc and libm functions such as
# memcpy from compiler_builtins.  It comes before the C library on the link
# line, so those would silently replace the C library versions for the whole
# image.  Drop every member that exports a C function name: Rust's own symbols
# are mangled and its helpers start with "__".
cp "$RUST_DIR/libferrari_os.a" "$RUST_LIB"
dropped="$("$BINUTILS/aarch64-zephyr-elf-nm" "$RUST_LIB" | awk -v exports="$RUST_EXPORTS" '
	BEGIN { pattern = "^(";
		for (i = 1; i <= split(exports, name, " "); i++) pattern = pattern (i > 1 ? "|" : "") name[i];
		pattern = pattern ")$" }
	/:$/ { member = substr($0, 1, length($0) - 1); next }
	$2 ~ /^[TW]$/ && $3 !~ /^(_R|__)/ && $3 !~ pattern { print member, $3 }')"
if [ -n "$dropped" ]; then
	# shellcheck disable=SC2046
	"$BINUTILS/aarch64-zephyr-elf-ar" d "$RUST_LIB" $(echo "$dropped" | cut -d' ' -f1 | sort -u)
	echo "rust: left to the C library $(echo "$dropped" | cut -d' ' -f2 | sort -u | tr '\n' ' ')"
fi
"$BINUTILS/aarch64-zephyr-elf-ranlib" "$RUST_LIB"

west_args=(--pristine auto --board ferrari/mimx8mm6/a53 --build-dir "$OUT/app" "$REPO/app"
	-DFERRARI_RUST_LIB="$RUST_LIB")
description="ferrari-os"
if [ -n "$PROBE" ]; then
	west_args+=(-DFERRARI_PROBE="$PROBE")
	description="ferrari-os probe $PROBE"
fi
west build "${west_args[@]}" "$@"

# The FIT must load the image exactly where it was linked.
link_addr="$(sed -n 's/^CONFIG_SRAM_BASE_ADDRESS=//p' "$OUT/app/zephyr/.config")"
if [ "$link_addr" != "$LOAD_ADDR" ]; then
	echo "image linked at $link_addr but the FIT loads at $LOAD_ADDR" >&2
	exit 1
fi

# The image must start with the ARM64 Linux Image header (magic "ARMd" at 56).
if [ "$(od -An -tx1 -j56 -N4 "$OUT/app/zephyr/zephyr.bin" | tr -d ' \n')" != "41524d64" ]; then
	echo "zephyr.bin has no ARM64 image header" >&2
	exit 1
fi

# The header must declare the 4 KiB page size, bit 3 of the flags field at
# 24.  bootm() starts the kernel through booti_setup(), which moves an image
# without a declared page size to the start of RAM, away from the address it
# was linked at; the kernel then puts the running copy's address into
# VBAR_EL1 and dies on the first exception once the MMU is on.
flags="$(od -An -tx1 -j24 -N1 "$OUT/app/zephyr/zephyr.bin" | tr -d ' \n')"
printf "\\x$(printf %02x $(( 0x$flags | 0x08 )))" |
	dd of="$OUT/app/zephyr/zephyr.bin" bs=1 seek=24 count=1 conv=notrunc 2> /dev/null
flags="$(od -An -tx1 -j24 -N1 "$OUT/app/zephyr/zephyr.bin" | tr -d ' \n')"
if [ $(( 0x$flags & 0x08 )) -eq 0 ]; then
	echo "could not set the page size bit in the image header" >&2
	exit 1
fi

mkdir -p "$OUT/fit"
sed -e "s|@KERNEL@|$OUT/app/zephyr/zephyr.bin|g" \
	-e "s|@STOCK_BOOT@|$STOCK_BOOT|g" \
	-e "s|@LOAD@|$LOAD_ADDR|g" \
	-e "s|@DESCRIPTION@|$description|g" \
	"$REPO/fit/ferrari.its.in" > "$OUT/fit/ferrari.its"
mkimage -f "$OUT/fit/ferrari.its" "$OUT/fitImage" > "$OUT/fit/mkimage.log"

dumpimage -l "$OUT/fitImage" > "$OUT/fit/fitImage.txt"
if command -v sha256sum > /dev/null; then
	sha256sum "$OUT/fitImage" "$OUT/app/zephyr/zephyr.bin"
else
	shasum -a 256 "$OUT/fitImage" "$OUT/app/zephyr/zephyr.bin"
fi
ls -la "$OUT/fitImage" "$OUT/app/zephyr/zephyr.bin"
