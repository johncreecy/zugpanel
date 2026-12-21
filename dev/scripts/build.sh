#!/bin/sh
# Container build, the same one CI uses. Only needs Docker.
#   dev/scripts/build.sh test        fmt, clippy, tests, docs and the dependency check
#   dev/scripts/build.sh binaries    the pi programs for 64-bit and 32-bit into ./out
set -eu
cd "$(dirname "$0")/../.."

export DOCKER_BUILDKIT=1
# the name of the build: a release tag or the commit, with -devbuild for changes that are not committed
ZUGPANEL_BUILD_ID="${ZUGPANEL_BUILD_ID:-$(git describe --tags --always --dirty=-devbuild 2>/dev/null || echo unknown)}"
# UTC, whatever time zone this machine is set to
ZUGPANEL_BUILD_TIME="${ZUGPANEL_BUILD_TIME:-$(date -u "+%Y-%m-%d %H:%M UTC")}"

# the build time has spaces in it, so the arguments are quoted here and not kept in a variable
docker_build() {
	docker build \
		--build-arg "ZUGPANEL_BUILD_ID=$ZUGPANEL_BUILD_ID" \
		--build-arg "ZUGPANEL_BUILD_TIME=$ZUGPANEL_BUILD_TIME" \
		"$@"
}

case "${1:-}" in
test)
	echo "running fmt, clippy, tests, docs and the dependency check ..."
	docker build --progress=plain --target test . >/dev/null
	echo "checks passed"
	;;
binaries)
	rm -rf out && mkdir out
	for p in linux/arm64 linux/arm/v7; do
		name="zugpanel-linuxfb-$(echo "$p" | sed 's|arm/v7|armv7|; s|/|-|')"
		tmp="$(mktemp -d)"
		echo "building $p ..."
		docker_build --progress=quiet --target binaries --platform "$p" --output "$tmp" . >/dev/null
		mv "$tmp/zugpanel-linuxfb" "out/$name"
		rmdir "$tmp"
	done
	echo
	echo "Built $ZUGPANEL_BUILD_ID into $(pwd)/out:"
	for f in out/*; do
		printf '  %s  (%s)\n' "$(pwd)/$f" "$(du -h "$f" | cut -f1 | tr -d ' ')"
	done
	;;
*)
	echo "usage: $0 test|binaries" >&2
	exit 2
	;;
esac
