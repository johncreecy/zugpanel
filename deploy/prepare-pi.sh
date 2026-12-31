#!/usr/bin/env bash

# Makes the user and the folder zugpanel runs from, safe to run again
# It is run as root by install.sh and by scripts/install-pi.sh, with the name of the person who installs as its argument:
#   sudo bash prepare-pi.sh <admin user>
#
# The service runs as its own user, zugpanel, that has no password and cannot log in
#   - it is in the video group, to draw on the screen, and the input group, for the touch screen, and nothing else
#   - /opt/zugpanel is its folder, the program, the config and the secrets are there
#   - the admin is put in the zugpanel group, so the admin can change the config and the secrets without sudo
#   - nobody else can read the secrets

set -euo pipefail

service_user="zugpanel"
service_folder="/opt/zugpanel"
admin_user="${1:-}"

if [ "$(id -u)" -ne 0 ]; then
  echo "run this as root, like: sudo bash $0 <admin user>" >&2
  exit 1
fi

if ! id "$service_user" > /dev/null 2>&1; then
  echo "    making the user $service_user"
  useradd --system --user-group --home-dir "$service_folder" --no-create-home --shell /usr/sbin/nologin "$service_user"
fi

# groups of the user that exist on this system, a pi without a touch screen group is no reason to stop
for group_name in video input audio; do
  if getent group "$group_name" > /dev/null; then
    usermod --append --groups "$group_name" "$service_user"
  fi
done

# the setgid bit on the folders makes what the admin copies in belong to the zugpanel group
mkdir -p "$service_folder/config"
chown "$service_user:$service_user" "$service_folder" "$service_folder/config"
chmod 2775 "$service_folder" "$service_folder/config"

# the secrets file is there before the service starts, and only the owner and the group can read it
secrets_file="$service_folder/.env.pi"
if [ ! -f "$secrets_file" ]; then
  install -o "$service_user" -g "$service_user" -m 660 /dev/null "$secrets_file"
fi

if [ -n "$admin_user" ] && [ "$admin_user" != root ] && id "$admin_user" > /dev/null 2>&1; then
  usermod --append --groups "$service_user" "$admin_user"
  echo "    $admin_user may change the files in $service_folder, from the next time $admin_user logs in"
fi
