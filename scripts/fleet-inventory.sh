# Reads the inventory of the fleet, for the scripts that work on all the Pis of it
# This file is sourced by them, it is not run on its own
#
# Gives inventory_path, and read_inventory, which fills pi_names and pi_pins, two lists of the same length
# A pin is empty, a release, or hold

inventory_path="${ZUGPANEL_FLEET:-config/fleet.local.txt}"

# the Pis and their pins from the inventory, into pi_names and pi_pins, which are the same length
read_inventory() {
  local line
  local name
  local pin
  local extra

  if [ ! -f "$inventory_path" ]; then
    echo "no inventory at $inventory_path, copy config/fleet.example.txt to config/fleet.local.txt and list your Pis in it" >&2
    exit 1
  fi

  pi_names=()
  pi_pins=()
  while IFS= read -r line || [ -n "$line" ]; do
    # a comment, and the empty lines, are skipped
    line="${line%%#*}"
    read -r name pin extra <<< "$line"
    if [ -z "$name" ]; then
      continue
    fi
    if [ -n "${extra:-}" ]; then
      echo "$inventory_path: too many words in the line of $name, a line is a name and at most one release" >&2
      exit 1
    fi
    pi_names+=("$name")
    pi_pins+=("${pin:-}")
  done < "$inventory_path"

  if [ ${#pi_names[@]} -eq 0 ]; then
    echo "$inventory_path has no Pis in it" >&2
    exit 1
  fi
}
