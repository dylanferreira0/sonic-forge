//! Floats to integers: exact at 24 bits, TPDF-dithered at 16.

mod common;

use sf_flac::{quantize, FlacBits, FlacError};

const SEEDS: [u64; 5] = [0, 1, 42, 0xDEAD_BEEF, u64::MAX];

#[test]
fn values_on_the_24_bit_grid_come_out_exactly() {
    let mut ks: Vec<i32> = vec![-(1 << 23), -(1 << 23) + 1, -12_345, -1, 0, 1, 2, 777, (1 << 22) + 3, (1 << 23) - 1];
    let mut rng = common::Rng::new(5);
    ks.extend((0..10_000).map(|_| (rng.next() % (1 << 24)) as i32 - (1 << 23)));
    let x: Vec<f32> = ks.iter().map(|&k| k as f32 / 8_388_608.0).collect();
    for seed in SEEDS {
        let q = quantize(std::slice::from_ref(&x), FlacBits::TwentyFour, seed).unwrap();
        assert_eq!(q, vec![ks.clone()], "24-bit is exact and has no dither (seed {seed})");
    }
}

#[test]
fn twenty_four_bit_rounds_to_the_nearest_step() {
    let step = 1.0 / 8_388_608.0f64;
    let x: Vec<f32> = [0.4, 0.6, -0.4, -0.6, 10.3].iter().map(|f| (f * step) as f32).collect();
    let q = quantize(&[x], FlacBits::TwentyFour, 0).unwrap();
    assert_eq!(q[0], [0, 1, 0, -1, 10]);
}

#[test]
fn values_past_full_scale_are_clamped() {
    let x = vec![1.0f32, 2.0, f32::MAX, -1.0, -2.0, f32::MIN, 0.999_999_9];
    let q = quantize(std::slice::from_ref(&x), FlacBits::TwentyFour, 0).unwrap();
    assert_eq!(q[0], [(1 << 23) - 1, (1 << 23) - 1, (1 << 23) - 1, -(1 << 23), -(1 << 23), -(1 << 23), (1 << 23) - 1]);
    for seed in SEEDS {
        let q = quantize(std::slice::from_ref(&x), FlacBits::Sixteen, seed).unwrap();
        let q = &q[0];
        assert_eq!(&q[..3], [32_767, 32_767, 32_767], "seed {seed}");
        // -1.0 is exactly the lowest step; dither may lift it by one.
        assert!((-32_768..=-32_767).contains(&q[3]), "seed {seed}: {}", q[3]);
        assert_eq!(&q[4..6], [-32_768, -32_768], "seed {seed}");
        assert!((32_766..=32_767).contains(&q[6]), "seed {seed}: {}", q[6]);
    }
}

fn test_tone(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.25 * (i as f64 * 0.013).sin()) as f32).collect()
}

#[test]
fn sixteen_bit_dither_is_deterministic_for_a_seed_and_differs_between_seeds() {
    let x = vec![test_tone(20_000), test_tone(20_000)];
    for seed in SEEDS {
        let a = quantize(&x, FlacBits::Sixteen, seed).unwrap();
        let b = quantize(&x, FlacBits::Sixteen, seed).unwrap();
        assert_eq!(a, b, "seed {seed} gives the same samples twice");
        let other = quantize(&x, FlacBits::Sixteen, seed.wrapping_add(1)).unwrap();
        let differ = a[0].iter().zip(&other[0]).filter(|(p, q)| p != q).count();
        assert!(differ > 5_000, "seeds {seed} and {} differ in only {differ} of 20000 samples", seed.wrapping_add(1));
        // The two channels carry the same signal but get their own dither.
        let between = a[0].iter().zip(&a[1]).filter(|(p, q)| p != q).count();
        assert!(between > 5_000, "seed {seed}: the channels' dither differs in only {between} samples");
    }
}

#[test]
fn dither_on_silence_stays_within_one_step() {
    let silence = vec![vec![0.0f32; 48_000]; 2];
    for seed in SEEDS {
        let q = quantize(&silence, FlacBits::Sixteen, seed).unwrap();
        assert_eq!(q.iter().map(Vec::len).collect::<Vec<_>>(), [48_000, 48_000], "seed {seed}: two channels of 48000");
        for c in &q {
            assert!(c.iter().all(|v| (-1..=1).contains(v)), "seed {seed}: dither past one step");
            let nonzero = c.iter().filter(|&&v| v != 0).count();
            // TPDF of ±1 step rounds to ±1 an eighth of the time each: about a quarter overall.
            assert!((8_000..16_000).contains(&nonzero), "seed {seed}: {nonzero} of 48000 samples dithered off zero");
            let mean = c.iter().map(|&v| f64::from(v)).sum::<f64>() / c.len() as f64;
            assert!(mean.abs() < 0.02, "seed {seed}: the dither's mean is {mean}");
        }
    }
}

/// TPDF dither makes the error's mean independent of the signal. A slow -60 dBFS sine (about 33
/// steps high) visits every position between two steps; undithered rounding would leave a mean
/// error of up to half a step at each, depending on where the signal sits. Grouped by that
/// position, the dithered error must average under 0.1 step everywhere.
#[test]
fn a_quiet_slow_sine_has_no_error_bias() {
    let n = 96_000;
    let amp = 10f64.powf(-60.0 / 20.0);
    let x: Vec<f32> =
        (0..n).map(|i| (amp * (std::f64::consts::TAU * 3.0 * i as f64 / 48_000.0).sin()) as f32).collect();
    for seed in SEEDS {
        let q = quantize(std::slice::from_ref(&x), FlacBits::Sixteen, seed).unwrap();
        let mut sums = [0.0f64; 10];
        let mut counts = [0usize; 10];
        let mut total = 0.0;
        for (v, &d) in x.iter().zip(&q[0]) {
            let exact = f64::from(*v) * 32_768.0;
            let err = f64::from(d) - exact;
            total += err;
            let bin = ((exact - exact.floor()) * 10.0) as usize;
            sums[bin] += err;
            counts[bin] += 1;
        }
        let mean = total / n as f64;
        assert!(mean.abs() < 0.1, "seed {seed}: the mean error is {mean} steps");
        for b in 0..10 {
            let m = sums[b] / counts[b] as f64;
            assert!(
                m.abs() < 0.1,
                "seed {seed}: signal {:.1}..{:.1} of the way between steps averages {m:+.3} steps of error",
                b as f64 / 10.0,
                (b + 1) as f64 / 10.0
            );
        }
    }
}

#[test]
fn a_nan_or_infinity_is_an_error_naming_where_it_is() {
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let mut x = vec![vec![0.1f32; 10], vec![0.2f32; 10]];
        x[1][5] = f32::NAN;
        assert_eq!(quantize(&x, bits, 0), Err(FlacError::NotFinite { channel: 1, index: 5 }));
        x[1][5] = 0.0;
        x[0][9] = f32::INFINITY;
        assert_eq!(quantize(&x, bits, 0), Err(FlacError::NotFinite { channel: 0, index: 9 }));
        x[0][9] = f32::NEG_INFINITY;
        assert_eq!(quantize(&x, bits, 0), Err(FlacError::NotFinite { channel: 0, index: 9 }));
    }
}

#[test]
fn quantize_keeps_the_shape_of_its_input() {
    let x = vec![vec![0.0f32; 3], vec![0.5f32; 3]];
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let q = quantize(&x, bits, 9).unwrap();
        assert_eq!(q.len(), 2);
        assert!(q.iter().all(|c| c.len() == 3));
    }
    assert_eq!(quantize(&[], FlacBits::Sixteen, 0), Ok(Vec::new()));
}
