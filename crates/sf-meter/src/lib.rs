//! Deterministic audio measurements in pure Rust: loudness, true peak, stereo and spectrum.
//!
//! * Loudness per ITU-R BS.1770 (K-weighting, 400 ms momentary, 3 s short-term, gated
//!   integrated) in LUFS, and loudness range per EBU Tech 3342.
//! * True peak (4x oversampled, dBTP) and sample peak (dBFS).
//! * RMS, crest factor, stereo correlation and width, a dynamic-range estimate.
//! * A 10-band octave spectrum balance.
//!
//! Use [`measure`] for a finished buffer, or feed blocks to a [`Meter`]. `Meter::new` allocates;
//! `process` and all the scalar readers never do, so a `Meter` can live on the audio thread.
//! Anything that would be minus infinity is reported as [`FLOOR_DB`] so results stay finite and
//! serialisable.

mod hist;
pub mod kweight;
pub mod truepeak;

use hist::{lufs_from_energy, Histogram};
use kweight::{Biquad, Filter};
use serde::{Deserialize, Serialize};
use truepeak::TruePeak;

/// Reported instead of minus infinity (silence, or not enough audio yet).
pub const FLOOR_DB: f64 = -120.0;

/// Octave band centres in Hz.
pub const BAND_CENTRES: [f64; 10] = [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

const SUB_PER_MOMENTARY: usize = 4; // 4 x 100 ms = 400 ms
const SUB_PER_SHORT: usize = 30; // 30 x 100 ms = 3 s

/// One octave band of the spectrum balance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub center_hz: f64,
    /// RMS level of the (L+R)/2 signal inside the band, dBFS.
    pub level_db: f64,
    /// This band's fraction of the total band energy (all bands sum to 1; 0 for silence).
    pub share: f64,
}

/// Everything the meter knows, in one serialisable value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub sample_rate: u32,
    pub duration_s: f64,
    /// Gated programme loudness (BS.1770-4), LUFS.
    pub integrated_lufs: f64,
    /// Loudness of the last 3 s (or all audio so far if shorter), LUFS.
    pub short_term_lufs: f64,
    pub short_term_max_lufs: f64,
    /// Loudness of the last 400 ms (or all audio so far if shorter), LUFS.
    pub momentary_lufs: f64,
    pub momentary_max_lufs: f64,
    /// Loudness range (EBU Tech 3342), LU.
    pub loudness_range_lu: f64,
    pub true_peak_dbtp: f64,
    pub sample_peak_dbfs: f64,
    /// RMS of both channels together, dBFS.
    pub rms_dbfs: f64,
    /// Sample peak minus RMS, dB.
    pub crest_factor_db: f64,
    /// Dynamic-range estimate: peak-to-loudness ratio (true peak minus integrated loudness), dB.
    pub dynamic_range_db: f64,
    /// Pearson correlation of left and right, -1 to 1 (0 for silence).
    pub correlation: f64,
    /// Side / (mid + side) by RMS: 0 for mono, 0.5 for uncorrelated equal channels, 1 for out of phase.
    pub width: f64,
    pub spectrum: Vec<Band>,
}

fn db_amp(a: f64) -> f64 {
    if a <= 1e-6 {
        FLOOR_DB
    } else {
        (20.0 * a.log10()).max(FLOOR_DB)
    }
}

fn db_pow(p: f64) -> f64 {
    if p <= 1e-12 {
        FLOOR_DB
    } else {
        (10.0 * p.log10()).max(FLOOR_DB)
    }
}

/// Streaming meter. Feed it blocks of any size; read the current values at any time.
pub struct Meter {
    sample_rate: u32,
    // K-weighting, per channel.
    k: [[Filter; 2]; 2],
    sub_len: usize,
    sub_fill: usize,
    sub_acc: f64,
    ring: [f64; SUB_PER_SHORT],
    subs_done: u64,
    gate: Histogram,
    lra: Histogram,
    momentary_max: f64,
    short_max: f64,
    // Peaks and levels.
    true_peak: [TruePeak; 2],
    sample_peak: f64,
    samples: u64,
    sum_ll: f64,
    sum_rr: f64,
    sum_lr: f64,
    // Spectrum.
    bands: [[Filter; 2]; 10],
    band_active: [bool; 10],
    band_energy: [f64; 10],
}

impl Meter {
    pub fn new(sample_rate: u32) -> Self {
        let fs = sample_rate as f64;
        let chain = || [Filter::new(kweight::stage1(fs)), Filter::new(kweight::stage2(fs))];
        let silent = Biquad { b: [0.0; 3], a: [0.0; 2] };
        let mut bands = [[Filter::new(silent); 2]; 10];
        let mut band_active = [false; 10];
        for (i, &c) in BAND_CENTRES.iter().enumerate() {
            if c < 0.45 * fs {
                let bp = kweight::bandpass(fs, c, std::f64::consts::SQRT_2);
                bands[i] = [Filter::new(bp), Filter::new(bp)];
                band_active[i] = true;
            }
        }
        Self {
            sample_rate,
            k: [chain(), chain()],
            sub_len: ((fs * 0.1).round() as usize).max(1),
            sub_fill: 0,
            sub_acc: 0.0,
            ring: [0.0; SUB_PER_SHORT],
            subs_done: 0,
            gate: Histogram::new(),
            lra: Histogram::new(),
            momentary_max: FLOOR_DB,
            short_max: FLOOR_DB,
            true_peak: [TruePeak::new(), TruePeak::new()],
            sample_peak: 0.0,
            samples: 0,
            sum_ll: 0.0,
            sum_rr: 0.0,
            sum_lr: 0.0,
            bands,
            band_active,
            band_energy: [0.0; 10],
        }
    }

    /// Forget everything measured so far. Does not allocate.
    pub fn reset(&mut self) {
        for ch in self.k.iter_mut() {
            for f in ch.iter_mut() {
                f.reset();
            }
        }
        for b in self.bands.iter_mut() {
            b[0].reset();
            b[1].reset();
        }
        self.true_peak[0].reset();
        self.true_peak[1].reset();
        self.gate.clear();
        self.lra.clear();
        self.sub_fill = 0;
        self.sub_acc = 0.0;
        self.ring = [0.0; SUB_PER_SHORT];
        self.subs_done = 0;
        self.momentary_max = FLOOR_DB;
        self.short_max = FLOOR_DB;
        self.sample_peak = 0.0;
        self.samples = 0;
        self.sum_ll = 0.0;
        self.sum_rr = 0.0;
        self.sum_lr = 0.0;
        self.band_energy = [0.0; 10];
    }

    /// Feed a block. If the slices differ in length the shorter one decides.
    pub fn process(&mut self, left: &[f32], right: &[f32]) {
        for (&l, &r) in left.iter().zip(right.iter()) {
            let (l, r) = (l as f64, r as f64);
            let l = if l.is_finite() { l } else { 0.0 };
            let r = if r.is_finite() { r } else { 0.0 };

            // Loudness.
            let mut z = 0.0;
            for (ch, x) in [l, r].into_iter().enumerate() {
                let s1 = self.k[ch][0].tick(x);
                let y = self.k[ch][1].tick(s1);
                z += y * y;
            }
            self.sub_acc += z;
            self.sub_fill += 1;
            if self.sub_fill == self.sub_len {
                let z_sub = self.sub_acc / self.sub_len as f64;
                self.sub_fill = 0;
                self.sub_acc = 0.0;
                self.finish_sub_block(z_sub);
            }

            // Peaks.
            self.sample_peak = self.sample_peak.max(l.abs()).max(r.abs());
            self.true_peak[0].push(l);
            self.true_peak[1].push(r);

            // Levels and stereo.
            self.samples += 1;
            self.sum_ll += l * l;
            self.sum_rr += r * r;
            self.sum_lr += l * r;

            // Spectrum on the mono sum.
            let m = 0.5 * (l + r);
            for i in 0..10 {
                if self.band_active[i] {
                    let s1 = self.bands[i][0].tick(m);
                    let y = self.bands[i][1].tick(s1);
                    self.band_energy[i] += y * y;
                }
            }
        }
    }

    fn finish_sub_block(&mut self, z_sub: f64) {
        self.ring[(self.subs_done % SUB_PER_SHORT as u64) as usize] = z_sub;
        self.subs_done += 1;
        if self.subs_done >= SUB_PER_MOMENTARY as u64 {
            let z = self.window_mean(SUB_PER_MOMENTARY);
            let l = lufs_from_energy(z);
            self.gate.add(l, z);
            self.momentary_max = self.momentary_max.max(l);
        }
        if self.subs_done >= SUB_PER_SHORT as u64 {
            let z = self.window_mean(SUB_PER_SHORT);
            let l = lufs_from_energy(z);
            self.lra.add(l, z);
            self.short_max = self.short_max.max(l);
        }
    }

    /// Mean energy of the last `want` completed sub-blocks (fewer if not that many exist yet).
    fn window_mean(&self, want: usize) -> f64 {
        let n = (self.subs_done as usize).min(want);
        if n == 0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for j in 0..n {
            let idx = ((self.subs_done - 1 - j as u64) % SUB_PER_SHORT as u64) as usize;
            sum += self.ring[idx];
        }
        sum / n as f64
    }

    pub fn momentary_lufs(&self) -> f64 {
        lufs_from_energy(self.window_mean(SUB_PER_MOMENTARY))
    }
    pub fn momentary_max_lufs(&self) -> f64 {
        self.momentary_max
    }
    pub fn short_term_lufs(&self) -> f64 {
        lufs_from_energy(self.window_mean(SUB_PER_SHORT))
    }
    pub fn short_term_max_lufs(&self) -> f64 {
        self.short_max
    }
    /// Gated integrated loudness so far (absolute gate -70 LUFS, relative gate -10 LU).
    pub fn integrated_lufs(&self) -> f64 {
        self.gate.gated_mean(-10.0).unwrap_or(FLOOR_DB)
    }
    pub fn loudness_range_lu(&self) -> f64 {
        self.lra.range()
    }
    pub fn sample_peak_dbfs(&self) -> f64 {
        db_amp(self.sample_peak)
    }
    pub fn true_peak_dbtp(&self) -> f64 {
        // The interpolator is a delayed, filtered copy; never report below the sample peak.
        db_amp(self.true_peak[0].peak().max(self.true_peak[1].peak()).max(self.sample_peak))
    }
    pub fn rms_dbfs(&self) -> f64 {
        if self.samples == 0 {
            return FLOOR_DB;
        }
        db_pow((self.sum_ll + self.sum_rr) / (2.0 * self.samples as f64))
    }
    pub fn crest_factor_db(&self) -> f64 {
        let rms = self.rms_dbfs();
        if rms <= FLOOR_DB {
            0.0
        } else {
            self.sample_peak_dbfs() - rms
        }
    }
    pub fn dynamic_range_db(&self) -> f64 {
        let i = self.integrated_lufs();
        if i <= FLOOR_DB {
            0.0
        } else {
            self.true_peak_dbtp() - i
        }
    }
    pub fn correlation(&self) -> f64 {
        let d = (self.sum_ll * self.sum_rr).sqrt();
        if d <= 1e-18 {
            0.0
        } else {
            (self.sum_lr / d).clamp(-1.0, 1.0)
        }
    }
    pub fn width(&self) -> f64 {
        let mid = ((self.sum_ll + self.sum_rr + 2.0 * self.sum_lr) / 4.0).max(0.0).sqrt();
        let side = ((self.sum_ll + self.sum_rr - 2.0 * self.sum_lr) / 4.0).max(0.0).sqrt();
        if mid + side <= 1e-12 {
            0.0
        } else {
            side / (mid + side)
        }
    }
    /// Per-band RMS level in dBFS, lowest band first. Does not allocate.
    pub fn spectrum_db(&self) -> [f64; 10] {
        let mut out = [FLOOR_DB; 10];
        if self.samples > 0 {
            for (level, energy) in out.iter_mut().zip(self.band_energy.iter()) {
                *level = db_pow(energy / self.samples as f64);
            }
        }
        out
    }
    /// Per-band share of the total band energy. Does not allocate.
    pub fn spectrum_share(&self) -> [f64; 10] {
        let total: f64 = self.band_energy.iter().sum();
        let mut out = [0.0; 10];
        if total > 1e-18 {
            for (share, energy) in out.iter_mut().zip(self.band_energy.iter()) {
                *share = energy / total;
            }
        }
        out
    }

    /// Snapshot of every measurement. Allocates (the spectrum vector); not for the audio thread.
    pub fn report(&self) -> Report {
        let db = self.spectrum_db();
        let share = self.spectrum_share();
        Report {
            sample_rate: self.sample_rate,
            duration_s: self.samples as f64 / self.sample_rate as f64,
            integrated_lufs: self.integrated_lufs(),
            short_term_lufs: self.short_term_lufs(),
            short_term_max_lufs: self.short_term_max_lufs().max(self.short_term_lufs()),
            momentary_lufs: self.momentary_lufs(),
            momentary_max_lufs: self.momentary_max_lufs().max(self.momentary_lufs()),
            loudness_range_lu: self.loudness_range_lu(),
            true_peak_dbtp: self.true_peak_dbtp(),
            sample_peak_dbfs: self.sample_peak_dbfs(),
            rms_dbfs: self.rms_dbfs(),
            crest_factor_db: self.crest_factor_db(),
            dynamic_range_db: self.dynamic_range_db(),
            correlation: self.correlation(),
            width: self.width(),
            spectrum: (0..10).map(|i| Band { center_hz: BAND_CENTRES[i], level_db: db[i], share: share[i] }).collect(),
        }
    }
}

/// Measure a finished stereo buffer in one call. For mono, pass the same slice twice.
pub fn measure(left: &[f32], right: &[f32], sample_rate: u32) -> Report {
    let mut m = Meter::new(sample_rate);
    m.process(left, right);
    m.report()
}

// The README's code examples, compiled as tests.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
