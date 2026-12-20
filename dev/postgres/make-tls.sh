#!/bin/sh
# Makes the certificates the test PostgreSQL needs for TLS, it runs inside a throwaway alpine container
# (dev/scripts/pg-up.sh starts it), because the postgres image has no openssl and a Mac has an old one
#
# /certs is a docker volume that the server reads: its own certificate and key
# /hostcerts is dev/postgres/tls on this computer, it gets the certificates that are not secret
#   ca.crt        the certificate authority that signed the certificate of the server, for ca_cert
#   other-ca.crt  another one that signed nothing, for the test that a server nobody trusts is refused
#
# The certificate of the server is for localhost and 127.0.0.1 only, and everything here is throwaway
set -eu

apk add --no-cache openssl > /dev/null

cd /certs

if [ ! -f server.crt ]; then
  # the certificate authority
  openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 3650 \
    -subj "/CN=zugpanel test ca" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" 2> /dev/null

  # the certificate of the server, signed by it
  openssl req -newkey rsa:2048 -nodes -keyout server.key -out server.csr -subj "/CN=localhost" 2> /dev/null
  printf '%s\n' \
    "subjectAltName=DNS:localhost,IP:127.0.0.1" \
    "basicConstraints=CA:FALSE" \
    "keyUsage=digitalSignature,keyEncipherment" \
    "extendedKeyUsage=serverAuth" > server.ext
  openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
    -out server.crt -days 3650 -extfile server.ext 2> /dev/null

  # an authority that signed nothing
  openssl req -x509 -newkey rsa:2048 -nodes -keyout other-ca.key -out other-ca.crt -days 3650 \
    -subj "/CN=zugpanel other test ca" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" 2> /dev/null

  # the server runs as the postgres user, 70 in the alpine image, and wants a key only it can read
  chown 70:70 server.key server.crt
  chmod 600 server.key
  chmod 644 server.crt ca.crt other-ca.crt
fi

cp ca.crt other-ca.crt /hostcerts/
