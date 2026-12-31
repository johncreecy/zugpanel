// The sound of the buzzer, which is made in code, and how much of it is given to the speaker

use std::time::Duration;

use zugpanel_intercom::{BUZZ_EVERY, BUZZ_HEAD_START, buzz_sound, pieces_to_play};

const LOUDNESS: i16 = 12_000;
const BYTES_PER_WAVE: usize = 200;

fn samples(sound: &[u8]) -> Vec<i16> {
    let mut samples = Vec::new();
    // as_chunks gives the pairs of bytes, and the bytes left over that make no pair, there are none here
    for pair in sound.as_chunks::<2>().0 {
        samples.push(i16::from_le_bytes(*pair));
    }
    samples
}

#[test]
fn a_piece_of_the_buzzer_is_100_milliseconds_of_16_bit_mono_sound() {
    // 16000 samples a second, 2 bytes each, for a tenth of a second
    assert_eq!(buzz_sound().len(), 3_200);
    assert_eq!(BUZZ_EVERY, Duration::from_millis(100));
}

#[test]
fn the_buzzer_is_a_square_wave_of_160_hertz() {
    let samples = samples(&buzz_sound());

    // a wave is 100 samples, loud for 50 and then quiet for 50
    for wave in samples.chunks(100) {
        let (loud, quiet) = wave.split_at(50);
        assert!(loud.iter().all(|sample| *sample == LOUDNESS));
        assert!(quiet.iter().all(|sample| *sample == -LOUDNESS));
    }
    // 1600 samples of 100 is 16 waves in a tenth of a second, which is 160 a second
    assert_eq!(samples.len() / 100, 16);
}

#[test]
fn pieces_of_the_buzzer_join_up_because_each_one_is_whole_waves() {
    let sound = buzz_sound();

    // every wave is the same as the first, so a piece after a piece carries on where the last one ended
    let first_wave = sound.get(..BYTES_PER_WAVE).unwrap_or_default();
    for wave in sound.chunks(BYTES_PER_WAVE) {
        assert_eq!(wave, first_wave);
    }
    assert_eq!(sound.len() % BYTES_PER_WAVE, 0);
}

#[test]
fn the_buzzer_is_not_the_loudest_sound_the_speaker_can_make() {
    let loudest = samples(&buzz_sound())
        .iter()
        .map(|sample| i32::from(*sample).abs())
        .max()
        .unwrap_or(0);

    // below half of what a 16 bit sample can hold, a small speaker is not driven as hard as it goes
    assert!(loudest > 0);
    assert!(loudest < i32::from(i16::MAX) / 2);
}

#[test]
fn the_first_buzz_gives_the_speaker_its_head_start_at_once() {
    // 200 milliseconds of sound ahead, in pieces of 100
    assert_eq!(BUZZ_HEAD_START, Duration::from_millis(200));
    assert_eq!(pieces_to_play(Duration::ZERO, 0), 2);
}

#[test]
fn every_100_milliseconds_one_more_piece_keeps_the_head_start() {
    assert_eq!(pieces_to_play(Duration::from_millis(100), 2), 1);
    assert_eq!(pieces_to_play(Duration::from_millis(200), 3), 1);
}

#[test]
fn a_buzz_that_comes_early_gives_nothing_more_than_the_head_start() {
    assert_eq!(pieces_to_play(Duration::from_millis(50), 2), 0);
    assert_eq!(pieces_to_play(Duration::from_millis(99), 2), 0);
}

#[test]
fn a_buzz_that_comes_late_makes_up_for_it_at_once() {
    // nothing came for 600 milliseconds, the speaker was given 2 pieces, and 10 are due (800 plus the head start)
    assert_eq!(pieces_to_play(Duration::from_millis(800), 2), 8);
}

#[test]
fn the_sound_never_gets_further_ahead_than_it_was_asked_for() {
    assert_eq!(pieces_to_play(Duration::ZERO, 5), 0);
    assert_eq!(pieces_to_play(Duration::from_millis(300), 100), 0);
}
