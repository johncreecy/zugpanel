#!/usr/bin/env bash
# Records a new reading in the test PostgreSQL, so you can change what a tile shows
#   dev/scripts/pg-set.sh temperature 25.5
# Only a name like temperature and a number are accepted
set -euo pipefail
cd "$(dirname "$0")/../.."

if [ "$#" -ne 2 ]; then
  echo "Usage: dev/scripts/pg-set.sh <name> <number>" >&2
  exit 2
fi

metric_name="$1"
reading="$2"

if ! [[ "$metric_name" =~ ^[a-z_]+$ ]]; then
  echo "the name must be lowercase letters and underscores, like temperature" >&2
  exit 2
fi
if ! [[ "$reading" =~ ^-?[0-9]+(\.[0-9]+)?$ ]]; then
  echo "the value must be a number, like 25.5" >&2
  exit 2
fi

# psql fills in the variables, so nothing typed here becomes part of the sql text
echo "INSERT INTO readings (name, value) VALUES (:'metric_name', (:'reading')::float8);" |
  docker compose -f dev/postgres/docker-compose.yml exec -T postgres \
    psql -q -U postgres -d zugpanel -v ON_ERROR_STOP=1 \
    -v "metric_name=$metric_name" -v "reading=$reading"

echo "==> $metric_name is now $reading"
