#!/usr/bin/env bash
# Stops the test PostgreSQL, its data goes with it
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/postgres/docker-compose.yml down
# the certificates are kept, docker volume rm zugpanel-test-pg-tls makes new ones at the next start
