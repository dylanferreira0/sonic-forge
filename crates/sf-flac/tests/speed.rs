//! How long a 10-minute stereo 24-bit 48 kHz song takes. The target (under 10 s in a release
//! build on the machine it runs on) is reported, not asserted. A debug build times 20 seconds of it instead.
//! Run `cargo test -p sf-flac --release --test speed -- --nocapture` for the number.

mod common;

use std::time::Instant;

use common::*;
use sf_flac::{encode, quantize, FlacBits, FlacTags};

#[test]
fn a_ten_minute_song_encodes_quickly_and_exactly() {
    let seconds = if cfg!(debug_assertions) { 20.0 } else { 600.0 };
    let rate = 48_000;
    let song = song(seconds, rate, 2026);
    let start = Instant::now();
    let ints = quantize(&song, FlacBits::TwentyFour, 1).unwrap();
    let quantized = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let bytes = encode(&ints, rate, FlacBits::TwentyFour, &FlacTags::default()).unwrap();
    let encoded = start.elapsed().as_secs_f64();
    let pcm = ints[0].len() * 2 * 3;
    println!(
        "{} build: {seconds} s of stereo 24-bit 48 kHz: quantize {quantized:.2} s, encode {encoded:.2} s, total {:.2} s; {} bytes, {:.1}% of PCM",
        if cfg!(debug_assertions) { "debug" } else { "release" },
        quantized + encoded,
        bytes.len(),
        100.0 * bytes.len() as f64 / pcm as f64
    );
    let (_, _, got) = decode_ints(&bytes, FlacBits::TwentyFour);
    assert!(got == ints, "the whole song decodes back sample for sample");
}
