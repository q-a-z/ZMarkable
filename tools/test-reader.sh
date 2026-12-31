#!/usr/bin/env bash
# Host-side integration of the production page renderer, with generated files.
set -euo pipefail
cd "$(dirname "$0")/.."
bash tools/build-djvu.sh host
make -C build/desk/mupdf -j6 libs OUT=build/host-books-v1 build=release \
  HAVE_LIBCRYPTO=no HAVE_GLUT=no HAVE_X11=no extract=no mujs=no xps=no \
  brotli=no tofu=yes tofu_cjk=yes \
  XCFLAGS="-DFZ_ENABLE_ICC=0 -DFZ_ENABLE_OFFICE=0 -DFZ_ENABLE_MOBI=1 -DFZ_ENABLE_FB2=1 -DFZ_ENABLE_TXT=1 -DFZ_ENABLE_JPX=1"
python3 -I tests/reader.py
cc -Ibuild/desk/mupdf/include -O2 tests/page_render.c app/src/page_render.c \
  -Lbuild/desk/mupdf/build/host-books-v1 -lmupdf -lmupdf-third build/desk/djvu-host/libreader-djvu.a -Wl,-dead_strip -lc++ -o build/desk/page-render
build/desk/page-render
python3 -I tests/reader_formats.py
cc -Ibuild/desk/mupdf/include -Ibuild/desk/reader-formats -O2 tests/formats.c app/src/page_render.c \
  -Lbuild/desk/mupdf/build/host-books-v1 -lmupdf -lmupdf-third build/desk/djvu-host/libreader-djvu.a -Wl,-dead_strip -lc++ -o build/desk/check-formats
build/desk/check-formats
