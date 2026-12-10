use sf_theory::{midi_to_name, name_to_midi, Accidentals, Note, NoteName, PitchClass};

fn midi(text: &str) -> u8 {
    Note::parse(text).unwrap_or_else(|e| panic!("{text}: {e}")).midi()
}

#[test]
fn middle_c_is_c4_is_60() {
    assert_eq!(midi("C4"), 60);
    assert_eq!(name_to_midi("C4").unwrap(), 60);
}

#[test]
fn known_midi_numbers() {
    // A4 = 69 (concert pitch), the bottom and top of the MIDI range, and a spread of others.
    for (name, expected) in [
        ("A4", 69),
        ("C-1", 0),
        ("G9", 127),
        ("C0", 12),
        ("B3", 59),
        ("C5", 72),
        ("F#3", 54),
        ("Bb2", 46),
        ("E2", 40),
        ("A0", 21),
        ("C8", 108),
    ] {
        assert_eq!(midi(name), expected, "{name}");
    }
}

#[test]
fn sharps_and_flats_name_the_same_key() {
    for (sharp, flat, expected) in
        [("C#4", "Db4", 61), ("D#4", "Eb4", 63), ("F#4", "Gb4", 66), ("G#4", "Ab4", 68), ("A#4", "Bb4", 70)]
    {
        assert_eq!(midi(sharp), expected);
        assert_eq!(midi(flat), expected);
    }
}

#[test]
fn white_key_enharmonics_follow_the_octave_of_the_letter() {
    // B#3 is the same key as C4, and Cb4 the same as B3: the octave belongs to the letter.
    assert_eq!(midi("B#3"), 60);
    assert_eq!(midi("Cb4"), 59);
    assert_eq!(midi("E#4"), 65);
    assert_eq!(midi("Fb4"), 64);
    assert_eq!(midi("C##4"), 62);
    assert_eq!(midi("Dbb4"), 60);
}

#[test]
fn names_are_case_and_symbol_tolerant() {
    assert_eq!(NoteName::parse("bb").unwrap().to_string(), "Bb");
    assert_eq!(NoteName::parse("f#").unwrap().to_string(), "F#");
    assert_eq!(NoteName::parse("B♭").unwrap().to_string(), "Bb");
    assert_eq!(NoteName::parse("F♯").unwrap().to_string(), "F#");
    assert_eq!(NoteName::parse("  G  ").unwrap().to_string(), "G");
    assert_eq!(midi("c4"), 60);
    assert_eq!(midi("bb3"), 58);
}

#[test]
fn double_accidentals_parse_and_print() {
    let f_double_sharp = NoteName::parse("F##").unwrap();
    assert_eq!(f_double_sharp.accidental, 2);
    assert_eq!(f_double_sharp.pitch_class().value(), 7);
    assert_eq!(f_double_sharp.to_string(), "F##");
    let b_double_flat = NoteName::parse("Bbb").unwrap();
    assert_eq!(b_double_flat.accidental, -2);
    assert_eq!(b_double_flat.pitch_class().value(), 9);
    assert_eq!(b_double_flat.to_string(), "Bbb");
}

#[test]
fn spelling_matters_but_sound_is_shared() {
    let c_sharp = NoteName::parse("C#").unwrap();
    let d_flat = NoteName::parse("Db").unwrap();
    assert_ne!(c_sharp, d_flat);
    assert!(c_sharp.is_enharmonic_with(d_flat));
    assert_eq!(c_sharp.pitch_class(), d_flat.pitch_class());
    assert!(!c_sharp.is_enharmonic_with(NoteName::parse("D").unwrap()));
}

#[test]
fn pitch_class_wraps() {
    assert_eq!(PitchClass::new(-1).value(), 11);
    assert_eq!(PitchClass::new(13).value(), 1);
    assert_eq!(PitchClass::new(0).value(), 0);
    assert_eq!(PitchClass::new(-13).value(), 11);
    assert_eq!(PitchClass::new(5).transpose(9).value(), 2);
    assert_eq!(PitchClass::new(2).transpose(-3).value(), 11);
}

#[test]
fn every_pitch_class_has_a_sharp_and_a_flat_name() {
    let sharps = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let flats = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    for pc in 0..12 {
        assert_eq!(PitchClass::new(pc).name(Accidentals::Sharps).to_string(), sharps[pc as usize]);
        assert_eq!(PitchClass::new(pc).name(Accidentals::Flats).to_string(), flats[pc as usize]);
    }
}

#[test]
fn midi_to_name_uses_the_preferred_accidentals() {
    assert_eq!(midi_to_name(61, Accidentals::Sharps).unwrap(), "C#4");
    assert_eq!(midi_to_name(61, Accidentals::Flats).unwrap(), "Db4");
    assert_eq!(midi_to_name(60, Accidentals::Sharps).unwrap(), "C4");
    assert_eq!(midi_to_name(70, Accidentals::Flats).unwrap(), "Bb4");
    assert_eq!(midi_to_name(0, Accidentals::Sharps).unwrap(), "C-1");
    assert_eq!(midi_to_name(127, Accidentals::Sharps).unwrap(), "G9");
}

#[test]
fn every_midi_number_round_trips_through_its_name() {
    for prefer in [Accidentals::Sharps, Accidentals::Flats] {
        for m in 0..=127u8 {
            let name = midi_to_name(m, prefer).unwrap();
            assert_eq!(name_to_midi(&name).unwrap(), m, "{name}");
            let note = Note::from_midi(m, prefer).unwrap();
            assert_eq!(note.midi(), m);
            assert_eq!(note.to_string(), name);
        }
    }
}

#[test]
fn note_parts_are_readable() {
    let note = Note::parse("F#3").unwrap();
    assert_eq!(note.octave(), 3);
    assert_eq!(note.name().to_string(), "F#");
    assert_eq!(note.pitch_class().value(), 6);
    assert_eq!(Note::parse("C-1").unwrap().octave(), -1);
}

#[test]
fn notes_outside_midi_are_rejected_not_wrapped() {
    assert!(Note::parse("G#9").is_err()); // 128
    assert!(Note::parse("C10").is_err());
    assert!(Note::parse("Cb-1").is_err()); // -1
    assert!(Note::from_midi(128, Accidentals::Sharps).is_err());
    assert!(name_to_midi("A9").is_err()); // 129
}

#[test]
fn nonsense_is_an_error_with_a_message() {
    for bad in ["", "H4", "C#b4", "4", "C", "C#4x", "C 4", "##", "Cx4"] {
        let result = Note::parse(bad);
        assert!(result.is_err(), "{bad:?} should not parse as a note");
    }
    for bad in ["", "H", "C#b", "C4", "1", "Cx"] {
        assert!(NoteName::parse(bad).is_err(), "{bad:?} should not parse as a name");
    }
    let message = Note::parse("H4").unwrap_err().to_string();
    assert!(message.contains("H4"), "{message}");
}

#[test]
fn from_str_matches_parse() {
    let n: Note = "Eb5".parse().unwrap();
    assert_eq!(n.midi(), 75);
    let name: NoteName = "G#".parse().unwrap();
    assert_eq!(name.pitch_class().value(), 8);
}

#[test]
fn transposing_by_semitones_respells_with_the_preference() {
    let c = NoteName::parse("C").unwrap();
    assert_eq!(c.transpose_semitones(1, Accidentals::Sharps).to_string(), "C#");
    assert_eq!(c.transpose_semitones(1, Accidentals::Flats).to_string(), "Db");
    assert_eq!(c.transpose_semitones(-1, Accidentals::Flats).to_string(), "B");
    assert_eq!(c.transpose_semitones(14, Accidentals::Sharps).to_string(), "D");
}
