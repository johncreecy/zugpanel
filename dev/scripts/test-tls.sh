#!/usr/bin/env bash
# Runs the TLS live tests of the Home Assistant, Prometheus and PostgreSQL sources
# The test servers are started first if needed, and left running, dev/scripts/tls-down.sh, ha-down.sh and pg-down.sh stop them
set -euo pipefail
cd "$(dirname "$0")/../.."

./scripts/tls-up.sh
./scripts/pg-up.sh

# one at a time, the Home Assistant tests share the same entities, and a Postgres test ends the connections of the others
cargo test -p zugpanel-homeassistant --test live_test over_tls -- --ignored --test-threads=1
cargo test -p zugpanel-prometheus --test live_test -- --ignored --test-threads=1
cargo test -p zugpanel-postgres --test live_test -- --ignored --test-threads=1
