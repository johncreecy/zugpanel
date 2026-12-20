#!/usr/bin/env bash
# Starts the test Home Assistant and waits until it is ready
# It listens on 127.0.0.1:18123, the live tests make their own user and token
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/ha/docker-compose.yml up -d --wait
echo "==> home assistant is ready at http://127.0.0.1:18123"
