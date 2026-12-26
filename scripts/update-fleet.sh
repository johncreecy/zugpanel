#!/usr/bin/env bash

set -euo pipefail

# the inventory, and the reading of it, are shared with push-config.sh
source "$(dirname "$0")/fleet-inventory.sh"

release_repository="${ZUGPANEL_REPO:-johncreecy/zugpanel}"
requested_release="latest"
only_show_status=false
force_update=false
# --config sends the config of each Pi after the program, --config-only does not touch the program
send_config=false
update_program=true

pi_service_folders="/opt/zugpanel \$HOME/zugpanel"


print_usage() {
  echo "Brings the Pis of a fleet to a release, and tells which ones are not on it."
  echo
  echo "Usage:"
  echo "  scripts/update-fleet.sh                       # every Pi in the inventory to the latest stable release"
  echo "  scripts/update-fleet.sh --release=v0.1.0      # every Pi to that release"
  echo "  scripts/update-fleet.sh --status              # only show what each Pi runs, changes nothing"
  echo "  scripts/update-fleet.sh --force               # also reinstall a Pi that already runs the release"
  echo "  scripts/update-fleet.sh --config              # after the program, send each Pi its config"
  echo "  scripts/update-fleet.sh --config-only         # only send each Pi its config, the program is not touched"
  echo "  scripts/update-fleet.sh --inventory=FILE      # another inventory than $inventory_path"
  echo
  echo "  the inventory lists the Pis, see config/fleet.example.txt, a Pi can be pinned to a release, or held"
  echo "  a Pi that is already on the release is left alone, so its panel is not restarted for nothing"
  echo "  a Pi gets config/<its name>.local.yaml, or config/local.yaml, the same as with scripts/push-config.sh"
  echo "  the work for each Pi is done by scripts/install-pi.sh for the program, and scripts/push-config.sh for the config"
}

read_arguments() {
  for argument in "$@"; do
    case "$argument" in
      -h|--help)
        print_usage
        exit 0
        ;;
      --release=*)
        requested_release="${argument#--release=}"
        if [ -z "$requested_release" ]; then
          echo "--release needs a tag, like --release=v0.1.0" >&2
          exit 2
        fi
        ;;
      --inventory=*)
        inventory_path="${argument#--inventory=}"
        ;;
      --status)
        only_show_status=true
        ;;
      --force)
        force_update=true
        ;;
      --config)
        send_config=true
        ;;
      --config-only)
        send_config=true
        update_program=false
        ;;
      *)
        echo "unknown option: $argument" >&2
        print_usage >&2
        exit 2
        ;;
    esac
  done
}

# the gh tool when it is there and logged in, it also works while the repository is private
gh_is_usable() {
  command -v gh > /dev/null && gh auth status > /dev/null 2>&1
}

# "latest" becomes a tag, the one GitHub calls the latest release, which is never a pre-release
resolve_latest_release() {
  local tag=""

  if gh_is_usable; then
    tag=$(gh release view --repo "$release_repository" --json tagName --jq .tagName) || tag=""
  else
    tag=$(curl -fsS "https://api.github.com/repos/$release_repository/releases/latest" \
      | sed -nE 's/.*"tag_name": *"([^"]+)".*/\1/p' | head -n 1) || tag=""
  fi

  if [ -z "$tag" ]; then
    echo "could not find a release of $release_repository" >&2
    exit 1
  fi
  echo "$tag"
}

# the version of the program a Pi runs, like v0.1.0, or what it says when it is a build of a developer
# nothing when the Pi cannot be reached or has no zugpanel
running_release_on_pi() {
  local pi_name=$1

  ssh -o BatchMode=yes -o ConnectTimeout=8 "$pi_name" \
    "for folder in $pi_service_folders; do if [ -x \"\$folder/zugpanel-linuxfb\" ]; then \"\$folder/zugpanel-linuxfb\" --version; break; fi; done" 2> /dev/null \
    | awk '{ print $2 }' | head -n 1 || true
}

# which Pis the program has to be put on, as "release:name" words in pis_to_update_by_release
# also fills in held_pis, current_pis and failed_pis, and prints what each Pi runs
look_at_the_program_of_each_pi() {
  local target_release=$1
  local index
  local pi_name
  local wanted
  local running

  for index in "${!pi_names[@]}"; do
    pi_name="${pi_names[$index]}"

    if [ "${pi_pins[$index]}" = hold ]; then
      echo "    $pi_name: held, left alone"
      held_pis+=("$pi_name")
      continue
    fi

    # a pin to a release wins over the release asked for, and "latest" follows the latest stable one
    wanted="${pi_pins[$index]:-$target_release}"
    if [ "$wanted" = latest ]; then
      wanted="$target_release"
    fi

    running=$(running_release_on_pi "$pi_name")
    if [ -z "$running" ]; then
      echo "    $pi_name: could not read its version, is it on, and is zugpanel installed?" >&2
      if [ "$only_show_status" = true ]; then
        failed_pis+=("$pi_name")
        continue
      fi
      # a Pi with no zugpanel yet is installed, one that cannot be reached fails in install-pi.sh
      running="none"
    fi

    if [ "$running" = "$wanted" ] && [ "$force_update" = false ]; then
      echo "    $pi_name: runs $running, current"
      current_pis+=("$pi_name")
      continue
    fi

    if [ "$only_show_status" = true ]; then
      echo "    $pi_name: runs $running, $wanted is wanted"
      continue
    fi

    echo "    $pi_name: runs $running, to be updated to $wanted"
    pis_to_update_by_release="$pis_to_update_by_release$wanted:$pi_name "
  done
}

# the Pis that go to the same release are done together, one download for them
install_the_programs() {
  local releases_to_install=""
  local entry
  local release
  local group

  for entry in $pis_to_update_by_release; do
    case " $releases_to_install " in
      *" ${entry%%:*} "*) ;;
      *) releases_to_install="$releases_to_install ${entry%%:*}" ;;
    esac
  done

  for release in $releases_to_install; do
    group=()
    for entry in $pis_to_update_by_release; do
      if [ "${entry%%:*}" = "$release" ]; then
        group+=("${entry#*:}")
      fi
    done

    echo
    echo "==> $release onto: ${group[*]}"
    if ! scripts/install-pi.sh "--release=$release" "${group[@]}"; then
      # install-pi.sh says which of them failed, and carries on with the others
      failed_pis+=("${group[@]}")
    fi
  done
}

# each Pi that is not held gets its own config
send_the_configs() {
  local index
  local config_pis=()

  for index in "${!pi_names[@]}"; do
    if [ "${pi_pins[$index]}" != hold ]; then
      config_pis+=("${pi_names[$index]}")
    fi
  done

  if [ ${#config_pis[@]} -eq 0 ]; then
    return 0
  fi

  echo
  echo "==> config onto: ${config_pis[*]}"
  if ! scripts/push-config.sh "${config_pis[@]}"; then
    config_failed=true
  fi
}

main() {
  read_arguments "$@"

  cd "$(dirname "$0")/.."

  read_inventory

  local target_release
  if [ "$requested_release" = latest ]; then
    target_release=$(resolve_latest_release)
  else
    target_release="$requested_release"
  fi
  echo "==> release $target_release, ${#pi_names[@]} Pis in $inventory_path"

  pis_to_update_by_release=" "
  failed_pis=()
  held_pis=()
  current_pis=()
  config_failed=false

  if [ "$update_program" = true ]; then
    look_at_the_program_of_each_pi "$target_release"
  fi

  if [ "$only_show_status" = true ]; then
    if [ ${#failed_pis[@]} -gt 0 ]; then
      exit 1
    fi
    exit 0
  fi

  if [ "$update_program" = true ]; then
    install_the_programs
  fi

  if [ "$send_config" = true ]; then
    send_the_configs
  fi

  echo
  if [ "$update_program" = true ]; then
    echo "==> fleet: ${#current_pis[@]} already current, ${#held_pis[@]} held, ${#failed_pis[@]} with a problem in the program"
  fi
  if [ ${#failed_pis[@]} -gt 0 ]; then
    echo "    check: ${failed_pis[*]}" >&2
  fi
  if [ ${#failed_pis[@]} -gt 0 ] || [ "$config_failed" = true ]; then
    exit 1
  fi
}

main "$@"
