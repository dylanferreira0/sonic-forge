//! Chord recognition: from a set of notes to ranked chord candidates with confidences.
//!
//! The same notes often have more than one reasonable reading (A C E G is Am7 or C6; a
//! diminished seventh has four roots), so the answer is always a ranked list, never one
//! forced guess.
//!
//! How a candidate is scored:
//! * `fit` says how completely the chord's own notes are present. A chord with all its tones
//!   fits 1.0; leaving out the fifth costs 12% and leaving out an inner extension costs 6%.
//!   A candidate may not leave out a defining tone (the third, the seventh, the top extension)
//!   and may not contain notes the chord does not have, except for a bass note, which makes a
//!   slash chord. Sixth chords may not leave out their fifth: C E A is Am/C, not a bare C6.
//! * The bass matters: when the lowest note is the root, a candidate keeps its full weight; a
//!   chord tone in the bass (an inversion) counts for 0.4; a bass that is not a chord tone
//!   (a slash chord such as `C/D`) counts for 0.2.
//! * `weight = fit × position × how common the chord type is`. Each candidate's confidence is
//!   its share of the total weight, scaled by the top candidate's `fit`. So confidences add up
//!   to at most the best fit, and two readings of equal weight split the confidence evenly.
//! * For one root, only the best reading of each kind (root position, inversion, slash) is
//!   kept, so a chord is not listed twice just because a bigger chord also covers its notes.
//! * Inversions and slash chords need at least three chord tones (two notes cannot be told
//!   from their own inversion), and a slash chord, or an upper extension in the bass, needs
//!   the whole chord. A slash reading is dropped when the same root already has an inversion
//!   with a core bass tone: `C/A` is just a worse way to write `C6/A`.

use crate::chord::Chord;
use crate::chord_types::{ChordType, CHORD_TYPES};
use crate::interval::Quality;
use crate::note::{Accidentals, Note, NoteName, PitchClass};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// One possible reading of a set of notes.
#[derive(Clone, Debug)]
pub struct ChordCandidate {
    /// The chord, including a slash bass when the lowest note is not the root (`C/E`).
    pub chord: Chord,
    /// 0 to 1: how completely the chord's own tones are present.
    pub fit: f64,
    /// 0 to 1: how much of the total evidence this reading holds. Candidates share it out.
    pub confidence: f64,
    /// Chord tones that were not played (an omitted fifth, for example).
    pub missing: Vec<NoteName>,
}

impl ChordCandidate {
    /// The chord symbol, such as `"Am7"` or `"C/E"`.
    pub fn symbol(&self) -> String {
        self.chord.symbol()
    }
}

/// Settings for recognition.
#[derive(Clone, Debug)]
pub struct RecognizeOptions {
    /// How to spell roots when the input has no spelling (MIDI numbers and pitch classes).
    /// `None` uses the usual lead-sheet names: C Db D Eb E F F# G Ab A Bb B.
    pub prefer: Option<Accidentals>,
    /// The most candidates to return.
    pub max_candidates: usize,
    /// Candidates below this confidence are dropped.
    pub min_confidence: f64,
}

impl Default for RecognizeOptions {
    fn default() -> Self {
        RecognizeOptions { prefer: None, max_candidates: 5, min_confidence: 0.03 }
    }
}

/// Recognise the chord in MIDI note numbers. The lowest note is taken as the bass; octave
/// doublings and order do not matter. Numbers above 127 are ignored.
pub fn recognize_midi(notes: &[u8]) -> Vec<ChordCandidate> {
    recognize_midi_with(notes, &RecognizeOptions::default())
}

pub fn recognize_midi_with(notes: &[u8], options: &RecognizeOptions) -> Vec<ChordCandidate> {
    let valid: Vec<u8> = notes.iter().copied().filter(|&n| n <= 127).collect();
    let Some(&lowest) = valid.iter().min() else { return Vec::new() };
    let mask = valid.iter().fold(0u16, |mask, &n| mask | 1 << (n % 12));
    let prefer = options.prefer;
    let spell = move |pc: u8| conventional_name(pc, prefer);
    recognize_core(mask, Some(lowest % 12), &spell, options)
}

/// Recognise the chord in spelled notes. Roots and bass keep the spelling you gave
/// (`Db4 F4 Ab4` is `Db`, `C#4 E#4 G#4` is `C#`).
pub fn recognize_notes(notes: &[Note]) -> Vec<ChordCandidate> {
    let Some(lowest) = notes.iter().min_by_key(|n| n.midi()) else { return Vec::new() };
    let mut names: [Option<NoteName>; 12] = [None; 12];
    for note in notes {
        names[note.pitch_class().value() as usize].get_or_insert(note.name());
    }
    let mask = notes.iter().fold(0u16, |mask, n| mask | 1 << n.pitch_class().value());
    let spell = move |pc: u8| names[pc as usize].unwrap_or_else(|| conventional_name(pc, None));
    recognize_core(mask, Some(lowest.pitch_class().value()), &spell, &RecognizeOptions::default())
}

/// Recognise from pitch classes alone. With `bass` the candidates include inversions and
/// slash chords; without it there is no way to tell them apart.
pub fn recognize_pitch_classes(
    pitch_classes: &[PitchClass],
    bass: Option<PitchClass>,
    options: &RecognizeOptions,
) -> Vec<ChordCandidate> {
    let mask = pitch_classes.iter().fold(0u16, |mask, p| mask | 1 << p.value());
    let prefer = options.prefer;
    let spell = move |pc: u8| conventional_name(pc, prefer);
    recognize_core(mask, bass.map(PitchClass::value), &spell, options)
}

/// Weights for where the bass sits relative to a candidate's root.
const INVERSION_WEIGHT: f64 = 0.4;
const SLASH_WEIGHT: f64 = 0.2;
/// Fit factors for chord tones that were not played.
const OMITTED_FIFTH_FIT: f64 = 0.88;
const OMITTED_EXTENSION_FIT: f64 = 0.94;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Position {
    Root,
    Inversion,
    Slash,
}

struct Reading {
    root: u8,
    type_index: usize,
    fit: f64,
    weight: f64,
    missing: u16,
    /// True for an inversion whose bass is the third, fifth, sixth or seventh of the chord.
    core_bass: bool,
}

/// The usual lead-sheet names for the twelve pitch classes, or sharps/flats if asked.
fn conventional_name(pitch_class: u8, prefer: Option<Accidentals>) -> NoteName {
    let pc = PitchClass::new(pitch_class as i32);
    match prefer {
        Some(accidentals) => pc.name(accidentals),
        None if pitch_class == 6 => pc.name(Accidentals::Sharps),
        None => pc.name(Accidentals::Flats),
    }
}

/// Rotates a 12-bit pitch-class set so `root` becomes bit 0.
fn relative_to(mask: u16, root: u8) -> u16 {
    ((mask >> root) | (mask << (12 - root))) & 0xFFF
}

fn type_mask(chord_type: &ChordType) -> u16 {
    chord_type.intervals.iter().fold(0u16, |mask, i| mask | 1 << i.semitones().rem_euclid(12))
}

/// The chord tones a player may leave out: the fifth (except in sixth chords, where leaving
/// it out makes a minor triad) and any extension below the chord's highest tone.
fn omittable(chord_type: &ChordType) -> u16 {
    let tones = chord_type.intervals;
    if tones.len() < 3 {
        return 0;
    }
    let mut mask = 0u16;
    if !tones.iter().any(|i| i.number() == 6) {
        for i in tones.iter().filter(|i| i.number() == 5 && i.quality() == Quality::Perfect) {
            mask |= 1 << i.semitones().rem_euclid(12);
        }
    }
    let top = tones[tones.len() - 1];
    for i in tones.iter().filter(|&&i| i.number() >= 9 && i != top) {
        mask |= 1 << i.semitones().rem_euclid(12);
    }
    mask
}

fn recognize_core(
    mask: u16,
    bass: Option<u8>,
    spell: &dyn Fn(u8) -> NoteName,
    options: &RecognizeOptions,
) -> Vec<ChordCandidate> {
    let mask = match bass {
        Some(b) => mask | 1 << b,
        None => mask,
    };
    if mask.count_ones() < 2 {
        return Vec::new();
    }

    let mut best: HashMap<(u8, Position), Reading> = HashMap::new();
    for root in (0..12u8).filter(|&r| mask & (1 << r) != 0) {
        let played = relative_to(mask, root);
        let bass_offset = bass.map(|b| (b + 12 - root) % 12);
        for (type_index, chord_type) in CHORD_TYPES.iter().enumerate() {
            let tones = type_mask(chord_type);
            let missing = tones & !played;
            let extras = played & !tones;
            if missing & !omittable(chord_type) != 0 || (tones & played).count_ones() < 2 {
                continue;
            }
            // Notes outside the chord are only allowed as the bass of a slash chord.
            if extras != 0 && bass_offset.is_none_or(|b| extras != 1 << b) {
                continue;
            }
            let (position, position_weight, core_bass) = match bass_offset {
                None | Some(0) => (Position::Root, 1.0, true),
                Some(b) if tones & (1 << b) != 0 => {
                    let core = chord_type
                        .intervals
                        .iter()
                        .any(|i| i.semitones().rem_euclid(12) == b as i32 && i.number() <= 7);
                    (Position::Inversion, INVERSION_WEIGHT, core)
                }
                Some(_) => (Position::Slash, SLASH_WEIGHT, false),
            };
            if position != Position::Root {
                // A bare interval cannot be told from its inversion, and an upper extension or a
                // foreign note in the bass only makes sense over a complete chord.
                if (tones & played).count_ones() < 3 || (!core_bass && missing != 0) {
                    continue;
                }
            }
            let mut fit = 1.0;
            for tone in (0..12).filter(|t| missing & (1 << t) != 0) {
                fit *= if tone == 7 { OMITTED_FIFTH_FIT } else { OMITTED_EXTENSION_FIT };
            }
            let reading = Reading {
                root,
                type_index,
                fit,
                weight: fit * position_weight * chord_type.prior,
                missing,
                core_bass: position == Position::Inversion && core_bass,
            };
            match best.entry((root, position)) {
                Entry::Occupied(mut existing) => {
                    let old = existing.get();
                    if reading.weight > old.weight
                        || (reading.weight == old.weight && reading.type_index < old.type_index)
                    {
                        existing.insert(reading);
                    }
                }
                Entry::Vacant(vacant) => {
                    vacant.insert(reading);
                }
            }
        }
    }

    // "C/A" says nothing that "C6/A" has not already said better.
    let inverted_roots: HashSet<u8> = best.iter().filter(|(_, r)| r.core_bass).map(|(&(root, _), _)| root).collect();
    best.retain(|&(root, position), _| position != Position::Slash || !inverted_roots.contains(&root));

    let mut readings: Vec<Reading> = best.into_values().collect();
    readings.sort_by(|a, b| {
        b.weight
            .partial_cmp(&a.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.type_index.cmp(&b.type_index))
            .then(a.root.cmp(&b.root))
    });
    let Some(top) = readings.first() else { return Vec::new() };
    let evidence = top.fit;
    let total: f64 = readings.iter().map(|r| r.weight).sum();

    readings
        .iter()
        .map(|reading| {
            let chord_type = &CHORD_TYPES[reading.type_index];
            let root_name = spell(reading.root);
            let mut chord = Chord::new(root_name, chord_type);
            if let Some(b) = bass {
                chord = chord.with_bass(spell(b));
            }
            let missing = chord_type
                .intervals
                .iter()
                .filter(|i| reading.missing & (1 << i.semitones().rem_euclid(12)) != 0)
                .map(|&i| root_name.transpose(i))
                .collect();
            ChordCandidate { chord, fit: reading.fit, confidence: reading.weight / total * evidence, missing }
        })
        .filter(|candidate| candidate.confidence >= options.min_confidence)
        .take(options.max_candidates)
        .collect()
}
