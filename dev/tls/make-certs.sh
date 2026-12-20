#!/bin/sh
# Makes the certificates of the TLS test harness, it runs inside a throwaway alpine container
# (dev/scripts/tls-up.sh starts it), because a Mac has an old openssl
#
# They go to /out, which is dev/tls/certs on this computer
#   ca.crt        the certificate authority that signed the certificate of the server, for ca_cert
#   other-ca.crt  another one that signed nothing, for the test that a server nobody trusts is refused
#   server.crt    the certificate of the server, for localhost and 127.0.0.1 only
#   server.key    its key
#
# Everything here is throwaway, and the keys never leave this computer
set -eu

apk add --no-cache openssl > /dev/null

cd /out

if [ ! -f server.crt ]; then
  openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 3650 \
    -subj "/CN=zugpanel test ca" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" 2> /dev/null

  openssl req -newkey rsa:2048 -nodes -keyout server.key -out server.csr -subj "/CN=localhost" 2> /dev/null
  printf '%s\n' \
    "subjectAltName=DNS:localhost,IP:127.0.0.1" \
    "basicConstraints=CA:FALSE" \
    "keyUsage=digitalSignature,keyEncipherment" \
    "extendedKeyUsage=serverAuth" > server.ext
  openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
    -out server.crt -days 3650 -extfile server.ext 2> /dev/null

  openssl req -x509 -newkey rsa:2048 -nodes -keyout other-ca.key -out other-ca.crt -days 3650 \
    -subj "/CN=zugpanel other test ca" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" 2> /dev/null

  # the proxy reads them as another user than the one that made them, and none of this is secret
  chmod 644 *.crt *.key
fi
