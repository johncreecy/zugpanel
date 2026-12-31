use zugpanel_intercom::{
    MOST_NAME_BYTES, MOST_SOUND_BYTES, Packet, SOUND_BYTES_PER_PACKET, decode, encode_buzz,
    encode_end, encode_sound,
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

// ---------------------------------------------------------------------------
// buzz
// ---------------------------------------------------------------------------

// a buzz packet with any bytes as its name
fn buzz_with(name_bytes: &[u8]) -> Vec<u8> {
    let mut bytes = vec![b'Z', b'I', 1, 3];
    bytes.extend_from_slice(name_bytes);
    bytes
}

#[test]
fn a_buzz_is_decoded_to_the_name_of_the_panel() {
    let bytes = encode_buzz("Kitchen");

    assert_eq!(decode(&bytes), Some(Packet::Buzz("Kitchen")));
}

#[test]
fn a_buzz_carries_letters_that_are_more_than_one_byte() {
    let bytes = encode_buzz("Küche");

    assert_eq!(decode(&bytes), Some(Packet::Buzz("Küche")));
}

#[test]
fn a_name_that_is_too_long_is_cut_short_when_it_is_sent() {
    let name = "k".repeat(MOST_NAME_BYTES + 10);

    let bytes = encode_buzz(&name);

    assert_eq!(
        decode(&bytes),
        Some(Packet::Buzz("k".repeat(MOST_NAME_BYTES).as_str()))
    );
}

#[test]
fn a_name_is_never_cut_in_the_middle_of_a_letter() {
    // each of these letters is two bytes, so the last one does not fit whole and is left out
    let name = "é".repeat(MOST_NAME_BYTES);

    let bytes = encode_buzz(&name);

    let expected = "é".repeat(MOST_NAME_BYTES / 2);
    assert_eq!(decode(&bytes), Some(Packet::Buzz(expected.as_str())));
}

#[test]
fn a_buzz_with_no_name_is_still_a_buzz() {
    assert_eq!(decode(&buzz_with(b"")), Some(Packet::Buzz("")));
}

#[test]
fn a_buzz_with_a_name_that_is_not_text_is_dropped() {
    assert_eq!(decode(&buzz_with(&[0xff, 0xfe, 0xfd])), None);
}

#[test]
fn a_buzz_with_a_name_that_is_too_long_is_dropped() {
    let name = vec![b'k'; MOST_NAME_BYTES + 1];

    assert_eq!(decode(&buzz_with(&name)), None);
}

#[test]
fn a_buzz_with_control_characters_in_its_name_is_dropped() {
    assert_eq!(decode(&buzz_with(b"Kit\nchen")), None);
    assert_eq!(decode(&buzz_with(b"Kit\0chen")), None);
}

#[test]
fn a_buzz_is_not_taken_for_sound_or_the_end() {
    let bytes = encode_buzz("Kitchen");

    assert!(!matches!(decode(&bytes), Some(Packet::Sound(_))));
    assert_ne!(decode(&bytes), Some(Packet::End));
}
