use zugpanel_intercom::{
    MOST_SOUND_BYTES, Packet, SOUND_BYTES_PER_PACKET, decode, encode_end, encode_sound,
};

#[test]
fn a_packet_of_sound_is_decoded_to_the_same_sound() {
    let sound = [1u8, 2, 3, 4];

    let bytes = encode_sound(&sound);

    assert_eq!(decode(&bytes), Some(Packet::Sound(&sound)));
}

#[test]
fn the_end_of_the_talking_is_decoded() {
    assert_eq!(decode(&encode_end()), Some(Packet::End));
}

#[test]
fn a_packet_of_twenty_milliseconds_is_640_bytes_of_sound() {
    let bytes = encode_sound(&[0u8; SOUND_BYTES_PER_PACKET]);

    assert_eq!(bytes.len(), SOUND_BYTES_PER_PACKET + 4);
    assert!(decode(&bytes).is_some());
}

#[test]
fn bytes_that_are_not_a_packet_are_dropped() {
    assert_eq!(decode(b""), None);
    assert_eq!(decode(b"ZI"), None);
    assert_eq!(decode(b"hello there"), None);
}

#[test]
fn a_packet_of_another_version_is_dropped() {
    let mut bytes = encode_sound(&[0u8; 4]);
    bytes[2] = 2;

    assert_eq!(decode(&bytes), None);
}

#[test]
fn a_packet_of_an_unknown_kind_is_dropped() {
    let mut bytes = encode_end();
    bytes[3] = 9;

    assert_eq!(decode(&bytes), None);
}

#[test]
fn sound_that_is_not_whole_samples_is_dropped() {
    assert_eq!(decode(&encode_sound(&[1u8, 2, 3])), None);
}

#[test]
fn sound_that_is_longer_than_a_packet_may_be_is_dropped() {
    assert_eq!(
        decode(&encode_sound(&vec![0u8; MOST_SOUND_BYTES + 2])),
        None
    );
    assert!(decode(&encode_sound(&vec![0u8; MOST_SOUND_BYTES])).is_some());
}

#[test]
fn an_end_packet_that_carries_sound_is_dropped() {
    let mut bytes = encode_end();
    bytes.extend_from_slice(&[0u8; 2]);

    assert_eq!(decode(&bytes), None);
}
