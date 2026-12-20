#!/usr/bin/env bash
# Stops the test Home Assistant
# Pass --reset to also forget its users and history, so the next start is a fresh one
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/ha/docker-compose.yml down

if [ "${1:-}" = "--reset" ]; then
  rm -rf dev/ha/config/.storage dev/ha/config/.cloud dev/ha/config/home-assistant.log* \
    dev/ha/config/home-assistant_v2.db* dev/ha/config/.HA_VERSION dev/ha/config/.ha_run.lock
  echo "==> reset"
fi
