#!/usr/bin/env bash

set -euo pipefail

# the inventory of the fleet, and the reading of it, are shared with update-fleet.sh
source "$(dirname "$0")/fleet-inventory.sh"

# the pis that "all" means: the ones in the inventory of the fleet that are not held, or else ZUGPANEL_PIS
known_pis_as_text="${ZUGPANEL_PIS:-}"
read -ra known_pis <<< "$known_pis_as_text"

# the Pis of the inventory, without the ones that are held, when there is an inventory
use_inventory_for_all() {
  local index

  if [ ! -f "$inventory_path" ]; then
    return 0
  fi

  read_inventory
  known_pis=()
  for index in "${!pi_names[@]}"; do
    if [ "${pi_pins[$index]}" != hold ]; then
      known_pis+=("${pi_names[$index]}")
    fi
  done
}

# where zugpanel is on a pi, found for each pi: /opt/zugpanel where install-pi.sh or install.sh put it, else ~/zugpanel
pi_folder=""
pi_config_path=""
pi_new_config_path=""
local_config_path="config/local.yaml"

wait_for_reload=true
# a file given with --config goes to every pi of this run, in place of their own
config_file_given=""
seconds_to_wait=40


print_usage() {
  echo "Sends a changed config to running panels, they restart themselves to run it."
  echo "The program and the service are not touched, use scripts/install-pi.sh for those."
  echo
  echo "Usage:"
  echo "  scripts/push-config.sh zugpanel2             # single pi"
  echo "  scripts/push-config.sh zugpanel zugpanel2    # multi pi"
  echo "  scripts/push-config.sh all                   # all pis in config/fleet.local.txt, or in ZUGPANEL_PIS"
  echo "  scripts/push-config.sh --no-wait zugpanel2   # do not wait for the panel to say it runs the new config"
  echo "  scripts/push-config.sh --config=FILE zugpanel2   # send this file, for this run only"
  echo
  echo "  a pi with a config/<its name>.local.yaml gets that file, the others get config/local.yaml"
  echo "  the new file is checked by the program on the pi first, a file that is not good is not installed"
}

read_pis_from_arguments() {
  if [ $# -eq 0 ]; then
    print_usage >&2
    exit 2
  fi

  pis_to_update=()
  for argument in "$@"; do
    case "$argument" in
      -h|--help)
        print_usage
        exit 0
        ;;
      --no-wait)
        wait_for_reload=false
        ;;
      --config=*)
        config_file_given="${argument#--config=}"
        if [ ! -f "$config_file_given" ]; then
          echo "no such file: $config_file_given" >&2
          exit 2
        fi
        # the script changes folder later, so the path is made absolute now
        config_file_given="$(cd "$(dirname "$config_file_given")" && pwd)/$(basename "$config_file_given")"
        ;;
      all)
        use_inventory_for_all
        if [ ${#known_pis[@]} -eq 0 ]; then
          echo "all needs the pis of your fleet, list them in config/fleet.local.txt (see config/fleet.example.txt) or set ZUGPANEL_PIS, like ZUGPANEL_PIS=\"zugpanel1 zugpanel2\"" >&2
          exit 2
        fi
        pis_to_update+=("${known_pis[@]}")
        ;;
      -*)
        echo "unknown option: $argument" >&2
        print_usage >&2
        exit 2
        ;;
      *)
        pis_to_update+=("$argument")
        ;;
    esac
  done
}

# says where zugpanel is on the pi, and sets the paths of its config files
find_folder_on_pi() {
  local pi_name=$1

  if ! pi_folder=$(ssh -o BatchMode=yes "$pi_name" 'if [ -d /opt/zugpanel ]; then echo /opt/zugpanel; else echo "$HOME/zugpanel"; fi'); then
    echo "    could not reach $pi_name over ssh" >&2
    return 1
  fi

  pi_config_path="$pi_folder/config/local.yaml"
  pi_new_config_path="$pi_folder/config/local.yaml.new"
}

# the config a pi gets, its own when it has one
config_file_for_pi() {
  local pi_name=$1
  local own_config_path="config/$pi_name.local.yaml"

  if [ -n "$config_file_given" ]; then
    echo "$config_file_given"
  elif [ -f "$own_config_path" ]; then
    echo "$own_config_path"
  else
    echo "$local_config_path"
  fi
}

# the port the panel serves its metrics on, from the listen line of the config, nothing when it has none
metrics_port_of_config() {
  local config_path=$1

  sed -nE 's/^[[:space:]]*listen:[[:space:]]*[^#[:space:]]*:([0-9]+).*/\1/p' "$config_path" | head -n 1
}

# what the panel says about itself, nothing when it cannot be asked
read_metrics_from_pi() {
  local pi_name=$1
  local port=$2

  ssh "$pi_name" "curl -fsS --max-time 3 http://127.0.0.1:$port/metrics" 2> /dev/null || true
}

# the fingerprint of the config the running panel says it has, nothing when it cannot be asked
running_fingerprint_on_pi() {
  local pi_name=$1
  local port=$2

  read_metrics_from_pi "$pi_name" "$port" |
    sed -nE 's/^zugpanel_config_loaded\{[^}]*fingerprint="([0-9a-f]+)"[^}]*\} 1.*/\1/p' |
    head -n 1
}

# copies the file next to the one in use, and has the program on the pi check it
# prints the fingerprint of the file
check_new_config_on_pi() {
  local pi_name=$1
  local config_path=$2
  local check_output

  if ! ssh "$pi_name" "mkdir -p $pi_folder/config"; then
    echo "    could not reach $pi_name" >&2
    return 1
  fi

  if ! rsync -t "$config_path" "$pi_name:$pi_new_config_path"; then
    echo "    could not copy $config_path to $pi_name" >&2
    return 1
  fi

  if ! check_output=$(ssh "$pi_name" "cd $pi_folder && ./zugpanel-linuxfb --check config/local.yaml.new" 2>&1); then
    echo "    the program on $pi_name does not accept $config_path, nothing was changed:" >&2
    echo "$check_output" | sed 's/^/      /' >&2
    ssh "$pi_name" "rm -f $pi_new_config_path" || true
    return 1
  fi

  echo "$check_output" | sed -E 's/^/    /; s/^    ok: [^:]*: /    ok: /' >&2
  echo "$check_output" | sed -nE 's/.*fingerprint=([0-9a-f]+).*/\1/p' | head -n 1
}

# puts the checked file where the panel looks, in one step so the panel never sees half a file
install_new_config_on_pi() {
  local pi_name=$1

  if ! ssh "$pi_name" "mv $pi_new_config_path $pi_config_path"; then
    echo "    could not put the new config in place on $pi_name" >&2
    return 1
  fi
}

# the panel looks at its file every second, and restarts when the new one stays the same for two looks
wait_until_pi_runs_config() {
  local pi_name=$1
  local port=$2
  local fingerprint=$3
  local waited=0
  local metrics

  while [ "$waited" -lt "$seconds_to_wait" ]; do
    sleep 1
    waited=$((waited + 1))

    metrics=$(read_metrics_from_pi "$pi_name" "$port")
    if echo "$metrics" | grep -q "^zugpanel_config_loaded{[^}]*fingerprint=\"$fingerprint\"[^}]*} 1"; then
      echo "    the panel runs the new config, after ${waited}s"
      return 0
    fi
  done

  # a panel that could not load the file says so, until then it says so about the file before this one too
  if echo "$metrics" | grep -q "^zugpanel_config_reload_failed{[^}]*} 1"; then
    echo "    the panel could not load the file and keeps running the old config" >&2
  else
    echo "    the panel did not say it runs the new config in ${seconds_to_wait}s, is it running?" >&2
  fi
  echo "    see: ssh $pi_name journalctl -u zugpanel -n 20" >&2
  return 1
}

update_pi() {
  local pi_name=$1
  local config_path
  local port
  local running_fingerprint=""
  local new_fingerprint

  find_folder_on_pi "$pi_name" || return 1

  config_path=$(config_file_for_pi "$pi_name")
  if [ ! -f "$config_path" ]; then
    echo "    no $config_path, copy config/example.yaml to it and fill in your values" >&2
    return 1
  fi
  echo "    config: $config_path"

  port=$(metrics_port_of_config "$config_path")
  if [ -n "$port" ]; then
    running_fingerprint=$(running_fingerprint_on_pi "$pi_name" "$port")
  fi

  new_fingerprint=$(check_new_config_on_pi "$pi_name" "$config_path") || return 1

  if [ -n "$running_fingerprint" ] && [ "$running_fingerprint" = "$new_fingerprint" ]; then
    echo "    the panel already runs this config, nothing to do"
    ssh "$pi_name" "rm -f $pi_new_config_path" || true
    return 0
  fi

  install_new_config_on_pi "$pi_name" || return 1

  if [ "$wait_for_reload" = false ]; then
    echo "    sent, the panel restarts to run it within a few seconds"
    return 0
  fi

  if [ -z "$port" ]; then
    echo "    sent, the panel restarts to run it within a few seconds (the config has no metrics listen, so it cannot be checked)"
    return 0
  fi

  wait_until_pi_runs_config "$pi_name" "$port" "$new_fingerprint"
}

main() {
  read_pis_from_arguments "$@"

  cd "$(dirname "$0")/.."

  local succeeded_pis=()
  local failed_pis=()
  local pi_name

  for pi_name in "${pis_to_update[@]}"; do
    echo "==> $pi_name"

    if update_pi "$pi_name"; then
      succeeded_pis+=("$pi_name")
    else
      echo "    FAILED" >&2
      failed_pis+=("$pi_name")
    fi
  done

  echo
  if [ ${#succeeded_pis[@]} -gt 0 ]; then
    echo "==> config is current on: ${succeeded_pis[*]}"
  fi
  if [ ${#failed_pis[@]} -gt 0 ]; then
    echo "==> failed: ${failed_pis[*]}" >&2
    exit 1
  fi
}

main "$@"
