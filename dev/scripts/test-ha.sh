#!/usr/bin/env bash
# Runs the live tests against the test Home Assistant, which is started first if needed
# It is left running afterwards, dev/scripts/ha-down.sh stops it
set -euo pipefail
cd "$(dirname "$0")/../.."

./scripts/ha-up.sh

# one at a time, the tests share the same entities
cargo test -p zugpanel-homeassistant --test live_test -- --ignored --test-threads=1
