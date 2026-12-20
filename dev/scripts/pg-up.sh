#!/usr/bin/env bash
# Starts the test PostgreSQL and waits until it is ready
# It listens on 127.0.0.1:15432, the data is in memory and is new every time it starts
set -euo pipefail
cd "$(dirname "$0")/../.."

# the certificates for TLS, made once, the ones that are not secret are copied to dev/postgres/tls
mkdir -p dev/postgres/tls
docker volume create zugpanel-test-pg-tls > /dev/null
docker run --rm \
  -v zugpanel-test-pg-tls:/certs \
  -v "$PWD/dev/postgres/tls:/hostcerts" \
  -v "$PWD/dev/postgres/make-tls.sh:/make-tls.sh:ro" \
  alpine:3 sh /make-tls.sh

docker compose -f dev/postgres/docker-compose.yml up -d --wait
echo "==> postgres is ready at postgres://zugpanel_reader@127.0.0.1:15432/zugpanel"
echo "==> it speaks TLS, the certificate authority is dev/postgres/tls/ca.crt"
