//! A note placed in time: the input to key estimation, transposition and quantisation.

/// Velocity used when none is given (the same default the assistant bridge uses).
pub const DEFAULT_VELOCITY: f32 = 0.8;

/// A MIDI note with a start time and a duration. Times are in beats (quarter notes) unless a
/// caller says otherwise; every function that takes times is unit-agnostic as long as its
/// grid is given in the same unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedNote {
    /// MIDI note number, 0 to 127. Middle C is 60.
    pub pitch: u8,
    pub start: f64,
    pub duration: f64,
    /// 0 to 1.
    pub velocity: f32,
}

impl TimedNote {
    pub fn new(pitch: u8, start: f64, duration: f64) -> TimedNote {
        TimedNote { pitch, start, duration, velocity: DEFAULT_VELOCITY }
    }

    pub fn with_velocity(self, velocity: f32) -> TimedNote {
        TimedNote { velocity, ..self }
    }

    /// When the note stops sounding.
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}
