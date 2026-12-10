use sf_theory::{Interval, NoteName, Quality};

fn name(text: &str) -> NoteName {
    NoteName::parse(text).unwrap()
}

fn interval(text: &str) -> Interval {
    Interval::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn semitone_sizes_of_the_standard_intervals() {
    for (text, semitones) in [
        ("P1", 0),
        ("m2", 1),
        ("M2", 2),
        ("m3", 3),
        ("M3", 4),
        ("P4", 5),
        ("A4", 6),
        ("d5", 6),
        ("P5", 7),
        ("A5", 8),
        ("m6", 8),
        ("M6", 9),
        ("d7", 9),
        ("m7", 10),
        ("M7", 11),
        ("P8", 12),
        ("m9", 13),
        ("M9", 14),
        ("A9", 15),
        ("P11", 17),
        ("A11", 18),
        ("m13", 20),
        ("M13", 21),
        ("P15", 24),
    ] {
        assert_eq!(interval(text).semitones(), semitones, "{text}");
    }
}

#[test]
fn augmented_fourth_and_diminished_fifth_are_different_intervals() {
    assert_eq!(interval("A4").semitones(), interval("d5").semitones());
    assert_ne!(interval("A4"), interval("d5"));
    assert_eq!(interval("A4"), Interval::AUGMENTED_FOURTH);
    assert_eq!(interval("d5"), Interval::DIMINISHED_FIFTH);
}

#[test]
fn invalid_quality_and_number_combinations_are_rejected() {
    assert!(Interval::new(Quality::Perfect, 3).is_err());
    assert!(Interval::new(Quality::Major, 5).is_err());
    assert!(Interval::new(Quality::Minor, 4).is_err());
    assert!(Interval::new(Quality::Major, 1).is_err());
    assert!(Interval::new(Quality::Major, 0).is_err());
    assert!(Interval::new(Quality::Perfect, 8).is_ok());
    assert!(Interval::new(Quality::Perfect, 200).is_err());
    for bad in ["", "P3", "M5", "m4", "X3", "3", "M", "m0", "P-5", "M3x"] {
        assert!(Interval::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn interval_names_read_naturally() {
    assert_eq!(interval("m3").name(), "minor third");
    assert_eq!(interval("P5").name(), "perfect fifth");
    assert_eq!(interval("A4").name(), "augmented fourth");
    assert_eq!(interval("d5").name(), "diminished fifth");
    assert_eq!(interval("M9").name(), "major ninth");
    assert_eq!(interval("P8").name(), "perfect octave");
    assert_eq!(interval("P1").name(), "perfect unison");
    assert_eq!(interval("M13").name(), "major thirteenth");
    assert_eq!(interval("m7").to_string(), "m7");
    assert_eq!(interval("A4").to_string(), "A4");
}

#[test]
fn from_semitones_picks_the_usual_spelling() {
    let expected = ["P1", "m2", "M2", "m3", "M3", "P4", "A4", "P5", "m6", "M6", "m7", "M7", "P8"];
    for (semitones, text) in expected.iter().enumerate() {
        assert_eq!(Interval::from_semitones(semitones as i32).unwrap().to_string(), *text);
    }
    assert_eq!(Interval::from_semitones(14).unwrap().to_string(), "M9");
    assert_eq!(Interval::from_semitones(24).unwrap().to_string(), "P15");
    assert!(Interval::from_semitones(-1).is_err());
    assert!(Interval::from_semitones(100).is_err());
}

#[test]
fn between_names_the_interval_from_the_spelling() {
    for (low, high, expected) in [
        ("C", "E", "M3"),
        ("C", "Eb", "m3"),
        ("C", "G", "P5"),
        ("C", "F", "P4"),
        ("C", "C", "P1"),
        ("E", "C", "m6"),
        ("F#", "C", "d5"),
        ("C", "F#", "A4"),
        ("F#", "Bb", "d4"),
        ("C", "B#", "A7"),
        ("C", "C#", "A1"),
        ("B", "D", "m3"),
        ("Bb", "D", "M3"),
        ("A", "G", "m7"),
        ("G#", "B#", "M3"),
    ] {
        assert_eq!(Interval::between(name(low), name(high)).unwrap().to_string(), expected, "{low} to {high}");
    }
}

#[test]
fn transposing_a_name_by_an_interval_keeps_the_spelling_correct() {
    for (start, step, expected) in [
        ("C", "m3", "Eb"),
        ("C", "M3", "E"),
        ("E", "M3", "G#"),
        ("G#", "M3", "B#"),
        ("F#", "d5", "C"),
        ("F#", "P5", "C#"),
        ("B", "P5", "F#"),
        ("Bb", "M3", "D"),
        ("Db", "A4", "G"),
        ("C", "M9", "D"),
        ("C", "P8", "C"),
        ("D#", "M3", "F##"),
        ("Gb", "m3", "Bbb"),
        ("A", "m7", "G"),
        ("F", "A4", "B"),
        ("Cb", "P5", "Gb"),
    ] {
        assert_eq!(name(start).transpose(interval(step)).to_string(), expected, "{start} + {step}");
    }
}

#[test]
fn transposing_up_then_measuring_gives_the_interval_back() {
    for start in ["C", "Db", "E", "F#", "G", "Ab", "Bb", "B"] {
        for step in ["m2", "M2", "m3", "M3", "P4", "A4", "d5", "P5", "m6", "M6", "m7", "M7"] {
            let from = name(start);
            let to = from.transpose(interval(step));
            assert_eq!(Interval::between(from, to).unwrap(), interval(step), "{start} + {step} = {to}");
        }
    }
}

#[test]
fn inversion_flips_quality_and_number() {
    for (text, inverted) in [
        ("M3", "m6"),
        ("m3", "M6"),
        ("P5", "P4"),
        ("P4", "P5"),
        ("A4", "d5"),
        ("d5", "A4"),
        ("m7", "M2"),
        ("M2", "m7"),
        ("P1", "P8"),
    ] {
        assert_eq!(interval(text).invert().to_string(), inverted, "{text}");
    }
    // A ninth folds to a second before inverting.
    assert_eq!(interval("M9").invert().to_string(), "m7");
}

#[test]
fn compound_intervals_fold_to_simple_ones() {
    assert!(interval("M9").is_compound());
    assert!(!interval("P8").is_compound());
    assert_eq!(interval("M9").simple(), interval("M2"));
    assert_eq!(interval("P11").simple(), interval("P4"));
    assert_eq!(interval("M13").simple(), interval("M6"));
    assert_eq!(interval("P8").simple(), interval("P8"));
    assert_eq!(interval("M3").simple(), interval("M3"));
}
