#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
for sdk in "$PWD"/../zephyrproject/zephyr-sdk-*; do
 prefix="$sdk/gnu/aarch64-zephyr-elf/bin/aarch64-zephyr-elf-"
done
bash tools/build-djvu.sh
cd build/desk/mupdf
test "$(git rev-parse HEAD)" = ccf690fdf943bfbf9d568d097fc540306bf5b8fe
make -j6 libs OS=Zephyr build=release OUT=build/ferrari-books-v1 CC="${prefix}gcc" CXX="${prefix}g++" LD="${prefix}ld" AR="${prefix}ar" HAVE_OBJCOPY=yes HAVE_LIBDL=no HAVE_PTHREAD=no HAVE_LIBCRYPTO=no extract=no mujs=no xps=no brotli=no tofu=yes tofu_cjk=yes \
 XCFLAGS="-I../../../app/reader -include ../../../app/reader/compat.h -Os -mcpu=cortex-a53 -specs=picolibc.specs -ffunction-sections -fdata-sections -DFZ_ENABLE_ICC=0 -DFZ_ENABLE_OFFICE=0 -DFZ_ENABLE_MOBI=1 -DFZ_ENABLE_FB2=1 -DFZ_ENABLE_TXT=1 -DFZ_ENABLE_JPX=1 -DHAVE_NO_MMAP -DNO_GETENV -DCMS_NO_PTHREADS -DHB_NO_MT -DHB_NO_MMAP -DHB_NO_SETLOCALE" XCXXFLAGS="-fno-exceptions -fno-rtti"
