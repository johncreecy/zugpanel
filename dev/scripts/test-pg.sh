#!/usr/bin/env bash
# Runs the live tests against the test PostgreSQL, which is started first if needed
# It is left running afterwards, dev/scripts/pg-down.sh stops it
set -euo pipefail
cd "$(dirname "$0")/../.."

./scripts/pg-up.sh

# one at a time, a test ends the connections of the others
cargo test -p zugpanel-postgres --test live_test -- --ignored --test-threads=1
