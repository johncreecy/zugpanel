#!/usr/bin/env bash

# Installs zugpanel on the Raspberry Pi this is run on, and starts it as a service
# Run it again later to update the Pi to a newer release, the config and the secrets are kept
#
#   curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh | bash
#
# To read it before running it:
#   curl -fsSLO https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh
#   less install.sh
#   bash install.sh
#
# What it does:
#   - downloads the program for this Pi and checks it against SHA256SUMS of the release
#   - makes the user zugpanel and the folder /opt/zugpanel (deploy/prepare-pi.sh), asks for sudo once
#   - puts the program there, and a starter config when there is no config yet
#   - installs the service, and starts it
#
# Settings, in the environment:
#   ZUGPANEL_VERSION=v0.1.0       a release of your choice, also a pre-release, the latest stable one when this is left out
#   ZUGPANEL_REPO=owner/name      another repository than johncreecy/zugpanel
#   ZUGPANEL_RELEASE_DIR=folder   take the files from this folder, not from GitHub (for trying a build before it is released)

set -euo pipefail

release_repository="${ZUGPANEL_REPO:-johncreecy/zugpanel}"
release_tag="${ZUGPANEL_VERSION:-latest}"
release_folder="${ZUGPANEL_RELEASE_DIR:-}"

service_user="zugpanel"
service_name="zugpanel"
install_folder="/opt/zugpanel"
binary_name="zugpanel-linuxfb"

download_folder=$(mktemp -d)
trap 'rm -rf "$download_folder"' EXIT


say() {
  echo "==> $*"
}

stop_with() {
  echo "$*" >&2
  exit 1
}

# sudo is not needed, and not there, when this is run as root
use_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  else
    sudo "$@"
  fi
}

# runs a command as the service user, the way the service will run it
run_as_service_user() {
  if [ "$(id -u)" -eq 0 ]; then
    runuser -u "$service_user" -- "$@"
  else
    sudo -u "$service_user" "$@"
  fi
}

check_this_pi() {
  if [ "$(uname -s)" != Linux ]; then
    stop_with "this installs zugpanel on a Raspberry Pi, and $(uname -s) is not one"
  fi

  for needed in curl sha256sum systemctl; do
    if ! command -v "$needed" > /dev/null; then
      stop_with "$needed is needed and was not found"
    fi
  done

  if [ "$(id -u)" -ne 0 ] && ! command -v sudo > /dev/null; then
    stop_with "sudo is needed, or run this as root"
  fi

  case "$(uname -m)" in
    aarch64)
      release_name=arm64
      ;;
    armv7l|armv8l)
      release_name=armv7
      ;;
    *)
      stop_with "this Pi is $(uname -m), there is no build for that, the choices are aarch64 (64-bit) and armv7l (32-bit)"
      ;;
  esac
}

# "latest" becomes a tag, the one GitHub calls the latest release, which is never a pre-release
find_release_tag() {
  if [ "$release_tag" != latest ]; then
    return 0
  fi

  release_tag=$(curl -fsS "https://api.github.com/repos/$release_repository/releases/latest" \
    | sed -nE 's/.*"tag_name": *"([^"]+)".*/\1/p' | head -n 1) || release_tag=""

  if [ -z "$release_tag" ]; then
    stop_with "could not find a release of $release_repository"
  fi
}

fetch_file() {
  local file_name=$1

  if [ -n "$release_folder" ]; then
    cp "$release_folder/$file_name" "$download_folder/$file_name" \
      || stop_with "no $file_name in $release_folder"
    return 0
  fi

  curl -fsSL -o "$download_folder/$file_name" "https://github.com/$release_repository/releases/download/$release_tag/$file_name" \
    || stop_with "could not download $file_name of $release_tag from $release_repository"
}

# every file that is used is checked against the checksums of the release
fetch_and_check_the_files() {
  local file_name
  local expected_checksum
  local actual_checksum

  if [ -n "$release_folder" ]; then
    say "files from $release_folder"
  else
    find_release_tag
    say "release $release_tag"
  fi

  program_file="$binary_name-linux-$release_name"
  for file_name in SHA256SUMS "$program_file" zugpanel.service prepare-pi.sh starter.yaml; do
    fetch_file "$file_name"
  done

  for file_name in "$program_file" zugpanel.service prepare-pi.sh starter.yaml; do
    expected_checksum=$(awk -v name="$file_name" '$2 == name || $2 == "*" name { print $1 }' "$download_folder/SHA256SUMS")
    actual_checksum=$(sha256sum "$download_folder/$file_name" | awk '{ print $1 }')

    if [ -z "$expected_checksum" ] || [ "$expected_checksum" != "$actual_checksum" ]; then
      stop_with "the checksum of $file_name does not match SHA256SUMS, nothing was installed"
    fi
  done
  echo "    checksums ok"
}

make_user_and_folder() {
  local admin_user

  # the person who installs may change the config afterwards, without sudo
  admin_user="${SUDO_USER:-$(id -un)}"

  if [ "$(id -u)" -eq 0 ]; then
    say "the user $service_user and the folder $install_folder"
  else
    say "the user $service_user and the folder $install_folder, sudo may ask for the password of $admin_user"
  fi
  use_sudo bash "$download_folder/prepare-pi.sh" "$admin_user"
}

install_program_and_config() {
  say "the program"
  # a running program cannot be written over, and the service is replaced below anyway
  use_sudo systemctl stop "$service_name" 2> /dev/null || true
  use_sudo install -o "$service_user" -g "$service_user" -m 755 \
    "$download_folder/$program_file" "$install_folder/$binary_name"

  if [ -f "$install_folder/config/local.yaml" ]; then
    echo "    keeping the config that is there, $install_folder/config/local.yaml"
  else
    say "a starter config"
    use_sudo install -o "$service_user" -g "$service_user" -m 664 \
      "$download_folder/starter.yaml" "$install_folder/config/local.yaml"
  fi

  if ! run_as_service_user "$install_folder/$binary_name" --check "$install_folder/config/local.yaml"; then
    stop_with "the program does not accept $install_folder/config/local.yaml, fix it and run this again"
  fi
}

install_and_start_service() {
  say "the service"
  # the filled in unit gets another name than the template, or the shell empties the template before sed reads it
  local unit_path="$download_folder/filled-in-$service_name.service"
  sed -e "s#@USER@#$service_user#g" -e "s#@FOLDER@#$install_folder#g" \
    "$download_folder/zugpanel.service" > "$unit_path"
  if [ ! -s "$unit_path" ] || grep -q '@USER@\|@FOLDER@' "$unit_path"; then
    stop_with "could not fill in the service file"
  fi

  use_sudo install -m 644 "$unit_path" "/etc/systemd/system/$service_name.service"
  # a service file that is empty makes systemd treat the service as masked
  if [ "$(stat -c %s "/etc/systemd/system/$service_name.service")" != "$(stat -c %s "$unit_path")" ]; then
    stop_with "the service file was not written in full, run the installer again"
  fi
  sync
  use_sudo systemctl daemon-reload
  use_sudo systemctl enable "$service_name"
  use_sudo systemctl restart "$service_name"

  sleep 4
  if ! systemctl is-active --quiet "$service_name"; then
    stop_with "the service is not running, see: journalctl -u $service_name -n 30"
  fi
}

say_what_next() {
  echo
  say "zugpanel is running on this Pi"
  echo
  echo "    The screen shows a Help page and a Zugpanel page."
  echo "    The config is $install_folder/config/local.yaml, the panel loads it again within seconds when it changes."
  echo "    Tokens and passwords go in $install_folder/.env.pi, never in the config, then: sudo systemctl restart $service_name"
  echo "    Use a read only user for each source, that is all the panel needs."
  echo "    Logs: journalctl -u $service_name -f"
  echo "    To update, run the install command again."
  echo "    To remove it: curl -fsSL https://github.com/$release_repository/releases/latest/download/uninstall.sh | bash"
  if [ "$(id -u)" -ne 0 ]; then
    echo
    echo "    $(id -un) is now in the $service_user group, log out and in again to edit the files without sudo."
  fi
}


main() {
  check_this_pi
  fetch_and_check_the_files
  make_user_and_folder
  install_program_and_config
  install_and_start_service
  say_what_next
}

main "$@"
