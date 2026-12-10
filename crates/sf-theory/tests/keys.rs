use sf_theory::{
    estimate_key, estimate_key_from_histogram, pitch_class_histogram, Chord, Key, KeyCandidate, Mode, Note, TimedNote,
};
use std::collections::HashSet;

fn key(text: &str) -> Key {
    Key::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// Block chords, each held for `beats`.
fn progression(chords: &[&str], beats: f64) -> Vec<TimedNote> {
    let mut notes = Vec::new();
    for (i, symbol) in chords.iter().enumerate() {
        for pitch in Chord::parse(symbol).unwrap().voicing(3).unwrap() {
            notes.push(TimedNote::new(pitch, i as f64 * beats, beats));
        }
    }
    notes
}

/// A melody written as (note name, duration in beats).
fn melody(tune: &[(&str, f64)]) -> Vec<TimedNote> {
    let mut start = 0.0;
    tune.iter()
        .map(|&(name, duration)| {
            let note = TimedNote::new(Note::parse(name).unwrap().midi(), start, duration);
            start += duration;
            note
        })
        .collect()
}

fn names(candidates: &[KeyCandidate], count: usize) -> Vec<String> {
    candidates.iter().take(count).map(|c| c.key.to_string()).collect()
}

#[test]
fn keys_parse_and_print() {
    assert_eq!(key("C major").to_string(), "C major");
    assert_eq!(key("F# minor").to_string(), "F# minor");
    assert_eq!(key("Bb major").to_string(), "Bb major");
    assert_eq!(key("Am").to_string(), "A minor");
    assert_eq!(key("C#m").to_string(), "C# minor");
    assert_eq!(key("a minor").to_string(), "A minor");
    assert_eq!(key("G").to_string(), "G major");
    assert_eq!(key("Eb maj").to_string(), "Eb major");
    assert_eq!(key("D min").to_string(), "D minor");
    assert_eq!(key("F M").mode, Mode::Major);
    for bad in ["", "H major", "C dorian", "C major minor", "major", "Cx"] {
        assert!(Key::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn key_signatures() {
    for (text, expected) in [
        ("C major", 0),
        ("G major", 1),
        ("D major", 2),
        ("A major", 3),
        ("E major", 4),
        ("B major", 5),
        ("F# major", 6),
        ("F major", -1),
        ("Bb major", -2),
        ("Eb major", -3),
        ("Ab major", -4),
        ("Db major", -5),
        ("A minor", 0),
        ("E minor", 1),
        ("B minor", 2),
        ("F# minor", 3),
        ("C# minor", 4),
        ("D minor", -1),
        ("G minor", -2),
        ("C minor", -3),
    ] {
        assert_eq!(key(text).signature(), expected, "{text}");
    }
}

#[test]
fn relative_and_parallel_keys() {
    assert_eq!(key("C major").relative().to_string(), "A minor");
    assert_eq!(key("A minor").relative().to_string(), "C major");
    assert_eq!(key("Eb major").relative().to_string(), "C minor");
    assert_eq!(key("F# minor").relative().to_string(), "A major");
    assert_eq!(key("C major").parallel().to_string(), "C minor");
    assert_eq!(key("Bb minor").parallel().to_string(), "Bb major");
    assert_eq!(key("C major").relative().signature(), key("C major").signature());
}

#[test]
fn a_keys_scale_holds_its_notes() {
    let notes = |text: &str| key(text).scale().notes().iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    assert_eq!(notes("D major"), "D E F# G A B C#");
    assert_eq!(notes("A minor"), "A B C D E F G");
    assert_eq!(notes("Eb minor"), "Eb F Gb Ab Bb Cb Db");
}

#[test]
fn histogram_adds_up_durations_per_pitch_class() {
    let notes = [TimedNote::new(60, 0.0, 1.0), TimedNote::new(72, 1.0, 2.0), TimedNote::new(64, 3.0, 0.5)];
    let h = pitch_class_histogram(&notes);
    assert_eq!(h[0], 3.0);
    assert_eq!(h[4], 0.5);
    assert_eq!(h.iter().sum::<f64>(), 3.5);
    // Silent, negative, non-finite and non-MIDI notes count for nothing.
    let junk = [
        TimedNote::new(60, 0.0, 0.0),
        TimedNote::new(61, 0.0, -1.0),
        TimedNote::new(62, 0.0, f64::NAN),
        TimedNote::new(63, 0.0, f64::INFINITY),
        TimedNote::new(200, 0.0, 1.0),
    ];
    assert_eq!(pitch_class_histogram(&junk), [0.0; 12]);
}

#[test]
fn a_pop_loop_in_c_is_c_major() {
    let found = estimate_key(&progression(&["C", "G", "Am", "F"], 4.0));
    assert_eq!(found[0].key.to_string(), "C major");
    assert!(found[0].confidence > 0.5, "{}", found[0].confidence);
}

#[test]
fn the_same_loop_starting_on_the_minor_chord_is_ambiguous_between_the_relative_keys() {
    // Am F C G holds exactly the notes of C major and A minor, so both must be offered.
    let found = estimate_key(&progression(&["Am", "F", "C", "G"], 4.0));
    let top_two: HashSet<String> = names(&found, 2).into_iter().collect();
    assert_eq!(top_two, HashSet::from(["C major".to_string(), "A minor".to_string()]), "{:?}", names(&found, 4));
    assert!(found[0].confidence < 0.75, "should not be sure: {}", found[0].confidence);
    assert!(found[0].confidence + found[1].confidence > 0.6);
}

#[test]
fn a_minor_cadence_with_a_raised_seventh_is_a_minor() {
    let found = estimate_key(&progression(&["Am", "Dm", "E7", "Am"], 4.0));
    assert_eq!(found[0].key.to_string(), "A minor", "{:?}", names(&found, 4));
}

#[test]
fn a_major_ii_v_i_is_in_its_key() {
    let found = estimate_key(&progression(&["Dm7", "G7", "Cmaj7", "Cmaj7"], 4.0));
    assert_eq!(found[0].key.to_string(), "C major", "{:?}", names(&found, 4));
    let flat = estimate_key(&progression(&["Cm7", "F7", "Bbmaj7", "Bbmaj7"], 4.0));
    assert_eq!(flat[0].key.to_string(), "Bb major", "{:?}", names(&flat, 4));
}

#[test]
fn the_sharp_side_progressions_are_found_too() {
    let d = estimate_key(&progression(&["D", "A", "Bm", "G"], 4.0));
    assert_eq!(d[0].key.to_string(), "D major", "{:?}", names(&d, 4));
    let e_minor = estimate_key(&progression(&["Em", "C", "G", "D"], 4.0));
    let top_two: HashSet<String> = names(&e_minor, 2).into_iter().collect();
    assert!(top_two.contains("E minor") || top_two.contains("G major"), "{:?}", names(&e_minor, 4));
}

#[test]
fn a_twelve_bar_blues_keeps_its_tonic_in_the_running_but_stays_open() {
    // E7 E7 E7 E7 | A7 A7 E7 E7 | B7 A7 E7 B7 with seventh chords throughout: every chord is
    // dominant, so no major or minor key is a clean fit.
    let blues = ["E7", "E7", "E7", "E7", "A7", "A7", "E7", "E7", "B7", "A7", "E7", "B7"];
    let found = estimate_key(&progression(&blues, 4.0));
    let top_three = names(&found, 3);
    assert!(top_three.contains(&"E major".to_string()) || top_three.contains(&"A major".to_string()), "{top_three:?}");
    assert!(found[0].confidence < 0.8, "a blues is not a clean major key: {}", found[0].confidence);
}

/// All sixteen bars of Beethoven's "Ode to Joy" melody in C major.
fn ode_to_joy() -> Vec<(&'static str, f64)> {
    let phrase_a = |ending: [(&'static str, f64); 3]| {
        let mut bars = vec![
            ("E4", 1.0),
            ("E4", 1.0),
            ("F4", 1.0),
            ("G4", 1.0),
            ("G4", 1.0),
            ("F4", 1.0),
            ("E4", 1.0),
            ("D4", 1.0),
            ("C4", 1.0),
            ("C4", 1.0),
            ("D4", 1.0),
            ("E4", 1.0),
        ];
        bars.extend(ending);
        bars
    };
    let mut tune = phrase_a([("E4", 1.5), ("D4", 0.5), ("D4", 2.0)]);
    tune.extend(phrase_a([("D4", 1.5), ("C4", 0.5), ("C4", 2.0)]));
    tune.extend([
        ("D4", 1.0),
        ("D4", 1.0),
        ("E4", 1.0),
        ("C4", 1.0),
        ("D4", 1.0),
        ("E4", 0.5),
        ("F4", 0.5),
        ("E4", 1.0),
        ("C4", 1.0),
        ("D4", 1.0),
        ("E4", 0.5),
        ("F4", 0.5),
        ("E4", 1.0),
        ("D4", 1.0),
        ("C4", 1.0),
        ("D4", 1.0),
        ("G3", 2.0),
    ]);
    tune.extend(phrase_a([("D4", 1.5), ("C4", 0.5), ("C4", 2.0)]));
    tune
}

#[test]
fn the_whole_of_ode_to_joy_is_c_major_and_a_tone_higher_it_is_d_major() {
    let c = melody(&ode_to_joy());
    let found = estimate_key(&c);
    assert_eq!(found[0].key.to_string(), "C major", "{:?}", names(&found, 4));
    // The tune only uses five pitch classes, so confidence is modest in absolute terms, but C major
    // must clearly beat the runner-up.
    assert!(found[0].confidence > 2.0 * found[1].confidence, "{} vs {}", found[0].confidence, found[1].confidence);

    let d: Vec<TimedNote> = c.iter().map(|n| TimedNote { pitch: n.pitch + 2, ..*n }).collect();
    assert_eq!(estimate_key(&d)[0].key.to_string(), "D major");
}

#[test]
fn a_five_note_fragment_of_ode_to_joy_is_open_to_several_keys() {
    // The first phrase uses only C D E F G, which fits E minor, D minor and G major almost
    // as well as C major. The answer must show that instead of choosing one.
    let fragment = melody(&ode_to_joy()[..15]);
    let found = estimate_key(&fragment);
    assert!(names(&found, 3).contains(&"C major".to_string()), "{:?}", names(&found, 4));
    assert!(found[0].confidence < 0.5, "should not be sure: {}", found[0].confidence);
    assert!(found.iter().filter(|c| c.confidence > 0.1).count() >= 3);
}

#[test]
fn twinkle_twinkle_little_star_is_c_major() {
    let tune = melody(&[
        ("C4", 1.0),
        ("C4", 1.0),
        ("G4", 1.0),
        ("G4", 1.0),
        ("A4", 1.0),
        ("A4", 1.0),
        ("G4", 2.0),
        ("F4", 1.0),
        ("F4", 1.0),
        ("E4", 1.0),
        ("E4", 1.0),
        ("D4", 1.0),
        ("D4", 1.0),
        ("C4", 2.0),
    ]);
    let found = estimate_key(&tune);
    assert_eq!(found[0].key.to_string(), "C major");
    assert!(found[0].confidence > 0.4, "{}", found[0].confidence);
}

#[test]
fn fur_elise_opening_is_a_minor() {
    let tune = melody(&[
        ("E5", 0.5),
        ("D#5", 0.5),
        ("E5", 0.5),
        ("D#5", 0.5),
        ("E5", 0.5),
        ("B4", 0.5),
        ("D5", 0.5),
        ("C5", 0.5),
        ("A4", 1.5),
        ("C4", 0.5),
        ("E4", 0.5),
        ("A4", 0.5),
        ("B4", 1.5),
        ("E4", 0.5),
        ("G#4", 0.5),
        ("B4", 0.5),
        ("C5", 1.5),
    ]);
    let found = estimate_key(&tune);
    assert_eq!(found[0].key.to_string(), "A minor", "{:?}", names(&found, 4));
}

#[test]
fn a_bare_fifth_does_not_force_a_key() {
    // Only C and G: C major, G major, F major, A minor, E minor... all fit about as well.
    let drone = [TimedNote::new(48, 0.0, 8.0), TimedNote::new(55, 0.0, 8.0)];
    let found = estimate_key(&drone);
    assert_eq!(found.len(), 24);
    assert!(found[0].confidence < 0.3, "{}", found[0].confidence);
    assert!(found.iter().filter(|c| c.confidence > 0.03).count() >= 6);
}

#[test]
fn a_single_note_says_almost_nothing_about_the_key() {
    let found = estimate_key(&[TimedNote::new(61, 0.0, 4.0)]);
    assert_eq!(found.len(), 24);
    assert!(found[0].confidence < 0.12, "{}", found[0].confidence);
}

#[test]
fn a_clear_passage_is_more_confident_than_a_vague_one() {
    let clear = estimate_key(&progression(&["C", "F", "G", "C", "F", "G7", "C", "C"], 4.0));
    let vague = estimate_key(&[TimedNote::new(48, 0.0, 8.0), TimedNote::new(55, 0.0, 8.0)]);
    assert!(clear[0].confidence > vague[0].confidence + 0.2, "{} vs {}", clear[0].confidence, vague[0].confidence);
}

#[test]
fn how_long_a_note_sounds_matters() {
    // The same three pitches; whichever is held longest pulls the key its way.
    let c_heavy = [TimedNote::new(60, 0.0, 6.0), TimedNote::new(64, 6.0, 1.0), TimedNote::new(67, 7.0, 1.0)];
    let a_heavy = [TimedNote::new(57, 0.0, 6.0), TimedNote::new(60, 6.0, 1.0), TimedNote::new(64, 7.0, 1.0)];
    assert_eq!(estimate_key(&c_heavy)[0].key.to_string(), "C major");
    assert_eq!(estimate_key(&a_heavy)[0].key.to_string(), "A minor");
}

#[test]
fn transposing_a_passage_moves_every_key_with_it() {
    let original = progression(&["Am", "Dm", "E7", "Am", "C", "G", "Am", "E7"], 4.0);
    let base = estimate_key(&original);
    for shift in 1..12u8 {
        let moved: Vec<TimedNote> = original.iter().map(|n| TimedNote { pitch: n.pitch + shift, ..*n }).collect();
        let found = estimate_key(&moved);
        assert_eq!(found[0].key.mode, base[0].key.mode, "shift {shift}");
        assert_eq!(
            found[0].key.pitch_class().value(),
            (base[0].key.pitch_class().value() + shift) % 12,
            "shift {shift}"
        );
        assert!((found[0].correlation - base[0].correlation).abs() < 1e-9, "shift {shift}");
        assert!((found[0].confidence - base[0].confidence).abs() < 1e-9, "shift {shift}");
    }
}

#[test]
fn the_ranking_is_complete_ordered_and_adds_up() {
    for notes in [
        progression(&["C", "G", "Am", "F"], 4.0),
        progression(&["Bm7b5", "E7", "Am"], 2.0),
        vec![TimedNote::new(61, 0.0, 1.0)],
    ] {
        let found = estimate_key(&notes);
        assert_eq!(found.len(), 24);
        let distinct: HashSet<String> = found.iter().map(|c| c.key.to_string()).collect();
        assert_eq!(distinct.len(), 24, "every key appears once");
        assert!((found.iter().map(|c| c.confidence).sum::<f64>() - 1.0).abs() < 1e-9);
        for pair in found.windows(2) {
            assert!(pair[0].correlation >= pair[1].correlation);
            assert!(pair[0].confidence >= pair[1].confidence);
        }
        for c in &found {
            assert!((-1.0..=1.0).contains(&c.correlation));
            assert!((0.0..=1.0).contains(&c.confidence));
        }
    }
}

#[test]
fn nothing_to_go_on_gives_an_empty_answer() {
    assert!(estimate_key(&[]).is_empty());
    assert!(estimate_key(&[TimedNote::new(60, 0.0, 0.0)]).is_empty());
    assert!(estimate_key(&[TimedNote::new(60, 0.0, -2.0)]).is_empty());
    // All twelve pitch classes equally often: no key stands out, so none is claimed.
    let chromatic: Vec<TimedNote> = (60..72).map(|p| TimedNote::new(p, 0.0, 1.0)).collect();
    assert!(estimate_key(&chromatic).is_empty());
    assert!(estimate_key_from_histogram(&[0.0; 12]).is_empty());
    assert!(estimate_key_from_histogram(&[1.0; 12]).is_empty());
}

#[test]
fn the_histogram_entry_point_matches_the_note_entry_point() {
    let notes = progression(&["C", "G", "Am", "F"], 4.0);
    let from_notes = estimate_key(&notes);
    let from_histogram = estimate_key_from_histogram(&pitch_class_histogram(&notes));
    assert_eq!(from_notes, from_histogram);
}
