// The buzzer: the sound it makes, which is made here and not played from a file, and the sending of it
//
// A buzz travels as a name and nothing else, every 100 milliseconds while the finger is held
// The panel that receives it makes the sound itself, so the panel that buzzes needs no sound card

use std::net::{SocketAddr, UdpSocket};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use zugpanel_data::PanelEvent;

use crate::packet::{encode_buzz, encode_end};
use crate::talk::END_PACKETS;

/// How often a buzz is sent while the finger is held, and how much sound each one stands for
pub const BUZZ_EVERY: Duration = Duration::from_millis(100);

/// How much sound the receiver keeps ready, so that a buzz that comes late is not heard as a gap
pub const BUZZ_HEAD_START: Duration = Duration::from_millis(200);

// the sound is 16 kHz, mono, 16 bit, like all the sound of the intercom, so 100 milliseconds is 1600 samples
const SAMPLES_PER_SECOND: usize = 16_000;

// 100 samples to a wave is 160 Hz, a low note that a small speaker can still make
// it divides 1600 evenly, so every 100 milliseconds of sound ends where a wave ends and the next one can start
const SAMPLES_PER_WAVE: usize = 100;

// how far from the middle the wave goes, 12000 of 32767 is a bit more than a third of the loudest
// a buzzer that is full volume is hard on a small speaker, and the volume of the card can be turned up
const LOUDNESS: i16 = 12_000;

// a finger that never comes up must not leave the other panel buzzing for ever, 600 buzzes is one minute
const MOST_BUZZES_FOR_ONE_PRESS: u32 = 600;

/// 100 milliseconds of the buzzer, as bytes the speaker can play
///
/// It is a square wave: half of each wave at the loud end and half at the quiet end, over and over
/// Played one after the other the pieces join up without a click, because each one is whole waves
pub fn buzz_sound() -> Vec<u8> {
    let waves = BUZZ_EVERY.as_millis() as usize * SAMPLES_PER_SECOND / 1_000 / SAMPLES_PER_WAVE;
    let mut sound = Vec::with_capacity(waves * SAMPLES_PER_WAVE * 2);

    for _ in 0..waves {
        for place_in_wave in 0..SAMPLES_PER_WAVE {
            let first_half = place_in_wave < SAMPLES_PER_WAVE / 2;
            let sample = if first_half { LOUDNESS } else { -LOUDNESS };
            sound.extend_from_slice(&sample.to_le_bytes());
        }
    }

    sound
}

/// How many pieces of `buzz_sound` to give the speaker now, with the buzzing `buzzing_for` old
///
/// The speaker is kept `BUZZ_HEAD_START` ahead of the clock, so a buzz that is a little late still finds sound to play
/// A buzz that is later still makes up for it at once, and the sound never runs ahead more than that
pub fn pieces_to_play(buzzing_for: Duration, already_played: u32) -> u32 {
    let wanted_until = buzzing_for + BUZZ_HEAD_START;
    let pieces_wanted = wanted_until.as_millis() / BUZZ_EVERY.as_millis();

    (pieces_wanted as u32).saturating_sub(already_played)
}

/// One press of a buzz tile, sending its buzz until `finish` is called
pub(crate) struct Buzzer {
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

impl Buzzer {
    /// Sends a buzz to `peer` at once, and again every `BUZZ_EVERY`
    pub(crate) fn start(
        socket: UdpSocket,
        peer: SocketAddr,
        name: String,
        events: Sender<PanelEvent>,
    ) -> Buzzer {
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            send_buzzes(&socket, peer, &name, &stopped, &events);
        });

        Buzzer { stop, thread }
    }

    /// Stops the buzzing and waits until the end of it is sent
    pub(crate) fn finish(self) {
        // a thread that is gone already, because it reached the most buzzes, is no problem
        let _ = self.stop.send(());
        let _ = self.thread.join();
    }
}

fn send_buzzes(
    socket: &UdpSocket,
    peer: SocketAddr,
    name: &str,
    stopped: &mpsc::Receiver<()>,
    events: &Sender<PanelEvent>,
) {
    let buzz = encode_buzz(name);
    let mut told_about_send_problem = false;
    let mut buzzes_sent = 0;

    while buzzes_sent < MOST_BUZZES_FOR_ONE_PRESS {
        let sent = socket.send_to(&buzz, peer);
        if let Err(error) = sent
            && !told_about_send_problem
        {
            told_about_send_problem = true;
            let message = format!("intercom: could not send to {peer}: {error}");
            let _ = events.send(PanelEvent::IntercomProblem(message));
        }
        buzzes_sent += 1;

        // waiting for the stop, and not for the time alone, is what makes the buzzing end the moment the finger is up
        match stopped.recv_timeout(BUZZ_EVERY) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    for _ in 0..END_PACKETS {
        let _ = socket.send_to(&encode_end(), peer);
    }
}
