#!/usr/bin/env bash

set -euo pipefail

# the pis that "all" means, set ZUGPANEL_PIS in your shell, like ZUGPANEL_PIS="zugpanel1 zugpanel2"
known_pis_as_text="${ZUGPANEL_PIS:-}"
read -ra known_pis <<< "$known_pis_as_text"

export PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
binary_name="$PACKAGE"
run_after_copy=true
install_service=false

# set for each pi, a pi with a 32-bit system gets another binary than one with a 64-bit system
local_binary_path=""
pi_folder="zugpanel"
pi_temporary_path="$pi_folder/$binary_name.new"
pi_final_path="$pi_folder/$binary_name"
local_env_path=".env.local"
pi_env_path="$pi_folder/.env.pi"
local_config_path="config/local.yaml"
pi_config_path="$pi_folder/config/local.yaml"
service_template_path="deploy/zugpanel.service"
service_name="zugpanel"

# set with --latest or --release=TAG, a pi then gets the build from that GitHub release rather than one made here
release_tag=""
release_repository="${ZUGPANEL_REPO:-johncreecy/zugpanel}"
release_folder="target/pi-releases"


print_usage() {
  echo "Usage:"
  echo "  dev/scripts/run-pi.sh zugpanel2             # single pi"
  echo "  dev/scripts/run-pi.sh zugpanel zugpanel2    # multi pi"
  echo "  dev/scripts/run-pi.sh all                   # all pis in ZUGPANEL_PIS"
  echo "  dev/scripts/run-pi.sh --no-run zugpanel2    # copy only"
  echo "  dev/scripts/run-pi.sh --service zugpanel2   # copy, then install and (re)start the systemd service, asks for sudo on the pi"
  echo "  dev/scripts/run-pi.sh --latest --service zugpanel2          # deploy the newest GitHub release, a pre-release too, nothing is built here"
  echo "  dev/scripts/run-pi.sh --release=v0.0.6 --service zugpanel2  # deploy that release, needs the gh tool, logged in"
  echo "  a pi with a config/<its name>.local.yaml gets that file, the others get config/local.yaml"
  echo "  each pi is asked what it is (aarch64 or armv7l), and only the builds that are needed are made"
}

read_pis_from_arguments() {
  if [ $# -eq 0 ]; then
    print_usage >&2
    exit 2
  fi

  pis_to_deploy=()
  for argument in "$@"; do
    case "$argument" in
      -h|--help)
        print_usage
        exit 0
        ;;
      --no-run)
        run_after_copy=false
        ;;
      --service)
        install_service=true
        run_after_copy=false
        ;;
      --latest)
        release_tag="latest"
        ;;
      --release=*)
        release_tag="${argument#--release=}"
        if [ -z "$release_tag" ]; then
          echo "--release needs a tag, like --release=v0.0.6" >&2
          exit 2
        fi
        ;;
      all)
        if [ "${#known_pis[@]}" -eq 0 ]; then
          echo "all needs the names of your pis, set ZUGPANEL_PIS, like ZUGPANEL_PIS=\"zugpanel1 zugpanel2\"" >&2
          exit 1
        fi
        pis_to_deploy+=("${known_pis[@]}")
        ;;
      *)
        pis_to_deploy+=("$argument")
        ;;
    esac
  done
}

# Says which build a pi needs: aarch64, or armv7l for a 32-bit system
# a 32-bit system on a 64-bit kernel says armv8l, it runs the same 32-bit build
find_architecture_of_pi() {
  local pi_name=$1
  local pi_architecture

  if ! pi_architecture=$(ssh -o BatchMode=yes "$pi_name" uname -m); then
    echo "    could not reach $pi_name over ssh" >&2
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

# Builds for each kind of pi that is going to get a binary, one build for each, however many pis there are
build_for_the_pis() {
  local pi_name
  local pi_architecture
  local architectures_to_build=" "

  for pi_name in "${pis_to_deploy[@]}"; do
    # a pi that cannot be reached is reported when its turn comes
    pi_architecture=$(find_architecture_of_pi "$pi_name" 2> /dev/null) || continue

    case "$architectures_to_build" in
      *" $pi_architecture "*) ;;
      *) architectures_to_build="$architectures_to_build$pi_architecture " ;;
    esac
  done

  if [ "$architectures_to_build" = " " ]; then
    echo "no pi could be reached, nothing to build" >&2
    exit 1
  fi

  for pi_architecture in $architectures_to_build; do
    if [ -n "$release_tag" ]; then
      download_release_build "$pi_architecture"
    else
      ARCH="$pi_architecture" dev/scripts/build-pi.sh
    fi
  done
}

# the release files are named for the 64-bit or 32-bit ARM system, not for what uname says
release_name_of_architecture() {
  case "$1" in
    aarch64) echo arm64 ;;
    armv7l) echo armv7 ;;
  esac
}

# Turns "latest" into a tag, the newest release counts even when it is a pre-release
find_release_tag() {
  if [ "$release_tag" != "latest" ]; then
    return 0
  fi

  if ! release_tag=$(gh release list --repo "$release_repository" --limit 1 --json tagName --jq '.[0].tagName') \
      || [ -z "$release_tag" ]; then
    echo "could not find a release of $release_repository" >&2
    exit 1
  fi
}

# Downloads one build and the files that go with it, then checks it against SHA256SUMS
download_release_build() {
  local pi_architecture=$1
  local release_name
  local asset_name
  local download_folder
  local expected_checksum
  local actual_checksum

  release_name=$(release_name_of_architecture "$pi_architecture")
  asset_name="$binary_name-linux-$release_name"
  download_folder="$release_folder/$release_tag"

  echo "==> downloading $release_tag, $asset_name"
  if ! gh release download "$release_tag" --repo "$release_repository" --dir "$download_folder" --clobber \
      --pattern "$asset_name" --pattern SHA256SUMS --pattern zugpanel.service; then
    echo "could not download $release_tag from $release_repository, is it a release with $asset_name?" >&2
    exit 1
  fi

  expected_checksum=$(awk -v name="$asset_name" '$2 == name || $2 == "*" name { print $1 }' "$download_folder/SHA256SUMS")
  actual_checksum=$(shasum -a 256 "$download_folder/$asset_name" | awk '{ print $1 }')
  if [ -z "$expected_checksum" ] || [ "$expected_checksum" != "$actual_checksum" ]; then
    echo "the checksum of $asset_name does not match SHA256SUMS, not deploying it" >&2
    exit 1
  fi
  echo "    checksum ok"
}

create_folder_on_pi() {
  local pi_name=$1

  if ! ssh "$pi_name" "mkdir -p $pi_folder"; then
    echo "    could not create ~/$pi_folder on $pi_name" >&2
    return 1
  fi
}

copy_binary_to_pi() {
  local pi_name=$1

  if ! rsync -az "$local_binary_path" "$pi_name:$pi_temporary_path"; then
    echo "    the copy to $pi_name failed" >&2
    return 1
  fi

  # a download does not keep the executable bit
  if ! ssh "$pi_name" "chmod +x $pi_temporary_path && mv $pi_temporary_path $pi_final_path"; then
    echo "    could not move the binary into place on $pi_name" >&2
    return 1
  fi
}

copy_env_file_to_pi() {
  local pi_name=$1

  if [ ! -f "$local_env_path" ]; then
    echo "    no $local_env_path, keeping the ~/$pi_env_path already on $pi_name"
    return 0
  fi

  if ! rsync -t "$local_env_path" "$pi_name:$pi_env_path"; then
    echo "    could not copy $local_env_path to $pi_name" >&2
    return 1
  fi

  if ! ssh "$pi_name" "chmod 600 $pi_env_path"; then
    echo "    could not restrict the permissions of ~/$pi_env_path on $pi_name" >&2
    return 1
  fi
}

copy_config_file_to_pi() {
  local pi_name=$1

  # a pi with a config of its own gets that one, the others get config/local.yaml
  local config_path=$local_config_path
  local own_config_path="config/$pi_name.local.yaml"
  if [ -f "$own_config_path" ]; then
    config_path=$own_config_path
  fi

  if [ ! -f "$config_path" ]; then
    echo "    no $config_path, copy config/example.yaml to it and fill in your values" >&2
    return 1
  fi
  echo "    config: $config_path"

  if ! ssh "$pi_name" "mkdir -p ~/$pi_folder/config"; then
    echo "    could not make the config folder on $pi_name" >&2
    return 1
  fi

  if ! rsync -t "$config_path" "$pi_name:$pi_config_path"; then
    echo "    could not copy $config_path to $pi_name" >&2
    return 1
  fi
}

# the service and a run by hand would both draw on the screen
stop_service_on_pi() {
  local pi_name=$1

  ssh "$pi_name" "sudo -n systemctl stop $service_name 2>/dev/null || true"
}

# fills in the user and folder of the pi, installs the unit and starts it
install_service_on_pi() {
  local pi_name=$1
  local pi_user
  local pi_home
  local unit_text

  if ! pi_user=$(ssh "$pi_name" 'id -un') || ! pi_home=$(ssh "$pi_name" 'echo $HOME'); then
    echo "    could not read the user of $pi_name" >&2
    return 1
  fi

  unit_text=$(sed -e "s#@USER@#$pi_user#g" -e "s#@FOLDER@#$pi_home/$pi_folder#g" "$service_template_path")

  echo "    installing $service_name.service on $pi_name for $pi_user"
  if ! printf '%s\n' "$unit_text" | ssh "$pi_name" "cat > /tmp/$service_name.service"; then
    echo "    could not copy the unit to $pi_name" >&2
    return 1
  fi

  if ! ssh -t "$pi_name" "sudo install -m 644 /tmp/$service_name.service /etc/systemd/system/$service_name.service \
      && rm /tmp/$service_name.service \
      && sudo systemctl daemon-reload \
      && sudo systemctl enable $service_name \
      && sudo systemctl restart $service_name"; then
    echo "    could not install the service on $pi_name" >&2
    return 1
  fi

  echo "    started, logs: ssh $pi_name journalctl -u $service_name -f"
  echo "    to hide the cursor before the service starts and keep the screen from going blank, add vt.global_cursor_default=0 consoleblank=0 to /boot/firmware/cmdline.txt"
}

run_binary_on_pi() {
  local pi_name=$1

  stop_service_on_pi "$pi_name"

  echo "    running $binary_name on $pi_name, press Ctrl-C to stop"
  ssh -t "$pi_name" "cd ~/$pi_folder && set -a; . ./.env.pi; set +a; ./$binary_name" || true
}

deploy_to_pi() {
  local pi_name=$1
  local pi_architecture

  pi_architecture=$(find_architecture_of_pi "$pi_name") || return 1
  if [ -n "$release_tag" ]; then
    local_binary_path="$release_folder/$release_tag/$binary_name-linux-$(release_name_of_architecture "$pi_architecture")"
  else
    local_binary_path="target/pi/$pi_architecture/$binary_name"
  fi
  echo "    $pi_architecture"
  create_folder_on_pi "$pi_name" || return 1
  copy_binary_to_pi "$pi_name" || return 1
  copy_env_file_to_pi "$pi_name" || return 1
  copy_config_file_to_pi "$pi_name" || return 1

  if [ "$install_service" = true ]; then
    install_service_on_pi "$pi_name" || return 1
  fi

  if [ "$run_after_copy" = true ]; then
    run_binary_on_pi "$pi_name"
  fi
}


main() {
  read_pis_from_arguments "$@"

  cd "$(dirname "$0")/../.."

  if [ -n "$release_tag" ]; then
    if [ "$binary_name" != "zugpanel-linuxfb" ]; then
      echo "releases only have zugpanel-linuxfb" >&2
      exit 1
    fi
    if ! command -v gh > /dev/null; then
      echo "--latest and --release need the gh tool, and gh auth login" >&2
      exit 1
    fi
    find_release_tag
    # the unit of that release goes with its program
    service_template_path="$release_folder/$release_tag/zugpanel.service"
  fi

  build_for_the_pis

  local succeeded_pis=()
  local failed_pis=()
  local pi_name

  for pi_name in "${pis_to_deploy[@]}"; do
    echo "==> $pi_name"

    if deploy_to_pi "$pi_name"; then
      echo "    ok"
      succeeded_pis+=("$pi_name")
    else
      echo "    FAILED" >&2
      failed_pis+=("$pi_name")
    fi
  done

  echo
  if [ ${#succeeded_pis[@]} -gt 0 ]; then
    echo "==> deployed $binary_name to: ${succeeded_pis[*]}"
  fi
  if [ ${#failed_pis[@]} -gt 0 ]; then
    echo "==> failed: ${failed_pis[*]}" >&2
    exit 1
  fi
}

main "$@"
