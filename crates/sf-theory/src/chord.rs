//! Building chords from symbols such as `C`, `Cm7`, `F#dim`, `Bbmaj9`, `Gsus4` and `C/E`,
//! and voicing them in any inversion.

use crate::chord_types::{ChordType, CHORD_TYPES};
use crate::error::{Result, TheoryError};
use crate::interval::{Interval, Quality};
use crate::note::{parse_name_prefix, Accidentals, Note, NoteName, PitchClass};
use std::fmt;
use std::str::FromStr;

/// Every chord quality the library knows, in a stable order.
pub fn chord_types() -> &'static [ChordType] {
    &CHORD_TYPES
}

/// A chord: a root, a set of spelled intervals above it, and an optional bass note for slash
/// chords such as `C/E`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    root: NoteName,
    intervals: Vec<Interval>,
    suffix: String,
    bass: Option<NoteName>,
}

/// An alteration written after a quality: `b9`, `#11`, `add13`, `no3`.
#[derive(Clone, Copy, Debug)]
enum Modifier {
    /// Replace the natural 5th, 9th, 11th or 13th with a raised or lowered one (+1 or -1).
    Alter(u8, i8),
    /// Add a note on top (`add9`, `add#11`).
    Add(u8, i8),
    /// Leave the 3rd or 5th out.
    Omit(u8),
}

impl Chord {
    /// Builds the chord of a known quality on a root.
    pub fn new(root: NoteName, chord_type: &ChordType) -> Chord {
        Chord { root, intervals: chord_type.intervals.to_vec(), suffix: chord_type.symbol.to_string(), bass: None }
    }

    /// Reads a chord symbol: a root (`C`, `F#`, `Bb`), a quality (`m7`, `dim`, `maj9`, `sus4`,
    /// `7#9`, `add9`, `m7b5`, `13`...), optional alterations in any bracketing (`C7(b9)`) and an
    /// optional slash bass (`C/E`). Common aliases are accepted (`min`, `-`, `M7`, `Δ`, `ø`...).
    ///
    /// A flat sign directly after the root belongs to the root: `Bb5` is a B-flat power chord.
    pub fn parse(symbol: &str) -> Result<Chord> {
        let fail = |reason: &str| TheoryError::parse("chord symbol", symbol, reason);
        let text = symbol.trim();

        // A slash bass is the last '/' followed by a note name and nothing else. That keeps
        // "6/9" (not a note) inside the quality.
        let (head, bass) = match text.rfind('/') {
            Some(i) => match NoteName::parse(&text[i + 1..]) {
                Ok(bass) => (&text[..i], Some(bass)),
                Err(_) => (text, None),
            },
            None => (text, None),
        };

        let (root, rest) =
            parse_name_prefix(head).map_err(|_| fail("it must start with a root note (A to G, with # or b)"))?;
        let cleaned = clean_suffix(rest).ok_or_else(|| fail("the brackets do not match"))?;

        for variant in [cleaned.clone(), relax_case(&cleaned)] {
            if let Some(chord) = build(root, &variant, bass) {
                return Ok(chord);
            }
        }
        Err(fail("the quality after the root is not one this library knows"))
    }

    pub fn root(&self) -> NoteName {
        self.root
    }

    /// The slash bass, if the symbol had one that differs from the root.
    pub fn slash_bass(&self) -> Option<NoteName> {
        self.bass
    }

    /// The lowest note: the slash bass if there is one, otherwise the root.
    pub fn bass(&self) -> NoteName {
        self.bass.unwrap_or(self.root)
    }

    /// The intervals above the root, ascending, starting with the unison.
    pub fn intervals(&self) -> &[Interval] {
        &self.intervals
    }

    /// The quality part of the symbol, such as `"m7"` (empty for a major triad).
    pub fn suffix(&self) -> &str {
        &self.suffix
    }

    /// The same chord over a different bass note (a bass that matches the root is dropped).
    pub fn with_bass(&self, bass: NoteName) -> Chord {
        let mut chord = self.clone();
        chord.bass = if bass.pitch_class() == self.root.pitch_class() { None } else { Some(bass) };
        chord
    }

    /// The chord tones in root position, spelled (not including a slash bass).
    pub fn notes(&self) -> Vec<NoteName> {
        self.intervals.iter().map(|&interval| self.root.transpose(interval)).collect()
    }

    pub fn pitch_classes(&self) -> Vec<PitchClass> {
        self.notes().iter().map(|n| n.pitch_class()).collect()
    }

    /// The normalised symbol, such as `"Cm7/Bb"`.
    pub fn symbol(&self) -> String {
        match self.bass {
            Some(bass) => format!("{}{}/{}", self.root, self.suffix, bass),
            None => format!("{}{}", self.root, self.suffix),
        }
    }

    /// The number of inversions, which is the number of chord tones (root position is inversion 0).
    pub fn inversion_count(&self) -> usize {
        self.intervals.len()
    }

    /// The chord tones with tone number `inversion` (0 = root position) in the bass.
    pub fn inversion(&self, inversion: usize) -> Result<Vec<NoteName>> {
        let notes = self.notes();
        if inversion >= notes.len() {
            return Err(TheoryError::Invalid(format!(
                "{} has {} chord tones, so inversion {inversion} does not exist (0 is root position)",
                self.symbol(),
                notes.len()
            )));
        }
        Ok(notes[inversion..].iter().chain(&notes[..inversion]).copied().collect())
    }

    /// Every inversion, starting with root position.
    pub fn inversions(&self) -> Vec<Vec<NoteName>> {
        (0..self.inversion_count()).map(|i| self.inversion(i).expect("index is in range")).collect()
    }

    /// Which chord tone the bass is: 0 for root position (or no slash bass), 1 for first
    /// inversion, and so on. `None` when the slash bass is not a chord tone, as in `C/D`.
    pub fn bass_inversion(&self) -> Option<usize> {
        match self.bass {
            None => Some(0),
            Some(bass) => self.pitch_classes().iter().position(|&p| p == bass.pitch_class()),
        }
    }

    /// MIDI notes, lowest first, for an inversion with the root at `root_octave` (so `C` at
    /// octave 4 is 60, 64, 67). In an inversion the bass tone stays near the root and the
    /// rest stack above it. Fails if any note falls outside MIDI 0 to 127.
    pub fn midi_notes(&self, root_octave: i32, inversion: usize) -> Result<Vec<u8>> {
        let count = self.intervals.len();
        if inversion >= count {
            return Err(TheoryError::Invalid(format!(
                "{} has {count} chord tones, so inversion {inversion} does not exist (0 is root position)",
                self.symbol()
            )));
        }
        let root_midi = Note::new(self.root, root_octave)?.midi() as i32;
        let offsets: Vec<i32> = self.intervals.iter().map(|i| i.semitones().rem_euclid(12)).collect();
        let order = (inversion..count).chain(0..inversion);
        let mut pitches: Vec<i32> = Vec::with_capacity(count);
        for tone in order {
            let pitch = match pitches.last() {
                None => root_midi + offsets[tone],
                Some(&below) => {
                    let mut pitch = below + 1;
                    while (pitch - root_midi).rem_euclid(12) != offsets[tone] {
                        pitch += 1;
                    }
                    pitch
                }
            };
            pitches.push(pitch);
        }
        to_midi(&pitches, &self.symbol())
    }

    /// Like [`midi_notes`](Chord::midi_notes) but honouring a slash bass: `C/E` is first
    /// inversion, and `C/D` puts a D below the chord.
    pub fn voicing(&self, root_octave: i32) -> Result<Vec<u8>> {
        let Some(bass) = self.bass else {
            return self.midi_notes(root_octave, 0);
        };
        if let Some(inversion) = self.bass_inversion() {
            return self.midi_notes(root_octave, inversion);
        }
        let root_midi = Note::new(self.root, root_octave)?.midi() as i32;
        let mut bass_pitch = root_midi - 1;
        while bass_pitch.rem_euclid(12) != bass.pitch_class().value() as i32 {
            bass_pitch -= 1;
        }
        let mut pitches = vec![bass_pitch];
        pitches.extend(self.midi_notes(root_octave, 0)?.iter().map(|&m| m as i32));
        to_midi(&pitches, &self.symbol())
    }

    /// Moves the whole chord, keeping the spelling right.
    pub fn transpose(&self, interval: Interval) -> Chord {
        Chord {
            root: self.root.transpose(interval),
            intervals: self.intervals.clone(),
            suffix: self.suffix.clone(),
            bass: self.bass.map(|b| b.transpose(interval)),
        }
    }

    /// Moves the whole chord by semitones, respelling the root and bass.
    pub fn transpose_semitones(&self, semitones: i32, prefer: Accidentals) -> Chord {
        Chord {
            root: self.root.transpose_semitones(semitones, prefer),
            intervals: self.intervals.clone(),
            suffix: self.suffix.clone(),
            bass: self.bass.map(|b| b.transpose_semitones(semitones, prefer)),
        }
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.symbol())
    }
}

impl FromStr for Chord {
    type Err = TheoryError;
    fn from_str(s: &str) -> Result<Chord> {
        Chord::parse(s)
    }
}

fn to_midi(pitches: &[i32], symbol: &str) -> Result<Vec<u8>> {
    pitches
        .iter()
        .map(|&p| {
            u8::try_from(p)
                .ok()
                .filter(|&m| m <= 127)
                .ok_or_else(|| TheoryError::OutOfRange(format!("{symbol} would need MIDI note {p}, outside 0 to 127")))
        })
        .collect()
}

/// Drops spaces, commas and brackets from the quality text, returning `None` if the brackets
/// are not balanced.
fn clean_suffix(rest: &str) -> Option<String> {
    let mut depth = 0i32;
    let mut cleaned = String::new();
    for c in rest.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ',' | ' ' => {}
            _ => cleaned.push(c),
        }
    }
    (depth == 0).then_some(cleaned)
}

/// Lower-cases every run of three or more letters, so `Maj7`, `MAJ7`, `Dim` and `SUS4` match
/// their usual spellings while `M7` and `m7` (where case carries meaning) are left alone.
fn relax_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.chars().count() >= 3 {
            out.push_str(&run.to_lowercase());
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphabetic() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Tries every known quality name that starts `suffix`, longest first, and accepts the first
/// whose remainder reads as valid alterations.
fn build(root: NoteName, suffix: &str, bass: Option<NoteName>) -> Option<Chord> {
    let mut names: Vec<(&'static ChordType, &'static str)> = Vec::new();
    for chord_type in CHORD_TYPES.iter() {
        names.push((chord_type, chord_type.symbol));
        names.extend(chord_type.aliases.iter().map(|&alias| (chord_type, alias)));
    }
    names.sort_by_key(|&(_, name)| std::cmp::Reverse(name.len()));
    for (chord_type, name) in names {
        let Some(rest) = suffix.strip_prefix(name) else { continue };
        let Some(modifiers) = parse_modifiers(rest) else { continue };
        if let Some(chord) = apply(root, chord_type, &modifiers, bass) {
            return Some(chord);
        }
    }
    None
}

fn parse_modifiers(rest: &str) -> Option<Vec<Modifier>> {
    let mut modifiers = Vec::new();
    let mut s = rest;
    while !s.is_empty() {
        if let Some(after) = s.strip_prefix("add") {
            let (accidental, after) = take_accidental(after);
            let (degree, after) = take_number(after)?;
            modifiers.push(Modifier::Add(degree, accidental));
            s = after;
        } else if let Some(after) = s.strip_prefix("no") {
            let (degree, after) = take_number(after)?;
            modifiers.push(Modifier::Omit(degree));
            s = after;
        } else {
            let (accidental, after) = take_accidental(s);
            if accidental == 0 {
                return None;
            }
            let (degree, after) = take_number(after)?;
            modifiers.push(Modifier::Alter(degree, accidental));
            s = after;
        }
    }
    Some(modifiers)
}

fn take_accidental(s: &str) -> (i8, &str) {
    match s.chars().next() {
        Some('#') | Some('\u{266F}') => (1, &s[s.chars().next().map_or(0, char::len_utf8)..]),
        Some('b') | Some('\u{266D}') => (-1, &s[s.chars().next().map_or(0, char::len_utf8)..]),
        _ => (0, s),
    }
}

fn take_number(s: &str) -> Option<(u8, &str)> {
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    if digits >= 2 {
        if let Ok(value) = s[..2].parse::<u8>() {
            if value == 11 || value == 13 {
                return Some((value, &s[2..]));
            }
        }
    }
    Some((s.as_bytes()[0] - b'0', &s[1..]))
}

/// The natural interval a chord degree refers to.
fn natural(degree: u8) -> Option<Interval> {
    Some(match degree {
        2 | 9 => Interval::new(Quality::Major, 9).ok()?,
        4 | 11 => Interval::new(Quality::Perfect, 11).ok()?,
        5 => Interval::PERFECT_FIFTH,
        6 => Interval::MAJOR_SIXTH,
        13 => Interval::new(Quality::Major, 13).ok()?,
        _ => return None,
    })
}

/// Raises (+1) or lowers (-1) a natural interval by a semitone.
fn shifted(interval: Interval, by: i8) -> Option<Interval> {
    let perfect = interval.quality() == Quality::Perfect;
    let quality = match (by, perfect) {
        (0, _) => interval.quality(),
        (1, _) => Quality::Augmented,
        (-1, true) => Quality::Diminished,
        (-1, false) => Quality::Minor,
        _ => return None,
    };
    Interval::new(quality, interval.number()).ok()
}

fn apply(
    root: NoteName,
    chord_type: &'static ChordType,
    modifiers: &[Modifier],
    bass: Option<NoteName>,
) -> Option<Chord> {
    let mut intervals = chord_type.intervals.to_vec();
    let mut text = String::new();
    for &modifier in modifiers {
        match modifier {
            Modifier::Alter(degree, by) => {
                // Only these alterations are meaningful in chord symbols.
                if !matches!((degree, by), (5, 1) | (5, -1) | (9, 1) | (9, -1) | (11, 1) | (13, -1)) {
                    return None;
                }
                let natural = natural(degree)?;
                if degree == 5 {
                    intervals.retain(|i| i.number() != 5);
                } else {
                    intervals.retain(|&i| i != natural);
                }
                intervals.push(shifted(natural, by)?);
                text.push(if by > 0 { '#' } else { 'b' });
                text.push_str(&degree.to_string());
            }
            Modifier::Add(degree, by) => {
                if (matches!(degree, 2 | 4 | 6) && by != 0) || !matches!(degree, 2 | 4 | 6 | 9 | 11 | 13) {
                    return None;
                }
                if matches!((degree, by), (11, -1) | (13, 1)) {
                    return None;
                }
                let added = shifted(natural(degree)?, by)?;
                if !intervals.contains(&added) {
                    intervals.push(added);
                }
                text.push_str("add");
                match by {
                    1 => text.push('#'),
                    -1 => text.push('b'),
                    _ => {}
                }
                text.push_str(&degree.to_string());
            }
            Modifier::Omit(degree) => {
                if degree != 3 && degree != 5 {
                    return None;
                }
                intervals.retain(|i| i.number() != degree);
                text.push_str(&format!("no{degree}"));
            }
        }
    }
    intervals.sort_by_key(|i| i.semitones());
    intervals.dedup();
    if intervals.len() < 2 {
        return None;
    }
    let suffix = if modifiers.is_empty() {
        chord_type.symbol.to_string()
    } else if let Some(known) = CHORD_TYPES.iter().find(|t| t.intervals == intervals.as_slice()) {
        known.symbol.to_string()
    } else {
        format!("{}{}", chord_type.symbol, text)
    };
    let bass = bass.filter(|b| b.pitch_class() != root.pitch_class());
    Some(Chord { root, intervals, suffix, bass })
}
