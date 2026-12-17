#!/usr/bin/env bash

set -euo pipefail

known_pis_as_text="${ZUGPANEL_PIS:-zugpanel zugpanel2}"
read -ra known_pis <<< "$known_pis_as_text"

export PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
binary_name="$PACKAGE"
expected_architecture="aarch64"
run_after_copy=true
install_service=false

local_binary_path="target/pi/$binary_name"
pi_folder="zugpanel"
pi_temporary_path="$pi_folder/$binary_name.new"
pi_final_path="$pi_folder/$binary_name"
local_env_path=".env.local"
pi_env_path="$pi_folder/.env.pi"
local_config_path="config/local.yaml"
pi_config_path="$pi_folder/config/local.yaml"
service_template_path="deploy/zugpanel.service"
service_name="zugpanel"


print_usage() {
  echo "Usage:"
  echo "  scripts/run-pi.sh zugpanel2             # single pi"
  echo "  scripts/run-pi.sh zugpanel zugpanel2    # multi pi"
  echo "  scripts/run-pi.sh all                   # all pis in known_pis_as_text"
  echo "  scripts/run-pi.sh --no-run zugpanel2    # copy only"
  echo "  scripts/run-pi.sh --service zugpanel2   # copy, then install and (re)start the systemd service, asks for sudo on the pi"
  echo "  a pi with a config/<its name>.local.yaml gets that file, the others get config/local.yaml"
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
      all)
        pis_to_deploy+=("${known_pis[@]}")
        ;;
      *)
        pis_to_deploy+=("$argument")
        ;;
    esac
  done
}

check_pi_can_run_the_binary() {
  local pi_name=$1
  local pi_architecture

  if ! pi_architecture=$(ssh "$pi_name" uname -m); then
    echo "    could not reach $pi_name over ssh" >&2
    return 1
  fi

  if [ "$pi_architecture" != "$expected_architecture" ]; then
    echo "    $pi_name is $pi_architecture, but this build is for $expected_architecture" >&2
    return 1
  fi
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

  if ! ssh "$pi_name" "mv $pi_temporary_path $pi_final_path"; then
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

  check_pi_can_run_the_binary "$pi_name" || return 1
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

  cd "$(dirname "$0")/.."
  scripts/build-pi.sh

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
