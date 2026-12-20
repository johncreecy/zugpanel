#!/usr/bin/env bash
# Opens the mac window with tiles from Home Assistant, Prometheus and PostgreSQL, all three over TLS
# Starts the test servers if needed, nothing real is attached
# It does not read .env.local, the token and the password are the throwaway ones of the test servers
set -euo pipefail
cd "$(dirname "$0")/../.."

./scripts/tls-up.sh
./scripts/pg-up.sh

HA_TOKEN="$(cargo run -q -p zugpanel-homeassistant --example ha_token)"
export HA_TOKEN
export POSTGRES_PASSWORD="zugpanel-test-password"
export ZUGPANEL_CONFIG="config/test/tls.yaml"

cargo run -p zugpanel-mac
