//! Scales and modes, spelled correctly for every root.

use crate::error::{Result, TheoryError};
use crate::interval::Interval;
use crate::note::{NoteName, PitchClass};
use std::fmt;

/// The scales this library knows. The seven modes of the major scale come first, then the
/// minor variants, the pentatonics and the blues scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScaleKind {
    /// Major, also called Ionian.
    Major,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    /// Natural minor, also called Aeolian.
    NaturalMinor,
    Locrian,
    HarmonicMinor,
    /// Melodic minor as played ascending (the "jazz minor").
    MelodicMinor,
    MajorPentatonic,
    MinorPentatonic,
    /// The minor blues scale: minor pentatonic plus the flat fifth.
    Blues,
    /// The major blues scale: major pentatonic plus the flat third.
    MajorBlues,
}

/// A scale on a particular root, such as D Dorian or F# harmonic minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scale {
    root: NoteName,
    kind: ScaleKind,
}

const P1: Interval = Interval::UNISON;
const M2: Interval = Interval::MAJOR_SECOND;
const MIN2: Interval = Interval::MINOR_SECOND;
const MIN3: Interval = Interval::MINOR_THIRD;
const M3: Interval = Interval::MAJOR_THIRD;
const P4: Interval = Interval::PERFECT_FOURTH;
const A4: Interval = Interval::AUGMENTED_FOURTH;
const D5: Interval = Interval::DIMINISHED_FIFTH;
const P5: Interval = Interval::PERFECT_FIFTH;
const MIN6: Interval = Interval::MINOR_SIXTH;
const M6: Interval = Interval::MAJOR_SIXTH;
const MIN7: Interval = Interval::MINOR_SEVENTH;
const M7: Interval = Interval::MAJOR_SEVENTH;

impl ScaleKind {
    pub const ALL: [ScaleKind; 13] = [
        ScaleKind::Major,
        ScaleKind::Dorian,
        ScaleKind::Phrygian,
        ScaleKind::Lydian,
        ScaleKind::Mixolydian,
        ScaleKind::NaturalMinor,
        ScaleKind::Locrian,
        ScaleKind::HarmonicMinor,
        ScaleKind::MelodicMinor,
        ScaleKind::MajorPentatonic,
        ScaleKind::MinorPentatonic,
        ScaleKind::Blues,
        ScaleKind::MajorBlues,
    ];

    /// The canonical lower-case name, such as "dorian" or "natural minor".
    pub fn name(self) -> &'static str {
        match self {
            ScaleKind::Major => "major",
            ScaleKind::Dorian => "dorian",
            ScaleKind::Phrygian => "phrygian",
            ScaleKind::Lydian => "lydian",
            ScaleKind::Mixolydian => "mixolydian",
            ScaleKind::NaturalMinor => "natural minor",
            ScaleKind::Locrian => "locrian",
            ScaleKind::HarmonicMinor => "harmonic minor",
            ScaleKind::MelodicMinor => "melodic minor",
            ScaleKind::MajorPentatonic => "major pentatonic",
            ScaleKind::MinorPentatonic => "minor pentatonic",
            ScaleKind::Blues => "blues",
            ScaleKind::MajorBlues => "major blues",
        }
    }

    /// The intervals above the root, starting with the unison.
    pub fn intervals(self) -> &'static [Interval] {
        match self {
            ScaleKind::Major => &[P1, M2, M3, P4, P5, M6, M7],
            ScaleKind::Dorian => &[P1, M2, MIN3, P4, P5, M6, MIN7],
            ScaleKind::Phrygian => &[P1, MIN2, MIN3, P4, P5, MIN6, MIN7],
            ScaleKind::Lydian => &[P1, M2, M3, A4, P5, M6, M7],
            ScaleKind::Mixolydian => &[P1, M2, M3, P4, P5, M6, MIN7],
            ScaleKind::NaturalMinor => &[P1, M2, MIN3, P4, P5, MIN6, MIN7],
            ScaleKind::Locrian => &[P1, MIN2, MIN3, P4, D5, MIN6, MIN7],
            ScaleKind::HarmonicMinor => &[P1, M2, MIN3, P4, P5, MIN6, M7],
            ScaleKind::MelodicMinor => &[P1, M2, MIN3, P4, P5, M6, M7],
            ScaleKind::MajorPentatonic => &[P1, M2, M3, P5, M6],
            ScaleKind::MinorPentatonic => &[P1, MIN3, P4, P5, MIN7],
            ScaleKind::Blues => &[P1, MIN3, P4, D5, P5, MIN7],
            ScaleKind::MajorBlues => &[P1, M2, MIN3, M3, P5, M6],
        }
    }

    /// Reads a scale name, including common aliases ("ionian", "aeolian", "minor",
    /// "pentatonic minor", "jazz minor"). Case and extra spaces are ignored.
    pub fn parse(text: &str) -> Result<ScaleKind> {
        let normalized = text.replace('-', " ").to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        let kind = match normalized.as_str() {
            "major" | "ionian" => ScaleKind::Major,
            "dorian" => ScaleKind::Dorian,
            "phrygian" => ScaleKind::Phrygian,
            "lydian" => ScaleKind::Lydian,
            "mixolydian" => ScaleKind::Mixolydian,
            "natural minor" | "minor" | "aeolian" => ScaleKind::NaturalMinor,
            "locrian" => ScaleKind::Locrian,
            "harmonic minor" => ScaleKind::HarmonicMinor,
            "melodic minor" | "jazz minor" => ScaleKind::MelodicMinor,
            "major pentatonic" | "pentatonic major" => ScaleKind::MajorPentatonic,
            "minor pentatonic" | "pentatonic minor" => ScaleKind::MinorPentatonic,
            "blues" | "minor blues" => ScaleKind::Blues,
            "major blues" => ScaleKind::MajorBlues,
            _ => {
                let known: Vec<&str> = ScaleKind::ALL.iter().map(|k| k.name()).collect();
                return Err(TheoryError::parse("scale name", text, format!("known scales are: {}", known.join(", "))));
            }
        };
        Ok(kind)
    }
}

impl Scale {
    pub fn new(root: NoteName, kind: ScaleKind) -> Scale {
        Scale { root, kind }
    }

    /// Reads text such as "C major", "D dorian", "F# harmonic minor" or "Bb minor pentatonic".
    pub fn parse(text: &str) -> Result<Scale> {
        let trimmed = text.trim();
        let (root, kind) = trimmed.split_once(char::is_whitespace).ok_or_else(|| {
            TheoryError::parse("scale", text, "expected a root note and a scale name, like \"C major\"")
        })?;
        Ok(Scale::new(NoteName::parse(root)?, ScaleKind::parse(kind)?))
    }

    pub fn root(&self) -> NoteName {
        self.root
    }

    pub fn kind(&self) -> ScaleKind {
        self.kind
    }

    /// The scale notes from the root up, spelled so that seven-note scales use every letter once.
    pub fn notes(&self) -> Vec<NoteName> {
        self.kind.intervals().iter().map(|&interval| self.root.transpose(interval)).collect()
    }

    /// The pitch classes of the scale, in scale order starting from the root.
    pub fn pitch_classes(&self) -> Vec<PitchClass> {
        self.notes().iter().map(|n| n.pitch_class()).collect()
    }

    pub fn contains(&self, pitch_class: PitchClass) -> bool {
        self.degree_of(pitch_class).is_some()
    }

    /// The 1-based scale degree of a pitch class (the root is 1), or `None` if it is not in the scale.
    pub fn degree_of(&self, pitch_class: PitchClass) -> Option<usize> {
        self.pitch_classes().iter().position(|&p| p == pitch_class).map(|i| i + 1)
    }

    /// Every MIDI note from `low` to `high` (inclusive) that belongs to the scale.
    pub fn midi_notes(&self, low: u8, high: u8) -> Vec<u8> {
        let pitch_classes = self.pitch_classes();
        (low..=high.min(127)).filter(|&m| pitch_classes.contains(&PitchClass::new(m as i32))).collect()
    }
}

impl fmt::Display for Scale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.root, self.kind.name())
    }
}

impl fmt::Display for ScaleKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
