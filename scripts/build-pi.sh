#!/usr/bin/env bash

set -euo pipefail
cd "$(dirname "$0")/.."

RUST_VERSION="${RUST_VERSION:-1.97}"
PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
IMAGE="rust:${RUST_VERSION}-bookworm"
OUT="target/pi"

echo "==> building $PACKAGE (release) in $IMAGE"
mkdir -p "$OUT"
docker run --rm --platform linux/arm64 \
  -v "$PWD":/src:ro \
  -v "$PWD/$OUT":/out \
  -v jcreecy-zugpanel-target:/target \
  -v jcreecy-zugpanel-cargo:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/target \
  -e PACKAGE="$PACKAGE" \
  -w /src "$IMAGE" bash -c \
  'cargo build --release -p "$PACKAGE" && cp "/target/release/$PACKAGE" "/out/$PACKAGE"'
echo "==> $OUT/$PACKAGE ($(du -h "$OUT/$PACKAGE" | cut -f1))"
