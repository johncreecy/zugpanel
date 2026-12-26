#!/usr/bin/env bash
# Starts the test ntfy servers and waits until they are ready
# One listens on 127.0.0.1:18090 and lets anyone read and publish
# The other listens on 127.0.0.1:18091 and asks for a login, see dev/ntfy/login-server.yml
set -euo pipefail
cd "$(dirname "$0")/../.."

docker compose -f dev/ntfy/docker-compose.yml up -d --wait
echo "==> ntfy is ready at http://127.0.0.1:18090, anyone can read and publish"
echo "==> ntfy with a login is ready at http://127.0.0.1:18091, the token is in dev/ntfy/login-server.yml"
