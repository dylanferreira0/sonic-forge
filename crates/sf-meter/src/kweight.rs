//! Biquad filters: the two K-weighting stages of ITU-R BS.1770 and octave band-pass filters.
//!
//! Coefficients are derived from the analogue prototypes with the bilinear transform, so they are
//! correct at any sample rate (the standard only tabulates 48 kHz). Written from the public
//! description of the standard; at 48 kHz the result matches the standard's table.

use std::f64::consts::PI;

/// Normalised biquad coefficients (a0 = 1): `b` feed-forward, `a` holds a1 and a2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Biquad {
    pub b: [f64; 3],
    pub a: [f64; 2],
}

/// Stage 1: the "head" high shelf (about +4 dB above 2 kHz).
pub fn stage1(fs: f64) -> Biquad {
    let f0 = 1681.974450955533;
    let gain_db = 3.999843853973347;
    let q = 0.7071752369554196;
    let k = (PI * f0 / fs).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    }
}

/// Stage 2: the RLB high-pass (about 38 Hz).
pub fn stage2(fs: f64) -> Biquad {
    let f0 = 38.13547087602444;
    let q = 0.5003270373238773;
    let k = (PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0] }
}

/// Constant 0 dB peak-gain band-pass (RBJ cookbook form) with the given centre and Q.
pub fn bandpass(fs: f64, centre: f64, q: f64) -> Biquad {
    let w0 = 2.0 * PI * centre / fs;
    let alpha = w0.sin() / (2.0 * q);
    let a0 = 1.0 + alpha;
    Biquad { b: [alpha / a0, 0.0, -alpha / a0], a: [-2.0 * w0.cos() / a0, (1.0 - alpha) / a0] }
}

/// A running biquad (transposed direct form II).
#[derive(Debug, Clone, Copy)]
pub struct Filter {
    c: Biquad,
    z1: f64,
    z2: f64,
}

impl Filter {
    pub fn new(c: Biquad) -> Self {
        Self { c, z1: 0.0, z2: 0.0 }
    }
    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        let y = self.c.b[0] * x + self.z1;
        self.z1 = self.c.b[1] * x - self.c.a[0] * y + self.z2;
        self.z2 = self.c.b[2] * x - self.c.a[1] * y;
        y
    }
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}
