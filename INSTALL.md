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
./zugpanel-linuxfb --check config/local.yaml
```

`--check` prints `ok: ...` when the file is good, and the problem when it is not. It does not need your secrets.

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

Edit `~/zugpanel/config/local.yaml`. Within a few seconds the panel notices, loads the new file and restarts itself to run it. No `systemctl` needed.

A config that does not load when the panel starts is shown on the screen, in red, with the reason. The panel stays there, looks at the file every second, and starts by itself when it loads.

If the new file is not good while the panel runs, the panel keeps running the old one, writes the reason to the journal and the log tile, and sets `zugpanel_config_reload_failed` to 1 on `/metrics` until the file is fixed. Run `--check` first to catch mistakes.

Every config file starts with a `version`. Raise it each time you change the file: the Zugpanel info tile shows it, so you can see on the screen that the new file arrived.

## TLS to the servers

Every source can use TLS. For Home Assistant and Prometheus end `url` with `https://`, for PostgreSQL it is the default. The certificate of the server and its host name are always checked.

A certificate from a public authority needs nothing more. For one from your own authority, copy the certificate of that authority to the Pi, in pem format, and name it with `ca_cert` on the source. One file can serve all three sources, when one authority signed all three certificates. With `ca_cert` only that authority is trusted. The file is read when the config loads, so a file that is missing is an error of the config.

```
sources:
  home:
    kind: homeassistant
    url: https://home.example.lan:8123
    ca_cert: /home/pi/zugpanel/config/home-ca.pem
```

The name in the url must be one the certificate is made for. An address in the url needs a certificate for that address.

### PostgreSQL

The server needs `ssl = on` in `postgresql.conf`, with a certificate and a key. A database with no TLS is connected to by ending the url with `?sslmode=disable`. Anyone on the network can then read the queries and the answers, and the password is sent in a way that is easy to listen in on.

## Several Pis

Keep the layouts in a git repository, one file per Pi, and copy them out:

```
for pi in zp-hall zp-kitchen; do
  rsync layouts/$pi.yaml $pi:zugpanel/config/local.yaml
done
```

With this repository checked out, `scripts/push-config.sh zp-hall zp-kitchen` (or `all`, for the Pis in `ZUGPANEL_PIS`) does the same and more: each Pi gets `config/<its name>.local.yaml` (or `config/local.yaml`), has its own program check the file first, so a file that is not good is never installed, and then waits for the panel to say it runs the new config.

To see which config each Pi runs, compare the `fingerprint` that `--check` prints with `zugpanel_config_loaded` on its `/metrics` page (turn metrics on with `metrics: listen: 0.0.0.0:8082` in the config).

## Updating the program

Repeat step 1 with the new `VERSION`, then `sudo systemctl restart zugpanel`.
