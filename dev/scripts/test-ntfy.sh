#!/usr/bin/env bash
# Runs the live tests against the test ntfy servers, which are started first if needed
# They are left running afterwards, dev/scripts/ntfy-down.sh stops them
set -euo pipefail
cd "$(dirname "$0")/../.."

./dev/scripts/ntfy-up.sh

cargo test -p zugpanel-ntfy --test live_test -- --ignored
