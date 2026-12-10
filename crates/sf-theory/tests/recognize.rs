use sf_theory::{
    chord_types, recognize_midi, recognize_midi_with, recognize_notes, recognize_pitch_classes, Accidentals, Chord,
    ChordCandidate, Note, PitchClass, RecognizeOptions,
};
use std::collections::HashSet;

fn symbols(candidates: &[ChordCandidate]) -> Vec<String> {
    candidates.iter().map(|c| c.symbol()).collect()
}

fn midi_of(symbol: &str, octave: i32) -> Vec<u8> {
    Chord::parse(symbol).unwrap().voicing(octave).unwrap()
}

fn notes(names: &[&str]) -> Vec<Note> {
    names.iter().map(|n| Note::parse(n).unwrap()).collect()
}

#[test]
fn no_two_chord_types_share_the_same_pitch_classes() {
    // Otherwise recognition could not tell them apart even in principle.
    let mut seen: Vec<(Vec<i32>, &str)> = Vec::new();
    for chord_type in chord_types() {
        let mut set: Vec<i32> = chord_type.intervals.iter().map(|i| i.semitones() % 12).collect();
        set.sort();
        for (other, name) in &seen {
            assert_ne!(&set, other, "{} and {} are the same notes", chord_type.name, name);
        }
        seen.push((set, chord_type.name));
    }
}

#[test]
fn every_chord_type_is_recognised_in_root_position_on_several_roots() {
    for root in ["C", "F#", "Bb", "Eb", "A", "D"] {
        for chord_type in chord_types() {
            let symbol = format!("{root}{}", chord_type.symbol);
            let midi = midi_of(&symbol, 3);
            let found = recognize_midi(&midi);
            assert!(!found.is_empty(), "{symbol} {midi:?} found nothing");
            assert_eq!(found[0].symbol(), symbol, "{symbol} {midi:?} gave {:?}", symbols(&found));
            assert_eq!(found[0].fit, 1.0, "{symbol}");
            assert!(found[0].missing.is_empty(), "{symbol}");
        }
    }
}

#[test]
fn inversions_come_back_as_slash_chords() {
    let first = recognize_midi(&[64, 67, 72]); // E G C
    assert_eq!(first[0].symbol(), "C/E");
    assert!(first[0].confidence > 0.9, "{}", first[0].confidence);
    assert_eq!(first[0].chord.bass_inversion(), Some(1));

    let second = recognize_midi(&[55, 60, 64]); // G C E
    assert_eq!(second[0].symbol(), "C/G");
    assert_eq!(second[0].chord.bass_inversion(), Some(2));

    let seventh_in_bass = recognize_midi(&midi_of("Bbmaj7/A", 3));
    assert_eq!(seventh_in_bass[0].symbol(), "Bbmaj7/A");
}

#[test]
fn the_same_notes_with_a_different_bass_change_the_ranking() {
    // A C E G: Am7 when A is lowest, C6 when C is lowest.
    let a_bass = recognize_midi(&[45, 60, 64, 67]);
    assert_eq!(a_bass[0].symbol(), "Am7");
    assert_eq!(a_bass[1].symbol(), "C6/A");
    assert!(a_bass[0].confidence > 0.6 && a_bass[1].confidence < 0.4, "{a_bass:?}");

    let c_bass = recognize_midi(&[48, 57, 64, 67]);
    assert_eq!(c_bass[0].symbol(), "C6");
    assert_eq!(c_bass[1].symbol(), "Am7/C");
}

#[test]
fn without_a_bass_an_ambiguous_set_is_split_not_forced() {
    let pcs: Vec<PitchClass> = [9, 0, 4, 7].iter().map(|&p| PitchClass::new(p)).collect();
    let found = recognize_pitch_classes(&pcs, None, &RecognizeOptions::default());
    assert_eq!(found.len(), 2, "{:?}", symbols(&found));
    let names: HashSet<String> = symbols(&found).into_iter().collect();
    assert_eq!(names, HashSet::from(["Am7".to_string(), "C6".to_string()]));
    let (top, second) = (&found[0], &found[1]);
    assert!(top.confidence < 0.6, "no single reading should dominate: {}", top.confidence);
    assert!(top.confidence - second.confidence < 0.15, "{} vs {}", top.confidence, second.confidence);
}

#[test]
fn a_diminished_seventh_has_four_equal_roots_and_the_bass_breaks_the_tie() {
    let found = recognize_midi(&[60, 63, 66, 69]);
    assert_eq!(found.len(), 4);
    assert_eq!(found[0].symbol(), "Cdim7");
    let rest: HashSet<String> = symbols(&found[1..]).into_iter().collect();
    assert_eq!(rest, HashSet::from(["Ebdim7/C".to_string(), "F#dim7/C".to_string(), "Adim7/C".to_string()]));
    assert!(found[0].confidence > found[1].confidence);
    // The three inversions are equally likely.
    assert!((found[1].confidence - found[3].confidence).abs() < 1e-9);
}

#[test]
fn the_confidences_never_add_up_to_more_than_the_evidence() {
    for midi in [
        vec![60, 64, 67],
        vec![60, 63, 66, 69],
        vec![57, 60, 64, 67],
        vec![60, 64, 70],
        vec![60, 62, 64, 67, 69],
        vec![48, 52, 55, 59],
    ] {
        let found = recognize_midi(&midi);
        assert!(!found.is_empty(), "{midi:?}");
        let total: f64 = found.iter().map(|c| c.confidence).sum();
        let best_fit = found.iter().map(|c| c.fit).fold(0.0, f64::max);
        assert!(total <= best_fit + 1e-9, "{midi:?}: {total} > {best_fit}");
        for window in found.windows(2) {
            assert!(window[0].confidence >= window[1].confidence - 1e-12, "ranked: {midi:?}");
        }
        for candidate in &found {
            assert!((0.0..=1.0).contains(&candidate.confidence));
            assert!((0.0..=1.0).contains(&candidate.fit));
        }
    }
}

#[test]
fn a_major_seventh_is_also_a_minor_triad_over_its_root() {
    let found = recognize_midi(&[48, 52, 55, 59]); // C E G B
    assert_eq!(found[0].symbol(), "Cmaj7");
    assert_eq!(found[1].symbol(), "Em/C");
    assert!(found[0].confidence > 0.75, "{}", found[0].confidence);
    assert!(found[1].confidence > 0.1, "{}", found[1].confidence);
}

#[test]
fn a_bass_that_is_not_a_chord_tone_gives_a_slash_chord_among_the_candidates() {
    let found = recognize_midi(&midi_of("C/D", 4)); // D C E G
    assert!(symbols(&found).contains(&"C/D".to_string()), "{:?}", symbols(&found));
    // The alternative reading, D9sus4 with no fifth, is listed too.
    assert!(symbols(&found).contains(&"D9sus4".to_string()), "{:?}", symbols(&found));
    let c_over_d = found.iter().find(|c| c.symbol() == "C/D").unwrap();
    assert_eq!(c_over_d.chord.bass_inversion(), None);
}

#[test]
fn leaving_out_the_fifth_lowers_the_fit_and_names_what_is_missing() {
    let found = recognize_midi(&[60, 64, 70]); // C E Bb
    assert_eq!(found[0].symbol(), "C7");
    assert!(found[0].fit < 1.0 && found[0].fit > 0.8, "{}", found[0].fit);
    assert_eq!(found[0].missing.iter().map(|n| n.to_string()).collect::<Vec<_>>(), vec!["G"]);
    assert!(found[0].confidence < 0.95);

    let dyad = recognize_midi(&[60, 64]);
    assert_eq!(dyad[0].symbol(), "C");
    assert_eq!(dyad[0].missing[0].to_string(), "G");
}

#[test]
fn an_extension_may_be_left_out_but_the_defining_tone_may_not() {
    // C13 shell: root, third, seventh, thirteenth. The fifth and ninth are missing.
    let found = recognize_midi(&[48, 52, 58, 69]); // C E Bb A
    assert_eq!(found[0].symbol(), "C13");
    assert_eq!(found[0].missing.len(), 2);
    // Without the thirteenth it is only a seventh chord with an added sixth, never a 13.
    let found = recognize_midi(&[48, 52, 58, 62]); // C E Bb D
    assert_eq!(found[0].symbol(), "C9");
    assert!(!symbols(&found).contains(&"C13".to_string()));
}

#[test]
fn power_chords_and_their_inversion() {
    let found = recognize_midi(&[60, 67]);
    assert_eq!(found[0].symbol(), "C5");
    assert!(found[0].confidence > 0.7, "{}", found[0].confidence);
}

#[test]
fn redundant_readings_are_not_listed_alongside_the_better_one() {
    // A bare third-plus-fifth is C/E, not also "C5 over E" or a fifth-less sus chord.
    assert_eq!(symbols(&recognize_midi(&[64, 67, 72])), vec!["C/E"]);
    // A bare fifth is C5 only: a fourth-less "Gsus4 over C" is not a second opinion, it is the same two notes.
    assert_eq!(symbols(&recognize_midi(&[60, 67])), vec!["C5"]);
    // A C6 in first inversion over A is not also "C over A", and Am7's own inversions do not repeat.
    assert_eq!(symbols(&recognize_midi(&[45, 60, 64, 67])), vec!["Am7", "C6/A"]);
    assert_eq!(symbols(&recognize_midi(&[50, 53, 57, 60])), vec!["Dm7", "F6/D"]);
    // The diminished triad over a diminished seventh's bass is just that chord's inversion.
    assert!(!symbols(&recognize_midi(&[60, 63, 66, 69])).contains(&"Ebdim/C".to_string()));
    // Two readings of the same notes over the same root and role are not both listed.
    let lydian = symbols(&recognize_midi(&Chord::parse("Cmaj7#11").unwrap().voicing(3).unwrap()));
    assert_eq!(lydian.iter().filter(|s| s.starts_with("Cmaj")).count(), 1, "{lydian:?}");
    // An upper extension in the bass needs the whole chord: Gm11 minus two notes is not offered over C.
    assert_eq!(symbols(&recognize_midi(&[48, 53, 55, 58])), vec!["C7sus4"]);
}

#[test]
fn things_that_are_not_chords_return_nothing() {
    assert!(recognize_midi(&[]).is_empty());
    assert!(recognize_midi(&[60]).is_empty());
    assert!(recognize_midi(&[60, 72, 84]).is_empty()); // one pitch class in three octaves
    assert!(recognize_midi(&[60, 61, 62]).is_empty()); // a chromatic cluster
    assert!(recognize_midi(&[200, 201]).is_empty()); // not MIDI
}

#[test]
fn order_and_octave_doubling_do_not_change_the_answer() {
    let base = symbols(&recognize_midi(&[48, 52, 55]));
    assert_eq!(symbols(&recognize_midi(&[55, 48, 52])), base);
    assert_eq!(symbols(&recognize_midi(&[48, 52, 55, 60, 64, 67, 72])), base);
    assert_eq!(symbols(&recognize_midi(&[48, 48, 52, 55])), base);
    // Spread voicings across the keyboard read the same.
    assert_eq!(recognize_midi(&[36, 55, 64, 72])[0].symbol(), "C");
}

#[test]
fn spelled_notes_keep_their_spelling() {
    assert_eq!(recognize_notes(&notes(&["Db4", "F4", "Ab4"]))[0].symbol(), "Db");
    assert_eq!(recognize_notes(&notes(&["C#4", "E#4", "G#4"]))[0].symbol(), "C#");
    assert_eq!(recognize_notes(&notes(&["Cb4", "Eb4", "Gb4"]))[0].symbol(), "Cb");
    assert_eq!(recognize_notes(&notes(&["F#3", "A3", "C4", "E4"]))[0].symbol(), "F#m7b5");
    assert_eq!(recognize_notes(&notes(&["Gb3", "A3", "C4", "E4"]))[0].symbol(), "Gbm7b5");
}

#[test]
fn spelling_options_choose_root_names_for_plain_midi() {
    let c_sharp_major = [61, 65, 68];
    assert_eq!(recognize_midi(&c_sharp_major)[0].symbol(), "Db");
    let sharps = RecognizeOptions { prefer: Some(Accidentals::Sharps), ..RecognizeOptions::default() };
    assert_eq!(recognize_midi_with(&c_sharp_major, &sharps)[0].symbol(), "C#");
    let flats = RecognizeOptions { prefer: Some(Accidentals::Flats), ..RecognizeOptions::default() };
    assert_eq!(recognize_midi_with(&[66, 70, 73], &flats)[0].symbol(), "Gb");
    assert_eq!(recognize_midi(&[66, 70, 73])[0].symbol(), "F#");
}

#[test]
fn the_number_of_candidates_can_be_limited() {
    let one = RecognizeOptions { max_candidates: 1, ..RecognizeOptions::default() };
    assert_eq!(recognize_midi_with(&[60, 63, 66, 69], &one).len(), 1);
    let all = RecognizeOptions { max_candidates: 10, min_confidence: 0.0, ..RecognizeOptions::default() };
    assert_eq!(recognize_midi_with(&[60, 63, 66, 69], &all).len(), 4);
    let strict = RecognizeOptions { min_confidence: 0.4, ..RecognizeOptions::default() };
    assert_eq!(recognize_midi_with(&[60, 63, 66, 69], &strict).len(), 1);
}

#[test]
fn pitch_classes_with_and_without_a_bass() {
    let pcs: Vec<PitchClass> = [0, 4, 7].iter().map(|&p| PitchClass::new(p)).collect();
    let options = RecognizeOptions::default();
    assert_eq!(recognize_pitch_classes(&pcs, None, &options)[0].symbol(), "C");
    assert_eq!(recognize_pitch_classes(&pcs, Some(PitchClass::new(4)), &options)[0].symbol(), "C/E");
    // A bass that is not among the notes is added to them.
    let with_extra_bass = recognize_pitch_classes(&pcs, Some(PitchClass::new(2)), &options);
    assert!(symbols(&with_extra_bass).contains(&"C/D".to_string()));
}

#[test]
fn a_run_of_real_progression_voicings_is_read_back_chord_by_chord() {
    // I-vi-ii-V-I in C, a jazz turnaround, and a pop loop in A, voiced as the library voices them.
    let progression = [
        "C", "Am7", "Dm7", "G7", "Cmaj7", "Fmaj7", "Em7", "A7", "D7", "Bm7b5", "E7", "Am", "F", "G", "Bb", "Gm7", "C7",
        "Ebmaj7",
    ];
    for symbol in progression {
        let expected = Chord::parse(symbol).unwrap().symbol();
        for octave in [2, 3, 4] {
            let found = recognize_midi(&midi_of(symbol, octave));
            assert_eq!(found[0].symbol(), expected, "{symbol} at octave {octave}");
        }
    }
}

#[test]
fn common_inversions_of_a_progression_are_still_found() {
    // Smooth voicings: C/E G/D Am/C F/A.
    for (symbol, midi) in
        [("C/E", vec![52, 55, 60]), ("G/D", vec![50, 55, 59]), ("Am/C", vec![48, 57, 64]), ("F/A", vec![57, 60, 65])]
    {
        let found = recognize_midi(&midi);
        assert_eq!(found[0].symbol(), symbol, "{midi:?} -> {:?}", symbols(&found));
    }
}
