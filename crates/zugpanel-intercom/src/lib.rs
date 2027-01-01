//! Push to talk and push to buzz between panels
//!
//! A tile holds a finger down and the microphone of the panel is sent to another panel, which plays it
//! It is one way at a time, there is no echo cancelling
//! The sound is recorded and played by arecord and aplay, which ship with Raspberry Pi OS
//!
//! A buzz tile sends the name of the panel while it is held, and the other panel makes the buzzer sound
//! and shows who buzzes, so the panel that buzzes needs no microphone and the other one only a speaker

mod buzz;
mod listen;
mod packet;
mod settings;
mod talk;

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use zugpanel_data::{PanelEvent, TalkAction};

pub use buzz::{BUZZ_EVERY, BUZZ_HEAD_START, buzz_sound, pieces_to_play};
pub use packet::{
    MOST_NAME_BYTES, MOST_SOUND_BYTES, Packet, SOUND_BYTES_PER_PACKET, decode, encode_buzz,
    encode_end, encode_sound,
};
pub use settings::{
    DEFAULT_BUZZ_VOLUME_PERCENT, DEFAULT_LONGEST_TALK, DEFAULT_PORT, IntercomSettings,
};

use buzz::Buzzer;
use talk::Talker;

// the name a panel gives when it buzzes, if nothing says another
const DEFAULT_NAME: &str = "zugpanel";

// what a finger held on a tile is doing
enum Active {
    Voice(Talker),
    Buzz(Buzzer),
}

impl Active {
    fn finish(self) {
        match self {
            Active::Voice(talker) => talker.finish(),
            Active::Buzz(buzzer) => buzzer.finish(),
        }
    }
}

// what the listening thread and the talking share
struct Shared {
    socket: UdpSocket,
    capture_command: Vec<String>,
    // the name a buzz carries
    name: String,
    // how long one talk or buzz goes on at most
    longest_talk: Duration,
    // set while a finger is held on an intercom tile, the panel does not play anything then
    talking: AtomicBool,
    // the talking or buzzing that is going on, if one is
    talker: Mutex<Option<Active>>,
    events: Sender<PanelEvent>,
}

/// A panel that can send its microphone to other panels and play what they send
pub struct Intercom {
    shared: Arc<Shared>,
}

impl Intercom {
    /// Starts listening for the talking of other panels
    ///
    /// What happens is told on `events`: `IntercomReceiving` when sound comes in, `IntercomProblem` when something fails
    pub fn start(
        settings: IntercomSettings,
        events: Sender<PanelEvent>,
    ) -> Result<Intercom, String> {
        let socket = match UdpSocket::bind(settings.listen) {
            Ok(socket) => socket,
            Err(error) => {
                return Err(format!(
                    "intercom: could not listen on {}: {error}",
                    settings.listen
                ));
            }
        };
        if let Err(error) = socket.set_read_timeout(Some(listen::LOOK_AT_THE_CLOCK_EVERY)) {
            return Err(format!("intercom: could not set up the socket: {error}"));
        }
        let socket_for_listening = match socket.try_clone() {
            Ok(clone) => clone,
            Err(error) => return Err(format!("intercom: could not set up the socket: {error}")),
        };

        let shared = Arc::new(Shared {
            socket,
            capture_command: settings.capture_command,
            name: settings.name.unwrap_or_else(default_name),
            longest_talk: settings.longest_talk,
            talking: AtomicBool::new(false),
            talker: Mutex::new(None),
            events: events.clone(),
        });

        let for_listening = Arc::clone(&shared);
        thread::spawn(move || {
            listen::listen(
                &socket_for_listening,
                &settings.allowed,
                &settings.playback_command,
                &for_listening.talking,
                settings.buzz_volume_percent,
                &settings.peer_names,
                &events,
            );
        });

        Ok(Intercom { shared })
    }

    /// The address the panel listens on, which tells the port when the settings asked for any
    pub fn local_addr(&self) -> Result<SocketAddr, String> {
        match self.shared.socket.local_addr() {
            Ok(address) => Ok(address),
            Err(error) => Err(format!("intercom: {error}")),
        }
    }

    /// What an intercom tile does, talking to the panel at `peer`
    pub fn talk_to(&self, peer: SocketAddr) -> Box<dyn TalkAction> {
        Box::new(TalkToPeer {
            shared: Arc::clone(&self.shared),
            peer,
            buzzes: false,
        })
    }

    /// What a buzz tile does, buzzing the panel at `peer`
    pub fn buzz_to(&self, peer: SocketAddr) -> Box<dyn TalkAction> {
        Box::new(TalkToPeer {
            shared: Arc::clone(&self.shared),
            peer,
            buzzes: true,
        })
    }
}

fn default_name() -> String {
    String::from(DEFAULT_NAME)
}

/// What every tile does when a finger is held on it, one entry per tile, in the order of the tiles
///
/// `peers` and `buzzes` are the ones of the config, a tile with no peer does nothing
/// Without an intercom, because it did not start, no tile does anything
pub fn tile_actions(
    intercom: Option<&Intercom>,
    peers: &[Option<SocketAddr>],
    buzzes: &[bool],
) -> Vec<Option<Box<dyn TalkAction>>> {
    let mut actions = Vec::new();

    for (tile_index, peer) in peers.iter().enumerate() {
        let tile_buzzes = buzzes.get(tile_index).copied().unwrap_or(false);
        let action = match (intercom, peer) {
            (Some(intercom), Some(peer)) if tile_buzzes => Some(intercom.buzz_to(*peer)),
            (Some(intercom), Some(peer)) => Some(intercom.talk_to(*peer)),
            _ => None,
        };
        actions.push(action);
    }

    actions
}

struct TalkToPeer {
    shared: Arc<Shared>,
    peer: SocketAddr,
    // a buzz tile, which sends a name and no sound
    buzzes: bool,
}

impl TalkAction for TalkToPeer {
    fn start(&self) -> Result<(), String> {
        let mut talker = self
            .shared
            .talker
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        // a tap that is quickly followed by another must not have two microphones open
        if let Some(previous) = talker.take() {
            previous.finish();
        }

        let socket = match self.shared.socket.try_clone() {
            Ok(clone) => clone,
            Err(error) => return Err(format!("intercom: could not set up the socket: {error}")),
        };

        // the panel that buzzes plays nothing meanwhile, like one that talks
        self.shared.talking.store(true, Ordering::Relaxed);

        if self.buzzes {
            let buzzer = Buzzer::start(
                socket,
                self.peer,
                self.shared.name.clone(),
                self.shared.longest_talk,
                self.shared.events.clone(),
            );
            *talker = Some(Active::Buzz(buzzer));
            return Ok(());
        }

        let started = Talker::start(
            &self.shared.capture_command,
            socket,
            self.peer,
            self.shared.longest_talk,
            self.shared.events.clone(),
        );
        match started {
            Ok(started) => {
                *talker = Some(Active::Voice(started));
                Ok(())
            }
            Err(message) => {
                self.shared.talking.store(false, Ordering::Relaxed);
                Err(message)
            }
        }
    }

    fn stop(&self) {
        let mut talker = self
            .shared
            .talker
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        if let Some(talking) = talker.take() {
            talking.finish();
        }
        self.shared.talking.store(false, Ordering::Relaxed);
    }

    // a buzz stops with the finger, talking waits a moment in case the finger comes back
    fn lingers(&self) -> bool {
        !self.buzzes
    }
}
