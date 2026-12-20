#!/usr/bin/env bash
# Changes a value in the test home assistant, so a running panel can be watched reacting
#
#   dev/scripts/ha-set.sh input_number.test_number 80
#   dev/scripts/ha-set.sh input_boolean.test_switch on
#   dev/scripts/ha-set.sh sensor.fake_temp 21.5 C     # a made up entity, its name has to start with fake_, the unit is optional
#
# A made up entity has no device behind it and is gone when home assistant restarts
# The fake_ rule keeps a typo from overwriting a real entity
set -euo pipefail
cd "$(dirname "$0")/../.."

URL="${HA_TEST_URL:-http://127.0.0.1:18123}"

if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "Usage: dev/scripts/ha-set.sh <entity> <value> [unit]" >&2
  exit 2
fi

entity="$1"
value="$2"
unit="${3:-}"

# these end up inside json, so only plain characters are allowed
if [[ ! $entity =~ ^[a-z_]+\.[a-z0-9_]+$ ]]; then
  echo "not an entity id: $entity" >&2
  exit 2
fi
if [[ ! $value =~ ^[A-Za-z0-9._-]+$ ]]; then
  echo "not a plain value: $value" >&2
  exit 2
fi
if [[ $unit == *[\"\\]* ]]; then
  echo "not a plain unit: $unit" >&2
  exit 2
fi

token="$(cargo run -q -p zugpanel-homeassistant --example ha_token)"

post_json() {
  curl -fsS -X POST \
    -H "Authorization: Bearer $token" \
    -H "Content-Type: application/json" \
    -d "$2" "$URL$1" > /dev/null
}

domain="${entity%%.*}"

case "$domain" in
  input_number)
    if [[ ! $value =~ ^-?[0-9]+(\.[0-9]+)?$ ]]; then
      echo "a number is needed for $entity, got: $value" >&2
      exit 2
    fi
    post_json /api/services/input_number/set_value "{\"entity_id\":\"$entity\",\"value\":$value}"
    ;;
  input_boolean)
    case "$value" in
      on) service=turn_on ;;
      off) service=turn_off ;;
      *)
        echo "on or off is needed for $entity, got: $value" >&2
        exit 2
        ;;
    esac
    post_json "/api/services/input_boolean/$service" "{\"entity_id\":\"$entity\"}"
    ;;
  *)
    if [[ $entity != *.fake_* ]]; then
      echo "only input_number and input_boolean can be set, or a made up entity named like sensor.fake_temp, got: $entity" >&2
      exit 2
    fi
    attributes="{}"
    if [ -n "$unit" ]; then
      attributes="{\"unit_of_measurement\":\"$unit\"}"
    fi
    post_json "/api/states/$entity" "{\"state\":\"$value\",\"attributes\":$attributes}"
    ;;
esac

# say what it reads now
state="$(curl -fsS -H "Authorization: Bearer $token" "$URL/api/states/$entity" | grep -o '"state":"[^"]*"' | head -1)"
echo "$entity ${state#*:}"
