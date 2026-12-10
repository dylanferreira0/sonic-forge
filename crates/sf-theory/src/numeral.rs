//! Roman numerals: one reader for every chord written as a degree of a key ("i", "bVII", "V7",
//! "IVmaj7", "vii°", "iiø7", "V5", "Isus2").
//!
//! Case gives the triad (upper case major, lower case minor); `b`/`♭` and `#`/`♯` before the
//! numeral move its root by a semitone each; the suffix adds the rest. The root counts from the
//! key's own scale: in a minor key that is the natural minor, so "VI" in A minor is F, and the
//! leading-tone chord is "#vii°".
//!
//! | suffix | upper case | lower case |
//! | --- | --- | --- |
//! | (none) | major | minor |
//! | `°` `o` `dim` | | diminished |
//! | `+` `aug` | augmented | |
//! | `7` | dominant seventh | minor seventh |
//! | `maj7` `M7` `Δ7` `Δ` | major seventh | minor-major seventh |
//! | `°7` `o7` `dim7` | | diminished seventh |
//! | `ø` `ø7` `m7b5` | | half-diminished seventh |
//! | `9` | dominant ninth | minor ninth |
//! | `maj9` | major ninth | |
//! | `11` | | minor eleventh |
//! | `6` | major sixth | minor sixth |
//! | `add9` | added ninth | minor added ninth |
//! | `5` | power chord (either case) | |
//! | `sus2` `sus4` `7sus4` | suspended (either case) | |
//!
//! Anything else is an error, never a guess.

use crate::chord::Chord;
use crate::error::{Result, TheoryError};
use crate::key::{Key, Mode};
use crate::note::{Accidentals, PitchClass};
use std::fmt;

/// The chord a numeral stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumeralKind {
    Major,
    Minor,
    Diminished,
    Augmented,
    Power,
    Dominant7,
    Minor7,
    Major7,
    MinorMajor7,
    Diminished7,
    HalfDiminished7,
    Dominant9,
    Minor9,
    Major9,
    Minor11,
    Major6,
    Minor6,
    Add9,
    MinorAdd9,
    Sus2,
    Sus4,
    Sus4Seventh,
}

impl NumeralKind {
    /// Semitones above the chord's root.
    pub fn intervals(self) -> &'static [u8] {
        match self {
            NumeralKind::Major => &[0, 4, 7],
            NumeralKind::Minor => &[0, 3, 7],
            NumeralKind::Diminished => &[0, 3, 6],
            NumeralKind::Augmented => &[0, 4, 8],
            NumeralKind::Power => &[0, 7],
            NumeralKind::Dominant7 => &[0, 4, 7, 10],
            NumeralKind::Minor7 => &[0, 3, 7, 10],
            NumeralKind::Major7 => &[0, 4, 7, 11],
            NumeralKind::MinorMajor7 => &[0, 3, 7, 11],
            NumeralKind::Diminished7 => &[0, 3, 6, 9],
            NumeralKind::HalfDiminished7 => &[0, 3, 6, 10],
            NumeralKind::Dominant9 => &[0, 4, 7, 10, 14],
            NumeralKind::Minor9 => &[0, 3, 7, 10, 14],
            NumeralKind::Major9 => &[0, 4, 7, 11, 14],
            NumeralKind::Minor11 => &[0, 3, 7, 10, 14, 17],
            NumeralKind::Major6 => &[0, 4, 7, 9],
            NumeralKind::Minor6 => &[0, 3, 7, 9],
            NumeralKind::Add9 => &[0, 4, 7, 14],
            NumeralKind::MinorAdd9 => &[0, 3, 7, 14],
            NumeralKind::Sus2 => &[0, 2, 7],
            NumeralKind::Sus4 => &[0, 5, 7],
            NumeralKind::Sus4Seventh => &[0, 5, 7, 10],
        }
    }

    /// Scale steps above the root for each of [`NumeralKind::intervals`] (a third is 2, a ninth 1):
    /// which letter each tone is, so F-Ab-C is a minor triad and never F-G#-C.
    pub fn steps(self) -> &'static [u8] {
        use NumeralKind::*;
        match self {
            Major | Minor | Diminished | Augmented => &[0, 2, 4],
            Power => &[0, 4],
            Dominant7 | Minor7 | Major7 | MinorMajor7 | Diminished7 | HalfDiminished7 => &[0, 2, 4, 6],
            Dominant9 | Minor9 | Major9 => &[0, 2, 4, 6, 1],
            Minor11 => &[0, 2, 4, 6, 1, 3],
            Major6 | Minor6 => &[0, 2, 4, 5],
            Add9 | MinorAdd9 => &[0, 2, 4, 1],
            Sus2 => &[0, 1, 4],
            Sus4 => &[0, 3, 4],
            Sus4Seventh => &[0, 3, 4, 6],
        }
    }

    /// The suffix of the chord symbol (`sf_theory::Chord`'s canonical spelling).
    pub fn chord_suffix(self) -> &'static str {
        match self {
            NumeralKind::Major => "",
            NumeralKind::Minor => "m",
            NumeralKind::Diminished => "dim",
            NumeralKind::Augmented => "aug",
            NumeralKind::Power => "5",
            NumeralKind::Dominant7 => "7",
            NumeralKind::Minor7 => "m7",
            NumeralKind::Major7 => "maj7",
            NumeralKind::MinorMajor7 => "mMaj7",
            NumeralKind::Diminished7 => "dim7",
            NumeralKind::HalfDiminished7 => "m7b5",
            NumeralKind::Dominant9 => "9",
            NumeralKind::Minor9 => "m9",
            NumeralKind::Major9 => "maj9",
            NumeralKind::Minor11 => "m11",
            NumeralKind::Major6 => "6",
            NumeralKind::Minor6 => "m6",
            NumeralKind::Add9 => "add9",
            NumeralKind::MinorAdd9 => "madd9",
            NumeralKind::Sus2 => "sus2",
            NumeralKind::Sus4 => "sus4",
            NumeralKind::Sus4Seventh => "7sus4",
        }
    }

    /// How the numeral is written: upper case or not, and the suffix after it.
    fn written(self) -> (bool, &'static str) {
        match self {
            NumeralKind::Major => (true, ""),
            NumeralKind::Minor => (false, ""),
            NumeralKind::Diminished => (false, "°"),
            NumeralKind::Augmented => (true, "+"),
            NumeralKind::Power => (true, "5"),
            NumeralKind::Dominant7 => (true, "7"),
            NumeralKind::Minor7 => (false, "7"),
            NumeralKind::Major7 => (true, "maj7"),
            NumeralKind::MinorMajor7 => (false, "maj7"),
            NumeralKind::Diminished7 => (false, "°7"),
            NumeralKind::HalfDiminished7 => (false, "ø7"),
            NumeralKind::Dominant9 => (true, "9"),
            NumeralKind::Minor9 => (false, "9"),
            NumeralKind::Major9 => (true, "maj9"),
            NumeralKind::Minor11 => (false, "11"),
            NumeralKind::Major6 => (true, "6"),
            NumeralKind::Minor6 => (false, "6"),
            NumeralKind::Add9 => (true, "add9"),
            NumeralKind::MinorAdd9 => (false, "add9"),
            NumeralKind::Sus2 => (true, "sus2"),
            NumeralKind::Sus4 => (true, "sus4"),
            NumeralKind::Sus4Seventh => (true, "7sus4"),
        }
    }

    fn read(upper: bool, suffix: &str) -> Option<NumeralKind> {
        use NumeralKind::*;
        Some(match (upper, suffix) {
            (true, "") => Major,
            (false, "") => Minor,
            (_, "°" | "o" | "dim") => Diminished,
            (true, "+" | "aug") => Augmented,
            (_, "5") => Power,
            (true, "7") => Dominant7,
            (false, "7") => Minor7,
            (true, "maj7" | "M7" | "Δ7" | "Δ") => Major7,
            (false, "maj7" | "M7" | "Δ7" | "Δ") => MinorMajor7,
            (_, "°7" | "o7" | "dim7") => Diminished7,
            (_, "ø" | "ø7" | "m7b5") => HalfDiminished7,
            (true, "9") => Dominant9,
            (false, "9") => Minor9,
            (true, "maj9") => Major9,
            (false, "11") => Minor11,
            (true, "6") => Major6,
            (false, "6") => Minor6,
            (true, "add9") => Add9,
            (false, "add9") => MinorAdd9,
            (_, "sus2") => Sus2,
            (_, "sus4") => Sus4,
            (_, "7sus4") => Sus4Seventh,
            _ => return None,
        })
    }
}

/// A chord written as a degree of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Numeral {
    /// Semitones the root moves from the scale degree (`b` is -1, `#` is +1).
    pub shift: i8,
    /// The scale degree, 0 (I) to 6 (VII).
    pub degree: u8,
    pub kind: NumeralKind,
}

const NAMES: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
const MAJOR_STEPS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_STEPS: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// Semitones above the tonic of each degree of the mode's scale (natural minor for minor).
pub fn scale_steps(mode: Mode) -> &'static [u8; 7] {
    match mode {
        Mode::Major => &MAJOR_STEPS,
        Mode::Minor => &MINOR_STEPS,
    }
}

impl Numeral {
    /// Reads one numeral: "vi", "bVII", "V7", "#iv°", "iiø7".
    pub fn parse(text: &str) -> Result<Numeral> {
        let bad = |reason: &str| TheoryError::parse("roman numeral", text, reason);
        let mut rest = text.trim();
        let mut shift: i8 = 0;
        while let Some(c) = rest.chars().next() {
            match c {
                'b' | '♭' => shift -= 1,
                '#' | '♯' => shift += 1,
                _ => break,
            }
            if shift.abs() > 2 {
                return Err(bad("at most two accidentals"));
            }
            rest = &rest[c.len_utf8()..];
        }
        let numeral: String = rest.chars().take_while(|c| matches!(c, 'I' | 'V' | 'i' | 'v')).collect();
        if numeral.is_empty() {
            return Err(bad("expected I to VII (upper case major, lower case minor)"));
        }
        let upper = numeral.chars().all(|c| c.is_ascii_uppercase());
        let lower = numeral.chars().all(|c| c.is_ascii_lowercase());
        if !(upper || lower) {
            return Err(bad("a numeral is all upper case (major) or all lower case (minor)"));
        }
        let degree =
            NAMES.iter().position(|n| *n == numeral.to_ascii_uppercase()).ok_or_else(|| bad("expected I to VII"))?
                as u8;
        let suffix = &rest[numeral.len()..];
        let kind = NumeralKind::read(upper, suffix).ok_or_else(|| {
            bad(&format!(
                "unknown chord suffix {suffix:?} on {}",
                if upper { "an upper-case numeral" } else { "a lower-case numeral" }
            ))
        })?;
        Ok(Numeral { shift, degree, kind })
    }

    /// Semitones above the chord's root.
    pub fn intervals(&self) -> &'static [u8] {
        self.kind.intervals()
    }

    /// Semitones from the tonic to the chord's root, 0 to 11.
    pub fn root_offset(&self, mode: Mode) -> u8 {
        (i32::from(scale_steps(mode)[self.degree as usize]) + i32::from(self.shift)).rem_euclid(12) as u8
    }

    /// The chord's pitch classes counted from the tonic (0 = the tonic), root first.
    pub fn pitch_classes(&self, mode: Mode) -> Vec<u8> {
        let root = self.root_offset(mode);
        self.intervals().iter().map(|i| (root + i) % 12).collect()
    }

    /// True when every note of the chord is its own degree of the mode's scale, spelled as a stack
    /// on the root's letter: in A minor, F-A-C (VI) is, F-Ab-C (vi) is not, though Ab sounds as the
    /// G# minor may raise. Minor's seventh degree may be raised (V, V7, #vii° and III+ are minor's
    /// own, the harmonic minor's), as [`Key::admits`] admits the raised seventh.
    pub fn in_mode(&self, mode: Mode) -> bool {
        let scale = scale_steps(mode);
        let root = self.root_offset(mode);
        self.intervals().iter().zip(self.kind.steps()).all(|(interval, step)| {
            let degree = (usize::from(self.degree) + usize::from(*step)) % 7;
            let pc = (root + interval) % 12;
            pc == scale[degree] || (mode == Mode::Minor && degree == 6 && pc == 11)
        })
    }

    /// The chord in `key`, its root spelled from the key's scale ("bVII" in C is Bb, not A#).
    pub fn chord(&self, key: &Key) -> Result<Chord> {
        let scale_note = key.scale().notes()[self.degree as usize];
        let prefer = if key.signature() < 0 || self.shift < 0 { Accidentals::Flats } else { Accidentals::Sharps };
        let root =
            if self.shift == 0 { scale_note } else { scale_note.transpose_semitones(i32::from(self.shift), prefer) };
        Chord::parse(&format!("{root}{}", self.kind.chord_suffix()))
    }

    /// The root's pitch class in `key`.
    pub fn root_in(&self, key: &Key) -> PitchClass {
        key.pitch_class().transpose(i32::from(self.root_offset(key.mode)))
    }
}

impl fmt::Display for Numeral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let accidental = if self.shift < 0 { "b" } else { "#" };
        for _ in 0..self.shift.unsigned_abs() {
            f.write_str(accidental)?;
        }
        let (upper, suffix) = self.kind.written();
        let name = NAMES[self.degree as usize];
        if upper {
            f.write_str(name)?;
        } else {
            f.write_str(&name.to_ascii_lowercase())?;
        }
        f.write_str(suffix)
    }
}

/// Reads a progression of numerals separated by spaces, `-`, `,` or `|`.
pub fn parse_numerals(text: &str) -> Result<Vec<Numeral>> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '-' | ',' | '|'))
        .filter(|s| !s.is_empty())
        .map(Numeral::parse)
        .collect()
}
