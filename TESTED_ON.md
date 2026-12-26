# Tested on

The boards, systems and screens zugpanel has been run on, and how it performed.

| Board | CPU | OS | Screen | Render time | Peak RSS |
|---|---|---|---|---|---|
| Pi 5 | 4 × Cortex-A76 | Raspberry Pi OS (Debian 12 bookworm), 64-bit | 1920x1080, HDMI | 15 ms | 56 MB |
| Pi 4 | 4 × Cortex-A72 | Raspberry Pi OS (Debian 13 trixie), 64-bit | 800x480, DSI touchscreen | 11 ms | 26 MB |
| Pi 3 B+ | 4 × Cortex-A53 | Raspberry Pi OS (Debian 13 trixie), 64-bit | 800x480, DSI touchscreen | 17 ms | 19 MB |
| Pi 4 | 4 × Cortex-A72 | Raspberry Pi OS (Debian 13 trixie), 64-bit | 1920x1080, HDMI | 37 ms | 35 MB |
| Pi 4 | 4 × Cortex-A72 | Raspberry Pi OS (Debian 13 trixie), 64-bit | 3840x2160, HDMI | 178 ms | 125 MB |
| Orange Pi Zero 2W, 1 GB | 4 × Cortex-A53 (Allwinner H618) | DietPi 10.10 (Debian 13 trixie), 64-bit | 1920x1080, HDMI | 71 ms | not measured yet |
| Pi 2 | 4 × Cortex-A7 | Raspberry Pi OS (Debian 13 trixie), 32-bit | 1920x1080, HDMI | 177 ms | 29 MB |

Render time is the average time to draw one frame, the average of `zugpanel_render_seconds` on the `/metrics` page of the panel. Converting the frame and writing it to the screen comes on top of that. Peak RSS is the most memory the program held at one time.

Both grow with the number of pixels on the screen, so a screen with a lower resolution renders faster and uses less memory. The three Pi 4 rows show it. Both also depend on the config, like how many tiles and graphs it has, so compare the rows as a guide and not as a benchmark. The screen is only redrawn when something changes (a tap, new data, or a page flip).

The program used under 10% of one CPU core on every Raspberry Pi in my testing. On the Orange Pi the whole system, zugpanel included, used about 3% of one core.

In my own use, it runs well on every Raspberry Pi above. The Orange Pi is new here and has only had a short test so far.

## Orange Pi Zero 2W with DietPi

Measured with release v0.0.37, one page of 16 tiles in a 4 by 4 grid, 5 of them graphs, asked for new values every 15 seconds. The numbers are from the first 14 frames. Writing a frame to the screen took another 53 ms.

What works: the install command, drawing on `/dev/fb0` over HDMI, Prometheus tiles and graphs, and the metrics page. Touch was not tested, the screen had none.

Things to know when you set one up:

- **Boot to the console.** `systemctl get-default` said `graphical.target`, even with no desktop installed. Change it with `systemctl set-default multi-user.target`, then reboot.
- **WiFi without a keyboard.** After flashing, set the WiFi in `dietpi.txt` and `dietpi-wifi.txt` on the small setup partition of the SD card. The board then joins the network by itself, and `ssh` is on.
- **The first login takes a while.** DietPi updates itself and restarts before you can install anything. Choose no desktop when it asks about software.
- **Install `rsync`** if you use the scripts of this repository, it is not there by default: `apt install rsync`.
- **WiFi stalled once.** Early on the board did not answer on the network for about a minute, then came back by itself, with no restart of the board or the panel. The cause is not known. The signal was good and WiFi power saving was off.
- **CPU graphs can read too high.** The idle counter of the kernel (6.18.67) ran slow, so the usual "100 minus idle" query showed about 54% on a board that did almost nothing. Add up the busy modes instead: `sum(rate(node_cpu_seconds_total{mode!~"idle|iowait"}[2m]))`, which counts in cores.

An Armbian 26.11.0 Minimal image did not start on the same board and SD card, only the red light came on. The cause was not found, and it may have been a bad write of the card, so it says little about Armbian on this board.

## Not tested yet

- 32 bits per pixel on a Raspberry Pi, they all ran at 16
- Other boards that are not a Raspberry Pi
- A touch screen on the Orange Pi
- Pi Zero, Zero 2 or Pi 1
- Systems with no Linux framebuffer device (`/dev/fb0`, which zugpanel draws on) and only the Direct Rendering Manager (`/dev/dri/card0`)
