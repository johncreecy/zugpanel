// What goes over the network between two panels
//
// One UDP packet is 4 bytes of header and then the sound, or nothing when it says the talking has ended
// The sound is 16 kHz, mono, 16 bit signed little endian, 20 milliseconds of it in each packet
//   byte 0 and 1: the letters ZI
//   byte 2: the version of this format, 1
//   byte 3: 1 for sound, 2 for the end of the talking

/// How many bytes of sound are in one packet, 20 milliseconds
pub const SOUND_BYTES_PER_PACKET: usize = 640;

/// The most sound a packet may carry, a receiver drops a packet with more
pub const MOST_SOUND_BYTES: usize = 1280;

const HEADER_BYTES: usize = 4;
const INTERCOM_SIGNATURE: [u8; 2] = *b"ZI";
const VERSION: u8 = 1;
const KIND_SOUND: u8 = 1;
const KIND_END: u8 = 2;

/// What a packet carries
#[derive(Debug, PartialEq)]
pub enum Packet<'a> {
    /// A piece of the talking
    Sound(&'a [u8]),
    /// The finger came up, no more sound is coming
    End,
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
        _ => None,
    }
}
