//! Note names, pitch classes and MIDI numbers. Middle C is C4 = MIDI 60.

use crate::error::{Result, TheoryError};
use std::fmt;
use std::str::FromStr;

/// The seven natural note letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Letter {
    C,
    D,
    E,
    F,
    G,
    A,
    B,
}

/// Whether to spell the black keys with sharps or flats when a spelling has to be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Accidentals {
    Sharps,
    Flats,
}

/// A note with its octave forgotten: 0 = C, 1 = C#/Db ... 11 = B.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PitchClass(u8);

/// A spelled note name such as `F#`, `Bb` or `E##`. Spelling matters: `C#` and `Db` have the
/// same [`PitchClass`] but are different names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteName {
    pub letter: Letter,
    /// Sharps are positive, flats negative: `F#` is +1, `Bb` is -1, `E##` is +2.
    pub accidental: i8,
}

/// A spelled note in a specific octave, limited to the MIDI range 0 to 127.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Note {
    name: NoteName,
    octave: i8,
}

impl Letter {
    pub const ALL: [Letter; 7] = [Letter::C, Letter::D, Letter::E, Letter::F, Letter::G, Letter::A, Letter::B];

    /// Semitones above C for the natural note.
    pub fn semitone(self) -> i32 {
        [0, 2, 4, 5, 7, 9, 11][self.index()]
    }

    /// 0 for C up to 6 for B.
    pub fn index(self) -> usize {
        match self {
            Letter::C => 0,
            Letter::D => 1,
            Letter::E => 2,
            Letter::F => 3,
            Letter::G => 4,
            Letter::A => 5,
            Letter::B => 6,
        }
    }

    /// The letter `steps` letters above (or below, if negative), wrapping around.
    pub fn offset(self, steps: i32) -> Letter {
        Letter::ALL[(self.index() as i32 + steps).rem_euclid(7) as usize]
    }

    pub fn from_char(c: char) -> Option<Letter> {
        match c.to_ascii_uppercase() {
            'C' => Some(Letter::C),
            'D' => Some(Letter::D),
            'E' => Some(Letter::E),
            'F' => Some(Letter::F),
            'G' => Some(Letter::G),
            'A' => Some(Letter::A),
            'B' => Some(Letter::B),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        ['C', 'D', 'E', 'F', 'G', 'A', 'B'][self.index()]
    }
}

const SHARP_NAMES: [(Letter, i8); 12] = [
    (Letter::C, 0),
    (Letter::C, 1),
    (Letter::D, 0),
    (Letter::D, 1),
    (Letter::E, 0),
    (Letter::F, 0),
    (Letter::F, 1),
    (Letter::G, 0),
    (Letter::G, 1),
    (Letter::A, 0),
    (Letter::A, 1),
    (Letter::B, 0),
];

const FLAT_NAMES: [(Letter, i8); 12] = [
    (Letter::C, 0),
    (Letter::D, -1),
    (Letter::D, 0),
    (Letter::E, -1),
    (Letter::E, 0),
    (Letter::F, 0),
    (Letter::G, -1),
    (Letter::G, 0),
    (Letter::A, -1),
    (Letter::A, 0),
    (Letter::B, -1),
    (Letter::B, 0),
];

impl PitchClass {
    /// Any integer is wrapped into 0..12, so `new(-1)` is B.
    pub fn new(value: i32) -> PitchClass {
        PitchClass(value.rem_euclid(12) as u8)
    }

    pub fn value(self) -> u8 {
        self.0
    }

    pub fn transpose(self, semitones: i32) -> PitchClass {
        PitchClass::new(self.0 as i32 + semitones)
    }

    /// A readable name for the pitch class, spelled with sharps or flats.
    pub fn name(self, prefer: Accidentals) -> NoteName {
        let (letter, accidental) = match prefer {
            Accidentals::Sharps => SHARP_NAMES[self.0 as usize],
            Accidentals::Flats => FLAT_NAMES[self.0 as usize],
        };
        NoteName { letter, accidental }
    }
}

impl NoteName {
    pub const fn new(letter: Letter, accidental: i8) -> NoteName {
        NoteName { letter, accidental }
    }

    /// Reads names like `C`, `F#`, `Bb`, `e`, `B♭` or `F##` (letter case is ignored).
    pub fn parse(text: &str) -> Result<NoteName> {
        let (name, rest) = parse_name_prefix(text.trim())?;
        if rest.is_empty() {
            Ok(name)
        } else {
            Err(TheoryError::parse("note name", text, format!("unexpected {rest:?} after the note name")))
        }
    }

    pub fn pitch_class(self) -> PitchClass {
        PitchClass::new(self.letter.semitone() + self.accidental as i32)
    }

    /// True when both names sound the same, like `C#` and `Db`.
    pub fn is_enharmonic_with(self, other: NoteName) -> bool {
        self.pitch_class() == other.pitch_class()
    }

    /// Move by semitones and respell with the preferred accidentals (the old spelling is lost).
    pub fn transpose_semitones(self, semitones: i32, prefer: Accidentals) -> NoteName {
        self.pitch_class().transpose(semitones).name(prefer)
    }
}

impl Note {
    /// A note from a name and octave. Fails if the result is outside MIDI 0 to 127.
    pub fn new(name: NoteName, octave: i32) -> Result<Note> {
        let midi = 12 * (octave + 1) + name.letter.semitone() + name.accidental as i32;
        if !(0..=127).contains(&midi) {
            return Err(TheoryError::OutOfRange(format!(
                "{name}{octave} is MIDI {midi}, outside the MIDI range 0 to 127 (C-1 to G9)"
            )));
        }
        Ok(Note { name, octave: octave as i8 })
    }

    /// Reads names like `C4`, `F#3`, `Bb-1`. Middle C is `C4`.
    pub fn parse(text: &str) -> Result<Note> {
        let (name, rest) = parse_name_prefix(text.trim())?;
        let digits = rest.strip_prefix('-').unwrap_or(rest);
        if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(TheoryError::parse("note", text, "expected a note name followed by an octave, like C4 or F#3"));
        }
        let octave: i32 = rest.parse().map_err(|_| TheoryError::parse("note", text, "the octave is not a number"))?;
        Note::new(name, octave)
    }

    pub fn from_midi(midi: u8, prefer: Accidentals) -> Result<Note> {
        if midi > 127 {
            return Err(TheoryError::OutOfRange(format!("MIDI note {midi} is outside 0 to 127")));
        }
        let name = PitchClass::new(midi as i32).name(prefer);
        Note::new(name, midi as i32 / 12 - 1)
    }

    pub fn midi(self) -> u8 {
        (12 * (self.octave as i32 + 1) + self.name.letter.semitone() + self.name.accidental as i32) as u8
    }

    pub fn name(self) -> NoteName {
        self.name
    }

    pub fn octave(self) -> i8 {
        self.octave
    }

    pub fn pitch_class(self) -> PitchClass {
        self.name.pitch_class()
    }
}

/// The name of a MIDI note, such as `"C#4"` for 61.
pub fn midi_to_name(midi: u8, prefer: Accidentals) -> Result<String> {
    Ok(Note::from_midi(midi, prefer)?.to_string())
}

/// The MIDI number of a note name such as `"Db4"`.
pub fn name_to_midi(text: &str) -> Result<u8> {
    Ok(Note::parse(text)?.midi())
}

impl fmt::Display for NoteName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.letter.as_char())?;
        let mark = if self.accidental >= 0 { '#' } else { 'b' };
        for _ in 0..self.accidental.unsigned_abs() {
            write!(f, "{mark}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.name, self.octave)
    }
}

impl FromStr for NoteName {
    type Err = TheoryError;
    fn from_str(s: &str) -> Result<NoteName> {
        NoteName::parse(s)
    }
}

impl FromStr for Note {
    type Err = TheoryError;
    fn from_str(s: &str) -> Result<Note> {
        Note::parse(s)
    }
}

/// Reads a note name from the start of `text` and returns it with whatever follows.
/// The letter may be upper or lower case; accidentals are `#`/`b` (also the Unicode sharp,
/// flat, double-sharp and double-flat signs). Mixing sharps and flats, as in `C#b`, is an error.
pub(crate) fn parse_name_prefix(text: &str) -> Result<(NoteName, &str)> {
    let mut chars = text.chars();
    let first = chars.next().ok_or_else(|| TheoryError::parse("note name", text, "it is empty"))?;
    let letter = Letter::from_char(first)
        .ok_or_else(|| TheoryError::parse("note name", text, format!("{first:?} is not a note letter (A to G)")))?;
    let mut accidental: i32 = 0;
    let mut rest = chars.as_str();
    while let Some(c) = rest.chars().next() {
        let step = match c {
            '#' | '\u{266F}' => 1,
            'b' | '\u{266D}' => -1,
            '\u{1D12A}' => 2,
            '\u{1D12B}' => -2,
            _ => break,
        };
        if accidental != 0 && (accidental > 0) != (step > 0) {
            return Err(TheoryError::parse("note name", text, "it mixes sharps and flats"));
        }
        accidental += step;
        rest = &rest[c.len_utf8()..];
    }
    if accidental.abs() > 4 {
        return Err(TheoryError::parse("note name", text, "more than four sharps or flats"));
    }
    Ok((NoteName { letter, accidental: accidental as i8 }, rest))
}
