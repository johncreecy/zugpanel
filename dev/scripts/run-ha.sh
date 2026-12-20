#!/usr/bin/env bash
# Opens the mac window against the test home assistant, with nothing real attached
# It does not read .env.local, so your real token is never sent to it
#
#   dev/scripts/run-ha.sh            # the toggles, a light that changes at once and a slow one
#   dev/scripts/run-ha.sh sensors    # a temperature you set by hand, and a graph that moves by itself
#   dev/scripts/run-ha.sh pages      # the same entities on two pages, with a nav bar to switch between them
#   dev/scripts/run-ha.sh climate    # a thermostat with + and - buttons, the room it reads and its heater
#   dev/scripts/run-ha.sh dimmers    # two lights with + and - buttons for the brightness, one reports its level late
set -euo pipefail
cd "$(dirname "$0")/../.."

case "${1:-toggles}" in
  toggles) config=config/test/toggles.yaml ;;
  sensors) config=config/test/sensors.yaml ;;
  pages) config=config/test/pages.yaml ;;
  climate) config=config/test/climate.yaml ;;
  dimmers) config=config/test/dimmers.yaml ;;
  *)
    echo "Usage: dev/scripts/run-ha.sh [toggles|sensors|pages|climate|dimmers]" >&2
    exit 2
    ;;
esac

./scripts/ha-up.sh

HA_TOKEN="$(cargo run -q -p zugpanel-homeassistant --example ha_token)"
export HA_TOKEN
export ZUGPANEL_CONFIG="$config"

cargo run -p zugpanel-mac
