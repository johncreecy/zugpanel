# Installing zugpanel on a Raspberry Pi

For a Raspberry Pi running Raspberry Pi OS Lite (no desktop), with a screen on the HDMI or DSI port. If your Pi boots to a desktop, read [If your Pi boots to a desktop](#if-your-pi-boots-to-a-desktop) first.

## 1. Get the program

Pick the build for your Pi: `uname -m` says `aarch64` for a 64-bit system (use `arm64`) or `armv7l` for a 32-bit one (use `armv7`). Take the version from the [Releases](../../releases) page.

```
VERSION=v0.1.0
ARCH=arm64
BASE=https://github.com/johncreecy/zugpanel/releases/download/$VERSION

mkdir -p ~/zugpanel/config && cd ~/zugpanel
curl -fL -O $BASE/zugpanel-linuxfb-linux-$ARCH -O $BASE/zugpanel.service -O $BASE/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
mv zugpanel-linuxfb-linux-$ARCH zugpanel-linuxfb && chmod +x zugpanel-linuxfb
```

The checksum line must say `OK`.

## 2. Your secrets

Tokens and passwords never go in the config file. Put them in `~/zugpanel/.env.pi`, readable by you only:

```
nano ~/zugpanel/.env.pi      # HA_TOKEN=...   POSTGRES_PASSWORD=...
chmod 600 ~/zugpanel/.env.pi
```

## 3. Your config

```
curl -fL -o config/local.yaml https://raw.githubusercontent.com/johncreecy/zugpanel/main/config/example.yaml
nano config/local.yaml
```

## 4. Run it as a service

```
sed -e "s#@USER@#$USER#g" -e "s#@FOLDER@#$HOME/zugpanel#g" zugpanel.service | sudo tee /etc/systemd/system/zugpanel.service > /dev/null
sudo systemctl daemon-reload
sudo systemctl enable --now zugpanel
```

The panel now starts at boot and comes back if it stops. Logs: `journalctl -u zugpanel -f`.

To hide the cursor and keep the screen from going blank, add `vt.global_cursor_default=0 consoleblank=0` to the one line in `/boot/firmware/cmdline.txt`, then reboot.

## If your Pi boots to a desktop

zugpanel draws on the screen itself, so nothing else may be drawing there. On Raspberry Pi OS with a desktop, the desktop owns the screen and the panel's frames are not shown. Make the Pi boot to the console instead, which is what Raspberry Pi OS Lite does already:

```
sudo systemctl set-default multi-user.target
sudo reboot
```

The panel does not need anyone to log in, the service starts it at boot. SSH keeps working.

To try it without rebooting, stop the desktop and start the panel (`sudo systemctl stop lightdm`, then `sudo systemctl start zugpanel`). To get the desktop back, stop the panel first (`sudo systemctl stop zugpanel`, then `sudo systemctl set-default graphical.target` and reboot).

You can check that the Pi has a framebuffer to draw on with `ls /dev/fb0`. A screen on another framebuffer is chosen with `display: framebuffer:` in the config.

## Changing the config

Edit `~/zugpanel/config/local.yaml`, then restart the panel:

```
sudo systemctl restart zugpanel
```

## Several Pis

Keep the layouts in a git repository, one file per Pi, and copy them out:

```
for pi in zp-hall zp-kitchen; do
  rsync layouts/$pi.yaml $pi:zugpanel/config/local.yaml
  ssh $pi sudo systemctl restart zugpanel
done
```

## Updating the program

Repeat step 1 with the new `VERSION`, then `sudo systemctl restart zugpanel`.
