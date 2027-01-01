# zugpanel: guide for an agent that installs or configures it

zugpanel is a small program that shows values from Home Assistant, Prometheus and PostgreSQL, and the notifications of an ntfy server, on a Raspberry Pi screen. It draws straight onto the Linux framebuffer, so there is no desktop, browser or X server. This file is for an agent helping someone put it on a Pi and set up what it shows. The full text is in [README.md](README.md), [INSTALL.md](INSTALL.md) and [config/example.yaml](config/example.yaml), which lists every setting.

## Words

- **panel**: the whole device
- **tile**: one cell on the screen
- **page**: a tab that holds a grid of tiles
- **source**: where a tile's data comes from, named in the config

## Ground rules

- Secrets never go in the config file, in a command you show, or in chat. Tokens and passwords live only in `/opt/zugpanel/.env.pi`. Never ask the user to paste one to you, and never read that file back. Tell them which names to put there and let them edit it.
- Steps that need `sudo` are the user's to run. Show the command and wait, do not try to work around the password.
- Confirm before anything that changes the Pi, the Home Assistant server or a database.
- Do not invent entity IDs, queries or addresses. Ask the user, or tell them where to look (Home Assistant, Developer tools, States).
- Every source should use an account that can only do what the panel needs: a Home Assistant user that is not an administrator with a token of its own, a database role that can only read the tables the tiles use.

## Before installing, check the Pi

```
uname -m
cat /proc/device-tree/model
ls /dev/fb0
systemctl get-default
```

- `uname -m` says `aarch64` (64-bit) or `armv7l` (32-bit). Both are supported, and the installer picks the right build. A Pi 2 or newer works.
- `/dev/fb0` must exist. A screen on another framebuffer is chosen with `display: framebuffer: /dev/fb1` in the config.
- `systemctl get-default` must say `multi-user.target`. If it says `graphical.target`, a desktop owns the screen and the panel's frames are not shown. Raspberry Pi OS Lite is already right. For a desktop image, [INSTALL.md](INSTALL.md) has the steps, and it needs a reboot.
- Direct Rendering Manager devices (`/dev/dri/card0`) are not supported yet, so a system with no `/dev/fb0` cannot run it.

## Install

On the Pi:

```
curl -fsSL https://github.com/johncreecy/zugpanel/releases/latest/download/install.sh | bash
```

It downloads the latest stable release, checks it against the release's `SHA256SUMS`, makes a `zugpanel` user and `/opt/zugpanel`, puts in a starter config when there is none, installs the service and starts it. `sudo` asks for the password. The user is added to the `zugpanel` group, so they must log out and in once before they can edit files in `/opt/zugpanel` without `sudo`.

Running it again updates the program and keeps the config and secrets. `ZUGPANEL_VERSION=v0.1.0` picks a release.

To let the user read the script first, download it with `curl -fsSLO`, then `less install.sh` and `bash install.sh`.

Check it worked:

```
systemctl is-active zugpanel
journalctl -u zugpanel -n 30 --no-pager
```

The screen shows a Help page and a Zugpanel page. The Zugpanel page has a Zugpanel info tile with the config version and the build.

Several Pis from one computer use `scripts/install-pi.sh <pi>` and `scripts/push-config.sh <pi>` of a checkout of this repository, see the README.

## Where things are

- `/opt/zugpanel/zugpanel-linuxfb`: the program
- `/opt/zugpanel/config/local.yaml`: the config, and the only file the user edits
- `/opt/zugpanel/.env.pi`: the secrets
- `/etc/systemd/system/zugpanel.service`: the service, written by the installer, do not edit it by hand

The program runs as the `zugpanel` user. Do not run it as root.

## Configure

The config is one YAML file. The panel looks at it every second, and when it changes and is good, the panel restarts itself to run it. There is nothing to restart by hand.

1. Start from `config/example.yaml`, which explains every setting.
2. Edit `/opt/zugpanel/config/local.yaml`, or a copy in `/tmp` first.
3. Check it: `/opt/zugpanel/zugpanel-linuxfb --check FILE`. It prints `ok: ...` or the problem, and it needs no secrets.
4. Raise `version` (up to 12 characters, a number like `0.7` or a word) every time. The Zugpanel info tile shows it, so the user can see on the screen that the new file arrived.

A file that does not load when the panel starts is drawn on the screen in red with the reason, and the panel starts by itself once the file is fixed. When a running panel is given a bad file, it keeps the old one and writes the reason to the journal.

### The shape of the file

```yaml
version: 0.1

layout:
  columns: 3
  rows: 2

sources:
  homeassistant:
    kind: homeassistant
    url: http://homeassistant.example.lan:8123

pages:
  - name: Lights
    tiles:
      - label: Hall light
        source: homeassistant
        widget: toggle
        entity: light.example
```

- Unknown keys are an error, so a misspelled key shows up in `--check`.
- Use either `tiles` or `pages`, not both. Each page needs a name and at least one tile.
- A source has a `kind` of `homeassistant`, `prometheus`, `postgres` or `ntfy`, and a `url`. An `ntfy` source also has `topics`, a list of one or more topic names. A tile names its source with `source:`. Add `poll_interval: 30s` to ask less often (5 seconds by default, on a tile, a source or the top level).
- An optional `display: sleep_after: 10m` (`s`, `m` or `h`) blanks the screen when nobody has touched it for that long, and a tap wakes it. It is off unless set, so set it only on a touch screen, a panel that is only watched would go dark.
- An optional `theme:` block changes the colors: `background`, `card`, `card_pressed`, `text`, `text_muted`, `nav_bar`, `nav_active`, `graph_line`, `toggle_on`, `toggle_off`, `buzz_background` and `buzz_text` (the screen shown while another panel buzzes this one), `intercom_background` and `intercom_text` (the screen shown while another panel talks to this one), and `graph_range` (the time range like 15m in the top right corner of a graph tile). Each is `"#rrggbb"` and **must be in quotes**, an unquoted `#` starts a YAML comment. Colors not named keep the dark defaults. The colors of ntfy priorities and of the red error screen are fixed.
- `layout.columns` and `layout.rows` are optional, the screen picks a grid that fits when they are left out. **Tiles past `columns` × `rows` on a page are not drawn, and nothing says so.** Count them, and move the extras to another page.
- An `intercom` tile is push to talk: holding it sends the microphone of the panel to the panel named by `peer:` (an address like `192.168.1.60`, not a name, optionally with `:port`, 5004 by default), and a panel plays sound only from the addresses of its intercom tiles and of `intercom: allow:`. One way at a time. It needs `arecord` and `aplay` (`alsa-utils`) on the Pi, and `intercom: device:` names the sound card when the default is not the right one. A panel that is talked to shows a full screen that says INTERCOM and who it is from, the label of its own tile with that panel as the peer, or the address when no tile has it, and it wakes if it was asleep, it is shown even when the speaker does not work. `intercom: longest_talk:` (1s to 10m, 60s by default) ends a talk or buzz whose finger never comes up, and `intercom: hold_over:` (0ms to 5s, 1s by default) is how long the microphone stays on after the finger lifts.
- A `buzz` tile is push to buzz: holding it makes the panel named by `peer:` show a full screen with who it is from and play a buzzer sound. It needs no microphone, and the other panel only a speaker and the sender in its `intercom: allow:` (or as a tile peer). `intercom: name:` is the name the other panel shows, the name of the machine when it is left out. `intercom: buzz_volume:` is how loud the buzzer is on the panel that is buzzed, from 1 to 100 percent, 37 by default.
- A tile is at least a fixed minimum height. A big grid on a small screen is shown with smaller tiles, a screen with spare height makes them taller.

### Widgets

| Widget | Needs | Shows |
|---|---|---|
| none (a value) | a source and an `entity` or `query` | one value with its unit |
| `graph` | a source and an `entity` or `query` | the value over time with its highest and lowest value at the right and its time span under it (a tile too small for that has none), `history: local` records as values arrive, `history: query` asks Prometheus or the database for the past |
| `toggle` | a Home Assistant source and an `entity` | a switch to tap |
| `dimmer` | a Home Assistant source and a light `entity` | brightness with - and + buttons, `step` is the percent per press |
| `lock` | a Home Assistant source and a lock `entity` | a switch with Unlocked and Locked under its ends, tap to lock or unlock it, a lock that is moving or stuck is left alone |
| `climate` | a Home Assistant source and a `climate.` entity | the temperature and target with - and + buttons |
| `text` | `text:` | a note of your own, as wide as the screen |
| `system`, `network`, `hardware`, `zugpanel_info`, `screen` | nothing | what the machine, its network, its board, zugpanel and the screen report |
| `clock` | nothing, or `hours: 12` | the time of day as HH:MM, or like 3:30 PM with `hours: 12` (`hours: 24` is the default), in the time zone of the Pi, as of the last time the screen was drawn |
| `sleep` | nothing | a button that blacks out the screen until the next tap, and turns the backlight off on some DSI screens (an HDMI monitor is only shown black and saves almost no power) |
| `log` | nothing | the latest problems, as wide as the screen |
| `events` | an `ntfy` source | the latest notices of its topics, the newest first, each with its time, title and message, colored by ntfy priority: as wide as the screen and as tall as the rest of the page, so it gets a page of its own |

- A Home Assistant value tile with just an `entity` takes its unit from Home Assistant.
- A Prometheus query must return one value. Put it in single quotes in YAML.
- A PostgreSQL `query` must return one row with one number, cast other number types with `::float8`. The connection is read only. A graph from the database also needs a `history_query` that returns rows of a time and a number, with `$1` the start time and `$2` the step in seconds.
- `text` and `log` tiles take a whole row. An `events` tile takes the whole row and every row below it, so the tiles after it on the same page are not shown: give it a page of its own.

### Secrets

Names of the environment variables, set in `/opt/zugpanel/.env.pi`, one per line as `NAME=value`:

- `HA_TOKEN`: a long-lived access token, needed when a source has `kind: homeassistant`
- `POSTGRES_PASSWORD`: needed when a source has `kind: postgres` and the database asks for one, the user is in the source's `url`
- `NTFY_TOKEN`: an access token, needed only when a source has `kind: ntfy` and the server asks for a login

Only the user and the panel can read the file. Restart after editing it: `sudo systemctl restart zugpanel`. A config change does not reread it.

### TLS

A source whose url starts with `https://` has its certificate and name checked. A certificate from a private authority needs that authority's file in pem format, named with `ca_cert:` on the source. PostgreSQL uses TLS by default. A database with no TLS ends its url with `?sslmode=disable`. Whether to use plain `http://` on a home network is the user's choice, do not argue with it.

## When something is wrong

- A tile that cannot get its value shows the reason on the tile, under its label. `home assistant has no entity ...` means the entity ID is wrong. A rejected token shows as an error from the server. For an ntfy source, `ntfy said unauthorized (http 401)` means the token is wrong, and `ntfy said forbidden (http 403)` means there is no token, or the user of the token may not read that topic. An events tile that says `no events` has nothing to show: ntfy keeps its messages for 12 hours by default.
- `journalctl -u zugpanel -f` shows what the panel says.
- Nothing on the screen but the service is `active`: a desktop probably owns the screen, see the check above.
- `--check` fails: fix the line it names, the messages are meant to be read.
- A service that says `masked` or will not start: look at `ls -la /etc/systemd/system/zugpanel.service`. A file of 0 bytes is the cause, run the installer again.

## Do not

- put a token or a password in the YAML, a script or a commit
- edit the config with `sudo` or as root, which leaves a file the panel cannot read, the user is in the `zugpanel` group for this
- run `zugpanel-linuxfb` by hand next to the service, only one program can draw on the screen
- write to the framebuffer or the backlight yourself

## Working on zugpanel itself

That is a Cargo workspace in `crates/`, with test servers and build scripts in `dev/`. `dev/scripts/build.sh test` runs the checks CI runs. Keep real hostnames, IPs, entity IDs and secrets out of the repository, examples use made-up names like `light.example` and `homeassistant.example.lan`.
