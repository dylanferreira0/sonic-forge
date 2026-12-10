//! From a sung pitch to a note an instrument can play.
//!
//! A voice does not land on the twelve semitones the way a keyboard does. These rules decide
//! which note a sung pitch (a fractional MIDI number: 60.3 is 30 cents sharp of middle C) was
//! meant to be, using what the song already says:
//!
//! * [`snap_to_key`]: a pitch nearest an out-of-key note is moved to the key note it leans
//!   towards, unless it was sung close enough to the out-of-key note to have been meant.
//! * [`chord_tone_choice`]: a pitch about halfway between two notes goes to the one in the chord.
//! * [`estimate_tuning`]: how far a whole take sits from the A440 grid (a singer who is a third
//!   of a semitone flat throughout is in tune with himself, just not with the piano).
//! * [`estimate_swing`]: how much a song's off-beats are delayed, so quantising a sung part can
//!   follow the same feel.
//!
//! The thresholds are parameters: what they should be depends on the singer, and the caller
//! measures them (`sf-pitch`'s sung-melody benchmark does).

use crate::error::{Result, TheoryError};
use crate::key::{Key, Mode};
use crate::note::PitchClass;

/// Cents closer than this count as equal, so 66.2 is exactly 20 cents above 66.
const CENTS_EPSILON: f64 = 1e-6;

impl Key {
    /// Whether a melody in this key can use `pitch_class` without it being foreign: the key's
    /// scale, and in a minor key also the raised seventh (the leading tone of the V chord,
    /// which minor-key music uses all the time).
    pub fn admits(&self, pitch_class: PitchClass) -> bool {
        if self.scale().contains(pitch_class) {
            return true;
        }
        self.mode == Mode::Minor && pitch_class == self.pitch_class().transpose(11)
    }
}

/// What [`snap_to_key`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapKind {
    /// The nearest semitone was already in the key.
    InKey,
    /// The nearest semitone is out of the key, but it was sung close enough to be meant.
    KeptOutOfKey,
    /// The nearest semitone (`from`) is out of the key and the pitch leaned towards a key note.
    SnappedIntoKey { from: u8 },
}

/// The note chosen for a sung pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    /// MIDI note number.
    pub pitch: u8,
    pub kind: SnapKind,
    /// The sung pitch minus the chosen note, in cents.
    pub cents_off: f64,
}

fn check_pitch(sung: f64) -> Result<u8> {
    if !sung.is_finite() {
        return Err(TheoryError::Invalid(format!("a sung pitch must be a number, not {sung}")));
    }
    let nearest = sung.round();
    if !(0.0..=127.0).contains(&nearest) {
        return Err(TheoryError::OutOfRange(format!("{sung} is outside the MIDI notes 0 to 127")));
    }
    Ok(nearest as u8)
}

/// The note `sung` was meant to be in `key`.
///
/// The nearest semitone wins when the key admits it. When it does not, the pitch keeps that
/// out-of-key note if it is within `keep_cents` of it (a clearly sung blue note, passing tone or
/// borrowed chord tone), and otherwise moves to the neighbouring semitone it leans towards, which
/// in a major or minor key is always admitted. `keep_cents` runs from 0 (snap every out-of-key
/// note) to 50 (keep every one).
pub fn snap_to_key(sung: f64, key: &Key, keep_cents: f64) -> Result<Snap> {
    let nearest = check_pitch(sung)?;
    if !(keep_cents.is_finite() && (0.0..=50.0).contains(&keep_cents)) {
        return Err(TheoryError::Invalid(format!("the keep zone must be 0 to 50 cents, not {keep_cents}")));
    }
    let admitted = |pitch: i32| (0..=127).contains(&pitch) && key.admits(PitchClass::new(pitch));
    let off = (sung - f64::from(nearest)) * 100.0;
    if admitted(i32::from(nearest)) {
        return Ok(Snap { pitch: nearest, kind: SnapKind::InKey, cents_off: off });
    }
    if off.abs() <= keep_cents + CENTS_EPSILON {
        return Ok(Snap { pitch: nearest, kind: SnapKind::KeptOutOfKey, cents_off: off });
    }
    let lean = if off >= 0.0 { 1 } else { -1 };
    // The neighbour it leans towards, then the other one, then further out (only a scale with
    // two foreign semitones in a row, at the very edge of MIDI, gets that far).
    let order = [lean, -lean, 2 * lean, -2 * lean];
    let chosen = order
        .iter()
        .map(|step| i32::from(nearest) + step)
        .find(|pitch| admitted(*pitch))
        .ok_or_else(|| TheoryError::OutOfRange(format!("no note of {key} near {sung}")))? as u8;
    Ok(Snap {
        pitch: chosen,
        kind: SnapKind::SnappedIntoKey { from: nearest },
        cents_off: (sung - f64::from(chosen)) * 100.0,
    })
}

/// For a pitch that is about halfway between two semitones, the one that is a tone of `chord`.
///
/// "About halfway" means at least `ambiguity_cents` from both neighbours (50 would be exactly
/// halfway; 25 is the middle half of the gap). Returns `None` when the pitch is clearly one note,
/// when both or neither neighbour is a chord tone, or when `allowed` rules the chord tone out (a
/// caller passes the key here, so a chord tone never pulls a note out of key).
pub fn chord_tone_choice(
    sung: f64,
    chord: &[PitchClass],
    ambiguity_cents: f64,
    allowed: impl Fn(u8) -> bool,
) -> Option<u8> {
    if !sung.is_finite() || chord.is_empty() {
        return None;
    }
    let low = sung.floor();
    if !(0.0..127.0).contains(&low) {
        return None;
    }
    let (below, above) = (low as u8, low as u8 + 1);
    let to_below = (sung - low) * 100.0;
    let to_above = 100.0 - to_below;
    if to_below.min(to_above) + CENTS_EPSILON < ambiguity_cents {
        return None;
    }
    let tone = |pitch: u8| chord.contains(&PitchClass::new(i32::from(pitch)));
    match (tone(below), tone(above)) {
        (true, false) if allowed(below) => Some(below),
        (false, true) if allowed(above) => Some(above),
        _ => None,
    }
}

/// How far a whole take sits from the A440 semitone grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// -50 to 50: the take's notes sit this many cents above the nearest semitones (their median).
    pub cents: f64,
    /// 0 to 1: how much the notes agree on that offset (1 when every note has the same offset,
    /// near 0 when their offsets are scattered round the semitone and there is no offset to speak of).
    pub agreement: f64,
}

/// The weighted circular median of each pitch's offset from its nearest semitone.
///
/// Circular, because an offset of +48 cents and one of -48 cents are 4 cents apart, not 96: both
/// sit about halfway between semitones. A median, because a casual singer's notes spread wide and
/// one long note sung far off must not drag the whole take with it (a mean does). `pitches` are
/// (sung pitch, weight) pairs; pairs with a weight of zero or less, or that are not numbers, are
/// left out. `agreement` is the length of the weighted mean direction (the usual measure of
/// circular spread).
pub fn estimate_tuning(pitches: &[(f64, f64)]) -> Option<Tuning> {
    let offsets: Vec<(f64, f64)> = pitches
        .iter()
        .filter(|(pitch, weight)| pitch.is_finite() && weight.is_finite() && *weight > 0.0)
        .map(|&(pitch, weight)| ((pitch - pitch.round()) * 100.0, weight))
        .collect();
    let total: f64 = offsets.iter().map(|o| o.1).sum();
    if total <= 0.0 {
        return None;
    }
    let (mut x, mut y) = (0.0, 0.0);
    for &(cents, weight) in &offsets {
        let angle = cents / 100.0 * 2.0 * std::f64::consts::PI;
        x += weight * angle.cos();
        y += weight * angle.sin();
    }
    // The median on the circle: the offset with the least weighted distance to all the others,
    // searched in tenths of a cent.
    let wrapped = |d: f64| d - 100.0 * (d / 100.0).round();
    let cost = |centre: f64| offsets.iter().map(|&(cents, weight)| weight * wrapped(cents - centre).abs()).sum::<f64>();
    // Equal medians (two even clusters, say) go to the one nearest the mean direction.
    let mean = y.atan2(x) / (2.0 * std::f64::consts::PI) * 100.0;
    let mut best = (f64::INFINITY, f64::INFINITY, 0.0);
    for step in -500..500 {
        let centre = step as f64 / 10.0;
        let (c, from_mean) = (cost(centre), wrapped(centre - mean).abs());
        if c < best.0 - 1e-9 || (c < best.0 + 1e-9 && from_mean < best.1) {
            best = (c, from_mean, centre);
        }
    }
    Some(Tuning { cents: best.2, agreement: (x * x + y * y).sqrt() / total })
}

/// What [`estimate_swing`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingEstimate {
    /// 0.5 (straight) to 0.75, the convention [`crate::QuantizeOptions`] uses.
    pub swing: f64,
    /// How many off-beat notes it was measured on.
    pub off_beats: usize,
}

/// Fewer off-beat notes than this say nothing about swing.
const MIN_OFF_BEATS: usize = 4;
/// Off-beats must agree this closely (interquartile range, as a fraction of the pair of steps).
const MAX_SWING_SPREAD: f64 = 0.08;

/// How much the off-beats of a part are delayed on a grid of `grid` (0.5 for swung eighths in
/// beats, 0.25 for swung sixteenths), from its note start times.
///
/// Each pair of grid steps is one unit. A note in the second half of its pair, away from both
/// pair edges, is an off-beat; the median of where the off-beats fall is the swing. `None` when
/// there are fewer than four off-beats or they disagree (a part with no steady feel). Below
/// 0.53 counts as straight (0.5); above 0.75 is clamped to 0.75.
pub fn estimate_swing(starts: &[f64], grid: f64) -> Option<SwingEstimate> {
    if !(grid.is_finite() && grid > 0.0) {
        return None;
    }
    let pair = 2.0 * grid;
    let mut positions: Vec<f64> = starts
        .iter()
        .filter(|t| t.is_finite())
        .map(|t| t.rem_euclid(pair) / pair)
        .filter(|x| (0.35..=0.85).contains(x))
        .collect();
    if positions.len() < MIN_OFF_BEATS {
        return None;
    }
    positions.sort_by(|a, b| a.total_cmp(b));
    let at = |fraction: f64| positions[((positions.len() - 1) as f64 * fraction).round() as usize];
    if at(0.75) - at(0.25) > MAX_SWING_SPREAD {
        return None;
    }
    let median = at(0.5);
    let swing = if median < 0.53 { 0.5 } else { median.min(0.75) };
    Some(SwingEstimate { swing, off_beats: positions.len() })
}
