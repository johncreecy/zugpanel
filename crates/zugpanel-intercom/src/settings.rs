use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

/// The port a panel listens on, and talks to, when nothing says another
pub const DEFAULT_PORT: u16 = 5004;

/// How loud the buzzer is when nothing says another, in percent of the loudest sound
pub const DEFAULT_BUZZ_VOLUME_PERCENT: u8 = 37;

/// How long one talk or one buzz may go on when nothing says another
pub const DEFAULT_LONGEST_TALK: Duration = Duration::from_secs(60);

/// What the intercom of a panel needs to know
pub struct IntercomSettings {
    /// Where to listen for the talking of other panels
    pub listen: SocketAddr,
    /// The addresses sound is accepted from, a packet from any other address is dropped
    pub allowed: Vec<IpAddr>,
    /// The program that gives the sound of the microphone on its output, and its arguments
    pub capture_command: Vec<String>,
    /// The program that plays the sound it is given on its input, and its arguments
    pub playback_command: Vec<String>,
    /// The name this panel gives when it buzzes another, `None` is the name zugpanel
    pub name: Option<String>,
    /// How loud the buzzer is when this panel is buzzed, from 1 to 100 percent of the loudest sound
    pub buzz_volume_percent: u8,
    /// How long one talk or buzz of this panel goes on at most, in case the finger never comes up
    pub longest_talk: Duration,
    /// What to call the panel at an address when it talks to this one, like the label of the tile that talks to it
    /// an address that is not here is shown as the address
    pub peer_names: Vec<(IpAddr, String)>,
}

impl IntercomSettings {
    /// The settings that use the sound card of the machine, or the one named by `device`
    ///
    /// `device` is what arecord and aplay take after -D, like plughw:1,0, `None` is the default device
    ///
    /// A Mac has no arecord and aplay, it uses ffmpeg and ffplay, and `device` is the microphone
    /// as ffmpeg names it, like :0 or :default, ffplay plays on the default output
    pub fn new(
        listen: SocketAddr,
        allowed: Vec<IpAddr>,
        device: Option<&str>,
        name: Option<String>,
        buzz_volume_percent: u8,
        longest_talk: Duration,
        peer_names: Vec<(IpAddr, String)>,
    ) -> IntercomSettings {
        if cfg!(target_os = "macos") {
            return IntercomSettings {
                listen,
                allowed,
                capture_command: mac_capture_command(device),
                playback_command: mac_playback_command(),
                name,
                buzz_volume_percent,
                longest_talk,
                peer_names,
            };
        }

        IntercomSettings {
            listen,
            allowed,
            capture_command: sound_command("arecord", device),
            playback_command: sound_command("aplay", device),
            name,
            buzz_volume_percent,
            longest_talk,
            peer_names,
        }
    }
}

// ffmpeg takes the microphone as video:audio for avfoundation, so :0 is the first microphone
fn mac_capture_command(device: Option<&str>) -> Vec<String> {
    let microphone = device.unwrap_or(":default");
    let mut command = Vec::new();
    for part in [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "avfoundation",
        "-i",
    ] {
        command.push(part.to_string());
    }
    command.push(microphone.to_string());
    for part in ["-ar", "16000", "-ac", "1", "-f", "s16le", "-"] {
        command.push(part.to_string());
    }
    command
}

// -autoexit ends the player when the panel closes its input, without it ffplay waits for a key for ever
// -fflags nobuffer, so that the sound is not late
fn mac_playback_command() -> Vec<String> {
    let mut command = Vec::new();
    for part in [
        "ffplay",
        "-hide_banner",
        "-loglevel",
        "error",
        "-nodisp",
        "-autoexit",
        "-fflags",
        "nobuffer",
        "-f",
        "s16le",
        "-ar",
        "16000",
        "-ch_layout",
        "mono",
        "-i",
        "-",
    ] {
        command.push(part.to_string());
    }
    command
}

// arecord and aplay take the same arguments, the sound is raw 16 kHz mono 16 bit, as in packet.rs
// the buffer is 100 milliseconds, the default of aplay is long enough to be heard as a delay
fn sound_command(program: &str, device: Option<&str>) -> Vec<String> {
    let mut command = vec![
        program.to_string(),
        String::from("-q"),
        String::from("-t"),
        String::from("raw"),
        String::from("-f"),
        String::from("S16_LE"),
        String::from("-r"),
        String::from("16000"),
        String::from("-c"),
        String::from("1"),
        String::from("--buffer-time=100000"),
    ];

    if let Some(device) = device {
        command.push(String::from("-D"));
        command.push(device.to_string());
    }

    command
}
