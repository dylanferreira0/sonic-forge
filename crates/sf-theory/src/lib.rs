//! Deterministic music theory in pure Rust.
//!
//! Pure Rust, no audio, no dependencies. Every answer here is computed, never guessed, so an
//! assistant can call it instead of doing musical arithmetic in its head. Where an answer is
//! genuinely ambiguous (a chord that could be spelled two ways, a melody that fits two keys),
//! the functions return several scored candidates instead of one forced answer.
//!
//! Conventions: middle C is `C4` = MIDI 60. Times are in beats unless a function says otherwise.
//!
//! # A quick tour
//!
//! ```
//! use sf_theory::*;
//!
//! // Notes and MIDI numbers.
//! assert_eq!(name_to_midi("C4")?, 60);
//! assert_eq!(midi_to_name(61, Accidentals::Flats)?, "Db4");
//!
//! // Scales and chords are spelled correctly: F# major has E#, not F.
//! assert_eq!(Scale::parse("F# major")?.notes().last().unwrap().to_string(), "E#");
//! let chord = Chord::parse("F#dim")?;
//! assert_eq!(chord.notes().iter().map(|n| n.to_string()).collect::<Vec<_>>(), ["F#", "A", "C"]);
//! assert_eq!(Chord::parse("C/E")?.midi_notes(4, 1)?, vec![64, 67, 72]);
//!
//! // Recognising a chord gives ranked readings, each with a confidence, not one forced answer.
//! let readings = recognize_midi(&[45, 60, 64, 67]); // A C E G with A lowest
//! assert_eq!(readings[0].symbol(), "Am7");
//! assert_eq!(readings[1].symbol(), "C6/A");
//! assert!(readings[0].confidence > readings[1].confidence);
//!
//! // A C major scale: the key estimate lists all 24 keys, best first.
//! let scale: Vec<TimedNote> =
//!     [60, 62, 64, 65, 67, 69, 71, 72].iter().enumerate().map(|(i, &p)| TimedNote::new(p, i as f64, 1.0)).collect();
//! let keys = estimate_key(&scale);
//! assert_eq!(keys[0].key.to_string(), "C major");
//! assert_eq!(keys[1].key.to_string(), "A minor");
//!
//! // Transpose, and snap to a swung eighth-note grid.
//! assert_eq!(transpose_pitch(60, 7)?, 67);
//! let loose = [TimedNote::new(60, 0.03, 0.4), TimedNote::new(62, 0.58, 0.4)];
//! let swung = quantize(&loose, &QuantizeOptions::new(grid::EIGHTH).with_swing(2.0 / 3.0))?;
//! assert!((swung[1].start - 2.0 / 3.0).abs() < 1e-9);
//! # Ok::<(), TheoryError>(())
//! ```

pub mod chord;
mod chord_types;
pub mod error;
pub mod interval;
pub mod key;
pub mod note;
pub mod numeral;
pub mod recognize;
pub mod scale;
pub mod sung;
pub mod timed;
pub mod transform;

pub use chord::{chord_types, Chord};
pub use chord_types::ChordType;
pub use error::{Result, TheoryError};
pub use interval::{Interval, Quality};
pub use key::{estimate_key, estimate_key_from_histogram, pitch_class_histogram, Key, KeyCandidate, Mode};
pub use note::{midi_to_name, name_to_midi, Accidentals, Letter, Note, NoteName, PitchClass};
pub use numeral::{parse_numerals, scale_steps, Numeral, NumeralKind};
pub use recognize::{
    recognize_midi, recognize_midi_with, recognize_notes, recognize_pitch_classes, ChordCandidate, RecognizeOptions,
};
pub use scale::{Scale, ScaleKind};
pub use sung::{
    chord_tone_choice, estimate_swing, estimate_tuning, snap_to_key, Snap, SnapKind, SwingEstimate, Tuning,
};
pub use timed::TimedNote;
pub use transform::{grid, grid_position, quantize, quantize_time, transpose_notes, transpose_pitch, QuantizeOptions};

// The README's code examples, compiled as tests.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
