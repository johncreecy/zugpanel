// Two intercoms on this machine, one talks and the other plays
// The microphone and the speaker are small shell commands, so no sound device is needed

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use zugpanel_data::PanelEvent;
use zugpanel_intercom::{
    DEFAULT_BUZZ_VOLUME_PERCENT, DEFAULT_LONGEST_TALK, Intercom, IntercomSettings, Packet,
    buzz_sound, decode, encode_buzz, tile_actions,
};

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
        name: None,
        buzz_volume_percent: DEFAULT_BUZZ_VOLUME_PERCENT,
        longest_talk: DEFAULT_LONGEST_TALK,
        peer_names: Vec::new(),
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
        Ok(PanelEvent::IntercomReceiving(Some(_)))
    ));
    let _ = fs::remove_file(&heard);
}

// the name in the first event that says sound is coming in
fn name_of_the_talker(events: &Receiver<PanelEvent>) -> Option<String> {
    let give_up_at = Instant::now() + Duration::from_secs(3);
    while Instant::now() < give_up_at {
        if let Ok(PanelEvent::IntercomReceiving(Some(name))) =
            events.recv_timeout(Duration::from_millis(200))
        {
            return Some(name);
        }
    }
    None
}

#[test]
fn the_talker_is_named_by_the_peer_names_of_the_settings() {
    let heard = scratch_file("named-talker");
    let mut listener_settings = settings(vec![LOCALHOST], silent_command(), speaker_into(&heard));
    listener_settings.peer_names = vec![(LOCALHOST, String::from("Garage"))];
    let (listener, events) = started(listener_settings);
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let name = name_of_the_talker(&events);
    talk.stop();

    assert_eq!(name.as_deref(), Some("Garage"));
    let _ = fs::remove_file(&heard);
}

#[test]
fn a_talker_with_no_name_is_shown_as_its_address() {
    let heard = scratch_file("unnamed-talker");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let name = name_of_the_talker(&events);
    talk.stop();

    assert_eq!(name, Some(LOCALHOST.to_string()));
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
            Ok(PanelEvent::IntercomReceiving(Some(_))) => said_receiving = true,
            Ok(PanelEvent::IntercomReceiving(None)) => said_done = true,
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
            name: None,
            buzz_volume_percent: DEFAULT_BUZZ_VOLUME_PERCENT,
            longest_talk: DEFAULT_LONGEST_TALK,
            peer_names: Vec::new(),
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

// a microphone that keeps hearing, a packet of zeros every 20 milliseconds, until it is stopped
fn steady_microphone() -> Vec<String> {
    shell("while true; do head -c 640 /dev/zero; sleep 0.02; done", "")
}

// what the listener says about somebody talking in this time, in the order it says it
fn receiving_told_in(events: &Receiver<PanelEvent>, time: Duration) -> Vec<Option<String>> {
    let mut told = Vec::new();
    let give_up_at = Instant::now() + time;
    while Instant::now() < give_up_at {
        if let Ok(PanelEvent::IntercomReceiving(name)) =
            events.recv_timeout(Duration::from_millis(50))
        {
            told.push(name);
        }
    }
    told
}

// talks for a while to a listener with this speaker, and says what the listener told while the talking went on
// and whether it told that the talking was over once the talking stopped
fn talk_to_a_listener_with_speaker(speaker: Vec<String>) -> (Vec<Option<String>>, bool) {
    let (listener, events) = started(settings(vec![LOCALHOST], silent_command(), speaker));
    let (talker, _talker_events) = started(settings(vec![], steady_microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    let while_talking = receiving_told_in(&events, Duration::from_millis(1_500));
    talk.stop();
    let after_talking = receiving_told_in(&events, Duration::from_millis(1_500));

    let said_done = after_talking.contains(&None);
    (while_talking, said_done)
}

#[test]
fn a_speaker_that_cannot_start_still_shows_who_talks_until_the_talking_ends() {
    let (while_talking, said_done) =
        talk_to_a_listener_with_speaker(vec![String::from("zugpanel-no-such-program")]);

    // told once that somebody talks, and not told that it was over while the talking went on
    assert_eq!(while_talking.len(), 1);
    assert!(while_talking[0].is_some());
    assert!(said_done, "the listener never said the talking was over");
}

#[test]
fn a_speaker_that_stops_working_still_shows_who_talks_until_the_talking_ends() {
    // the speaker is `true`, it is gone before the first sound is written to it
    let (while_talking, said_done) = talk_to_a_listener_with_speaker(silent_command());

    assert_eq!(while_talking.len(), 1);
    assert!(while_talking[0].is_some());
    assert!(said_done, "the listener never said the talking was over");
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
        if let Ok(PanelEvent::IntercomReceiving(None)) =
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
            Some(Packet::Buzz(_)) | None => {}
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

// ---------------------------------------------------------------------------
// buzz
// ---------------------------------------------------------------------------

// a panel that buzzes needs no microphone and no sound card, so its microphone is a program that is not there
fn no_microphone() -> Vec<String> {
    vec![String::from("zugpanel-no-such-program")]
}

fn named(name: &str, capture: Vec<String>) -> IntercomSettings {
    IntercomSettings {
        listen: ANY_PORT,
        allowed: vec![],
        capture_command: capture,
        playback_command: silent_command(),
        name: Some(name.to_string()),
        buzz_volume_percent: DEFAULT_BUZZ_VOLUME_PERCENT,
        longest_talk: DEFAULT_LONGEST_TALK,
        peer_names: Vec::new(),
    }
}

// the next event that is a buzzing, with what it says, any other events on the way are skipped
fn next_buzzing(events: &Receiver<PanelEvent>, time: Duration) -> Option<Option<String>> {
    let give_up_at = Instant::now() + time;
    while Instant::now() < give_up_at {
        if let Ok(PanelEvent::IntercomBuzzing(who)) = events.recv_timeout(Duration::from_millis(50))
        {
            return Some(who);
        }
    }
    None
}

#[test]
fn a_buzz_is_shown_with_the_name_and_played_while_it_lasts_and_ends_with_the_finger() {
    let heard = scratch_file("buzzed");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    let shown = next_buzzing(&events, Duration::from_secs(2));
    let played = wait_until_file_has(&heard, buzz_sound(DEFAULT_BUZZ_VOLUME_PERCENT).len() * 2);
    buzz.stop();
    let ended = next_buzzing(&events, Duration::from_secs(2));

    assert_eq!(shown, Some(Some(String::from("Kitchen"))));
    assert!(played, "the speaker was not given the buzzer sound");
    assert_eq!(ended, Some(None), "the buzzing did not end with the finger");
    let _ = fs::remove_file(&heard);
}

#[test]
fn what_the_speaker_is_given_for_a_buzz_is_the_buzzer_sound() {
    let heard = scratch_file("buzz-sound");
    let (listener, _events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    let played = wait_until_file_has(&heard, buzz_sound(DEFAULT_BUZZ_VOLUME_PERCENT).len() * 2);
    buzz.stop();

    assert!(played);
    let sound = buzz_sound(DEFAULT_BUZZ_VOLUME_PERCENT);
    let given = fs::read(&heard).unwrap_or_default();
    // the file has whole pieces of the buzzer sound, one after the other
    assert!(given.len() >= sound.len() * 2);
    for piece in given.chunks_exact(sound.len()) {
        assert_eq!(piece, sound.as_slice());
    }
    let _ = fs::remove_file(&heard);
}

#[test]
fn a_panel_that_buzzes_needs_no_microphone() {
    let (buzzer, _events) = started(named("Kitchen", no_microphone()));

    let buzz = buzzer.buzz_to(ANY_PORT);

    // talking to the same panel would fail, there is no such program
    assert_eq!(buzz.start(), Ok(()));
    buzz.stop();
    assert!(buzzer.talk_to(ANY_PORT).start().is_err());
}

#[test]
fn a_buzz_stops_at_once_when_the_finger_comes_up_and_does_not_linger() {
    let (buzzer, _events) = started(named("Kitchen", no_microphone()));

    assert!(!buzzer.buzz_to(ANY_PORT).lingers());
    assert!(buzzer.talk_to(ANY_PORT).lingers());
}

#[test]
fn a_buzz_is_sent_every_100_milliseconds_with_the_name_and_ends_with_end_packets() {
    let Ok(receiver) = UdpSocket::bind(ANY_PORT) else {
        panic!("could not open a socket to listen on");
    };
    let _ = receiver.set_read_timeout(Some(Duration::from_millis(50)));
    let receiver_address = receiver.local_addr().unwrap_or(ANY_PORT);
    let (buzzer, _events) = started(named("Kitchen", no_microphone()));

    let buzz = buzzer.buzz_to(receiver_address);
    assert_eq!(buzz.start(), Ok(()));
    thread::sleep(Duration::from_millis(550));
    buzz.stop();

    let mut buzzes = 0;
    let mut ends = 0;
    let mut bytes = [0u8; 200];
    while let Ok(length) = receiver.recv(&mut bytes) {
        match bytes.get(..length).and_then(decode) {
            Some(Packet::Buzz(name)) => {
                assert_eq!(name, "Kitchen");
                buzzes += 1;
            }
            Some(Packet::End) => ends += 1,
            _ => {}
        }
    }

    // one at once and one more every 100 milliseconds, about 6 in 550, slow machines may have a few less
    assert!((4..=7).contains(&buzzes), "{buzzes} buzzes");
    assert_eq!(ends, 3);
}

#[test]
fn a_panel_with_no_name_buzzes_as_zugpanel() {
    let Ok(receiver) = UdpSocket::bind(ANY_PORT) else {
        panic!("could not open a socket to listen on");
    };
    let _ = receiver.set_read_timeout(Some(Duration::from_secs(2)));
    let receiver_address = receiver.local_addr().unwrap_or(ANY_PORT);
    let (buzzer, _events) = started(settings(vec![], no_microphone(), silent_command()));

    let buzz = buzzer.buzz_to(receiver_address);
    assert_eq!(buzz.start(), Ok(()));
    let mut bytes = [0u8; 200];
    let length = receiver.recv(&mut bytes).unwrap_or(0);
    buzz.stop();

    assert_eq!(
        bytes.get(..length).and_then(decode),
        Some(Packet::Buzz("zugpanel"))
    );
}

#[test]
fn a_buzz_whose_end_was_lost_ends_when_the_buzzes_stop_coming() {
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        silent_command(),
    ));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);
    let Ok(raw_sender) = UdpSocket::bind(ANY_PORT) else {
        panic!("could not open a socket to send from");
    };

    // one buzz and nothing after it, not even an end
    let sent = raw_sender.send_to(&encode_buzz("Garage"), listener_address);
    assert!(sent.is_ok());

    assert_eq!(
        next_buzzing(&events, Duration::from_secs(2)),
        Some(Some(String::from("Garage")))
    );
    assert_eq!(next_buzzing(&events, Duration::from_secs(3)), Some(None));
}

#[test]
fn a_buzz_from_an_address_that_is_not_allowed_is_ignored() {
    let heard = scratch_file("buzz-refused");
    let stranger = IpAddr::V4(Ipv4Addr::new(10, 9, 9, 9));
    let (listener, events) = started(settings(
        vec![stranger],
        silent_command(),
        speaker_into(&heard),
    ));
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    let shown = next_buzzing(&events, Duration::from_millis(800));
    buzz.stop();

    assert_eq!(shown, None, "a stranger buzzed the screen");
    assert!(!heard.exists(), "the speaker was started for a stranger");
}

#[test]
fn a_panel_that_is_talking_is_not_buzzed() {
    let heard = scratch_file("buzz-busy");
    let (busy, events) = started(settings(
        vec![LOCALHOST],
        microphone(),
        speaker_into(&heard),
    ));
    let (other, _other_events) = started(named("Kitchen", no_microphone()));
    let busy_address = busy.local_addr().unwrap_or(ANY_PORT);
    let other_address = other.local_addr().unwrap_or(ANY_PORT);

    let busy_talk = busy.talk_to(other_address);
    assert_eq!(busy_talk.start(), Ok(()));
    let buzz = other.buzz_to(busy_address);
    assert_eq!(buzz.start(), Ok(()));
    let shown = next_buzzing(&events, Duration::from_millis(800));
    buzz.stop();
    busy_talk.stop();

    assert_eq!(shown, None);
    assert!(!heard.exists(), "a panel that was talking played a buzz");
}

#[test]
fn a_speaker_that_cannot_start_still_shows_who_buzzes_and_tells_the_problem_once() {
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        vec![String::from("zugpanel-no-such-program")],
    ));
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    let mut shown = None;
    let mut problems = 0;
    let give_up_at = Instant::now() + Duration::from_millis(1_000);
    while Instant::now() < give_up_at {
        match events.recv_timeout(Duration::from_millis(50)) {
            Ok(PanelEvent::IntercomBuzzing(Some(name))) => shown = Some(name),
            Ok(PanelEvent::IntercomProblem(_)) => problems += 1,
            _ => {}
        }
    }
    buzz.stop();

    assert_eq!(shown.as_deref(), Some("Kitchen"));
    assert_eq!(problems, 1);
}

#[test]
fn the_voice_of_a_panel_is_not_played_while_it_buzzes() {
    // the speaker has the buzz, a second player on the same sound card would only fail
    let heard = scratch_file("buzz-and-voice");
    let (listener, events) = started(settings(
        vec![LOCALHOST],
        silent_command(),
        speaker_into(&heard),
    ));
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let (talker, _talker_events) = started(settings(vec![], microphone(), silent_command()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    assert_eq!(
        next_buzzing(&events, Duration::from_secs(2)),
        Some(Some(String::from("Kitchen")))
    );
    let talk = talker.talk_to(listener_address);
    assert_eq!(talk.start(), Ok(()));
    thread::sleep(Duration::from_millis(600));
    talk.stop();
    buzz.stop();

    // the zeros of the microphone would be 6400 bytes of silence among the buzz, there are none
    let given = fs::read(&heard).unwrap_or_default();
    let sound = buzz_sound(DEFAULT_BUZZ_VOLUME_PERCENT);
    for piece in given.chunks_exact(sound.len()) {
        assert_eq!(piece, sound.as_slice());
    }
    let _ = fs::remove_file(&heard);
}

#[test]
fn each_tile_gets_the_action_that_fits_it_and_a_tile_without_a_peer_gets_none() {
    let (intercom, _events) = started(named("Kitchen", no_microphone()));
    let peer = SocketAddr::new(LOCALHOST, 9);

    // tile 0 buzzes, tile 1 talks, tile 2 has no peer, tile 3 has a peer but no flag in the list
    let peers = [Some(peer), Some(peer), None, Some(peer)];
    let buzzes = [true, false, false];
    let actions = tile_actions(Some(&intercom), &peers, &buzzes);

    assert_eq!(actions.len(), 4);
    let lingers: Vec<Option<bool>> = actions
        .iter()
        .map(|action| action.as_ref().map(|action| action.lingers()))
        .collect();
    assert_eq!(lingers, vec![Some(false), Some(true), None, Some(true)]);
}

#[test]
fn without_an_intercom_no_tile_gets_an_action() {
    let peer = SocketAddr::new(LOCALHOST, 9);
    let actions = tile_actions(None, &[Some(peer), None], &[true, false]);

    assert_eq!(actions.len(), 2);
    assert!(actions.iter().all(|action| action.is_none()));
}

// ---------------------------------------------------------------------------
// settings
// ---------------------------------------------------------------------------

#[test]
fn a_talking_is_cut_off_at_the_longest_talk_the_settings_give() {
    let Ok(receiver) = UdpSocket::bind(ANY_PORT) else {
        panic!("could not open a socket to listen on");
    };
    let _ = receiver.set_read_timeout(Some(Duration::from_millis(200)));
    let receiver_address = receiver.local_addr().unwrap_or(ANY_PORT);
    let endless_microphone = shell("exec cat /dev/zero", "");
    let (talker, _events) = started(IntercomSettings {
        longest_talk: Duration::from_secs(1),
        ..settings(vec![], endless_microphone, silent_command())
    });

    let talk = talker.talk_to(receiver_address);
    assert_eq!(talk.start(), Ok(()));

    let mut sound_packets = 0;
    let mut saw_the_end = false;
    let mut bytes = [0u8; 2_000];
    let give_up_at = Instant::now() + Duration::from_secs(10);
    while Instant::now() < give_up_at && !saw_the_end {
        let Ok(length) = receiver.recv(&mut bytes) else {
            continue;
        };
        match bytes.get(..length).and_then(decode) {
            Some(Packet::Sound(_)) => sound_packets += 1,
            Some(Packet::End) => saw_the_end = true,
            Some(Packet::Buzz(_)) | None => {}
        }
    }
    talk.stop();

    assert!(saw_the_end, "the talking was not cut off");
    // a second is 50 packets of 20 milliseconds
    assert_eq!(sound_packets, 50);
}

#[test]
fn a_buzz_is_cut_off_at_the_longest_talk_the_settings_give() {
    let Ok(receiver) = UdpSocket::bind(ANY_PORT) else {
        panic!("could not open a socket to listen on");
    };
    let _ = receiver.set_read_timeout(Some(Duration::from_millis(200)));
    let receiver_address = receiver.local_addr().unwrap_or(ANY_PORT);
    let (buzzer, _events) = started(IntercomSettings {
        longest_talk: Duration::from_secs(1),
        ..named("Kitchen", no_microphone())
    });

    let buzz = buzzer.buzz_to(receiver_address);
    assert_eq!(buzz.start(), Ok(()));

    // the finger is never lifted
    let mut buzzes = 0;
    let mut saw_the_end = false;
    let mut bytes = [0u8; 200];
    let give_up_at = Instant::now() + Duration::from_secs(10);
    while Instant::now() < give_up_at && !saw_the_end {
        let Ok(length) = receiver.recv(&mut bytes) else {
            continue;
        };
        match bytes.get(..length).and_then(decode) {
            Some(Packet::Buzz(_)) => buzzes += 1,
            Some(Packet::End) => saw_the_end = true,
            Some(Packet::Sound(_)) | None => {}
        }
    }
    buzz.stop();

    assert!(saw_the_end, "the buzzing was not cut off");
    // a second is 10 buzzes of 100 milliseconds
    assert_eq!(buzzes, 10);
}

#[test]
fn the_buzzer_the_speaker_is_given_has_the_volume_of_the_settings() {
    let heard = scratch_file("buzz-volume");
    let (listener, _events) = started(IntercomSettings {
        buzz_volume_percent: 100,
        ..settings(vec![LOCALHOST], silent_command(), speaker_into(&heard))
    });
    let (buzzer, _buzzer_events) = started(named("Kitchen", no_microphone()));
    let listener_address = listener.local_addr().unwrap_or(ANY_PORT);

    let buzz = buzzer.buzz_to(listener_address);
    assert_eq!(buzz.start(), Ok(()));
    let played = wait_until_file_has(&heard, buzz_sound(100).len() * 2);
    buzz.stop();

    assert!(played);
    let loudest_sound = buzz_sound(100);
    let default_sound = buzz_sound(DEFAULT_BUZZ_VOLUME_PERCENT);
    assert_ne!(loudest_sound, default_sound);
    let given = fs::read(&heard).unwrap_or_default();
    for piece in given.chunks_exact(loudest_sound.len()) {
        assert_eq!(piece, loudest_sound.as_slice());
    }
    let _ = fs::remove_file(&heard);
}
