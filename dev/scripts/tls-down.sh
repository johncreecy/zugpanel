#!/usr/bin/env bash
# Stops the TLS proxy and the test Prometheus, the certificates are kept
# The test Home Assistant keeps running, dev/scripts/ha-down.sh stops it
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/tls/docker-compose.yml down
