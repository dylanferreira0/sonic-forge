//! Keys, and key estimation with the Krumhansl-Schmuckler algorithm.
//!
//! The algorithm: add up how long each of the twelve pitch classes sounds, then compare that
//! profile with the Krumhansl-Kessler probe-tone ratings for all 24 major and minor keys
//! (Krumhansl & Kessler, 1982) using the Pearson correlation. The best correlation is the
//! best-fitting key. Because relative keys (C major and A minor), and keys a fifth apart,
//! share most of their notes, the answer is returned as a full ranking with a confidence for
//! each key, never a single forced pick.

use crate::error::{Result, TheoryError};
use crate::interval::Interval;
use crate::note::{parse_name_prefix, Accidentals, Letter, NoteName, PitchClass};
use crate::scale::{Scale, ScaleKind};
use crate::timed::TimedNote;
use std::fmt;
use std::str::FromStr;

/// Major or minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Major,
    Minor,
}

/// A key such as C major or F# minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub tonic: NoteName,
    pub mode: Mode,
}

/// One possible key for a passage, with how well it fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyCandidate {
    pub key: Key,
    /// The Pearson correlation between the passage and the key's profile, -1 to 1.
    pub correlation: f64,
    /// 0 to 1: this key's share of the evidence. The confidences of all 24 keys add up to 1,
    /// so a passage that fits two keys about equally gives each about half. A passage with
    /// few different pitch classes is flattened further: two notes cannot settle a key.
    pub confidence: f64,
}

/// Krumhansl-Kessler probe-tone ratings (1982): how well each pitch class, counted up from
/// the tonic, completes a major or a minor key.
const MAJOR_PROFILE: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// How sharply correlation differences turn into confidence differences. The confidence of a
/// key is proportional to `exp(sharpness × correlation)`.
const SHARPNESS: f64 = 10.0;
/// A passage needs about this many different pitch classes (a full seven-note scale) to be
/// trusted at full sharpness. With fewer, the confidences are flattened in proportion: two
/// notes, or even one, cannot settle a key however well they happen to correlate.
const FULL_EVIDENCE_PITCH_CLASSES: f64 = 7.0;

impl Key {
    pub const fn new(tonic: NoteName, mode: Mode) -> Key {
        Key { tonic, mode }
    }

    /// Reads "C major", "F# minor", "Bb", "Am", "C#m", "a minor". A bare note name is major.
    pub fn parse(text: &str) -> Result<Key> {
        let (tonic, rest) = parse_name_prefix(text.trim())?;
        let mode = match rest.trim() {
            "" | "M" => Mode::Major,
            "m" => Mode::Minor,
            word => match word.to_lowercase().as_str() {
                "major" | "maj" => Mode::Major,
                "minor" | "min" => Mode::Minor,
                _ => return Err(TheoryError::parse("key", text, "expected \"major\" or \"minor\" after the tonic")),
            },
        };
        Ok(Key { tonic, mode })
    }

    /// The scale of the key (natural minor for minor keys).
    pub fn scale(&self) -> Scale {
        let kind = match self.mode {
            Mode::Major => ScaleKind::Major,
            Mode::Minor => ScaleKind::NaturalMinor,
        };
        Scale::new(self.tonic, kind)
    }

    /// Sharps (positive) or flats (negative) in the key signature: D major is 2, F major is -1.
    pub fn signature(&self) -> i8 {
        let letter_fifths: i32 = match self.tonic.letter {
            Letter::F => -1,
            Letter::C => 0,
            Letter::G => 1,
            Letter::D => 2,
            Letter::A => 3,
            Letter::E => 4,
            Letter::B => 5,
        };
        let major = letter_fifths + 7 * self.tonic.accidental as i32;
        (if self.mode == Mode::Minor { major - 3 } else { major }) as i8
    }

    /// The key with the same notes: A minor for C major and C major for A minor.
    pub fn relative(&self) -> Key {
        match self.mode {
            Mode::Major => Key { tonic: self.tonic.transpose(Interval::MAJOR_SIXTH), mode: Mode::Minor },
            Mode::Minor => Key { tonic: self.tonic.transpose(Interval::MINOR_THIRD), mode: Mode::Major },
        }
    }

    /// The key with the same tonic and the other mode.
    pub fn parallel(&self) -> Key {
        Key { tonic: self.tonic, mode: if self.mode == Mode::Major { Mode::Minor } else { Mode::Major } }
    }

    pub fn pitch_class(&self) -> PitchClass {
        self.tonic.pitch_class()
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.tonic, if self.mode == Mode::Major { "major" } else { "minor" })
    }
}

impl FromStr for Key {
    type Err = TheoryError;
    fn from_str(s: &str) -> Result<Key> {
        Key::parse(s)
    }
}

/// Total sounding time of each pitch class (index 0 = C). Notes with a zero, negative or
/// non-finite duration, or a pitch above 127, count for nothing.
pub fn pitch_class_histogram(notes: &[TimedNote]) -> [f64; 12] {
    let mut histogram = [0.0; 12];
    for note in notes {
        if note.pitch <= 127 && note.duration.is_finite() && note.duration > 0.0 {
            histogram[(note.pitch % 12) as usize] += note.duration;
        }
    }
    histogram
}

/// Estimate the key of a passage from notes weighted by their durations. Returns all 24
/// keys, best first, or an empty list when there is nothing to go on (no sounding notes, or
/// every pitch class equally present).
pub fn estimate_key(notes: &[TimedNote]) -> Vec<KeyCandidate> {
    estimate_key_from_histogram(&pitch_class_histogram(notes))
}

/// The same estimate from a ready-made pitch-class profile (index 0 = C). Negative and
/// non-finite entries count as zero.
pub fn estimate_key_from_histogram(histogram: &[f64; 12]) -> Vec<KeyCandidate> {
    let weights: Vec<f64> = histogram.iter().map(|&w| if w.is_finite() && w > 0.0 { w } else { 0.0 }).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let mean = total / 12.0;
    let spread: f64 = weights.iter().map(|w| (w - mean).powi(2)).sum::<f64>().sqrt();
    if spread <= total * 1e-12 {
        return Vec::new();
    }

    let mut candidates: Vec<KeyCandidate> = Vec::with_capacity(24);
    for tonic in 0..12 {
        for mode in [Mode::Major, Mode::Minor] {
            let profile = if mode == Mode::Major { &MAJOR_PROFILE } else { &MINOR_PROFILE };
            let rotated: Vec<f64> = (0..12).map(|pc| profile[(pc + 12 - tonic) % 12]).collect();
            let correlation = pearson(&weights, &rotated);
            let name = key_name(tonic as u8, mode);
            candidates.push(KeyCandidate { key: Key { tonic: name, mode }, correlation, confidence: 0.0 });
        }
    }

    // Sort by correlation, best first; equal fits (to 12 places) go to the lower tonic, major first.
    candidates.sort_by_key(|c| {
        let fit = (c.correlation * 1e12).round() as i64;
        (std::cmp::Reverse(fit), c.key.pitch_class().value(), c.key.mode == Mode::Minor)
    });

    // Pitch classes that sound for at least 1% of the total time count as evidence.
    let distinct = weights.iter().filter(|&&w| w > total * 0.01).count() as f64;
    let sharpness = SHARPNESS * (distinct / FULL_EVIDENCE_PITCH_CLASSES).min(1.0);
    let best = candidates[0].correlation;
    let denominator: f64 = candidates.iter().map(|c| (sharpness * (c.correlation - best)).exp()).sum();
    for candidate in &mut candidates {
        candidate.confidence = (sharpness * (candidate.correlation - best)).exp() / denominator;
    }
    candidates
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (mean_a, mean_b) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut covariance, mut variance_a, mut variance_b) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        covariance += (x - mean_a) * (y - mean_b);
        variance_a += (x - mean_a).powi(2);
        variance_b += (y - mean_b).powi(2);
    }
    covariance / (variance_a.sqrt() * variance_b.sqrt())
}

/// The conventional name for a key's tonic: major keys use C Db D Eb E F F# G Ab A Bb B, and
/// minor keys C C# D Eb E F F# G G# A Bb B, the spellings with the shorter key signatures.
fn key_name(pitch_class: u8, mode: Mode) -> NoteName {
    let pc = PitchClass::new(pitch_class as i32);
    let sharp = match mode {
        Mode::Major => matches!(pitch_class, 6),
        Mode::Minor => matches!(pitch_class, 1 | 6 | 8),
    };
    pc.name(if sharp { Accidentals::Sharps } else { Accidentals::Flats })
}
