//! Every file decodes back, sample for sample, through the test decoder (`tests/common/decoder.rs`, written separately).

mod common;

use common::*;
use sf_flac::{encode, FlacBits, FlacTags};

const LENGTHS: [usize; 5] = [1, 4095, 4096, 4097, 3 * 4096 + 17];
const RATES: [u32; 3] = [44_100, 48_000, 96_000];

fn matrix(bits: FlacBits, channels: usize) {
    for kind in SIGNALS {
        for n in LENGTHS {
            for rate in RATES {
                let what = format!("{kind:?}, {channels} ch, {n} samples, {rate} Hz, {} bit", bits_of(bits));
                let x = signals(kind, channels, n, rate, bits);
                let bytes = round_trip(&x, rate, bits, &what);
                let stream = parse(&bytes);
                assert_eq!(stream.frames.len(), n.div_ceil(BLOCK), "{what}: frame count");
                for f in &stream.frames {
                    match kind {
                        Signal::Silence => assert_eq!(f.first_subframe, 0, "{what}: silence is a CONSTANT subframe"),
                        // A frame of one sample is a constant; past that, uniform full-scale noise
                        // does not compress, and VERBATIM is the smallest way to store it.
                        Signal::Noise if channels != 2 && f.block > 1 => {
                            assert_eq!(f.first_subframe, 1, "{what}: white noise is a VERBATIM subframe")
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[test]
fn mono_16_bit_round_trips_exactly() {
    matrix(FlacBits::Sixteen, 1);
}

#[test]
fn stereo_16_bit_round_trips_exactly() {
    matrix(FlacBits::Sixteen, 2);
}

#[test]
fn six_channels_16_bit_round_trip_exactly() {
    matrix(FlacBits::Sixteen, 6);
}

#[test]
fn mono_24_bit_round_trips_exactly() {
    matrix(FlacBits::TwentyFour, 1);
}

#[test]
fn stereo_24_bit_round_trips_exactly() {
    matrix(FlacBits::TwentyFour, 2);
}

#[test]
fn six_channels_24_bit_round_trip_exactly() {
    matrix(FlacBits::TwentyFour, 6);
}

#[test]
fn every_channel_count_from_one_to_eight_round_trips() {
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        for channels in 1..=8 {
            let x: Vec<Vec<i32>> =
                (0..channels).map(|c| signal(SIGNALS[c % SIGNALS.len()], 2 * 4096 + 5, 48_000, bits, c)).collect();
            let bytes = round_trip(&x, 48_000, bits, &format!("{channels} channels, {} bit", bits_of(bits)));
            let stream = parse(&bytes);
            assert_eq!(stream.info.channels as usize, channels);
            for f in &stream.frames {
                if channels != 2 {
                    assert_eq!(f.assignment as usize, channels - 1, "independent channels");
                }
            }
        }
    }
}

/// Each of the four ways to store a stereo pair is chosen when it is the smallest, and all four
/// decode back exactly.
#[test]
fn each_stereo_decorrelation_is_chosen_when_it_is_smallest() {
    let n = 3 * 4096;
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let peak = f64::from(full_scale(bits).1);
        let sine: Vec<i32> = (0..n).map(|i| (0.5 * peak * (i as f64 * 0.01).sin()).round() as i32).collect();
        let mut rng = Rng::new(7);
        let small: Vec<i32> = (0..n).map(|_| (rng.next() % 401) as i32 - 200).collect();
        let loud: Vec<i32> = (0..n).map(|_| ((rng.unit() - 0.5) * peak) as i32).collect();
        let quiet_sine: Vec<i32> = sine.iter().map(|v| v / 64).collect();
        let cases: [(&str, Vec<i32>, Vec<i32>, u8); 4] = [
            // Unrelated: loud noise beside a quiet sine.
            ("independent", loud.clone(), quiet_sine.clone(), 1),
            // The right is the clean left plus a little noise: left and side are the cheapest.
            ("left/side", sine.clone(), sine.iter().zip(&small).map(|(a, b)| a - b).collect(), 8),
            // The mirror image.
            ("right/side", sine.iter().zip(&small).map(|(a, b)| a - b).collect(), sine.clone(), 9),
            // A clean centre with noise in opposite phase on the two sides: mid and side.
            (
                "mid/side",
                sine.iter().zip(&small).map(|(a, b)| a + b).collect(),
                sine.iter().zip(&small).map(|(a, b)| a - b).collect(),
                10,
            ),
        ];
        for (name, l, r, want) in cases {
            let what = format!("{name}, {} bit", bits_of(bits));
            let bytes = round_trip(&[l, r], 44_100, bits, &what);
            let stream = parse(&bytes);
            for f in &stream.frames {
                assert_eq!(f.assignment, want, "{what}: channel assignment of frame {}", f.number);
            }
        }
    }
}

#[test]
fn extremes_of_the_range_round_trip() {
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let (lo, hi) = full_scale(bits);
        // Full-scale steps between the two ends stress the side channel's extra bit and the
        // fixed predictors' largest residuals.
        let jumps: Vec<i32> = (0..5000).map(|i| if (i / 3) % 2 == 0 { hi } else { lo }).collect();
        let anti: Vec<i32> = jumps.iter().map(|&v| if v == hi { lo } else { hi }).collect();
        round_trip(&[jumps.clone(), anti.clone()], 48_000, bits, "opposite full-scale steps");
        round_trip(&[jumps.clone(), jumps.clone()], 48_000, bits, "identical full-scale steps");
        let mut rng = Rng::new(99);
        let spikes: Vec<i32> = (0..9000i32)
            .map(|i| {
                if i % 997 == 0 {
                    if rng.next().is_multiple_of(2) {
                        hi
                    } else {
                        lo
                    }
                } else {
                    i % 7
                }
            })
            .collect();
        round_trip(std::slice::from_ref(&spikes), 48_000, bits, "rare full-scale spikes in near silence");
        round_trip(&[vec![lo; 4097], vec![hi; 4097]], 48_000, bits, "constant at both ends");
    }
}

/// Samples whose low bits are all zero (16-bit audio stored as 24-bit) shrink with FLAC's
/// "wasted bits" and still round-trip.
#[test]
fn low_zero_bits_are_stored_as_wasted_bits() {
    let n = 2 * 4096;
    let x16 = signals(Signal::Sines, 2, n, 44_100, FlacBits::Sixteen);
    let x24: Vec<Vec<i32>> = x16.iter().map(|c| c.iter().map(|v| v << 8).collect()).collect();
    let small = round_trip(&x16, 44_100, FlacBits::Sixteen, "16-bit sines");
    let padded = round_trip(&x24, 44_100, FlacBits::TwentyFour, "the same sines shifted into 24 bits");
    assert!(
        padded.len() < small.len() + small.len() / 50,
        "24-bit copy of 16-bit audio: {} bytes against {} for the 16-bit file",
        padded.len(),
        small.len()
    );
}

#[test]
fn unusual_sample_rates_round_trip() {
    // 12345 Hz goes in the frame header in Hz, 50 kHz in kHz, 300 kHz in tens of Hz, and
    // 655349 Hz (too fine for any of those) only in STREAMINFO.
    for (rate, code) in [
        (1u32, 13u8),
        (8000, 4),
        (12_345, 13),
        (22_050, 6),
        (32_000, 8),
        (50_000, 12),
        (88_200, 1),
        (192_000, 3),
        (300_000, 14),
        (655_349, 0),
        (655_350, 14),
    ] {
        let x = signals(Signal::Sines, 1, 4097, 48_000, FlacBits::Sixteen);
        let bytes = round_trip(&x, rate, FlacBits::Sixteen, &format!("{rate} Hz"));
        let stream = parse(&bytes);
        assert_eq!(stream.info.rate, rate);
        for f in &stream.frames {
            assert_eq!(f.rate_code, code, "{rate} Hz: the frame header's rate code");
            if code != 0 {
                assert_eq!(f.header_rate, Some(rate), "{rate} Hz: the rate the frame header states");
            }
        }
    }
}

#[test]
fn an_empty_stream_is_a_valid_file_with_no_frames() {
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let bytes = encode(&[Vec::new(), Vec::new()], 48_000, bits, &FlacTags::default()).unwrap();
        let stream = parse(&bytes);
        assert!(stream.frames.is_empty());
        assert_eq!(stream.info.total, 0);
        let (_, channels, got) = decode_ints(&bytes, bits);
        assert_eq!(channels, 2);
        assert!(got.iter().all(Vec::is_empty));
    }
}
