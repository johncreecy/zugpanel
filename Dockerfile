# syntax=docker/dockerfile:1
# Everything (checks, tests, release binaries) builds in containers, so Docker is the only tool needed.
#   docker build --target test .                                  fmt, clippy, tests and docs
#   docker build --target binaries --platform linux/arm64 --output out .   the program for a 64-bit pi
#   docker build --target binaries --platform linux/arm/v7 --output out .  the program for a 32-bit pi
ARG RUST_VERSION=1.97

# runs on the build machine's own architecture and cross compiles, so no emulation is needed
# Debian 12 is the same system the pi build script uses, so the programs run on a pi
FROM --platform=$BUILDPLATFORM rust:${RUST_VERSION}-bookworm AS base
RUN apt-get update -qq \
    && apt-get install -y -qq gcc-aarch64-linux-gnu gcc-arm-linux-gnueabihf \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf \
    && rustup component add rustfmt clippy
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc \
    CC_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-gcc
WORKDIR /src
COPY . .

FROM base AS test
ENV RUSTDOCFLAGS="-D warnings"
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/cache/target \
    export CARGO_TARGET_DIR=/cache/target \
    && cargo fmt --all --check \
    && cargo clippy --workspace --all-targets -- -D warnings \
    && cargo test --workspace \
    && cargo doc --workspace --no-deps

FROM base AS build
ARG TARGETARCH
ARG TARGETVARIANT
# the container cannot see git, so the name and time of the build come in from outside
ARG ZUGPANEL_BUILD_ID=unknown
ARG ZUGPANEL_BUILD_TIME=unknown
ENV ZUGPANEL_BUILD_ID=${ZUGPANEL_BUILD_ID} ZUGPANEL_BUILD_TIME=${ZUGPANEL_BUILD_TIME}
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/cache/target \
    case "${TARGETARCH}${TARGETVARIANT}" in \
      arm64)  triple=aarch64-unknown-linux-gnu ;; \
      armv7)  triple=armv7-unknown-linux-gnueabihf ;; \
      *) echo "no build for ${TARGETARCH}${TARGETVARIANT}, the choices are arm64 and arm/v7" >&2; exit 2 ;; \
    esac \
    && export CARGO_TARGET_DIR=/cache/target \
    && cargo build --release -p zugpanel-linuxfb --target "$triple" \
    && mkdir -p /out \
    && cp "/cache/target/$triple/release/zugpanel-linuxfb" /out/zugpanel-linuxfb

# only the program, for --output
FROM scratch AS binaries
COPY --from=build /out/ /
