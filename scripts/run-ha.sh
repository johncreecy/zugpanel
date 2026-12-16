#!/usr/bin/env bash
# Opens the mac window against the test home assistant, with nothing real attached
# It does not read .env.local, so your real token is never sent to it
#
#   scripts/run-ha.sh            # the toggles, a light that changes at once and a slow one
#   scripts/run-ha.sh sensors    # a temperature you set by hand, and a graph that moves by itself
#   scripts/run-ha.sh pages      # the same entities on two pages, with a nav bar to switch between them
#   scripts/run-ha.sh climate    # a thermostat with + and - buttons, the room it reads and its heater
set -euo pipefail
cd "$(dirname "$0")/.."

case "${1:-toggles}" in
  toggles) config=zugpanel.test.yaml ;;
  sensors) config=zugpanel.test-sensors.yaml ;;
  pages) config=zugpanel.test-pages.yaml ;;
  climate) config=zugpanel.test-climate.yaml ;;
  *)
    echo "Usage: scripts/run-ha.sh [toggles|sensors|pages|climate]" >&2
    exit 2
    ;;
esac

./scripts/ha-up.sh

HA_TOKEN="$(cargo run -q -p zugpanel-homeassistant --example ha_token)"
export HA_TOKEN
export ZUGPANEL_CONFIG="$config"

cargo run -p zugpanel-mac
