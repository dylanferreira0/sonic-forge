use sf_theory::{chord_types, Accidentals, Chord, Interval, NoteName, PitchClass};
use std::collections::HashSet;

fn chord(symbol: &str) -> Chord {
    Chord::parse(symbol).unwrap_or_else(|e| panic!("{symbol}: {e}"))
}

fn names(notes: &[NoteName]) -> String {
    notes.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
}

fn spelled(symbol: &str) -> String {
    names(&chord(symbol).notes())
}

#[test]
fn the_common_chord_symbols() {
    assert_eq!(spelled("C"), "C E G");
    assert_eq!(spelled("Cm7"), "C Eb G Bb");
    assert_eq!(spelled("F#dim"), "F# A C");
    assert_eq!(spelled("Bbmaj9"), "Bb D F A C");
    assert_eq!(spelled("Gsus4"), "G C D");
    let slash = chord("C/E");
    assert_eq!(names(&slash.notes()), "C E G");
    assert_eq!(slash.slash_bass().unwrap().to_string(), "E");
    assert_eq!(slash.bass().to_string(), "E");
    assert_eq!(slash.bass_inversion(), Some(1));
}

#[test]
fn triads_and_open_chords() {
    for (symbol, expected) in [
        ("Cm", "C Eb G"),
        ("Cdim", "C Eb Gb"),
        ("Caug", "C E G#"),
        ("Csus2", "C D G"),
        ("C5", "C G"),
        ("D", "D F# A"),
        ("Ab", "Ab C Eb"),
        ("Abm", "Ab Cb Eb"),
        ("C#m", "C# E G#"),
        ("Bdim", "B D F"),
        ("F#", "F# A# C#"),
        ("Gbmaj7", "Gb Bb Db F"),
    ] {
        assert_eq!(spelled(symbol), expected, "{symbol}");
    }
}

#[test]
fn sixths_sevenths_and_added_notes() {
    for (symbol, expected) in [
        ("C6", "C E G A"),
        ("Cm6", "C Eb G A"),
        ("C69", "C E G A D"),
        ("C7", "C E G Bb"),
        ("Cmaj7", "C E G B"),
        ("CmMaj7", "C Eb G B"),
        ("Cdim7", "C Eb Gb Bbb"),
        ("Cm7b5", "C Eb Gb Bb"),
        ("C7sus4", "C F G Bb"),
        ("Cadd9", "C E G D"),
        ("Cmadd9", "C Eb G D"),
        ("D7", "D F# A C"),
        ("Ebmaj7", "Eb G Bb D"),
        ("F#m7b5", "F# A C E"),
        ("G#dim7", "G# B D F"),
        ("Db7", "Db F Ab Cb"),
        ("Bm7", "B D F# A"),
    ] {
        assert_eq!(spelled(symbol), expected, "{symbol}");
    }
}

#[test]
fn ninths_elevenths_and_thirteenths() {
    for (symbol, expected) in [
        ("C9", "C E G Bb D"),
        ("Cmaj9", "C E G B D"),
        ("Cm9", "C Eb G Bb D"),
        ("C11", "C E G Bb D F"),
        ("Cm11", "C Eb G Bb D F"),
        ("C13", "C E G Bb D A"),
        ("Cmaj13", "C E G B D A"),
        ("C7b9", "C E G Bb Db"),
        ("C7#9", "C E G Bb D#"),
        ("C7#5", "C E G# Bb"),
        ("C7#11", "C E G Bb F#"),
        ("Cmaj7#11", "C E G B F#"),
        ("C9sus4", "C F G Bb D"),
        ("Bbmaj9", "Bb D F A C"),
        ("F#m9", "F# A C# E G#"),
    ] {
        assert_eq!(spelled(symbol), expected, "{symbol}");
    }
}

#[test]
fn aliases_normalise_to_one_symbol() {
    for (written, normal) in [
        ("Cmin", "Cm"),
        ("C-", "Cm"),
        ("Cmi7", "Cm7"),
        ("Cmin7", "Cm7"),
        ("C-7", "Cm7"),
        ("CM7", "Cmaj7"),
        ("CMaj7", "Cmaj7"),
        ("CMAJ7", "Cmaj7"),
        ("C\u{394}", "Cmaj7"),
        ("C\u{394}7", "Cmaj7"),
        ("Cma7", "Cmaj7"),
        ("Cmaj", "C"),
        ("CM", "C"),
        ("Cmajor", "C"),
        ("Co", "Cdim"),
        ("C\u{b0}", "Cdim"),
        ("Co7", "Cdim7"),
        ("C\u{f8}", "Cm7b5"),
        ("C\u{f8}7", "Cm7b5"),
        ("Cmin7b5", "Cm7b5"),
        ("C+", "Caug"),
        ("Csus", "Csus4"),
        ("CDim", "Cdim"),
        ("CSUS4", "Csus4"),
        ("Cm(maj7)", "CmMaj7"),
        ("CmM7", "CmMaj7"),
        ("Cm7(b5)", "Cm7b5"),
        ("C7(#9)", "C7#9"),
        ("C6/9", "C69"),
        ("C+7", "C7#5"),
        ("Caug7", "C7#5"),
        ("C\u{266D}", "Cb"),
        ("C\u{266F}m", "C#m"),
        ("  Dm7  ", "Dm7"),
        ("dm7", "Dm7"),
        ("bbm7", "Bbm7"),
    ] {
        assert_eq!(chord(written).symbol(), normal, "{written}");
    }
}

#[test]
fn a_flat_root_wins_over_a_flat_five() {
    // "Bb5" is a B-flat power chord, never B with a flat five.
    assert_eq!(chord("Bb5").root().to_string(), "Bb");
    assert_eq!(spelled("Bb5"), "Bb F");
    assert_eq!(spelled("Ab9"), "Ab C Eb Gb Bb");
}

#[test]
fn alterations_replace_or_add_the_right_degree() {
    for (symbol, expected) in [
        ("C7b9", "C E G Bb Db"),
        ("C7(b9)", "C E G Bb Db"),
        ("C7(b9,#11)", "C E G Bb Db F#"),
        ("C7(b9)(#11)", "C E G Bb Db F#"),
        ("C7b5", "C E Gb Bb"),
        ("C9#11", "C E G Bb D F#"),
        ("C13b9", "C E G Bb Db A"),
        ("C13#11", "C E G Bb D F# A"),
        ("C7b13", "C E G Bb Ab"),
        ("Cmaj7#5", "C E G# B"),
        ("Cm7add11", "C Eb G Bb F"),
        ("Cm7#5", "C Eb G# Bb"),
        ("C7no5", "C E Bb"),
        ("Cmaj7no3", "C G B"),
        ("Cadd11", "C E G F"),
        ("C9add13", "C E G Bb D A"),
    ] {
        assert_eq!(spelled(symbol), expected, "{symbol}");
    }
    // A chord reached by alteration reports the canonical symbol of the same chord.
    assert_eq!(chord("C7(b9)").symbol(), "C7b9");
    assert_eq!(chord("C7b9").suffix(), "7b9");
    // One that is not a known type keeps its alterations in the symbol.
    assert_eq!(chord("C7(b9,#11)").symbol(), "C7b9#11");
}

#[test]
fn slash_chords() {
    let c_over_g = chord("C/G");
    assert_eq!(c_over_g.bass_inversion(), Some(2));
    assert_eq!(c_over_g.symbol(), "C/G");

    let a_minor_seven_over_g = chord("Am7/G");
    assert_eq!(a_minor_seven_over_g.bass_inversion(), Some(3));

    // A bass that is not a chord tone.
    let c_over_d = chord("C/D");
    assert_eq!(c_over_d.bass_inversion(), None);
    assert_eq!(c_over_d.slash_bass().unwrap().to_string(), "D");
    assert_eq!(names(&c_over_d.notes()), "C E G");

    // The bass is spelled as written, and a bass equal to the root is just the chord.
    assert_eq!(chord("Dm7/F#").slash_bass().unwrap().to_string(), "F#");
    assert_eq!(chord("C/C").slash_bass(), None);
    assert_eq!(chord("C/C").symbol(), "C");
    assert_eq!(chord("F#m7b5/C").symbol(), "F#m7b5/C");
    assert_eq!(chord("C-7/Bb").symbol(), "Cm7/Bb");

    // "6/9" is a quality, not a slash chord.
    assert_eq!(chord("C6/9").slash_bass(), None);
    assert_eq!(chord("C6/9/E").slash_bass().unwrap().to_string(), "E");
    assert_eq!(chord("C6/9/E").suffix(), "69");
}

#[test]
fn bad_symbols_are_errors_not_guesses() {
    for bad in [
        "", "H", "Cxyz", "C7#", "C7b", "C13#13", "Csus9", "C/", "/E", "C/E/G", "m7", "C7#4", "Cmaj7b11", "C7no", "C(",
        "Cno7", "Cadd",
    ] {
        assert!(Chord::parse(bad).is_err(), "{bad:?} should not parse");
    }
    let message = Chord::parse("Cxyz").unwrap_err().to_string();
    assert!(message.contains("Cxyz"), "{message}");
}

#[test]
fn inversions_rotate_the_chord_tones() {
    let c = chord("C");
    assert_eq!(c.inversion_count(), 3);
    assert_eq!(names(&c.inversion(0).unwrap()), "C E G");
    assert_eq!(names(&c.inversion(1).unwrap()), "E G C");
    assert_eq!(names(&c.inversion(2).unwrap()), "G C E");
    assert!(c.inversion(3).is_err());
    let all = c.inversions();
    assert_eq!(all.len(), 3);
    assert_eq!(names(&all[2]), "G C E");

    let cmaj7 = chord("Cmaj7");
    assert_eq!(cmaj7.inversion_count(), 4);
    assert_eq!(names(&cmaj7.inversion(3).unwrap()), "B C E G");

    let f_sharp_dim = chord("F#dim");
    assert_eq!(names(&f_sharp_dim.inversion(1).unwrap()), "A C F#");
}

#[test]
fn midi_voicings_for_each_inversion() {
    let c = chord("C");
    assert_eq!(c.midi_notes(4, 0).unwrap(), vec![60, 64, 67]);
    assert_eq!(c.midi_notes(4, 1).unwrap(), vec![64, 67, 72]);
    assert_eq!(c.midi_notes(4, 2).unwrap(), vec![67, 72, 76]);
    assert!(c.midi_notes(4, 3).is_err());
    assert_eq!(c.midi_notes(3, 0).unwrap(), vec![48, 52, 55]);

    assert_eq!(chord("Cmaj7").midi_notes(4, 3).unwrap(), vec![71, 72, 76, 79]);
    assert_eq!(chord("C9").midi_notes(4, 0).unwrap(), vec![60, 64, 67, 70, 74]);
    assert_eq!(chord("F#dim").midi_notes(3, 0).unwrap(), vec![54, 57, 60]);
    assert_eq!(chord("Bb").midi_notes(3, 0).unwrap(), vec![58, 62, 65]);
}

#[test]
fn every_inversion_keeps_the_pitch_classes_and_puts_the_right_note_in_the_bass() {
    for symbol in ["C", "Am7", "F#dim", "Bbmaj9", "G13", "Dsus4", "E7#9", "Ab6"] {
        let chord = chord(symbol);
        let tones: HashSet<u8> = chord.pitch_classes().iter().map(|p| p.value()).collect();
        for inversion in 0..chord.inversion_count() {
            let midi = chord.midi_notes(4, inversion).unwrap();
            assert!(midi.windows(2).all(|w| w[0] < w[1]), "{symbol} inversion {inversion} ascends: {midi:?}");
            let pcs: HashSet<u8> = midi.iter().map(|&m| m % 12).collect();
            assert_eq!(pcs, tones, "{symbol} inversion {inversion}");
            let bass_name = &chord.inversion(inversion).unwrap()[0];
            assert_eq!(midi[0] % 12, bass_name.pitch_class().value(), "{symbol} inversion {inversion} bass");
        }
    }
}

#[test]
fn voicing_honours_the_slash_bass() {
    assert_eq!(chord("C/E").voicing(4).unwrap(), vec![64, 67, 72]);
    assert_eq!(chord("C/G").voicing(4).unwrap(), vec![67, 72, 76]);
    // The root is A4 = 69, so the seventh (G) in the bass is G5, with A5 C6 E6 stacked above it.
    assert_eq!(chord("Am7/G").voicing(4).unwrap(), vec![79, 81, 84, 88]);
    assert_eq!(chord("Am7/G").voicing(3).unwrap(), vec![67, 69, 72, 76]);
    assert_eq!(chord("C").voicing(4).unwrap(), vec![60, 64, 67]);
    // A bass that is not a chord tone sits below the chord.
    assert_eq!(chord("C/D").voicing(4).unwrap(), vec![50, 60, 64, 67]);
    assert_eq!(chord("C/Bb").voicing(4).unwrap(), vec![58, 60, 64, 67]);
    assert_eq!(chord("D/C").voicing(4).unwrap(), vec![60, 62, 66, 69]);
}

#[test]
fn voicings_that_leave_the_midi_range_are_rejected() {
    assert!(chord("C").midi_notes(10, 0).is_err());
    assert!(chord("C").midi_notes(9, 2).is_err());
    assert!(chord("C").midi_notes(-2, 0).is_err());
    assert!(chord("C").midi_notes(9, 0).is_ok()); // C9 = 120, E9 = 124, G9 = 127
    assert!(chord("C/D").voicing(-1).is_err());
}

#[test]
fn transposing_a_chord_keeps_the_spelling_right() {
    assert_eq!(chord("Cmaj7").transpose(Interval::parse("M2").unwrap()).symbol(), "Dmaj7");
    assert_eq!(chord("Bb7").transpose(Interval::parse("m3").unwrap()).symbol(), "Db7");
    assert_eq!(chord("Am7/G").transpose(Interval::parse("P5").unwrap()).symbol(), "Em7/D");
    assert_eq!(names(&chord("E").transpose(Interval::parse("M3").unwrap()).notes()), "G# B# D#");
    assert_eq!(chord("C").transpose_semitones(1, Accidentals::Sharps).symbol(), "C#");
    assert_eq!(chord("C").transpose_semitones(1, Accidentals::Flats).symbol(), "Db");
    assert_eq!(chord("Am7/G").transpose_semitones(2, Accidentals::Sharps).symbol(), "Bm7/A");
    assert_eq!(chord("Cmaj7").transpose_semitones(-12, Accidentals::Sharps).symbol(), "Cmaj7");
}

#[test]
fn the_chord_table_is_consistent() {
    let mut seen = HashSet::new();
    for chord_type in chord_types() {
        for text in std::iter::once(&chord_type.symbol).chain(chord_type.aliases.iter()) {
            assert!(seen.insert(*text), "{text:?} is claimed by two chord types");
        }
        let semitones: Vec<i32> = chord_type.intervals.iter().map(|i| i.semitones()).collect();
        assert_eq!(semitones[0], 0, "{}", chord_type.name);
        assert!(semitones.windows(2).all(|w| w[0] < w[1]), "{} ascends", chord_type.name);
        assert!((0.0..=1.0).contains(&chord_type.prior), "{}", chord_type.name);
    }
}

#[test]
fn every_chord_type_on_every_root_builds_the_right_pitch_classes_and_round_trips() {
    let roots = ["C", "C#", "Db", "D", "Eb", "E", "F", "F#", "Gb", "G", "Ab", "A", "Bb", "B"];
    for root in roots {
        for chord_type in chord_types() {
            let text = format!("{root}{}", chord_type.symbol);
            let built = chord(&text);
            let root_pc = NoteName::parse(root).unwrap().pitch_class();
            let expected: Vec<PitchClass> =
                chord_type.intervals.iter().map(|i| root_pc.transpose(i.semitones())).collect();
            assert_eq!(built.pitch_classes(), expected, "{text}");
            assert_eq!(built.symbol(), text, "{text} keeps its canonical symbol");
            assert_eq!(chord(&built.symbol()), built, "{text} round-trips");
            for alias in chord_type.aliases {
                assert_eq!(chord(&format!("{root}{alias}")), built, "{root}{alias}");
            }
            // A slash chord on top keeps the quality.
            let with_bass = chord(&format!("{text}/{}", built.notes()[1]));
            assert_eq!(with_bass.suffix(), built.suffix());
            assert_eq!(with_bass.bass_inversion(), Some(1), "{text}/...");
        }
    }
}
