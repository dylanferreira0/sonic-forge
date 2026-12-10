//! Transposing notes and quantising their start times to a grid, with optional swing.

use crate::error::{Result, TheoryError};
use crate::timed::TimedNote;

/// Common grid sizes in beats (quarter notes).
pub mod grid {
    pub const QUARTER: f64 = 1.0;
    pub const EIGHTH: f64 = 0.5;
    pub const SIXTEENTH: f64 = 0.25;
    pub const THIRTY_SECOND: f64 = 0.125;
    pub const EIGHTH_TRIPLET: f64 = 1.0 / 3.0;
    pub const SIXTEENTH_TRIPLET: f64 = 1.0 / 6.0;
}

/// Move a MIDI note number by semitones. Fails rather than wrapping or clamping if the
/// result leaves 0 to 127.
pub fn transpose_pitch(pitch: u8, semitones: i32) -> Result<u8> {
    if pitch > 127 {
        return Err(TheoryError::OutOfRange(format!("{pitch} is not a MIDI note (0 to 127)")));
    }
    let moved = pitch as i64 + semitones as i64;
    if !(0..=127).contains(&moved) {
        return Err(TheoryError::OutOfRange(format!(
            "MIDI note {pitch} moved by {semitones} semitones would be {moved}, outside 0 to 127"
        )));
    }
    Ok(moved as u8)
}

/// Move every note by semitones, keeping starts, durations and velocities. All or nothing:
/// if any note would leave the MIDI range, nothing is returned and the error names the note.
pub fn transpose_notes(notes: &[TimedNote], semitones: i32) -> Result<Vec<TimedNote>> {
    notes.iter().map(|note| Ok(TimedNote { pitch: transpose_pitch(note.pitch, semitones)?, ..*note })).collect()
}

/// How to quantise.
///
/// The grid is a step size in the same unit as the notes' start times (beats, usually; see
/// [`grid`]). **Swing** delays every second step of the grid: with `swing` 0.5 the grid is
/// straight; with 2/3 each pair of steps is split 2:1, the triplet "shuffle" feel; 0.75 is a
/// hard dotted feel. This is the convention drum machines use (50% straight, 66% shuffle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuantizeOptions {
    /// Step size, greater than zero.
    pub grid: f64,
    /// 0.5 (straight) up to 0.75. Where the off-beat step falls within each pair of steps.
    pub swing: f64,
    /// 0 to 1. 1 puts every note exactly on the grid; 0.5 moves it halfway; 0 leaves it alone.
    pub strength: f64,
}

impl QuantizeOptions {
    /// Straight, full-strength quantising to `grid`.
    pub fn new(grid: f64) -> QuantizeOptions {
        QuantizeOptions { grid, swing: 0.5, strength: 1.0 }
    }

    pub fn with_swing(self, swing: f64) -> QuantizeOptions {
        QuantizeOptions { swing, ..self }
    }

    pub fn with_strength(self, strength: f64) -> QuantizeOptions {
        QuantizeOptions { strength, ..self }
    }

    fn validate(&self) -> Result<()> {
        if !(self.grid.is_finite() && self.grid > 0.0) {
            return Err(TheoryError::Invalid(format!("the grid must be a number above zero, not {}", self.grid)));
        }
        if !(0.5..=0.75).contains(&self.swing) {
            return Err(TheoryError::Invalid(format!(
                "swing must be between 0.5 (straight) and 0.75 (hard dotted), not {}",
                self.swing
            )));
        }
        if !(0.0..=1.0).contains(&self.strength) {
            return Err(TheoryError::Invalid(format!("strength must be between 0 and 1, not {}", self.strength)));
        }
        Ok(())
    }
}

/// Where grid step `step` falls: even steps on the straight grid, odd steps delayed by swing.
pub fn grid_position(step: i64, options: &QuantizeOptions) -> f64 {
    let pair_start = step.div_euclid(2) as f64 * 2.0 * options.grid;
    if step.rem_euclid(2) == 1 {
        pair_start + 2.0 * options.grid * options.swing
    } else {
        pair_start
    }
}

/// Snap one time to the nearest step of the (swung) grid, then move it by `strength`.
/// A time exactly halfway between two steps goes to the earlier one.
pub fn quantize_time(time: f64, options: &QuantizeOptions) -> Result<f64> {
    options.validate()?;
    if !time.is_finite() || (time / options.grid).abs() > 1e15 {
        return Err(TheoryError::Invalid(format!("cannot quantise the time {time}")));
    }
    let nearest_straight = (time / options.grid).floor() as i64;
    // Swing moves a step by at most half a grid unit, so these four steps include the nearest.
    let target = (nearest_straight - 1..=nearest_straight + 2)
        .map(|step| grid_position(step, options))
        .fold(None::<f64>, |best, position| match best {
            Some(current) if (current - time).abs() <= (position - time).abs() => Some(current),
            _ => Some(position),
        })
        .expect("the range is not empty");
    Ok(time + options.strength * (target - time))
}

/// Quantise note start times. Durations, pitches and velocities are untouched and the notes
/// stay in the order given. All or nothing: invalid options or a non-finite start fail the lot.
pub fn quantize(notes: &[TimedNote], options: &QuantizeOptions) -> Result<Vec<TimedNote>> {
    options.validate()?;
    notes.iter().map(|note| Ok(TimedNote { start: quantize_time(note.start, options)?, ..*note })).collect()
}
