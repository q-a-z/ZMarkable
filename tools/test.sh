#!/usr/bin/env bash
# Run the host tests of the Rust part: the reaction to the power button and
# the A/B slot encoding.  Nothing here needs the tablet.
#
# Environment:
#   CARGO_TARGET_DIR  cargo output directory   (default: <repo>/build/test)

set -euo pipefail

TOOLS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$TOOLS_DIR")"

host="$(rustc -vV | sed -n 's/^host: //p')"

# .cargo/config.toml selects the tablet target, the tests run on the host.
cd "$REPO/rust"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/build/test}" cargo test --target "$host" "$@"
