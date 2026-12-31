//! Push to talk between panels
//!
//! A tile holds a finger down and the microphone of the panel is sent to another panel, which plays it
//! It is one way at a time, there is no echo cancelling
//! The sound is recorded and played by arecord and aplay, which ship with Raspberry Pi OS

mod listen;
mod packet;
mod settings;
mod talk;

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use zugpanel_data::{PanelEvent, TalkAction};

pub use packet::{
    MOST_SOUND_BYTES, Packet, SOUND_BYTES_PER_PACKET, decode, encode_end, encode_sound,
};
pub use settings::{DEFAULT_PORT, IntercomSettings};

use talk::Talker;

// what the listening thread and the talking share
struct Shared {
    socket: UdpSocket,
    capture_command: Vec<String>,
    // set while a finger is held on an intercom tile, the panel does not play anything then
    talking: AtomicBool,
    // the talking that is going on, if one is
    talker: Mutex<Option<Talker>>,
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
        })
    }
}

struct TalkToPeer {
    shared: Arc<Shared>,
    peer: SocketAddr,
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

        self.shared.talking.store(true, Ordering::Relaxed);
        let started = Talker::start(
            &self.shared.capture_command,
            socket,
            self.peer,
            self.shared.events.clone(),
        );
        match started {
            Ok(started) => {
                *talker = Some(started);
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
}
