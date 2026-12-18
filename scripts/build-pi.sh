#!/usr/bin/env bash

set -euo pipefail
cd "$(dirname "$0")/.."

RUST_VERSION="${RUST_VERSION:-1.97}"
PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
IMAGE="rust:${RUST_VERSION}-bookworm"
OUT="target/pi"

# the container only sees the files, not git, so the name of the build is worked out here
# a release tag, or the commit, with -devbuild when there are changes that are not committed
BUILD_ID="${ZUGPANEL_BUILD_ID:-$(git describe --tags --always --dirty=-devbuild 2>/dev/null || echo unknown)}"
BUILD_DATE="${ZUGPANEL_BUILD_DATE:-$(date -u +%Y-%m-%d)}"

echo "==> building $PACKAGE $BUILD_ID (release) in $IMAGE"
mkdir -p "$OUT"
docker run --rm --platform linux/arm64 \
  -v "$PWD":/src:ro \
  -v "$PWD/$OUT":/out \
  -v jcreecy-zugpanel-target:/target \
  -v jcreecy-zugpanel-cargo:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/target \
  -e PACKAGE="$PACKAGE" \
  -e ZUGPANEL_BUILD_ID="$BUILD_ID" \
  -e ZUGPANEL_BUILD_DATE="$BUILD_DATE" \
  -w /src "$IMAGE" bash -c \
  'cargo build --release -p "$PACKAGE" && cp "/target/release/$PACKAGE" "/out/$PACKAGE"'
echo "==> $OUT/$PACKAGE ($(du -h "$OUT/$PACKAGE" | cut -f1))"
