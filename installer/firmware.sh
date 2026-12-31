#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export OUT="$PWD/build/desk/installer" PROBE=radio CARGO_NET_OFFLINE=true
mkdir -p "$OUT"
cd "$OUT"
cat > settings_map.h <<'END'
#include "binding.h"
#define B_START 8593442u
#define B_COUNT 8388608u
#define FILE_BLOCK zm_map.settings_data
#define INODE_BLOCK zm_map.settings.block
#define INODE_OFFSET zm_map.settings.offset
#define FILE_MARKER zm_map.settings.marker
#define b_uuid zm_map.uuid
END
cat > library_map.h <<'END'
#include "binding.h"
#define LIB_HEAD zm_map.first
#define LIB_FOOT zm_map.last
END
volume() {
    cat <<END
#include "binding.h"
#define ${1}_INODE_BLOCK zm_map.$2.block
#define ${1}_INODE_OFFSET zm_map.$2.offset
#define ${1}_MARKER zm_map.$2.marker
static const unsigned char *const ${3}_extent = zm_map.$2.extents;
END
}
volume INK ink ink > ink_map.h
volume CONTENT content content > content_map.h
volume ALT secondary alt > cloud_alt.h
volume CLOUD primary cloud > cloud_config.h
cat >> cloud_config.h <<'END'
#define CLOUD_BINDING zm_owner.binding
END
cd ../../..
bash tools/build.sh -DFERRARI_INSTALLER=ON -DFERRARI_SSH=ON -DFERRARI_SCAN_ONLY=OFF \
 -DFERRARI_WIFI_ONCE=OFF -DFERRARI_WEB_TEST=OFF -DFERRARI_CLOUD_READ_ONLY=ON \
 -DFERRARI_SETTINGS_MAP="$OUT/settings_map.h" -DFERRARI_LIBRARY_MAP="$OUT/library_map.h" \
 -DFERRARI_CONTENT_MAP="$OUT/content_map.h" -DFERRARI_INK_MAP="$OUT/ink_map.h" \
 -DFERRARI_CLOUD="$OUT/cloud_config.h" -DFERRARI_CLOUD_ALT="$OUT/cloud_alt.h" \
 -DFERRARI_READER="$PWD/build/desk/mupdf"
