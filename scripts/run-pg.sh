#!/usr/bin/env bash
# Runs zugpanel in a window on this Mac with the tiles for the test PostgreSQL
# Starts the test PostgreSQL if needed, change the temperature with scripts/pg-set.sh
# The password is the throwaway one of the test database, nothing is read from .env.local
set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/pg-up.sh

export POSTGRES_PASSWORD="zugpanel-test-password"
export ZUGPANEL_CONFIG="zugpanel.test-postgres.yaml"

cargo run -p zugpanel-mac
