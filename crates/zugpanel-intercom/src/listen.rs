use std::io::{ErrorKind, Write};
use std::net::{IpAddr, UdpSocket};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use zugpanel_data::PanelEvent;

use crate::buzz::{buzz_sound, pieces_to_play};
use crate::packet::{MOST_SOUND_BYTES, Packet, decode};

// how often the loop looks at the clock when no packet comes, the socket gives up waiting this often
pub(crate) const LOOK_AT_THE_CLOCK_EVERY: Duration = Duration::from_millis(200);

// the talking has ended when nothing came for this long, the end packet may have been lost
const SILENCE_THAT_ENDS_THE_TALKING: Duration = Duration::from_millis(600);

// the buzzing has ended when no buzz came for this long, buzzes come every 100 milliseconds
// the end packet is what normally ends it, this is for when it was lost
const SILENCE_THAT_ENDS_THE_BUZZING: Duration = Duration::from_millis(350);

// how long the speaker may take to play what it has left, a speaker that hangs is killed after it
const SPEAKER_MAY_TAKE_TO_FINISH: Duration = Duration::from_secs(2);

// the speaker, running while sound comes in
struct Player {
    speaker: Child,
    sound_to_speaker: ChildStdin,
    last_sound_at: Instant,
}

// another panel is buzzing this one
struct Buzzing {
    // None when the speaker could not be started, the screen still shows who is buzzing
    speaker: Option<Player>,
    started_at: Instant,
    last_buzz_at: Instant,
    // how many pieces of the buzzer sound the speaker was given
    pieces_played: u32,
}

// everything the listening keeps between packets
struct Listening {
    voice: Option<Player>,
    // set when the speaker could not be started or stopped working, the time of the latest packet since
    // a talking that goes on is not tried again for every packet, that would be 50 tries and 50 log lines a second
    gave_up: Option<Instant>,
    buzzing: Option<Buzzing>,
    buzz_sound: Vec<u8>,
}

/// Plays what other panels say, and buzzes when they buzz, until the program ends
///
/// Only packets from `allowed` addresses are played, and none while this panel is talking itself,
/// there is no echo cancelling, so two ways at once would only whistle
pub(crate) fn listen(
    socket: &UdpSocket,
    allowed: &[IpAddr],
    playback_command: &[String],
    talking: &AtomicBool,
    buzz_volume_percent: u8,
    peer_names: &[(IpAddr, String)],
    events: &Sender<PanelEvent>,
) {
    let mut packet_bytes = [0u8; MOST_SOUND_BYTES + 64];
    let mut listening = Listening {
        voice: None,
        gave_up: None,
        buzzing: None,
        buzz_sound: buzz_sound(buzz_volume_percent),
    };

    loop {
        match socket.recv_from(&mut packet_bytes) {
            Ok((length, from)) => {
                let known_sender = allowed.contains(&from.ip());
                let packet = packet_bytes.get(..length).and_then(decode);

                if let Some(packet) = packet
                    && known_sender
                    && !talking.load(Ordering::Relaxed)
                {
                    handle_packet(
                        packet,
                        from.ip(),
                        &mut listening,
                        playback_command,
                        peer_names,
                        events,
                    );
                }
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => {
                let message = format!("intercom: could not listen: {error}");
                let _ = events.send(PanelEvent::IntercomProblem(message));
                // a socket that fails at once would fill the log, so it waits
                std::thread::sleep(Duration::from_secs(1));
            }
        }

        let talking_now = talking.load(Ordering::Relaxed);
        if talking_now || voice_has_gone_silent(&listening.voice) {
            end_playing(&mut listening.voice, events);
        }
        if talking_now || buzzing_has_gone_silent(&listening.buzzing) {
            stop_buzzing(&mut listening.buzzing, events);
        }
    }
}

fn voice_has_gone_silent(voice: &Option<Player>) -> bool {
    match voice {
        Some(player) => player.last_sound_at.elapsed() > SILENCE_THAT_ENDS_THE_TALKING,
        None => false,
    }
}

fn buzzing_has_gone_silent(buzzing: &Option<Buzzing>) -> bool {
    match buzzing {
        Some(buzzing) => buzzing.last_buzz_at.elapsed() > SILENCE_THAT_ENDS_THE_BUZZING,
        None => false,
    }
}

fn handle_packet(
    packet: Packet<'_>,
    from: IpAddr,
    listening: &mut Listening,
    playback_command: &[String],
    peer_names: &[(IpAddr, String)],
    events: &Sender<PanelEvent>,
) {
    match packet {
        Packet::End => {
            listening.gave_up = None;
            end_playing(&mut listening.voice, events);
            stop_buzzing(&mut listening.buzzing, events);
        }
        Packet::Buzz(name) => handle_buzz(name, listening, playback_command, events),
        Packet::Sound(sound) => {
            handle_sound(sound, from, listening, playback_command, peer_names, events);
        }
    }
}

fn handle_sound(
    sound: &[u8],
    from: IpAddr,
    listening: &mut Listening,
    playback_command: &[String],
    peer_names: &[(IpAddr, String)],
    events: &Sender<PanelEvent>,
) {
    // a buzz has the speaker, two players on one sound card would only fail
    if listening.buzzing.is_some() {
        return;
    }

    if listening.voice.is_none() {
        // the same talking as when the speaker failed, which has not been quiet for long
        if let Some(latest) = listening.gave_up {
            if latest.elapsed() <= SILENCE_THAT_ENDS_THE_TALKING {
                listening.gave_up = Some(Instant::now());
                return;
            }
            listening.gave_up = None;
        }

        match start_player(playback_command) {
            Ok(started) => {
                listening.voice = Some(started);
                let name = name_of_sender(peer_names, from);
                let _ = events.send(PanelEvent::IntercomReceiving(Some(name)));
            }
            Err(message) => {
                listening.gave_up = Some(Instant::now());
                let _ = events.send(PanelEvent::IntercomProblem(message));
                return;
            }
        }
    }

    let Some(playing) = listening.voice.as_mut() else {
        return;
    };
    playing.last_sound_at = Instant::now();

    // the speaker program is gone, like when the sound device is busy or missing
    if playing.sound_to_speaker.write_all(sound).is_err() {
        let message = "intercom: the speaker stopped, is the sound device right and not busy?";
        let _ = events.send(PanelEvent::IntercomProblem(String::from(message)));
        listening.gave_up = Some(Instant::now());
        end_playing(&mut listening.voice, events);
    }
}

// What to call the panel that talks: the name it has in the settings, or else its address
fn name_of_sender(peer_names: &[(IpAddr, String)], from: IpAddr) -> String {
    for (address, name) in peer_names {
        if *address == from {
            return name.clone();
        }
    }

    from.to_string()
}

fn handle_buzz(
    name: &str,
    listening: &mut Listening,
    playback_command: &[String],
    events: &Sender<PanelEvent>,
) {
    // somebody is talking to this panel, a buzz would have to share the speaker with them
    if listening.voice.is_some() {
        return;
    }

    if listening.buzzing.is_none() {
        let speaker = match start_player(playback_command) {
            Ok(started) => Some(started),
            Err(message) => {
                // the screen still says who buzzes, only the sound is missing
                let _ = events.send(PanelEvent::IntercomProblem(message));
                None
            }
        };
        let now = Instant::now();
        listening.buzzing = Some(Buzzing {
            speaker,
            started_at: now,
            last_buzz_at: now,
            pieces_played: 0,
        });
        let _ = events.send(PanelEvent::IntercomBuzzing(Some(name.to_string())));
    }

    let Some(buzzing) = listening.buzzing.as_mut() else {
        return;
    };
    buzzing.last_buzz_at = Instant::now();

    let pieces = pieces_to_play(buzzing.started_at.elapsed(), buzzing.pieces_played);
    let mut speaker_stopped = false;
    if let Some(speaker) = buzzing.speaker.as_mut() {
        for _ in 0..pieces {
            if speaker
                .sound_to_speaker
                .write_all(&listening.buzz_sound)
                .is_err()
            {
                speaker_stopped = true;
                break;
            }
            buzzing.pieces_played += 1;
        }
    }

    if speaker_stopped {
        let message = "intercom: the speaker stopped, is the sound device right and not busy?";
        let _ = events.send(PanelEvent::IntercomProblem(String::from(message)));
        if let Some(gone) = buzzing.speaker.take() {
            stop_player_now(gone);
        }
    }
}

fn start_player(playback_command: &[String]) -> Result<Player, String> {
    let Some((program, arguments)) = playback_command.split_first() else {
        return Err(String::from(
            "intercom: there is no command for the speaker",
        ));
    };

    let spawned = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut speaker = match spawned {
        Ok(speaker) => speaker,
        Err(error) => return Err(format!("intercom: could not start {program}: {error}")),
    };

    let Some(sound_to_speaker) = speaker.stdin.take() else {
        let _ = speaker.kill();
        let _ = speaker.wait();
        return Err(format!("intercom: could not give sound to {program}"));
    };

    Ok(Player {
        speaker,
        sound_to_speaker,
        last_sound_at: Instant::now(),
    })
}

// Lets the speaker play what it has and waits for it to finish
fn end_playing(player: &mut Option<Player>, events: &Sender<PanelEvent>) {
    let Some(Player {
        mut speaker,
        sound_to_speaker,
        ..
    }) = player.take()
    else {
        return;
    };

    // closing its input is how the speaker program is told that the sound is over
    drop(sound_to_speaker);

    // one that does not finish, like a player that waits to be closed, would freeze the listening for good
    let give_up_at = Instant::now() + SPEAKER_MAY_TAKE_TO_FINISH;
    loop {
        match speaker.try_wait() {
            Ok(None) if Instant::now() < give_up_at => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) | Err(_) => {
                let _ = speaker.kill();
                let _ = speaker.wait();
                break;
            }
            Ok(Some(_)) => break,
        }
    }
    let _ = events.send(PanelEvent::IntercomReceiving(None));
}

// Ends the buzzing at once, what the speaker has left is thrown away, a buzz that goes on is no help
fn stop_buzzing(buzzing: &mut Option<Buzzing>, events: &Sender<PanelEvent>) {
    let Some(ended) = buzzing.take() else {
        return;
    };

    if let Some(speaker) = ended.speaker {
        stop_player_now(speaker);
    }
    let _ = events.send(PanelEvent::IntercomBuzzing(None));
}

fn stop_player_now(player: Player) {
    let Player {
        mut speaker,
        sound_to_speaker,
        ..
    } = player;

    drop(sound_to_speaker);
    let _ = speaker.kill();
    let _ = speaker.wait();
}
