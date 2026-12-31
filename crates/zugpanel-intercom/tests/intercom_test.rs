// Two intercoms on this machine, one talks and the other plays
// The microphone and the speaker are small shell commands, so no sound device is needed

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use zugpanel_data::PanelEvent;
use zugpanel_intercom::{Intercom, IntercomSettings, Packet, decode};

const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const ANY_PORT: SocketAddr = SocketAddr::new(LOCALHOST, 0);
const TEN_PACKETS: usize = 6_400;

fn shell(script: &str, argument: &str) -> Vec<String> {
    vec![
        String::from("sh"),
        String::from("-c"),
        String::from(script),
        String::from("argument"),
        String::from(argument),
    ]
}

// a microphone that hears ten packets of zeros and then nothing, until it is stopped
fn microphone() -> Vec<String> {
    shell("head -c 6400 /dev/zero; exec sleep 30", "")
}

// a speaker that keeps what it is given in a file
fn speaker_into(file: &Path) -> Vec<String> {
    shell("cat > \"$1\"", &file.to_string_lossy())
}

fn silent_command() -> Vec<String> {
    vec![String::from("true")]
}

fn settings(allowed: Vec<IpAddr>, capture: Vec<String>, playback: Vec<String>) -> IntercomSettings {
    IntercomSettings {
        listen: ANY_PORT,
        allowed,
        capture_command: capture,
        playback_command: playback,
    }
}

fn scratch_file(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("zugpanel-intercom-{}-{name}", std::process::id()));
    let _ = fs::remove_file(&path);
    path
}

fn wait_until_file_has(path: &Path, bytes: usize) -> bool {
    let give_up_at = Instant::now() + Duration::from_secs(5);
    while Instant::now() < give_up_at {
        let length = fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        if length >= bytes as u64 {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

fn started(settings: IntercomSettings) -> (Intercom, Receiver<PanelEvent>) {
    let (events_sender, events) = mpsc::channel();
    match Intercom::start(settings, events_sender) {
        Ok(intercom) => (intercom, events),
        Err(message) => panic!("the intercom did not start: {message}"),
    }
}

#[test]
fn what_one_panel_says_is_played_by_the_other() {
    let heard = scratch_file("heard");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let arrived = wait_until_file_has(&heard, TEN_PACKETS);
    talk.stop();

    assert!(arrived, "the listener did not play all of the sound");
    let first_event = events.recv_timeout(Duration::from_secs(2));
    assert!(matches!(
        first_event,
        Ok(PanelEvent::IntercomReceiving(true))
    ));
    let _ = fs::remove_file(&heard);
}

#[test]
fn the_end_of_the_talking_ends_the_playing() {
    let heard = scratch_file("ended");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    assert!(wait_until_file_has(&heard, TEN_PACKETS));
    talk.stop();

    let mut said_receiving = false;
    let mut said_done = false;
    let give_up_at = Instant::now() + Duration::from_secs(3);
    while Instant::now() < give_up_at && !said_done {
        match events.recv_timeout(Duration::from_millis(200)) {
            Ok(PanelEvent::IntercomReceiving(true)) => said_receiving = true,
            Ok(PanelEvent::IntercomReceiving(false)) => said_done = true,
            _ => {}
        }
    }
    assert!(said_receiving);
    assert!(said_done, "the listener never said the talking was over");
    let _ = fs::remove_file(&heard);
}

#[test]
fn sound_from_an_address_that_is_not_allowed_is_not_played() {
    let heard = scratch_file("refused");
    let stranger = IpAddr::V4(Ipv4Addr::new(10, 9, 9, 9));
    let (listener, _events) = started(settings(
        vec![stranger],
        silent_command(),
        speaker_into(&heard),
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    thread::sleep(Duration::from_millis(800));
    talk.stop();

    assert!(!heard.exists(), "the speaker was started for a stranger");
}

#[test]
fn a_panel_that_is_talking_plays_nothing() {
    // two panels that talk to each other at once, the first one to hold its button wins
    let heard = scratch_file("busy");
    let (busy, _events) = started(settings(
        vec![LOCALHOST],
        microphone(),
        speaker_into(&heard),
    ));
    let (other, _other_events) = started(settings(vec![], microphone(), silent_command()));
    let busy_address = busy.local_addr().unwrap_or(ANY_PORT);
    let other_address = other.local_addr().unwrap_or(ANY_PORT);

    let busy_talk = busy.talk_to(other_address);
    assert_eq!(busy_talk.start(), Ok(()));
    let other_talk = other.talk_to(busy_address);
    assert_eq!(other_talk.start(), Ok(()));
    thread::sleep(Duration::from_millis(800));
    other_talk.stop();
    busy_talk.stop();

    assert!(!heard.exists(), "a panel that was talking played sound");
}

#[test]
fn a_microphone_that_cannot_start_is_a_problem_to_tell() {
    let (talker, _events) = started(settings(
        vec![],
        vec![String::from("zugpanel-no-such-program")],
        silent_command(),
    ));

    let talk = talker.talk_to(ANY_PORT);

    let started = talk.start();
    assert!(started.is_err());
    assert!(
        started
            .err()
            .unwrap_or_default()
            .contains("zugpanel-no-such-program")
    );
}

#[test]
fn stopping_without_starting_does_nothing() {
    let (talker, _events) = started(settings(vec![], silent_command(), silent_command()));

    talker.talk_to(ANY_PORT).stop();
}

#[test]
fn a_panel_that_cannot_listen_says_why() {
    let (first, _events) = started(settings(vec![], silent_command(), silent_command()));
    let taken = first.local_addr().unwrap_or(ANY_PORT);
    let (events_sender, _events) = mpsc::channel();

    let second = Intercom::start(
        IntercomSettings {
            listen: taken,
            allowed: vec![],
            capture_command: silent_command(),
            playback_command: silent_command(),
        },
        events_sender,
    );

    assert!(
        second
            .err()
            .unwrap_or_default()
            .contains("could not listen")
    );
}

// ---------------------------------------------------------------------------
// a speaker that does not work, a speaker that does not stop, a talking that does not end
// ---------------------------------------------------------------------------

// how many problems are told in this time
fn problems_told_in(events: &Receiver<PanelEvent>, time: Duration) -> usize {
    let mut problems = 0;
    let give_up_at = Instant::now() + time;
    while Instant::now() < give_up_at {
        if let Ok(PanelEvent::IntercomProblem(_)) = events.recv_timeout(Duration::from_millis(50)) {
            problems += 1;
        }
    }
    problems
}

#[test]
fn a_speaker_that_cannot_start_is_told_once_for_the_whole_talking() {
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        vec![String::from("zugpanel-no-such-program")],
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let problems = problems_told_in(&events, Duration::from_millis(1_000));
    talk.stop();

    // ten packets came, each one used to try the speaker again and to tell it
    assert_eq!(problems, 1);
}

#[test]
fn a_speaker_that_stops_working_is_told_once_for_the_whole_talking() {
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        silent_command(),
    ));
    // ten packets, a pause, ten more, by then the speaker (which is `true`) is long gone
    let slow_microphone = shell(
        "head -c 6400 /dev/zero; sleep 0.3; head -c 6400 /dev/zero; exec sleep 30",
        "",
    );
    let (talker, _talker_events) = started(settings(vec![], slow_microphone, silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let problems = problems_told_in(&events, Duration::from_millis(1_200));
    talk.stop();

    assert_eq!(problems, 1);
}

#[test]
fn a_speaker_that_does_not_stop_when_its_sound_ends_is_ended_anyway() {
    // like ffplay without -autoexit, it never leaves on its own, and the listener must not wait for it
    let stubborn_speaker = shell("exec sleep 30", "");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        stubborn_speaker,
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    thread::sleep(Duration::from_millis(500));
    talk.stop();

    let mut said_done = false;
    let give_up_at = Instant::now() + Duration::from_secs(6);
    while Instant::now() < give_up_at && !said_done {
        if let Ok(PanelEvent::IntercomReceiving(false)) =
            events.recv_timeout(Duration::from_millis(200))
        {
            said_done = true;
        }
    }
    assert!(said_done, "the listener is stuck waiting for the speaker");
}

#[test]
fn a_talking_that_never_ends_is_cut_off_with_an_end_packet() {
    // a microphone that gives sound without stopping, the panel must stop sending by itself
    let receiver = UdpSocket::bind(ANY_PORT);
    let Ok(receiver) = receiver else {
        panic!("could not open a socket to listen on");
    };
    let _ = receiver.set_read_timeout(Some(Duration::from_millis(200)));
    let receiver_address = receiver.local_addr().unwrap_or(ANY_PORT);
    let endless_microphone = shell("exec cat /dev/zero", "");
    let (talker, _events) = started(settings(vec![], endless_microphone, silent_command()));

    let talk = talker.talk_to(receiver_address);
    assert_eq!(talk.start(), Ok(()));

    let mut sound_packets = 0;
    let mut saw_the_end = false;
    let mut bytes = [0u8; 2_000];
    let give_up_at = Instant::now() + Duration::from_secs(20);
    while Instant::now() < give_up_at && !saw_the_end {
        let Ok(length) = receiver.recv(&mut bytes) else {
            continue;
        };
        match bytes.get(..length).and_then(decode) {
            Some(Packet::Sound(_)) => sound_packets += 1,
            Some(Packet::End) => saw_the_end = true,
            None => {}
        }
    }
    talk.stop();

    assert!(
        saw_the_end,
        "a finger that is never lifted keeps the microphone on"
    );
    // 3000 packets of 20 milliseconds is one minute
    assert!(sound_packets <= 3_000, "{sound_packets} packets of sound");
}
