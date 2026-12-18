#!/usr/bin/env bash

set -euo pipefail
cd "$(dirname "$0")/.."

RUST_VERSION="${RUST_VERSION:-1.97}"
PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
BASE_IMAGE="rust:${RUST_VERSION}-bookworm"

# what the binary is built for, named as `uname -m` says it on the pi
#   aarch64  a Pi 3 or later with a 64-bit system
#   armv7l   a Pi 2, or a Pi 3 and later with a 32-bit system
ARCH="${ARCH:-aarch64}"
OUT="target/pi/$ARCH"

# the container only sees the files, not git, so the name of the build is worked out here
# a release tag, or the commit, with -devbuild when there are changes that are not committed
BUILD_ID="${ZUGPANEL_BUILD_ID:-$(git describe --tags --always --dirty=-devbuild 2>/dev/null || echo unknown)}"
BUILD_DATE="${ZUGPANEL_BUILD_DATE:-$(date -u +%Y-%m-%d)}"

case "$ARCH" in
  aarch64)
    IMAGE="$BASE_IMAGE"
    TARGET_VOLUME="jcreecy-zugpanel-target"
    BUILD_COMMAND='cargo build --release -p "$PACKAGE" && cp "/target/release/$PACKAGE" "/out/$PACKAGE"'
    # nothing extra, this one is here so that the list is never empty
    CROSS_SETTINGS=(-e "ZUGPANEL_CROSS=no")
    ;;
  armv7l)
    # the container is arm64 and runs at full speed, a 32-bit ARM container would be emulated on a Mac
    # so the 32-bit program is cross compiled, which needs a compiler for it and the Rust library for it
    # the image is made once, docker keeps it
    IMAGE="zugpanel-builder-armv7:$RUST_VERSION"
    docker build -q --platform linux/arm64 -t "$IMAGE" - > /dev/null <<DOCKERFILE
FROM $BASE_IMAGE
RUN apt-get update -qq && apt-get install -y -qq gcc-arm-linux-gnueabihf && rm -rf /var/lib/apt/lists/*
RUN rustup target add armv7-unknown-linux-gnueabihf
DOCKERFILE
    TARGET_VOLUME="jcreecy-zugpanel-target-armv7"
    BUILD_COMMAND='cargo build --release -p "$PACKAGE" --target armv7-unknown-linux-gnueabihf && cp "/target/armv7-unknown-linux-gnueabihf/release/$PACKAGE" "/out/$PACKAGE"'
    CROSS_SETTINGS=(
      -e CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc
      -e CC_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-gcc
    )
    ;;
  *)
    echo "no build for $ARCH, the choices are aarch64 and armv7l" >&2
    exit 2
    ;;
esac

echo "==> building $PACKAGE $BUILD_ID for $ARCH (release) in $IMAGE"
mkdir -p "$OUT"
# RUSTFLAGS is passed on when it is set, like RUSTFLAGS="-C target-cpu=cortex-a7" for a Pi 2
docker run --rm --platform linux/arm64 \
  -v "$PWD":/src:ro \
  -v "$PWD/$OUT":/out \
  -v "$TARGET_VOLUME":/target \
  -v jcreecy-zugpanel-cargo:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/target \
  -e PACKAGE="$PACKAGE" \
  -e ZUGPANEL_BUILD_ID="$BUILD_ID" \
  -e ZUGPANEL_BUILD_DATE="$BUILD_DATE" \
  -e RUSTFLAGS="${RUSTFLAGS:-}" \
  "${CROSS_SETTINGS[@]}" \
  -w /src "$IMAGE" bash -c "$BUILD_COMMAND"
echo "==> $OUT/$PACKAGE ($(du -h "$OUT/$PACKAGE" | cut -f1))"
