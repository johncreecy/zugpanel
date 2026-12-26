#!/usr/bin/env bash
# Stops the test ntfy servers, their messages go with them
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/ntfy/docker-compose.yml down
