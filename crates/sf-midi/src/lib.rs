//! Standard MIDI Files in pure Rust, with no dependencies: read and write formats 0 and 1, get
//! the notes a file plays (with their pitch bends), and write bent notes as MPE.
//!
//! * [`smf`]: the file itself. `read` takes formats 0 and 1 with running status, note on and off,
//!   controllers, pitch bend, program changes, tempo, meter and track names (anything else is kept
//!   as it was read); format 2 and SMPTE time are refused in words. `write` writes format 0 or 1
//!   with running status.
//! * [`import`]: what a file plays, as plain notes: one part per track (or per channel when
//!   a track holds several, as a format 0 file does), ticks at 480 a quarter note, the sustain
//!   pedal turned into held lengths, a note left on ended at its track's end, overlapping notes of
//!   one key split, and pitch bend copied onto every note sounding on its channel as bend points
//!   (within 4 cents, at most 256 a note, with RPN 0 for the bend range). An MPE track comes back
//!   as one part.
//! * [`export`]: the other way: a conductor track, then one track per part; a part with any bend
//!   is written as MPE (MIDI Polyphonic Expression 1.0).
//! * [`gm`]: General MIDI's names for drum keys.

pub mod export;
pub mod gm;
pub mod import;
pub mod smf;

pub use smf::{read, write, Event, Message, MidiError, Smf, Track};

/// Ticks per quarter note: what an import is rescaled to and what an export writes.
pub const PPQ: u16 = 480;

// The README's code examples, compiled as tests.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
