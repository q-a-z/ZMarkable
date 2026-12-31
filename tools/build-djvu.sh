#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
src="$PWD/build/desk/djvulibre"
test "$(git -C "$src" rev-parse HEAD)" = 5fb9bfc934cb153ff9babe34073d0683dcab5d9a
out="$PWD/build/desk/djvu-${1:-target}"
mkdir -p "$out"
cxx=c++
ar=ar
flags=("-ffile-prefix-map=$PWD=." -std=c++17 -Wno-register -Os -ffunction-sections -fdata-sections -fno-threadsafe-statics -I"$src/libdjvu" -include "$PWD/app/reader/djvu_single.h")
if [[ ${1:-target} == target ]]; then
 for sdk in "$PWD"/../zephyrproject/zephyr-sdk-*; do
  prefix="$sdk/gnu/aarch64-zephyr-elf/bin/aarch64-zephyr-elf-"
 done
 cxx=${prefix}g++
 ar=${prefix}ar
 flags+=(-mcpu=cortex-a53 -specs=picolibc.specs -fno-use-cxa-atexit)
fi
objects=()
for unit in Arrays GString IFFByteStream DjVuPalette BSByteStream ByteStream GBitmap GPixmap GContainer GException GSmartPointer GRect IW44Image JB2Image ZPCodec MMX; do
 obj="$out/$unit.o"
 if [[ ! -f $obj || $obj -ot $src/libdjvu/$unit.cpp || $obj -ot app/reader/djvu_single.h || $obj -ot tools/build-djvu.sh ]]; then
  "$cxx" "${flags[@]}" -c "$src/libdjvu/$unit.cpp" -o "$obj"
 fi
 objects+=("$obj")
done
"$cxx" "${flags[@]}" -c app/src/djvu_page.cpp -o "$out/page.o"
"$ar" rcs "$out/libreader-djvu.a" "$out/page.o" "${objects[@]}"
