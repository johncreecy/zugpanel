#!/usr/bin/env bash
# Starts the test PostgreSQL and waits until it is ready
# It listens on 127.0.0.1:15432, the data is in memory and is new every time it starts
set -euo pipefail
cd "$(dirname "$0")/.."

docker compose -f dev/postgres/docker-compose.yml up -d --wait
echo "==> postgres is ready at postgres://zugpanel_reader@127.0.0.1:15432/zugpanel"
