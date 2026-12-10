use sf_theory::{Key, Mode, Numeral, NumeralKind};

fn numeral(text: &str) -> Numeral {
    Numeral::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn symbol(text: &str, key: &str) -> String {
    numeral(text).chord(&Key::parse(key).unwrap()).unwrap().symbol()
}

#[test]
fn case_gives_the_triad_and_the_mode_gives_the_root() {
    assert_eq!(numeral("I").kind, NumeralKind::Major);
    assert_eq!(numeral("vi").kind, NumeralKind::Minor);
    assert_eq!(numeral("VI").root_offset(Mode::Major), 9);
    assert_eq!(numeral("VI").root_offset(Mode::Minor), 8, "in minor, VI is the minor scale's sixth");
    assert_eq!(numeral("bVI").root_offset(Mode::Major), 8);
    assert_eq!(numeral("#iv°").root_offset(Mode::Major), 6);
    assert_eq!(numeral("bII").root_offset(Mode::Minor), 1);
    assert_eq!(numeral("♭VII").root_offset(Mode::Major), 10);
    assert_eq!(numeral("vi").pitch_classes(Mode::Major), vec![9, 0, 4]);
    assert_eq!(numeral("i").pitch_classes(Mode::Minor), vec![0, 3, 7]);
}

#[test]
fn suffixes_give_sevenths_and_colours() {
    let cases: [(&str, &[u8]); 20] = [
        ("V7", &[0, 4, 7, 10]),
        ("ii7", &[0, 3, 7, 10]),
        ("IVmaj7", &[0, 4, 7, 11]),
        ("IVM7", &[0, 4, 7, 11]),
        ("Imaj9", &[0, 4, 7, 11, 14]),
        ("vii°", &[0, 3, 6]),
        ("viio", &[0, 3, 6]),
        ("vii°7", &[0, 3, 6, 9]),
        ("viiø7", &[0, 3, 6, 10]),
        ("iiø", &[0, 3, 6, 10]),
        ("III+", &[0, 4, 8]),
        ("V5", &[0, 7]),
        ("Isus2", &[0, 2, 7]),
        ("Vsus4", &[0, 5, 7]),
        ("V7sus4", &[0, 5, 7, 10]),
        ("Iadd9", &[0, 4, 7, 14]),
        ("iadd9", &[0, 3, 7, 14]),
        ("IV6", &[0, 4, 7, 9]),
        ("ii9", &[0, 3, 7, 10, 14]),
        ("ii11", &[0, 3, 7, 10, 14, 17]),
    ];
    for (text, intervals) in cases {
        assert_eq!(numeral(text).intervals(), intervals, "{text}");
    }
}

#[test]
fn text_round_trips_in_its_canonical_spelling() {
    for text in [
        "I", "ii", "iii", "IV", "V", "vi", "vii°", "i", "bIII", "bVI", "bVII", "iv", "V7", "ii7", "IVmaj7", "vii°7",
        "viiø7", "III+", "V5", "Isus2", "Vsus4", "V7sus4", "Iadd9", "iadd9", "IV6", "ii9", "Imaj9", "ii11", "#iv°",
        "bII", "VI7", "i6", "imaj7",
    ] {
        assert_eq!(numeral(text).to_string(), text);
    }
    assert_eq!(numeral("♭VII").to_string(), "bVII");
    assert_eq!(numeral("viio").to_string(), "vii°");
    assert_eq!(numeral("iiø").to_string(), "iiø7");
    assert_eq!(numeral("IVM7").to_string(), "IVmaj7");
}

#[test]
fn bad_numerals_are_errors_not_guesses() {
    for text in ["", "X", "Iv", "VIII", "IIII", "b", "V13b9", "I+7x", "vi+", "IV11", "iisus", "hello"] {
        assert!(Numeral::parse(text).is_err(), "{text:?} should not read");
    }
}

#[test]
fn chords_in_a_key_are_spelled_from_the_key() {
    assert_eq!(symbol("I", "C major"), "C");
    assert_eq!(symbol("vi", "C major"), "Am");
    assert_eq!(symbol("bVII", "C major"), "Bb");
    assert_eq!(symbol("iv", "C major"), "Fm");
    assert_eq!(symbol("V7", "A minor"), "E7");
    assert_eq!(symbol("VI", "A minor"), "F");
    assert_eq!(symbol("III", "F# minor"), "A");
    assert_eq!(symbol("vii°", "D major"), "C#dim");
    assert_eq!(symbol("IVmaj7", "Eb major"), "Abmaj7");
    assert_eq!(symbol("ii9", "Bb major"), "Cm9");
    assert_eq!(symbol("bII", "E minor"), "F");
}

#[test]
fn in_mode_tells_diatonic_from_borrowed() {
    for text in ["I", "ii", "iii", "IV", "V", "vi", "vii°", "Imaj7", "V7", "ii7", "IVadd9", "vi9", "Vsus4", "V5"] {
        assert!(numeral(text).in_mode(Mode::Major), "{text} is diatonic in major");
    }
    for text in ["bVII", "iv", "bVI", "bIII", "II", "VI7", "III", "v", "#iv°", "I7"] {
        assert!(!numeral(text).in_mode(Mode::Major), "{text} is borrowed or chromatic in major");
    }
    // Minor numerals count from the natural minor scale (as both old readers did), so the
    // leading-tone chord is #vii°; the raised seventh is admitted, as `Key::admits` does.
    for text in ["i", "ii°", "III", "iv", "v", "VI", "VII", "V", "V7", "#vii°", "#vii°7", "i7", "VImaj7", "III+"] {
        assert!(numeral(text).in_mode(Mode::Minor), "{text} is in minor (the raised seventh admitted)");
    }
    for text in ["IV", "bII", "I", "ii", "vi", "IV7", "vii°"] {
        assert!(!numeral(text).in_mode(Mode::Minor), "{text} is borrowed or chromatic in minor");
    }
}

#[test]
fn a_progression_reads_from_any_separators() {
    let all = sf_theory::parse_numerals("i - VI | III, VII").unwrap();
    assert_eq!(all.iter().map(|n| n.to_string()).collect::<Vec<_>>(), ["i", "VI", "III", "VII"]);
    assert!(sf_theory::parse_numerals("I V nope").is_err());
}
