//! The table of chord qualities. One table drives both building chords from symbols and
//! recognising them from notes, so the two can never disagree.
//!
//! Conventions worth knowing:
//! * Extended chords are spelled in full: `9` is 1 3 5 b7 9 and `11` is 1 3 5 b7 9 11.
//! * `13` chords leave out the 11th (it clashes with the major third), the usual convention.
//! * `m11` and `m13` keep their fifth; recognition lets a voicing leave out the fifth.

use crate::interval::{Interval, Quality};

/// One chord quality: its canonical symbol suffix, names people also write, its spelled
/// intervals above the root (ascending), and how common it is (used to break ties).
#[derive(Debug)]
pub struct ChordType {
    /// The canonical suffix after the root: `""` for major, `"m7"`, `"maj9"`, `"7#9"`.
    pub symbol: &'static str,
    /// A readable name such as "dominant seventh".
    pub name: &'static str,
    /// Other suffixes that mean the same thing, such as `"min7"` and `"-7"` for `"m7"`.
    pub aliases: &'static [&'static str],
    /// Intervals above the root, ascending by size, starting with the unison.
    pub intervals: &'static [Interval],
    /// 0 to 1: how likely a player means this chord over an equally good fit. Only breaks ties.
    pub prior: f64,
}

const ROOT: Interval = Interval::UNISON;
const MAJ2: Interval = Interval::MAJOR_SECOND;
const MIN3: Interval = Interval::MINOR_THIRD;
const MAJ3: Interval = Interval::MAJOR_THIRD;
const P4: Interval = Interval::PERFECT_FOURTH;
const D5: Interval = Interval::DIMINISHED_FIFTH;
const P5: Interval = Interval::PERFECT_FIFTH;
const A5: Interval = Interval::AUGMENTED_FIFTH;
const MAJ6: Interval = Interval::MAJOR_SIXTH;
const D7: Interval = Interval::DIMINISHED_SEVENTH;
const MIN7: Interval = Interval::MINOR_SEVENTH;
const MAJ7: Interval = Interval::MAJOR_SEVENTH;
const MIN9: Interval = Interval::raw(Quality::Minor, 9);
const MAJ9: Interval = Interval::raw(Quality::Major, 9);
const A9: Interval = Interval::raw(Quality::Augmented, 9);
const P11: Interval = Interval::raw(Quality::Perfect, 11);
const A11: Interval = Interval::raw(Quality::Augmented, 11);
const MAJ13: Interval = Interval::raw(Quality::Major, 13);

macro_rules! chord {
    ($symbol:expr, $name:expr, [$($alias:expr),*], [$($interval:expr),+], $prior:expr) => {
        ChordType { symbol: $symbol, name: $name, aliases: &[$($alias),*], intervals: &[$($interval),+], prior: $prior }
    };
}

pub static CHORD_TYPES: [ChordType; 42] = [
    // Triads and open chords.
    chord!("", "major", ["M", "maj", "major"], [ROOT, MAJ3, P5], 1.00),
    chord!("m", "minor", ["min", "-", "mi", "minor"], [ROOT, MIN3, P5], 1.00),
    chord!("dim", "diminished", ["o", "\u{b0}"], [ROOT, MIN3, D5], 0.95),
    chord!("aug", "augmented", ["+"], [ROOT, MAJ3, A5], 0.95),
    chord!("sus2", "suspended second", [], [ROOT, MAJ2, P5], 0.93),
    chord!("sus4", "suspended fourth", ["sus"], [ROOT, P4, P5], 0.93),
    chord!("5", "power chord", [], [ROOT, P5], 0.90),
    // Sixths.
    chord!("6", "major sixth", ["M6", "maj6"], [ROOT, MAJ3, P5, MAJ6], 0.92),
    chord!("m6", "minor sixth", ["min6", "-6", "mi6"], [ROOT, MIN3, P5, MAJ6], 0.92),
    chord!("69", "six nine", ["6/9", "6add9", "6add2"], [ROOT, MAJ3, P5, MAJ6, MAJ9], 0.88),
    // Sevenths.
    chord!("7", "dominant seventh", ["dom7"], [ROOT, MAJ3, P5, MIN7], 0.98),
    chord!("maj7", "major seventh", ["M7", "\u{394}", "\u{394}7", "ma7", "major7"], [ROOT, MAJ3, P5, MAJ7], 0.98),
    chord!("m7", "minor seventh", ["min7", "-7", "mi7"], [ROOT, MIN3, P5, MIN7], 0.98),
    chord!(
        "mMaj7",
        "minor major seventh",
        ["mM7", "mmaj7", "minMaj7", "minmaj7", "-maj7", "-M7", "m\u{394}", "m\u{394}7"],
        [ROOT, MIN3, P5, MAJ7],
        0.90
    ),
    chord!("dim7", "diminished seventh", ["o7", "\u{b0}7"], [ROOT, MIN3, D5, D7], 0.93),
    chord!(
        "m7b5",
        "half-diminished seventh",
        ["\u{f8}", "\u{f8}7", "min7b5", "-7b5", "halfdim", "halfdim7", "half-dim", "half-dim7"],
        [ROOT, MIN3, D5, MIN7],
        0.95
    ),
    chord!("7#5", "augmented seventh", ["aug7", "+7", "7+5", "7aug"], [ROOT, MAJ3, A5, MIN7], 0.90),
    chord!("7b5", "seventh flat five", [], [ROOT, MAJ3, D5, MIN7], 0.88),
    chord!("maj7#5", "major seventh sharp five", ["M7#5", "maj7+5", "+maj7", "+M7"], [ROOT, MAJ3, A5, MAJ7], 0.88),
    chord!("maj7#11", "major seventh sharp eleven", ["M7#11"], [ROOT, MAJ3, P5, MAJ7, A11], 0.88),
    chord!("7sus4", "seventh suspended fourth", ["7sus"], [ROOT, P4, P5, MIN7], 0.92),
    chord!("7sus2", "seventh suspended second", [], [ROOT, MAJ2, P5, MIN7], 0.85),
    // Added notes.
    chord!("add9", "added ninth", ["add2"], [ROOT, MAJ3, P5, MAJ9], 0.93),
    chord!("madd9", "minor added ninth", ["minadd9", "-add9", "madd2"], [ROOT, MIN3, P5, MAJ9], 0.92),
    chord!("add11", "added eleventh", ["add4"], [ROOT, MAJ3, P5, P11], 0.85),
    // Ninths.
    chord!("9", "dominant ninth", [], [ROOT, MAJ3, P5, MIN7, MAJ9], 0.96),
    chord!("maj9", "major ninth", ["M9", "\u{394}9", "major9"], [ROOT, MAJ3, P5, MAJ7, MAJ9], 0.95),
    chord!("m9", "minor ninth", ["min9", "-9", "mi9"], [ROOT, MIN3, P5, MIN7, MAJ9], 0.95),
    chord!("9sus4", "ninth suspended fourth", ["9sus"], [ROOT, P4, P5, MIN7, MAJ9], 0.88),
    chord!("7b9", "seventh flat nine", [], [ROOT, MAJ3, P5, MIN7, MIN9], 0.88),
    chord!("7#9", "seventh sharp nine", [], [ROOT, MAJ3, P5, MIN7, A9], 0.88),
    chord!("7#11", "seventh sharp eleven", [], [ROOT, MAJ3, P5, MIN7, A11], 0.85),
    // Elevenths and thirteenths.
    chord!("11", "dominant eleventh", [], [ROOT, MAJ3, P5, MIN7, MAJ9, P11], 0.90),
    chord!("m11", "minor eleventh", ["min11", "-11", "mi11"], [ROOT, MIN3, P5, MIN7, MAJ9, P11], 0.92),
    chord!("maj11", "major eleventh", ["M11"], [ROOT, MAJ3, P5, MAJ7, MAJ9, P11], 0.85),
    chord!("13", "dominant thirteenth", [], [ROOT, MAJ3, P5, MIN7, MAJ9, MAJ13], 0.92),
    chord!("maj13", "major thirteenth", ["M13"], [ROOT, MAJ3, P5, MAJ7, MAJ9, MAJ13], 0.90),
    chord!("m13", "minor thirteenth", ["min13", "-13", "mi13"], [ROOT, MIN3, P5, MIN7, MAJ9, MAJ13], 0.90),
    // Common altered and extended variants kept as their own types so they can be recognised.
    chord!("m7#5", "minor seventh sharp five", [], [ROOT, MIN3, A5, MIN7], 0.55),
    chord!("m69", "minor six nine", ["m6/9"], [ROOT, MIN3, P5, MAJ6, MAJ9], 0.80),
    chord!("9#11", "ninth sharp eleven", [], [ROOT, MAJ3, P5, MIN7, MAJ9, A11], 0.78),
    chord!("maj9#11", "major ninth sharp eleven", [], [ROOT, MAJ3, P5, MAJ7, MAJ9, A11], 0.80),
];
