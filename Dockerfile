# syntax=docker/dockerfile:1
# Everything (checks, tests, release binaries) builds in containers, so Docker is the only tool needed.
#   docker build --target test .                                  fmt, clippy, tests, docs and the dependency check
#   docker build --target binaries --platform linux/arm64 --output out .   the program for a 64-bit pi
#   docker build --target binaries --platform linux/arm/v7 --output out .  the program for a 32-bit pi

# runs on the build machine's own architecture and cross compiles, so no emulation is needed
# Debian 12 is the same system the pi build script uses, so the programs run on a pi
# the digest pins the exact image, Dependabot proposes the next one
FROM --platform=$BUILDPLATFORM rust:1.100-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS toolchain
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

# the tool that checks the dependencies, built apart from the source so it is cached
FROM toolchain AS cargo-deny
RUN cargo install --locked cargo-deny@0.22.3

FROM toolchain AS base
COPY . .

FROM base AS test
COPY --from=cargo-deny /usr/local/cargo/bin/cargo-deny /usr/local/cargo/bin/
ENV RUSTDOCFLAGS="-D warnings"
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/cache/target \
    export CARGO_TARGET_DIR=/cache/target \
    && cargo fmt --all --check \
    && cargo clippy --locked --workspace --all-targets -- -D warnings \
    && cargo test --locked --workspace \
    && cargo doc --locked --workspace --no-deps \
    && cargo deny --locked check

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
    && cargo build --locked --release -p zugpanel-linuxfb --target "$triple" \
    && mkdir -p /out \
    && cp "/cache/target/$triple/release/zugpanel-linuxfb" /out/zugpanel-linuxfb

# only the program, for --output
FROM scratch AS binaries
COPY --from=build /out/ /
