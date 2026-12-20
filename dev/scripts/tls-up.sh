#!/usr/bin/env bash
# Starts TLS in front of the test Home Assistant, and a test Prometheus with TLS
# They listen on 127.0.0.1:18443 (home assistant) and 127.0.0.1:19443 (prometheus)
# The certificates are made the first time, in dev/tls/certs
set -euo pipefail
cd "$(dirname "$0")/../.."

# the test home assistant is what the proxy leads to
./scripts/ha-up.sh

mkdir -p dev/tls/certs
docker run --rm \
  -v "$PWD/dev/tls/certs:/out" \
  -v "$PWD/dev/tls/make-certs.sh:/make-certs.sh:ro" \
  alpine:3 sh /make-certs.sh

docker compose -f dev/tls/docker-compose.yml up -d --wait
echo "==> home assistant with TLS is ready at https://localhost:18443"
echo "==> prometheus with TLS is ready at https://localhost:19443"
echo "==> the certificate authority is dev/tls/certs/ca.crt"
