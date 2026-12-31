use std::io::Read;
use std::net::{SocketAddr, UdpSocket};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use zugpanel_data::PanelEvent;

use crate::packet::{SOUND_BYTES_PER_PACKET, encode_end, encode_sound};

// every packet of sound is 20 milliseconds, as in packet.rs
const MILLISECONDS_PER_PACKET: u128 = 20;

// the end of the talking is sent a few times, one lost packet would leave the other panel waiting
pub(crate) const END_PACKETS: u32 = 3;

/// One talking, from a finger going down to it coming up
pub(crate) struct Talker {
    stop: Arc<AtomicBool>,
    microphone: Arc<Mutex<Child>>,
    thread: JoinHandle<()>,
}

impl Talker {
    /// Starts the microphone and sends what it hears to `peer`, until `finish` is called
    pub(crate) fn start(
        capture_command: &[String],
        socket: UdpSocket,
        peer: SocketAddr,
        longest: Duration,
        events: Sender<PanelEvent>,
    ) -> Result<Talker, String> {
        let Some((program, arguments)) = capture_command.split_first() else {
            return Err(String::from(
                "intercom: there is no command for the microphone",
            ));
        };

        let spawned = Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut microphone = match spawned {
            Ok(microphone) => microphone,
            Err(error) => {
                return Err(format!("intercom: could not start {program}: {error}"));
            }
        };

        let Some(sound_from_microphone) = microphone.stdout.take() else {
            let _ = microphone.kill();
            let _ = microphone.wait();
            return Err(format!("intercom: could not read the sound of {program}"));
        };

        // a finger that never comes up, because the touch screen lost it, must not leave the microphone on
        let most_packets = (longest.as_millis() / MILLISECONDS_PER_PACKET).max(1) as u32;

        let stop = Arc::new(AtomicBool::new(false));
        let microphone = Arc::new(Mutex::new(microphone));

        let thread = {
            let stop = Arc::clone(&stop);
            let microphone = Arc::clone(&microphone);
            thread::spawn(move || {
                send_sound(
                    sound_from_microphone,
                    &microphone,
                    &stop,
                    &socket,
                    peer,
                    most_packets,
                    &events,
                );
            })
        };

        Ok(Talker {
            stop,
            microphone,
            thread,
        })
    }

    /// Stops the microphone and waits until the end of the talking is sent
    pub(crate) fn finish(self) {
        self.stop.store(true, Ordering::Relaxed);

        // a microphone that hangs would keep the thread waiting for sound, killing it ends the wait
        let mut microphone = self
            .microphone
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let _ = microphone.kill();
        drop(microphone);

        let _ = self.thread.join();
    }
}

// Reads the sound of the microphone and sends it, 20 milliseconds at a time
// arecord gives the sound as fast as it is made, so there is no waiting to do here
fn send_sound(
    mut sound_from_microphone: ChildStdout,
    microphone: &Mutex<Child>,
    stop: &AtomicBool,
    socket: &UdpSocket,
    peer: SocketAddr,
    most_packets: u32,
    events: &Sender<PanelEvent>,
) {
    let mut sound = [0u8; SOUND_BYTES_PER_PACKET];
    let mut told_about_send_problem = false;
    let mut packets_sent = 0;

    while !stop.load(Ordering::Relaxed) && packets_sent < most_packets {
        if sound_from_microphone.read_exact(&mut sound).is_err() {
            // a microphone that was stopped on purpose is no problem
            if !stop.load(Ordering::Relaxed) {
                let message = "intercom: the microphone stopped, is the sound device right?";
                let _ = events.send(PanelEvent::IntercomProblem(String::from(message)));
            }
            break;
        }

        let sent = socket.send_to(&encode_sound(&sound), peer);
        if let Err(error) = sent
            && !told_about_send_problem
        {
            told_about_send_problem = true;
            let message = format!("intercom: could not send to {peer}: {error}");
            let _ = events.send(PanelEvent::IntercomProblem(message));
        }
        packets_sent += 1;
    }

    let mut microphone = microphone.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = microphone.kill();
    let _ = microphone.wait();
    drop(microphone);

    for _ in 0..END_PACKETS {
        let _ = socket.send_to(&encode_end(), peer);
    }
}
