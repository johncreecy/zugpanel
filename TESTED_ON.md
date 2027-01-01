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

## Intercom (experimental)

Tested from device to device, with every device having its own sound card, microphone and speaker. Talking worked both ways between the Pis, and so did a buzz (push to buzz, a full screen with the name of the sender and a buzzer sound). The panel that is talked to shows a full screen that says INTERCOM and who it is from while the sound plays, and that worked too.

| Device | Sound | Microphone | Speaker |
|---|---|---|---|
| Pi 4 with the 7" DSI touchscreen, Raspberry Pi OS (Debian 13 trixie), 64-bit | KEYESTUDIO ReSpeaker 2-Mic Pi HAT Shield (WM8960), `dtoverlay=wm8960-soundcard` | the two microphones on the HAT | a 3 W 8 ohm mini speaker on the speaker output of the HAT |
| Mac window (`zugpanel-mac`), macOS | `ffmpeg` and `ffplay` | a USB microphone | the default output of the Mac |

The Mac window sent to a Pi, and the Pi played it. The buzzer is made by the panel that receives it, so a panel that only sends buzzes needs no sound card. A panel that is buzzed and has no working speaker still shows the full screen with the name of the sender while the buzz lasts, only the buzzer sound is missing (tried on a Pi with no sound that works).

The same goes for talking: a panel that is talked to and has no working speaker keeps the INTERCOM screen up for the whole talk, and only the sound is missing (tried on the same Pi).

What is not tested: playing sound or a buzz from a Pi on the Mac, a buzz from the Mac, other sound cards, and a Pi 5.

The config of these panels is one page of 8 tiles in a 4 by 2 grid, 4 tiles that talk and 4 that buzz, one for each of the other panels, with `intercom: device: plughw:wm8960soundcard` and the buzzer at its default volume. [config/minimal-intercom.example.yaml](config/minimal-intercom.example.yaml) is that config with made up addresses.

The sound card starts with its microphone and speaker switched off or very quiet, so a fresh Pi needs the levels below. They are lost at a reboot until `sudo alsactl store` saves them.

```
amixer -c wm8960soundcard sset 'Left Input Mixer Boost' on
amixer -c wm8960soundcard sset 'Right Input Mixer Boost' on
amixer -c wm8960soundcard sset 'ADC High Pass Filter' on
amixer -c wm8960soundcard sset 'Left Output Mixer PCM' on
amixer -c wm8960soundcard sset 'Right Output Mixer PCM' on
amixer -c wm8960soundcard sset 'Capture' 60
amixer -c wm8960soundcard sset 'Speaker' 100%
amixer -c wm8960soundcard sset 'Playback' 100%
sudo alsactl store
```

- **Microphone.** The two Input Mixer Boost switches have to be on, with them off the microphone is silent. `Capture` is 0 to 63 in steps of 0.75 dB, 60 is +27.75 dB. At +12 dB (39) speech was quiet, at about +24 dB (55) and above it was clear, and 60 is what both Pis use.
- **High pass filter.** On, it removes the thump when the microphone starts.
- **Speaker.** The two Output Mixer PCM switches have to be on, with them off the speaker is silent. `Speaker` is 0 to 127 in steps of 1 dB, 121 is 0 dB (95%) and 127 is +6 dB (100%). At 50% it was too quiet to hear.
- **Sound device.** Set `intercom: device: plughw:wm8960soundcard` in the config. Another board has another name, see `arecord -l`.
- **A touch screen that lets go.** On one of the two panels, holding the talk tile made it flip between "Talking..." and "Hold to talk", because the touch screen reported the finger lifting and landing again many times a second. The same Pi software and touch controller on the other panel did not. The panel keeps talking for one second after a finger lifts, which hides short gaps, and it is the hardware of that one unit, not the program.

## Not tested yet

- 32 bits per pixel on a Raspberry Pi, they all ran at 16
- Other boards that are not a Raspberry Pi
- A touch screen on the Orange Pi
- Pi Zero, Zero 2 or Pi 1
- Systems with no Linux framebuffer device (`/dev/fb0`, which zugpanel draws on) and only the Direct Rendering Manager (`/dev/dri/card0`)
