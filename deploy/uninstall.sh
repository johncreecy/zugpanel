#!/usr/bin/env bash

# Removes zugpanel from the Raspberry Pi this is run on
#
#   curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/uninstall.sh | bash
#
# By default the service and the program go, and the config and the secrets stay, so a later install finds them
# To remove everything, the folder /opt/zugpanel with the config and the secrets, and the user zugpanel:
#
#   curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/uninstall.sh | bash -s -- --purge

set -euo pipefail

service_user="zugpanel"
service_name="zugpanel"
install_folder="/opt/zugpanel"
binary_name="zugpanel-linuxfb"
purge=false

for argument in "$@"; do
  case "$argument" in
    --purge)
      purge=true
      ;;
    -h|--help)
      echo "Removes zugpanel from this Pi, the config and the secrets are kept"
      echo "  --purge    remove $install_folder, with the config and the secrets, and the user $service_user too"
      exit 0
      ;;
    *)
      echo "unknown option: $argument, the only one is --purge" >&2
      exit 2
      ;;
  esac
done

# sudo is not needed, and not there, when this is run as root
use_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  else
    sudo "$@"
  fi
}

echo "==> stopping and removing the service, sudo may ask for a password"
use_sudo systemctl disable --now "$service_name" 2> /dev/null || true
use_sudo rm -f "/etc/systemd/system/$service_name.service"
use_sudo systemctl daemon-reload

# the service took the login prompt of the screen, it is given back
use_sudo systemctl start getty@tty1 2> /dev/null || true

echo "==> removing the program"
use_sudo rm -f "$install_folder/$binary_name" "$install_folder/$binary_name.new"

if [ "$purge" = true ]; then
  echo "==> removing $install_folder, the config and the secrets with it, and the user $service_user"
  use_sudo rm -rf "$install_folder"
  if id "$service_user" > /dev/null 2>&1; then
    use_sudo userdel "$service_user"
  fi
  if getent group "$service_user" > /dev/null; then
    use_sudo groupdel "$service_user" 2> /dev/null || true
  fi
  echo "==> zugpanel is gone"
else
  echo "==> zugpanel is removed, the config and the secrets in $install_folder are kept"
  echo "    to remove those and the user $service_user too, run this again with --purge"
fi
