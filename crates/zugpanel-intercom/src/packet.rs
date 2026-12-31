// What goes over the network between two panels
//
// One UDP packet is 4 bytes of header and then the sound, or the name of a buzzer, or nothing
// The sound is 16 kHz, mono, 16 bit signed little endian, 20 milliseconds of it in each packet
//   byte 0 and 1: the letters ZI
//   byte 2: the version of this format, 1
//   byte 3: 1 for sound, 2 for the end of the talking or buzzing, 3 for a buzz
// A buzz carries the name of the panel that buzzes, as text, and is sent again every 100 milliseconds
// The buzzing is made by the panel that receives it, no sound is sent for it

/// How many bytes of sound are in one packet, 20 milliseconds
pub const SOUND_BYTES_PER_PACKET: usize = 640;

/// The most sound a packet may carry, a receiver drops a packet with more
pub const MOST_SOUND_BYTES: usize = 1280;

/// The longest name a buzz may carry, in bytes, a receiver drops a packet with more
pub const MOST_NAME_BYTES: usize = 32;

const HEADER_BYTES: usize = 4;
const INTERCOM_SIGNATURE: [u8; 2] = *b"ZI";
const VERSION: u8 = 1;
const KIND_SOUND: u8 = 1;
const KIND_END: u8 = 2;
const KIND_BUZZ: u8 = 3;

/// What a packet carries
#[derive(Debug, PartialEq)]
pub enum Packet<'a> {
    /// A piece of the talking
    Sound(&'a [u8]),
    /// The finger came up, no more sound is coming, and the buzzing is over
    End,
    /// The panel with this name is buzzing
    Buzz(&'a str),
}

/// The bytes to send for a piece of sound
pub fn encode_sound(sound: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_BYTES + sound.len());
    bytes.extend_from_slice(&INTERCOM_SIGNATURE);
    bytes.push(VERSION);
    bytes.push(KIND_SOUND);
    bytes.extend_from_slice(sound);
    bytes
}

/// The bytes to send for a buzz from the panel with this name
///
/// A name longer than a buzz may carry is cut short, never in the middle of a letter
pub fn encode_buzz(name: &str) -> Vec<u8> {
    let mut end = name.len().min(MOST_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = name.get(..end).unwrap_or_default();

    let mut bytes = Vec::with_capacity(HEADER_BYTES + name.len());
    bytes.extend_from_slice(&INTERCOM_SIGNATURE);
    bytes.push(VERSION);
    bytes.push(KIND_BUZZ);
    bytes.extend_from_slice(name.as_bytes());
    bytes
}

/// The bytes to send when the talking has ended
pub fn encode_end() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_BYTES);
    bytes.extend_from_slice(&INTERCOM_SIGNATURE);
    bytes.push(VERSION);
    bytes.push(KIND_END);
    bytes
}

/// What the bytes of a packet say, `None` for anything that is not a packet of this format
///
/// A sound that is not whole 16 bit samples, or longer than a packet may be, is not a packet either
/// Neither is a buzz whose name is not text, is too long, or has control characters in it
pub fn decode(bytes: &[u8]) -> Option<Packet<'_>> {
    let (header, sound) = bytes.split_at_checked(HEADER_BYTES)?;
    if header.get(0..2)? != INTERCOM_SIGNATURE || *header.get(2)? != VERSION {
        return None;
    }

    match *header.get(3)? {
        KIND_SOUND => {
            let whole_samples = sound.len() % 2 == 0;
            if !whole_samples || sound.len() > MOST_SOUND_BYTES {
                return None;
            }
            Some(Packet::Sound(sound))
        }
        KIND_END if sound.is_empty() => Some(Packet::End),
        KIND_BUZZ => {
            // the name is drawn on the screen, so it must be text and nothing that is not a letter
            if sound.len() > MOST_NAME_BYTES {
                return None;
            }
            let name = std::str::from_utf8(sound).ok()?;
            if name.chars().any(char::is_control) {
                return None;
            }
            Some(Packet::Buzz(name))
        }
        _ => None,
    }
}
