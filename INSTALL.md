# Installing zugpanel on a Raspberry Pi

## The quick way

For a Raspberry Pi running Raspberry Pi OS Lite (no desktop). If your Pi boots to a desktop, read [If your Pi boots to a desktop](#if-your-pi-boots-to-a-desktop) first.

The program is built on Debian 12 (bookworm) and linked dynamically against glibc, so the Pi needs Raspberry Pi OS bookworm or trixie, or another system with glibc 2.35 or newer. Raspberry Pi OS bullseye (Debian 11) and older are not supported, and the program will not start there. [Check your system](#check-your-system) shows how to see which one you have. Systems that do not use glibc, like Alpine, cannot run it.

On the Pi, run this. It does everything on this page for you:

```
curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh | bash
```

It downloads the latest stable release, checks it, makes the `zugpanel` user and `/opt/zugpanel`, puts in a starter config and starts the service. The [README](README.md) says what to do next, and how to read the script before you run it.

## Check your system

```
cat /etc/os-release
ldd --version | head -n 1
```

`VERSION_CODENAME` should say `bookworm` or `trixie`, and the number on the `ldd` line should be 2.35 or higher.

What the program needs from the system today:

- **Three shared libraries**: `libc.so.6`, `libm.so.6` and `libgcc_s.so.1`, which Raspberry Pi OS and other Debian based systems have. Nothing else is linked. TLS (`rustls`) and the rest are built into the program, so there is no OpenSSL or fontconfig to install.
- **glibc 2.35 or newer**, because that is the newest symbol version the 64-bit program asks for. It is built on Debian 12 (bookworm), where glibc is 2.36.
- **The system's name lookup**, glibc's `getaddrinfo`, for the host names in the config. A name like `homeassistant.local` only resolves when the system itself can resolve it, which on Raspberry Pi OS comes from Avahi and `libnss-mdns`. An address like `192.168.1.50` always works.
- **`arecord` and `aplay`** (`alsa-utils`), only for the intercom and buzz tiles. They are programs the panel runs, not libraries it links. The Mac window uses `ffmpeg` and `ffplay` instead.

We may look at building with musl later, which would make one static program that does not depend on the C library of the system, and so would run on more systems. It is not planned yet. It would need a musl cross toolchain for the C code inside `rustls`, a check that names like `homeassistant.local` still resolve (musl has no NSS, so the program would need its own lookup for them), and a check that the speed and memory in [TESTED_ON.md](TESTED_ON.md) do not get worse.

## The same steps by hand

The rest of this page does what that command does, one step at a time, for when you want to see each one, or the one line cannot be used.

The Pi has a screen on the HDMI or DSI port.

## 1. Get the program

Pick the build for your Pi: `uname -m` says `aarch64` for a 64-bit system (use `arm64`) or `armv7l` for a 32-bit one (use `armv7`). Take the version from the [Releases](../../releases) page.

```
VERSION=v0.1.1
ARCH=arm64
BASE=https://github.com/johncreecy/zugpanel/releases/download/$VERSION

mkdir -p /tmp/zugpanel-install && cd /tmp/zugpanel-install
curl -fL -O $BASE/zugpanel-linuxfb-linux-$ARCH -O $BASE/zugpanel.service -O $BASE/prepare-pi.sh -O $BASE/starter.yaml -O $BASE/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
```

Every line must say `OK`.

## 2. The user and the folder

zugpanel runs as a user of its own, `zugpanel`, that has no password and cannot log in. It is only in the groups that let it draw on the screen (`video`) and read the touch screen (`input`). Its folder is `/opt/zugpanel`, and you are put in its group so you can change the config and the secrets without `sudo`.

```
sudo bash prepare-pi.sh $USER
```

Log out and in again once, so your new group counts. That script is short, read it if you want to see exactly what it does. By hand it is a `useradd --system`, a `usermod` for the groups, a folder with the `zugpanel` group on it, and an empty `.env.pi` that only the owner and the group can read.

## 3. Put the files in place

This is for a first install: the starter config replaces any `local.yaml` that is there. To update, only the first line is needed.

```
sudo install -o zugpanel -g zugpanel -m 755 zugpanel-linuxfb-linux-$ARCH /opt/zugpanel/zugpanel-linuxfb
sudo install -o zugpanel -g zugpanel -m 664 starter.yaml /opt/zugpanel/config/local.yaml
/opt/zugpanel/zugpanel-linuxfb --check /opt/zugpanel/config/local.yaml
```

`--check` prints `ok: ...` when the file is good, and the problem when it is not. It does not need your secrets. The starter config shows a Help page and a Zugpanel page, and is what you edit to show your own data. `config/example.yaml` in this repository explains every setting.

## 4. Your secrets

Tokens and passwords never go in the config file. Put them in `/opt/zugpanel/.env.pi`, which only you and the panel can read:

```
nano /opt/zugpanel/.env.pi      # HA_TOKEN=...   POSTGRES_PASSWORD=...   NTFY_TOKEN=...
```

The file is plain text on the Pi's SD card or disk, which Raspberry Pi OS does not encrypt by default. Anyone who has the card can read it. Use tokens and passwords that can only do what the panel needs, and if the Pi can be taken or the card pulled, [SECURITY.md](SECURITY.md) says what to do about it.

## 5. Run it as a service

```
sed -e "s#@USER@#zugpanel#g" -e "s#@FOLDER@#/opt/zugpanel#g" zugpanel.service | sudo tee /etc/systemd/system/zugpanel.service > /dev/null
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

Edit `/opt/zugpanel/config/local.yaml`. Within a few seconds the panel notices, loads the new file and restarts itself to run it. No `systemctl` needed.

A config that does not load when the panel starts is shown on the screen, in red, with the reason. The panel stays there, looks at the file every second, and starts by itself when it loads.

If the new file is not good while the panel runs, the panel keeps running the old one, writes the reason to the journal and the log tile, and sets `zugpanel_config_reload_failed` to 1 on `/metrics` until the file is fixed. Run `--check` first to catch mistakes.

Every config file starts with a `version`. Raise it each time you change the file: the Zugpanel info tile shows it, so you can see on the screen that the new file arrived.

## TLS to the servers

zugpanel checks the certificate and the host name of a server whenever it uses TLS. For Home Assistant, Prometheus and ntfy that is when the `url` starts with `https://`, for PostgreSQL it is the default.

Setting up TLS on your servers, and getting a certificate file onto the Pi, is up to you. The test servers in `dev/tls` and `dev/postgres` are a working example of each, with the scripts that make their certificates. A source can name the file of an authority of your own with `ca_cert`, see `config/example.yaml`, and then only that authority is trusted.

A PostgreSQL database with no TLS is connected to by ending the url with `?sslmode=disable`. Anyone on the network can then read the queries and the answers, and the password too unless the server uses `scram-sha-256`.

## Several Pis

Keep the layouts in a git repository, one file per Pi, and copy them out:

```
for pi in zp-hall zp-kitchen; do
  rsync layouts/$pi.yaml $pi:/opt/zugpanel/config/local.yaml
done
```

With this repository checked out, `scripts/push-config.sh zp-hall zp-kitchen` (or `all`, for the Pis in your fleet inventory, see the [README](README.md)) does the same and more: each Pi gets `config/<its name>.local.yaml` (or `config/local.yaml`), has its own program check the file first, so a file that is not good is never installed, and then waits for the panel to say it runs the new config.

`scripts/update-fleet.sh` puts a release on all the Pis of the inventory, see the [README](README.md).

To see which config each Pi runs, compare the `fingerprint` that `--check` prints with `zugpanel_config_loaded` on its `/metrics` page (turn metrics on with `metrics: listen: <the address of the Pi>:8082` in the config, see [SECURITY.md](SECURITY.md)).

## Updating the program

Repeat step 1 with the new `VERSION`, then the first line of step 3 (the program only, your config stays), then `sudo systemctl restart zugpanel`. The one line install of the [README](README.md) does all of that when it is run again, and so does `scripts/install-pi.sh <pi>` from a computer with this repository.
