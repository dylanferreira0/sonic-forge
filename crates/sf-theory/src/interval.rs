//! Intervals, with proper spelling: a major third above E is G#, not Ab.

use crate::error::{Result, TheoryError};
use crate::note::NoteName;
use std::fmt;
use std::str::FromStr;

/// How an interval is qualified. Unisons, fourths, fifths and octaves are perfect; seconds,
/// thirds, sixths and sevenths are major or minor. Any of them can be augmented or diminished.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Quality {
    Diminished,
    Minor,
    Perfect,
    Major,
    Augmented,
}

/// An ascending interval such as a minor third (`m3`), perfect fifth (`P5`) or major ninth
/// (`M9`). The number counts letter names (a third spans three letters), so `A4` and `d5`
/// are different intervals even though both are 6 semitones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interval {
    quality: Quality,
    number: u8,
}

/// Semitones from the root to each degree of the major scale.
const MAJOR_SCALE_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
/// The largest interval number accepted (three octaves).
const MAX_NUMBER: u8 = 22;

const ORDINALS: [&str; 23] = [
    "",
    "unison",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "octave",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "double octave",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
    "twenty-first",
    "twenty-second",
];

/// Unisons, fourths, fifths and octaves (and their compounds) are "perfect class".
fn is_perfect_class(number: u8) -> bool {
    matches!((number - 1) % 7, 0 | 3 | 4)
}

impl Interval {
    pub const UNISON: Interval = Interval { quality: Quality::Perfect, number: 1 };
    pub const MINOR_SECOND: Interval = Interval { quality: Quality::Minor, number: 2 };
    pub const MAJOR_SECOND: Interval = Interval { quality: Quality::Major, number: 2 };
    pub const MINOR_THIRD: Interval = Interval { quality: Quality::Minor, number: 3 };
    pub const MAJOR_THIRD: Interval = Interval { quality: Quality::Major, number: 3 };
    pub const PERFECT_FOURTH: Interval = Interval { quality: Quality::Perfect, number: 4 };
    pub const AUGMENTED_FOURTH: Interval = Interval { quality: Quality::Augmented, number: 4 };
    pub const DIMINISHED_FIFTH: Interval = Interval { quality: Quality::Diminished, number: 5 };
    pub const PERFECT_FIFTH: Interval = Interval { quality: Quality::Perfect, number: 5 };
    pub const AUGMENTED_FIFTH: Interval = Interval { quality: Quality::Augmented, number: 5 };
    pub const MINOR_SIXTH: Interval = Interval { quality: Quality::Minor, number: 6 };
    pub const MAJOR_SIXTH: Interval = Interval { quality: Quality::Major, number: 6 };
    pub const DIMINISHED_SEVENTH: Interval = Interval { quality: Quality::Diminished, number: 7 };
    pub const MINOR_SEVENTH: Interval = Interval { quality: Quality::Minor, number: 7 };
    pub const MAJOR_SEVENTH: Interval = Interval { quality: Quality::Major, number: 7 };
    pub const OCTAVE: Interval = Interval { quality: Quality::Perfect, number: 8 };

    /// Builds an interval without checking it. For constant tables only.
    pub(crate) const fn raw(quality: Quality, number: u8) -> Interval {
        Interval { quality, number }
    }

    /// Builds an interval, checking that the quality suits the number (there is no "major
    /// fifth" or "perfect third"). Numbers run from 1 (unison) to 22 (three octaves).
    pub fn new(quality: Quality, number: u8) -> Result<Interval> {
        if number == 0 || number > MAX_NUMBER {
            return Err(TheoryError::Invalid(format!("interval number {number} must be between 1 and {MAX_NUMBER}")));
        }
        let fits = if is_perfect_class(number) {
            !matches!(quality, Quality::Major | Quality::Minor)
        } else {
            quality != Quality::Perfect
        };
        if !fits {
            return Err(TheoryError::Invalid(format!(
                "there is no {} {}",
                Interval::quality_word(quality),
                ORDINALS[number as usize]
            )));
        }
        Ok(Interval { quality, number })
    }

    /// Reads short names such as `m3`, `M3`, `P5`, `A4`, `d5`, `M9`, `P11`.
    pub fn parse(text: &str) -> Result<Interval> {
        let trimmed = text.trim();
        let mut chars = trimmed.chars();
        let quality = match chars.next() {
            Some('P') => Quality::Perfect,
            Some('M') => Quality::Major,
            Some('m') => Quality::Minor,
            Some('A') => Quality::Augmented,
            Some('d') => Quality::Diminished,
            _ => {
                return Err(TheoryError::parse(
                    "interval",
                    text,
                    "expected a quality letter (P, M, m, A or d) followed by a number, like m3 or P5",
                ))
            }
        };
        let digits = chars.as_str();
        if digits.is_empty() || digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(TheoryError::parse("interval", text, "expected a number after the quality letter"));
        }
        let number: u8 = digits.parse().map_err(|_| TheoryError::parse("interval", text, "the number is not valid"))?;
        Interval::new(quality, number).map_err(|e| TheoryError::parse("interval", text, e.to_string()))
    }

    pub fn quality(self) -> Quality {
        self.quality
    }

    /// The interval number: 3 for a third, 8 for an octave, 9 for a ninth.
    pub fn number(self) -> u8 {
        self.number
    }

    /// Size in semitones. A diminished unison is -1.
    pub fn semitones(self) -> i32 {
        let octaves = (self.number as i32 - 1) / 7;
        let base = MAJOR_SCALE_SEMITONES[((self.number - 1) % 7) as usize];
        let adjustment = if is_perfect_class(self.number) {
            match self.quality {
                Quality::Augmented => 1,
                Quality::Diminished => -1,
                _ => 0,
            }
        } else {
            match self.quality {
                Quality::Augmented => 1,
                Quality::Minor => -1,
                Quality::Diminished => -2,
                _ => 0,
            }
        };
        12 * octaves + base + adjustment
    }

    /// The usual spelling of an interval of `semitones` (0 to 36): m2, M2, m3, M3, P4, A4
    /// (the tritone), P5, m6, M6, m7, M7, P8 and the same pattern above that.
    pub fn from_semitones(semitones: i32) -> Result<Interval> {
        if !(0..=36).contains(&semitones) {
            return Err(TheoryError::OutOfRange(format!("{semitones} semitones is outside 0 to 36")));
        }
        const SIMPLE: [Interval; 12] = [
            Interval::UNISON,
            Interval::MINOR_SECOND,
            Interval::MAJOR_SECOND,
            Interval::MINOR_THIRD,
            Interval::MAJOR_THIRD,
            Interval::PERFECT_FOURTH,
            Interval::AUGMENTED_FOURTH,
            Interval::PERFECT_FIFTH,
            Interval::MINOR_SIXTH,
            Interval::MAJOR_SIXTH,
            Interval::MINOR_SEVENTH,
            Interval::MAJOR_SEVENTH,
        ];
        let octaves = (semitones / 12) as u8;
        let remainder = (semitones % 12) as usize;
        let number = SIMPLE[remainder].number + 7 * octaves;
        Ok(Interval { quality: SIMPLE[remainder].quality, number })
    }

    /// The ascending interval from `from` up to `to` within an octave, keeping the spelling:
    /// C up to Eb is `m3`, C up to D# is `A2`. Fails for doubly augmented or diminished spans.
    pub fn between(from: NoteName, to: NoteName) -> Result<Interval> {
        let degree = (to.letter.index() as i32 - from.letter.index() as i32).rem_euclid(7);
        let number = (degree + 1) as u8;
        let base = MAJOR_SCALE_SEMITONES[degree as usize];
        let raw = (to.letter.semitone() + to.accidental as i32) - (from.letter.semitone() + from.accidental as i32);
        let semitones = (raw - base + 6).rem_euclid(12) - 6 + base;
        let adjustment = semitones - base;
        let quality = if is_perfect_class(number) {
            match adjustment {
                0 => Quality::Perfect,
                1 => Quality::Augmented,
                -1 => Quality::Diminished,
                _ => return Err(Interval::too_wide(from, to)),
            }
        } else {
            match adjustment {
                0 => Quality::Major,
                -1 => Quality::Minor,
                1 => Quality::Augmented,
                -2 => Quality::Diminished,
                _ => return Err(Interval::too_wide(from, to)),
            }
        };
        Ok(Interval { quality, number })
    }

    fn too_wide(from: NoteName, to: NoteName) -> TheoryError {
        TheoryError::Invalid(format!(
            "{from} up to {to} is a doubly augmented or diminished interval, which is not supported"
        ))
    }

    /// True for a ninth or larger.
    pub fn is_compound(self) -> bool {
        self.number > 8
    }

    /// The same interval folded into one octave: a ninth becomes a second. An octave stays
    /// an octave.
    pub fn simple(self) -> Interval {
        if self.number <= 8 {
            self
        } else {
            Interval { quality: self.quality, number: (self.number - 2) % 7 + 2 }
        }
    }

    /// The inverse within the octave: a third inverts to a sixth, major to minor, augmented
    /// to diminished. Compound intervals are folded first.
    pub fn invert(self) -> Interval {
        let simple = self.simple();
        let quality = match simple.quality {
            Quality::Major => Quality::Minor,
            Quality::Minor => Quality::Major,
            Quality::Augmented => Quality::Diminished,
            Quality::Diminished => Quality::Augmented,
            Quality::Perfect => Quality::Perfect,
        };
        Interval { quality, number: 9 - simple.number }
    }

    /// Long name such as "minor third" or "perfect fifth".
    pub fn name(self) -> String {
        format!("{} {}", Interval::quality_word(self.quality), ORDINALS[self.number as usize])
    }

    fn quality_word(quality: Quality) -> &'static str {
        match quality {
            Quality::Diminished => "diminished",
            Quality::Minor => "minor",
            Quality::Perfect => "perfect",
            Quality::Major => "major",
            Quality::Augmented => "augmented",
        }
    }
}

impl NoteName {
    /// The note an interval above this one, spelled correctly: `E` plus a major third is `G#`.
    pub fn transpose(self, interval: Interval) -> NoteName {
        let letter = self.letter.offset(interval.number() as i32 - 1);
        let target = self.letter.semitone() + self.accidental as i32 + interval.semitones();
        let accidental = (target - letter.semitone() + 6).rem_euclid(12) - 6;
        NoteName { letter, accidental: accidental as i8 }
    }
}

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = match self.quality {
            Quality::Diminished => 'd',
            Quality::Minor => 'm',
            Quality::Perfect => 'P',
            Quality::Major => 'M',
            Quality::Augmented => 'A',
        };
        write!(f, "{letter}{}", self.number)
    }
}

impl FromStr for Interval {
    type Err = TheoryError;
    fn from_str(s: &str) -> Result<Interval> {
        Interval::parse(s)
    }
}
