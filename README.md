# zugpanel

A small touch panel for your home or homelab that displays values from your data sources on a screen, and lets you switch things by touching them. It was designed to be fast and responsive, and to run around the clock without needing attention. It runs on low cost, low power single board computers like the Raspberry Pi, on a minimal Linux OS.

![A Raspberry Pi touchscreen with Home Assistant lights and thermostats, next to a screen of values from Prometheus, here the temperatures, load, power and network of a gaming PC](docs/images/zugpanel-home-assistant-and-pc-monitor.jpg)

[Watch the overview video](https://www.youtube.com/watch?v=CDSqOKif17E), which also walks through the install and the configuration.

**Use cases**

- **Home Assistant panel.** Tap lights, switches and thermostats, next to the readings you want to see.
- **PC hardware monitor.** Temperatures, fans, load, power and network of a gaming PC, through Prometheus.
- **Homelab status.** Servers, storage and network from Prometheus, on a screen nobody has to touch.
- **Other data you have.** Anything a Prometheus or PostgreSQL query can return.
- **Notifications.** The latest alerts of an ntfy server, on a page of their own.

**What it can show**

- **Live data and history.** A tile can show the current value, or a graph of how it changed. A graph can fill itself from a query of the past, so it is full the moment the panel starts, or it can build up from what the panel sees while it runs.
- **Controls.** Tap a tile to switch a light or a switch, or to lock or unlock a door lock, and use the buttons of a thermostat or a dimmer to change its target or its brightness.
- **Define your own layout and colors.** You decide the grid, how many columns and rows, and what goes in each tile. Put tiles on as many pages as you want, with tabs to tap between them, or let the pages rotate by themselves on a screen nobody touches. The layout is scaled to fit the screen, and an optional `theme` setting changes the colors, each as a hex value like `#ffbe3c`.
- **Notifications.** An events tile lists the latest notifications of an ntfy server, the newest first, with the time, the title and the message of each, colored by priority. It takes the rest of its page, so give it a page of its own.
- **The panel itself.** Tiles for the Pi's own load, temperature and network address, the screen, a clock, a sleep button, and a log of what has gone wrong.
- **Its own metrics.** The panel can offer its own numbers (how long a frame takes to draw, how many were drawn, what went wrong fetching) for Prometheus to scrape, so one dashboard can watch every panel. It is off until the config has a `metrics` setting, see `config/example.yaml`.

**Sleep.** The sleep button blacks the screen out until the next tap, and that tap only wakes it. The screen can also sleep by itself after a time without a touch, with `display: sleep_after` in the config. Only some DSI screens, like the Raspberry Pi touchscreen, also turn their backlight off, which saves power. zugpanel cannot control the backlight of an HDMI display yet, so sleep only blanks the screen and the monitor stays on.

**Intercom (experimental).** New and tested on few setups, so its settings and its network format may still change. An `intercom` tile is push to talk between two panels. Hold the tile and the microphone of this panel is played on the panel the tile names with `peer:`, let go to stop. The panel that is talked to wakes if it was asleep and shows a full screen that says INTERCOM and who it is from, the label of the tile of that panel, or its address when no tile names it, until the talking ends, even on a panel whose speaker does not work, where only the sound is missing. It is one way at a time, and the talking stops by itself after a minute (`intercom: longest_talk:` changes that). The microphone stays on for a second after a finger lifts, so a touch screen that loses the finger for a moment does not cut the talking, and `intercom: hold_over:` changes that too. It needs a sound card with a microphone and a speaker on both panels, and `arecord` and `aplay` (the package `alsa-utils`, already on Raspberry Pi OS). `intercom: device:` names the sound card when the default is not the right one. The sound goes as plain UDP packets to port 5004, and a panel plays sound only from the addresses of its intercom tiles and of `intercom: allow:`, which is a filter by address, not a login. The service runs in the `audio` group, so a panel that was installed before needs the installer run again. The Mac window talks too, with `ffmpeg` and `ffplay` installed. See `config/example.yaml`.

**Buzz (experimental).** A `buzz` tile is a push to buzz, like a doorbell between panels. Hold it and the panel it names with `peer:` shows a full screen that says who the buzz is from, wakes if it was asleep, and plays a buzzer sound for as long as the finger is held. It stops as soon as the finger is up, and after a minute if it never is (`intercom: longest_talk:`). `intercom: buzz_volume:` sets how loud the buzzer is on the panel that is buzzed, and `buzz_background` and `buzz_text` in `theme:` set the colors of the screen. The panel that buzzes needs no microphone and no sound card, and the panel that is buzzed needs only a speaker. The buzzer sound is made by the program, there is no sound file. The buzzed panel plays it only for addresses it allows, the same as for talking, so it needs `intercom: allow:` or a tile with the other panel as its peer. `intercom: name:` is the name the other panel shows, and it is the name of the machine when it is left out. A panel that is talking, or being talked to, ignores a buzz, and a tap on the buzz screen does nothing.

**Where the data comes from**

The current data sources are [Home Assistant](https://www.home-assistant.io/), [Prometheus](https://prometheus.io/) and [PostgreSQL](https://www.postgresql.org/), plus [ntfy](https://ntfy.sh/) for notifications. Each tile says which source it reads from, so one screen can mix them.

More data sources may be added in future releases.

**How it runs**

zugpanel is one program and one config file. It has its own 2D renderer, built on [tiny-skia](https://github.com/linebender/tiny-skia) for graphics and [cosmic-text](https://github.com/pop-os/cosmic-text) for text. It draws everything in software, straight to the Linux framebuffer, which is the screen itself. That means no desktop, no windowing system and no browser. All you need is a minimal Linux like Raspberry Pi OS Lite.

## What you need

- A Raspberry Pi 2 or newer (32-bit and 64-bit builds), running Raspberry Pi OS Lite (the one with no desktop). Raspberry Pi OS with a desktop works too, but the desktop has to be turned off first, because only one program can draw on the screen at a time. [INSTALL.md](INSTALL.md) shows how.
- A system with glibc 2.35 or newer, which means Debian 12 (bookworm) or newer, so Raspberry Pi OS bookworm or trixie. The program is built on Debian 12 and linked dynamically against glibc, the C library of Debian, Ubuntu, Raspberry Pi OS and DietPi, so an older system like Raspberry Pi OS bullseye (Debian 11) is not supported and the program will not start there. A system that has no glibc, like Alpine, cannot run it. We may look at building with musl later, which would make one static program that needs no particular system.
- A screen, connected by DSI or HDMI. OLED screens can show permanent burn-in when a static image stays on for a long time. LCD screens can show a temporary ghost image. Always follow the guidance of the screen's manufacturer.
- A touch screen or not. With a touch screen you can tap tiles to switch things and change pages. Without one the panel can still be used to view data, and there is also an auto page rotation feature. The touch screen can be on a DSI or an HDMI display, zugpanel uses the first touch input the Pi reports.
- `ssh` to the Pi, and a user with `sudo`. To install and manage Pis from your computer with the scripts in this repository, you also need `git` and `rsync` on your computer.
- Something to show: a Home Assistant, a Prometheus, a PostgreSQL, or an ntfy server.

## Install

The [overview video](https://www.youtube.com/watch?v=CDSqOKif17E) shows the install from a fresh Raspberry Pi OS Lite.

On the Pi, run this:

```
curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh | bash
```

It downloads the latest stable release, checks it, and sets it up as a service that starts at boot and comes back if it stops. `sudo` may ask for your password. When it is done the screen shows a **Help** page that says how to configure the panel, and a **Zugpanel** page with the config version, the Pi's address and load, the screen, and a sleep button.

To read the script before you run it:

```
curl -fsSLO https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh
less install.sh
bash install.sh
```

What it sets up:

- the program and your config, in `/opt/zugpanel`
- a user called `zugpanel` that runs the program. It has no password and cannot log in, and it can only use the screen and the touch input. You are put in its group, so you can change the files in `/opt/zugpanel` without `sudo` (log out and in once).
- the service, `zugpanel`

If your Pi boots to a desktop, read [INSTALL.md](INSTALL.md) first. zugpanel needs the Pi to boot to the console.

If you use an AI coding agent, [AGENTS.md](AGENTS.md) can guide it to install and configure zugpanel the right way: what to check on the Pi, how the config is shaped, where the secrets go, and what to do when a tile shows an error. Point your agent at that file.

## Configure

The config is one file, `/opt/zugpanel/config/local.yaml`. Download the example, which explains every setting, to read next to it, and copy what you need into your own file:

```
curl -fsSL https://raw.githubusercontent.com/johncreecy/zugpanel/main/config/example.yaml -o /tmp/example.yaml
less /tmp/example.yaml
nano /opt/zugpanel/config/local.yaml
```

To start smaller, [config/minimal.example.yaml](config/minimal.example.yaml) is the smallest config that shows something: one Home Assistant source and three tiles.

The panel looks at the file every second. When it changes and is good, the panel restarts itself to run it, and you do not need to do anything else. Raise the `version` line at the top each time you change the file: the Zugpanel info tile shows it, so you can see on the screen that the new file arrived.

To check a file before you save it over the old one:

```
/opt/zugpanel/zugpanel-linuxfb --check /tmp/your-file.yaml
```

A config that cannot be loaded when the panel starts is drawn on the screen, in red, with the reason. Fix the file and the panel starts by itself.

### Secrets

Tokens and passwords never go in the config. They go in `/opt/zugpanel/.env.pi`, which only you and the panel can read:

```
nano /opt/zugpanel/.env.pi
```

```
HA_TOKEN=your-home-assistant-token
POSTGRES_PASSWORD=your-database-password
NTFY_TOKEN=your-ntfy-access-token
```

`NTFY_TOKEN` is only needed for an ntfy server that asks for a login, and it is an access token of that server.

Then `sudo systemctl restart zugpanel`.

### Give it as little as you can

For every source, make a user that can only do what the panel needs, and nothing more: a Home Assistant user that is not an administrator, with a token of its own, a PostgreSQL role that can only read the tables the tiles use. That limits the harm if someone gets hold of its token. [SECURITY.md](SECURITY.md) has the details.

## Update

Run the install command again. The program is replaced, and your config and secrets are kept. To choose a release yourself, also a pre-release:

```
curl -fsSL https://github.com/johncreecy/zugpanel/releases/download/v0.1.0/install.sh | ZUGPANEL_VERSION=v0.1.0 bash
```

## Remove

```
curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/uninstall.sh | bash
```

This stops and removes the service and the program, and keeps your config and secrets. Add `-s -- --purge` after `bash` to remove `/opt/zugpanel` and the `zugpanel` user too.

## More than one Pi

If you have several panels, keep their configs on your computer, in a git checkout, and send them with the scripts. You need `git`, `ssh` and `rsync` on your computer, and `sudo` for the user on the Pi.

### Set up your checkout

```
git clone https://github.com/johncreecy/zugpanel.git
cd zugpanel
cp config/example.yaml config/zp-hall.local.yaml     # one file for each Pi, named for it
cp .env.example .env.local                           # the secrets, sent to the Pi with the program
```

Edit them, set up ssh keys (the next section), then, with `zp-hall` the name `ssh` knows the Pi by:

```
scripts/install-pi.sh zp-hall      # install, and update to the latest stable release
scripts/push-config.sh zp-hall     # send a changed config, it is checked on the Pi first
```

`install-pi.sh` does what the install command does, from your computer. `push-config.sh` has the Pi's own program check the new file first and installs it only when it is good, then waits until the panel says it runs it.

Both take options. `install-pi.sh --release=v0.1.0 zp-hall` installs a release of your choice, and `--program=FILE` installs a program you built yourself. `push-config.sh --config=FILE zp-hall` sends that file for this run only, and `--no-wait` does not wait for the panel to say it runs the new config.

A Pi with no file of its own gets `config/local.yaml`.

`install-pi.sh` replaces `/opt/zugpanel/.env.pi` on the Pi with your `.env.local`, so keep every secret there, a token that is only added on the Pi is gone after the next install. Without a `.env.local` the file on the Pi is left alone.

### Set up ssh keys first

The scripts talk to each Pi over `ssh`, several times for each Pi, so set up ssh key access to every Pi before you start. Without it every one of those connections would ask for a password, and the scripts do not ask: they stop with "could not reach ... over ssh". With keys it takes no typing at all.

```
ssh-keygen -t ed25519                  # once, if you have no key yet, give it a passphrase and load it with ssh-agent
ssh-copy-id zp-hall                    # for each Pi, it asks for the password of the Pi one last time
```

Name each Pi in `~/.ssh/config` so the scripts, and you, can use a short name:

```
Host zp-hall
  HostName 192.168.1.20
  User pi
```

`sudo` may still ask for the password of the Pi user while a program is installed, once or twice for each Pi. It is not needed to send a config.

### Keeping a fleet up to date

List your Pis in an inventory file, one on each line. It is a plain text file, so a shell script can read it:

```
cp config/fleet.example.txt config/fleet.local.txt     # then put your Pis in it
```

There are two things you do to a fleet, and each is one command.

**Put a release on all of them:**

```
scripts/update-fleet.sh --status                       # what each Pi runs, changes nothing
scripts/update-fleet.sh                                # every Pi to the latest stable release
scripts/update-fleet.sh --release=v0.1.0               # every Pi to that release
scripts/update-fleet.sh --force                        # also reinstall a Pi that already runs the release
```

**Send each Pi its own config:**

```
scripts/push-config.sh all                             # config/<name>.local.yaml for each Pi, or config/local.yaml
scripts/update-fleet.sh --config-only                  # the same, from the fleet script
scripts/update-fleet.sh --config                       # the program first, then the configs
```

A Pi that already runs the release is left alone, so its panel is not restarted for nothing. A line in the inventory can pin a Pi to a release (`zp-kitchen v0.1.0`) or hold it (`zp-garage hold`, not touched by either command), see `config/fleet.example.txt`. Without an inventory, `all` means the Pis in the `ZUGPANEL_PIS` variable.

## Tested on

zugpanel has been tested on a Raspberry Pi 2, 3 B+, 4 and 5 with Raspberry Pi OS, and on an Orange Pi Zero 2W with DietPi. [TESTED_ON.md](TESTED_ON.md) has the screens, the render times and the memory use, notes for the Orange Pi, and what is not tested yet.

## When something is wrong

```
journalctl -u zugpanel -f
```

shows what the panel says. A tile that cannot get its value shows the reason on the tile. For an ntfy source, `forbidden (http 403)` means there is no token, or its user may not read the topic, and `unauthorized (http 401)` means the token is wrong.

A service that says `masked` or will not start: look at `ls -la /etc/systemd/system/zugpanel.service`. A file of 0 bytes is the cause, run the installer again.

## How it is built

AI tooling is used heavily in the development of this project. The maintainer still drives the design, reviews and refines every set of changes, and validates them on real devices that the maintainer uses daily.

## More

- [INSTALL.md](INSTALL.md): installing by hand, a Pi that boots to a desktop, TLS to your servers
- [CONTRIBUTING.md](CONTRIBUTING.md): sending a change, and how AI tools fit in
- [TESTED_ON.md](TESTED_ON.md): the boards, systems and screens it was tested on, with performance numbers
- [SECURITY.md](SECURITY.md): how to report a problem, and what to know about secrets and the network
- `config/example.yaml`: every setting, explained
- `config/minimal.example.yaml`: the smallest config that shows something
- `config/minimal-intercom.example.yaml`: a whole config for an intercom panel, 4 tiles to talk and 4 to buzz
- `dev/`: for working on zugpanel itself (test servers in Docker, build and test scripts)
- [Discussions](https://github.com/johncreecy/zugpanel/discussions): questions and ideas
- [Issues](https://github.com/johncreecy/zugpanel/issues): bugs

zugpanel is licensed under the [Apache License 2.0](LICENSE). Copyright 2026 John Creecy.
