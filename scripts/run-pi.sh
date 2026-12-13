#!/usr/bin/env bash

set -euo pipefail

known_pis_as_text="${ZUGPANEL_PIS:-zugpanel zugpanel2}"
read -ra known_pis <<< "$known_pis_as_text"

export PACKAGE="${PACKAGE:-zugpanel-linuxfb}"
binary_name="$PACKAGE"
expected_architecture="aarch64"
service_name="zugpanel"
run_after_copy=true

local_binary_path="target/pi/$binary_name"
pi_folder="zugpanel"
pi_temporary_path="$pi_folder/$binary_name.new"
pi_final_path="$pi_folder/$binary_name"
local_env_path=".env.local"
pi_env_path="$pi_folder/.env.pi"
local_config_path="zugpanel.local.yaml"
pi_config_path="$pi_folder/zugpanel.local.yaml"


print_usage() {
  echo "Usage:"
  echo "  scripts/run-pi.sh zugpanel2             # single pi"
  echo "  scripts/run-pi.sh zugpanel zugpanel2    # multi pi"
  echo "  scripts/run-pi.sh all                   # all pis in known_pis_as_text"
  echo "  scripts/run-pi.sh --no-run zugpanel2    # copy only"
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

  if [ ! -f "$local_config_path" ]; then
    echo "    no $local_config_path, copy zugpanel.example.yaml to it and fill in your values" >&2
    return 1
  fi

  if ! rsync -t "$local_config_path" "$pi_name:$pi_config_path"; then
    echo "    could not copy $local_config_path to $pi_name" >&2
    return 1
  fi
}

stop_service_on_pi() {
  local pi_name=$1

  if ! ssh -t "$pi_name" "sudo systemctl stop $service_name"; then
    echo "    could not stop the $service_name service on $pi_name" >&2
    return 1
  fi
}

start_service_on_pi() {
  local pi_name=$1

  if ! ssh -t "$pi_name" "sudo systemctl start $service_name"; then
    echo "    could not start the $service_name service on $pi_name" >&2
    return 1
  fi
}

run_binary_on_pi() {
  local pi_name=$1

  echo "    running $binary_name on $pi_name, press Ctrl-C to stop"
  ssh -t "$pi_name" "cd ~/$pi_folder && set -a; . ./.env.pi; set +a; ./$binary_name" || true
}

run_on_pi() {
  local pi_name=$1

  stop_service_on_pi "$pi_name" || return 1
  run_binary_on_pi "$pi_name"
  start_service_on_pi "$pi_name" || return 1
}

deploy_to_pi() {
  local pi_name=$1

  check_pi_can_run_the_binary "$pi_name" || return 1
  create_folder_on_pi "$pi_name" || return 1
  copy_binary_to_pi "$pi_name" || return 1
  copy_env_file_to_pi "$pi_name" || return 1
  copy_config_file_to_pi "$pi_name" || return 1

  if [ "$run_after_copy" = true ]; then
    run_on_pi "$pi_name" || return 1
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
