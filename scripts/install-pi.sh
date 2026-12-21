#!/usr/bin/env bash

set -euo pipefail

# the pis that "all" means, set ZUGPANEL_PIS in your shell, like ZUGPANEL_PIS="zugpanel1 zugpanel2"
known_pis_as_text="${ZUGPANEL_PIS:-}"
read -ra known_pis <<< "$known_pis_as_text"

release_repository="${ZUGPANEL_REPO:-johncreecy/zugpanel}"
release_tag="latest"
# a program built on this computer, for trying it before it is released
local_program_path=""

binary_name="zugpanel-linuxfb"
service_name="zugpanel"
service_user="zugpanel"
pi_folder="/opt/zugpanel"

local_env_path=".env.local"
local_config_path="config/local.yaml"
# what comes with the repository, and goes together with it
service_template_path="deploy/zugpanel.service"
prepare_script_path="deploy/prepare-pi.sh"
starter_config_path="deploy/starter.yaml"

# the downloads of this run, removed when the script ends
download_folder=$(mktemp -d)
trap 'rm -rf "$download_folder"' EXIT


print_usage() {
  echo "Puts zugpanel on a Raspberry Pi and starts it as a service."
  echo "Run it again later to update the Pi to a newer release."
  echo
  echo "Usage:"
  echo "  scripts/install-pi.sh zugpanel2                    # the newest release onto one pi"
  echo "  scripts/install-pi.sh zugpanel zugpanel2           # several pis"
  echo "  scripts/install-pi.sh all                          # all pis in ZUGPANEL_PIS"
  echo "  scripts/install-pi.sh --release=v0.1.0 zugpanel2   # a release of your choice"
  echo "  scripts/install-pi.sh --program=FILE zugpanel2     # a program you built, for a pi of the kind it is built for"
  echo
  echo "  the pi is a name that ssh knows, with a key set up, and a user that may use sudo"
  echo "  the program runs as its own user, zugpanel, from /opt/zugpanel, and you are put in its group to change the files there"
  echo "  a pi that has a config keeps it, change it with scripts/push-config.sh"
  echo "  a pi with no config yet gets config/<its name>.local.yaml, or config/local.yaml, or the starter config with a Help page and a Zugpanel page"
  echo "  the secrets come from .env.local, see .env.example, and are kept in /opt/zugpanel/.env.pi on the pi"
  echo "  the config of the pi is checked by the new program before anything is changed, and a config that is not good stops the update of that pi"
}

read_arguments() {
  if [ $# -eq 0 ]; then
    print_usage >&2
    exit 2
  fi

  pis_to_install=()
  for argument in "$@"; do
    case "$argument" in
      -h|--help)
        print_usage
        exit 0
        ;;
      --release=*)
        release_tag="${argument#--release=}"
        if [ -z "$release_tag" ]; then
          echo "--release needs a tag, like --release=v0.1.0" >&2
          exit 2
        fi
        ;;
      --program=*)
        local_program_path="${argument#--program=}"
        if [ ! -f "$local_program_path" ]; then
          echo "no program at $local_program_path" >&2
          exit 2
        fi
        ;;
      all)
        if [ ${#known_pis[@]} -eq 0 ]; then
          echo "all needs the names of your pis, set ZUGPANEL_PIS, like ZUGPANEL_PIS=\"zugpanel1 zugpanel2\"" >&2
          exit 2
        fi
        pis_to_install+=("${known_pis[@]}")
        ;;
      -*)
        echo "unknown option: $argument" >&2
        print_usage >&2
        exit 2
        ;;
      *)
        pis_to_install+=("$argument")
        ;;
    esac
  done
}

# the gh tool when it is there and logged in, it also works while the repository is private
gh_is_usable() {
  command -v gh > /dev/null && gh auth status > /dev/null 2>&1
}

# "latest" becomes a tag, and the newest release counts even when it is a pre-release
find_release_tag() {
  if [ "$release_tag" != "latest" ]; then
    return 0
  fi

  if gh_is_usable; then
    release_tag=$(gh release list --repo "$release_repository" --limit 1 --json tagName --jq '.[0].tagName') || release_tag=""
  else
    release_tag=$(curl -fsS "https://api.github.com/repos/$release_repository/releases?per_page=1" \
      | sed -nE 's/.*"tag_name": *"([^"]+)".*/\1/p' | head -n 1) || release_tag=""
  fi

  if [ -z "$release_tag" ]; then
    echo "could not find a release of $release_repository" >&2
    exit 1
  fi
}

# sha256sum on Linux, shasum on a Mac
checksum_of_file() {
  if command -v sha256sum > /dev/null; then
    sha256sum "$1" | awk '{ print $1 }'
  else
    shasum -a 256 "$1" | awk '{ print $1 }'
  fi
}

# a file of the release, into the download folder
download_release_file() {
  local file_name=$1

  if gh_is_usable; then
    gh release download "$release_tag" --repo "$release_repository" --dir "$download_folder" --clobber --pattern "$file_name"
  else
    curl -fsSL -o "$download_folder/$file_name" "https://github.com/$release_repository/releases/download/$release_tag/$file_name"
  fi
}

# the release files are named for the 64-bit or 32-bit ARM system, not for what uname says
release_name_of_architecture() {
  case "$1" in
    aarch64) echo arm64 ;;
    armv7l) echo armv7 ;;
  esac
}

# Says which build a pi needs: aarch64, or armv7l for a 32-bit system
# a 32-bit system on a 64-bit kernel says armv8l, it runs the same 32-bit build
find_architecture_of_pi() {
  local pi_name=$1
  local pi_architecture

  if ! pi_architecture=$(ssh -o BatchMode=yes "$pi_name" uname -m); then
    echo "    could not reach $pi_name over ssh, does \"ssh $pi_name\" work without a password?" >&2
    return 1
  fi

  case "$pi_architecture" in
    aarch64)
      echo aarch64
      ;;
    armv7l|armv8l)
      echo armv7l
      ;;
    *)
      echo "    $pi_name is $pi_architecture, there is no build for that, the choices are aarch64 and armv7l" >&2
      return 1
      ;;
  esac
}

# the program of one kind of pi, downloaded once and checked against SHA256SUMS
# the path of the program is left in program_path
find_program_for() {
  local pi_architecture=$1
  local asset_name="$binary_name-linux-$(release_name_of_architecture "$pi_architecture")"
  local expected_checksum
  local actual_checksum

  if [ -n "$local_program_path" ]; then
    program_path="$local_program_path"
    echo "    the program you built, $local_program_path"
    return 0
  fi

  program_path="$download_folder/$asset_name"
  if [ -f "$program_path" ]; then
    return 0
  fi

  echo "    downloading $release_tag, $asset_name"
  if ! download_release_file "$asset_name"; then
    echo "    could not download $asset_name of $release_tag from $release_repository" >&2
    return 1
  fi

  expected_checksum=$(awk -v name="$asset_name" '$2 == name || $2 == "*" name { print $1 }' "$download_folder/SHA256SUMS")
  actual_checksum=$(checksum_of_file "$program_path")
  if [ -z "$expected_checksum" ] || [ "$expected_checksum" != "$actual_checksum" ]; then
    rm -f "$program_path"
    echo "    the checksum of $asset_name does not match SHA256SUMS, not installing it" >&2
    return 1
  fi
  echo "    checksum ok"
}

# a pi that has a config keeps it, config_path is left empty
# a pi with a config of its own file gets that one, the others get config/local.yaml, and a pi with none the starter
# the path of the config to send is left in config_path
find_config_for() {
  local pi_name=$1
  local own_config_path="config/$pi_name.local.yaml"

  config_path=""
  if ssh "$pi_name" "test -s $pi_folder/config/local.yaml"; then
    echo "    keeping the config that is on $pi_name, scripts/push-config.sh changes it"
    return 0
  fi

  if [ -f "$own_config_path" ]; then
    config_path="$own_config_path"
  elif [ -f "$local_config_path" ]; then
    config_path="$local_config_path"
  else
    config_path="$starter_config_path"
    echo "    no config of yours yet, the Pi gets the starter config, with a Help page and a Zugpanel page"
  fi
  echo "    config: $config_path"
}

# the user, the folder and the permissions, the same script that install.sh runs on a pi
prepare_pi() {
  local pi_name=$1
  local admin_user

  if ! admin_user=$(ssh "$pi_name" 'id -un'); then
    echo "    could not read the user of $pi_name" >&2
    return 1
  fi

  # the script is copied first, ssh cannot ask for a sudo password while the script is what it reads from
  if ! ssh "$pi_name" "cat > /tmp/zugpanel-prepare-pi.sh" < "$prepare_script_path"; then
    echo "    could not copy the setup script to $pi_name" >&2
    return 1
  fi

  echo "    the user $service_user and the folder $pi_folder, $pi_name may ask for the sudo password of $admin_user"
  if ! ssh -t "$pi_name" "sudo bash /tmp/zugpanel-prepare-pi.sh $admin_user; status=\$?; rm -f /tmp/zugpanel-prepare-pi.sh; exit \$status"; then
    echo "    could not prepare $pi_folder on $pi_name" >&2
    return 1
  fi
}

# the program and the config go next to the ones in use first, and the program checks the config, so a config that is not good changes nothing
stage_files_on_pi() {
  local pi_name=$1
  local check_output

  if ! rsync -t "$program_path" "$pi_name:$pi_folder/$binary_name.new"; then
    echo "    the copy of the program to $pi_name failed" >&2
    return 1
  fi

  # the config to check is the one that is sent, or the one that stays
  local config_to_check="config/local.yaml"
  local config_name="the config on $pi_name"
  if [ -n "$config_path" ]; then
    if ! rsync -t "$config_path" "$pi_name:$pi_folder/config/local.yaml.new"; then
      echo "    could not copy $config_path to $pi_name" >&2
      return 1
    fi
    config_to_check="config/local.yaml.new"
    config_name=$config_path
  fi

  if ! check_output=$(ssh "$pi_name" "cd $pi_folder && chmod 755 $binary_name.new && ./$binary_name.new --check $config_to_check" 2>&1); then
    echo "    the new program does not accept $config_name, nothing was changed:" >&2
    echo "$check_output" | sed 's/^/      /' >&2
    ssh "$pi_name" "rm -f $pi_folder/$binary_name.new $pi_folder/config/local.yaml.new" || true
    return 1
  fi

  echo "$check_output" | sed -E 's/^/    /; s/^    ok: [^:]*: /    config ok: /'
}

# the secrets go to the pi when there is a file for them, otherwise the ones on the pi stay
copy_secrets_to_pi() {
  local pi_name=$1

  if [ ! -f "$local_env_path" ]; then
    echo "    no $local_env_path, keeping the secrets that are on $pi_name, if there are any"
    return 0
  fi

  # the owner and the zugpanel group may read it, nobody else
  if ! rsync -t "$local_env_path" "$pi_name:$pi_folder/.env.pi" || ! ssh "$pi_name" "chmod 660 $pi_folder/.env.pi"; then
    echo "    could not copy $local_env_path to $pi_name" >&2
    return 1
  fi
}

# puts the staged files in place, fills in the user and folder in the service file, then installs it and (re)starts the service
install_and_start_on_pi() {
  local pi_name=$1
  local unit_text
  local unit_size
  local installed_size
  # a config that was sent is put in place with the program
  local move_config="true"
  if [ -n "$config_path" ]; then
    move_config="mv $pi_folder/config/local.yaml.new $pi_folder/config/local.yaml"
  fi

  unit_text=$(sed -e "s#@USER@#$service_user#g" -e "s#@FOLDER@#$pi_folder#g" "$service_template_path") || unit_text=""
  if [ -z "$unit_text" ] || printf '%s\n' "$unit_text" | grep -q '@USER@\|@FOLDER@'; then
    echo "    could not fill in the service file from $service_template_path" >&2
    return 1
  fi
  unit_size=$(printf '%s\n' "$unit_text" | wc -c | tr -d ' ')

  if ! printf '%s\n' "$unit_text" | ssh "$pi_name" "cat > /tmp/$service_name.service"; then
    echo "    could not copy the service file to $pi_name" >&2
    return 1
  fi

  # the program is replaced while the service is stopped, the file of a running program cannot be written over
  echo "    installing the service, $pi_name may ask for the sudo password again"
  if ! ssh -t "$pi_name" "sudo systemctl stop $service_name 2> /dev/null; \
      mv $pi_folder/$binary_name.new $pi_folder/$binary_name \
      && $move_config \
      && sudo install -m 644 /tmp/$service_name.service /etc/systemd/system/$service_name.service \
      && rm /tmp/$service_name.service \
      && sync \
      && sudo systemctl daemon-reload \
      && sudo systemctl enable $service_name \
      && sudo systemctl restart $service_name"; then
    echo "    could not install the service on $pi_name" >&2
    return 1
  fi

  # a service file that is empty makes systemd treat the service as masked
  installed_size=$(ssh "$pi_name" "stat -c %s /etc/systemd/system/$service_name.service") || installed_size="unknown"
  if [ "$installed_size" != "$unit_size" ]; then
    echo "    the service file on $pi_name is $installed_size bytes, it should be $unit_size, run the installer again" >&2
    return 1
  fi
}

# the service says it is active, and keeps saying it a few seconds later
check_service_runs_on_pi() {
  local pi_name=$1

  sleep 4
  if ! ssh "$pi_name" "systemctl is-active --quiet $service_name"; then
    echo "    the service is not running, see: ssh $pi_name journalctl -u $service_name -n 30" >&2
    return 1
  fi
  echo "    running, logs: ssh $pi_name journalctl -u $service_name -f"
}

install_on_pi() {
  local pi_name=$1
  local pi_architecture
  local program_path
  local config_path

  pi_architecture=$(find_architecture_of_pi "$pi_name") || return 1
  echo "    $pi_architecture"

  find_program_for "$pi_architecture" || return 1
  prepare_pi "$pi_name" || return 1
  find_config_for "$pi_name"
  stage_files_on_pi "$pi_name" || return 1
  copy_secrets_to_pi "$pi_name" || return 1
  install_and_start_on_pi "$pi_name" || return 1
  check_service_runs_on_pi "$pi_name"
}


main() {
  read_arguments "$@"

  cd "$(dirname "$0")/.."

  if [ -n "$local_program_path" ]; then
    release_tag="your build"
  else
    find_release_tag
    echo "==> release $release_tag"

    echo "    downloading SHA256SUMS"
    if ! download_release_file SHA256SUMS; then
      echo "could not download SHA256SUMS of $release_tag from $release_repository, is that a release?" >&2
      exit 1
    fi
  fi

  local succeeded_pis=()
  local failed_pis=()
  local pi_name

  for pi_name in "${pis_to_install[@]}"; do
    echo "==> $pi_name"

    if install_on_pi "$pi_name"; then
      echo "    ok"
      succeeded_pis+=("$pi_name")
    else
      echo "    FAILED" >&2
      failed_pis+=("$pi_name")
    fi
  done

  echo
  if [ ${#succeeded_pis[@]} -gt 0 ]; then
    echo "==> $release_tag is running on: ${succeeded_pis[*]}"
  fi
  if [ ${#failed_pis[@]} -gt 0 ]; then
    echo "==> failed: ${failed_pis[*]}" >&2
    exit 1
  fi
}

main "$@"
