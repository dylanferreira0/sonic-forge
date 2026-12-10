//! 4x oversampled peak detector (true peak, per BS.1770 Annex 2 in spirit). Public so the offline
//! mix layers (`sf-mixmeter`) measure true peak with the same interpolator as the live meter.
//!
//! A 96-tap Kaiser-windowed sinc, split into 4 polyphase branches of 24 taps. No allocation:
//! everything lives in fixed arrays.

use std::f64::consts::PI;

const PHASES: usize = 4;
const PER_PHASE: usize = 24;
const TAPS: usize = PHASES * PER_PHASE;
const KAISER_BETA: f64 = 5.0;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k as f64 * k as f64);
        sum += term;
        if term < 1e-18 * sum {
            break;
        }
    }
    sum
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

#[derive(Debug, Clone)]
pub struct TruePeak {
    taps: [[f64; PER_PHASE]; PHASES],
    /// History stored twice so the newest PER_PHASE samples are always contiguous.
    hist: [f64; 2 * PER_PHASE],
    pos: usize,
    peak: f64,
}

impl TruePeak {
    pub fn new() -> Self {
        let centre = (TAPS / 2) as f64;
        let norm = bessel_i0(KAISER_BETA);
        let mut taps = [[0.0; PER_PHASE]; PHASES];
        for i in 0..TAPS {
            let r = (i as f64 - centre) / centre;
            let w = if r.abs() >= 1.0 { 0.0 } else { bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / norm };
            taps[i % PHASES][i / PHASES] = sinc((i as f64 - centre) / PHASES as f64) * w;
        }
        Self { taps, hist: [0.0; 2 * PER_PHASE], pos: 0, peak: 0.0 }
    }

    #[inline]
    pub fn push(&mut self, x: f64) {
        // Newest sample goes at the lowest index of the window [pos, pos + PER_PHASE).
        self.pos = if self.pos == 0 { PER_PHASE - 1 } else { self.pos - 1 };
        self.hist[self.pos] = x;
        self.hist[self.pos + PER_PHASE] = x;
        let window = &self.hist[self.pos..self.pos + PER_PHASE];
        for phase in &self.taps {
            let mut acc = 0.0;
            for k in 0..PER_PHASE {
                acc += phase[k] * window[k];
            }
            let a = acc.abs();
            if a > self.peak {
                self.peak = a;
            }
        }
    }

    pub fn peak(&self) -> f64 {
        self.peak
    }

    /// The peak since the last call (or since `new`), then starts a new one. The history is
    /// kept, so reading peaks per block does not change what is measured.
    pub fn take_peak(&mut self) -> f64 {
        std::mem::take(&mut self.peak)
    }

    pub fn reset(&mut self) {
        self.hist = [0.0; 2 * PER_PHASE];
        self.pos = 0;
        self.peak = 0.0;
    }
}

impl Default for TruePeak {
    fn default() -> Self {
        Self::new()
    }
}
