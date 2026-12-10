use sf_theory::{NoteName, PitchClass, Scale, ScaleKind};
use std::collections::BTreeSet;

fn scale(text: &str) -> Scale {
    Scale::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn spelled(text: &str) -> String {
    scale(text).notes().iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
}

fn pitch_class_set(text: &str) -> BTreeSet<u8> {
    scale(text).pitch_classes().iter().map(|p| p.value()).collect()
}

#[test]
fn major_scales_are_spelled_with_every_letter_once() {
    assert_eq!(spelled("C major"), "C D E F G A B");
    assert_eq!(spelled("G major"), "G A B C D E F#");
    assert_eq!(spelled("F major"), "F G A Bb C D E");
    assert_eq!(spelled("F# major"), "F# G# A# B C# D# E#");
    assert_eq!(spelled("Gb major"), "Gb Ab Bb Cb Db Eb F");
    assert_eq!(spelled("Bb major"), "Bb C D Eb F G A");
    assert_eq!(spelled("C# major"), "C# D# E# F# G# A# B#");
    assert_eq!(spelled("Db major"), "Db Eb F Gb Ab Bb C");
}

#[test]
fn minor_scales_natural_harmonic_and_melodic() {
    assert_eq!(spelled("A natural minor"), "A B C D E F G");
    assert_eq!(spelled("A harmonic minor"), "A B C D E F G#");
    assert_eq!(spelled("A melodic minor"), "A B C D E F# G#");
    assert_eq!(spelled("C natural minor"), "C D Eb F G Ab Bb");
    assert_eq!(spelled("C harmonic minor"), "C D Eb F G Ab B");
    assert_eq!(spelled("C melodic minor"), "C D Eb F G A B");
    assert_eq!(spelled("E harmonic minor"), "E F# G A B C D#");
    assert_eq!(spelled("G# natural minor"), "G# A# B C# D# E F#");
}

#[test]
fn the_seven_modes_of_c_major() {
    assert_eq!(spelled("D dorian"), "D E F G A B C");
    assert_eq!(spelled("E phrygian"), "E F G A B C D");
    assert_eq!(spelled("F lydian"), "F G A B C D E");
    assert_eq!(spelled("G mixolydian"), "G A B C D E F");
    assert_eq!(spelled("A aeolian"), "A B C D E F G");
    assert_eq!(spelled("B locrian"), "B C D E F G A");
    assert_eq!(spelled("C ionian"), "C D E F G A B");
}

#[test]
fn modes_on_the_same_root_differ_by_their_altered_notes() {
    assert_eq!(spelled("C dorian"), "C D Eb F G A Bb");
    assert_eq!(spelled("C phrygian"), "C Db Eb F G Ab Bb");
    assert_eq!(spelled("C lydian"), "C D E F# G A B");
    assert_eq!(spelled("C mixolydian"), "C D E F G A Bb");
    assert_eq!(spelled("C aeolian"), "C D Eb F G Ab Bb");
    assert_eq!(spelled("C locrian"), "C Db Eb F Gb Ab Bb");
}

#[test]
fn modes_of_one_parent_share_the_same_pitch_classes() {
    let c_major = pitch_class_set("C major");
    for mode in ["D dorian", "E phrygian", "F lydian", "G mixolydian", "A aeolian", "B locrian"] {
        assert_eq!(pitch_class_set(mode), c_major, "{mode}");
    }
    assert_eq!(pitch_class_set("A natural minor"), c_major);
    // And a flat-side parent: Eb major holds F dorian, G phrygian, Ab lydian, Bb mixolydian, C aeolian, D locrian.
    let e_flat_major = pitch_class_set("Eb major");
    for mode in ["F dorian", "G phrygian", "Ab lydian", "Bb mixolydian", "C aeolian", "D locrian"] {
        assert_eq!(pitch_class_set(mode), e_flat_major, "{mode}");
    }
}

#[test]
fn pentatonic_and_blues_scales() {
    assert_eq!(spelled("C major pentatonic"), "C D E G A");
    assert_eq!(spelled("C minor pentatonic"), "C Eb F G Bb");
    assert_eq!(spelled("A minor pentatonic"), "A C D E G");
    assert_eq!(spelled("C blues"), "C Eb F Gb G Bb");
    assert_eq!(spelled("A blues"), "A C D Eb E G");
    assert_eq!(spelled("C major blues"), "C D Eb E G A");
    assert_eq!(spelled("F# minor pentatonic"), "F# A B C# E");
    // The relative major and minor pentatonics hold the same five notes.
    assert_eq!(pitch_class_set("C major pentatonic"), pitch_class_set("A minor pentatonic"));
}

#[test]
fn names_and_aliases_parse() {
    assert_eq!(scale("C major").kind(), ScaleKind::Major);
    assert_eq!(scale("C ionian").kind(), ScaleKind::Major);
    assert_eq!(scale("A minor").kind(), ScaleKind::NaturalMinor);
    assert_eq!(scale("A natural minor").kind(), ScaleKind::NaturalMinor);
    assert_eq!(scale("A aeolian").kind(), ScaleKind::NaturalMinor);
    assert_eq!(scale("A Harmonic Minor").kind(), ScaleKind::HarmonicMinor);
    assert_eq!(scale("A melodic minor").kind(), ScaleKind::MelodicMinor);
    assert_eq!(scale("A minor blues").kind(), ScaleKind::Blues);
    assert_eq!(scale("A blues").kind(), ScaleKind::Blues);
    assert_eq!(scale("A pentatonic minor").kind(), ScaleKind::MinorPentatonic);
    assert_eq!(scale("Bb  Dorian").root().to_string(), "Bb");
    assert!(ScaleKind::parse("whole tone").is_err());
    for kind in ScaleKind::ALL {
        assert_eq!(ScaleKind::parse(kind.name()).unwrap(), kind, "{}", kind.name());
    }
}

#[test]
fn bad_scale_text_is_an_error() {
    for bad in ["", "C", "H major", "C whole tone", "major", "C pentatonic", "C major minor"] {
        assert!(Scale::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn display_round_trips_through_parse() {
    for text in ["C major", "F# harmonic minor", "Bb dorian", "E minor pentatonic", "A blues", "G natural minor"] {
        assert_eq!(scale(text).to_string(), text);
    }
    for root in ["C", "Db", "E", "F#", "Ab", "B"] {
        for kind in ScaleKind::ALL {
            let s = Scale::new(NoteName::parse(root).unwrap(), kind);
            assert_eq!(Scale::parse(&s.to_string()).unwrap(), s);
        }
    }
}

#[test]
fn degrees_and_membership() {
    let c_major = scale("C major");
    assert_eq!(c_major.degree_of(PitchClass::new(0)), Some(1));
    assert_eq!(c_major.degree_of(PitchClass::new(7)), Some(5));
    assert_eq!(c_major.degree_of(PitchClass::new(11)), Some(7));
    assert_eq!(c_major.degree_of(PitchClass::new(1)), None);
    assert!(c_major.contains(PitchClass::new(4)));
    assert!(!c_major.contains(PitchClass::new(6)));
    // Degrees count from the scale's own root.
    let d_dorian = scale("D dorian");
    assert_eq!(d_dorian.degree_of(PitchClass::new(2)), Some(1));
    assert_eq!(d_dorian.degree_of(PitchClass::new(0)), Some(7));
}

#[test]
fn midi_notes_in_a_range() {
    assert_eq!(scale("C major").midi_notes(60, 72), vec![60, 62, 64, 65, 67, 69, 71, 72]);
    assert_eq!(scale("A minor pentatonic").midi_notes(57, 69), vec![57, 60, 62, 64, 67, 69]);
    assert_eq!(scale("C major").midi_notes(61, 61), Vec::<u8>::new());
    assert_eq!(scale("C major").midi_notes(72, 60), Vec::<u8>::new());
    // The whole keyboard.
    assert_eq!(scale("C major").midi_notes(0, 127).len(), 75);
}

#[test]
fn every_scale_on_every_root_is_well_formed() {
    let roots = ["C", "C#", "Db", "D", "Eb", "E", "F", "F#", "Gb", "G", "G#", "Ab", "A", "Bb", "B", "Cb"];
    for root in roots {
        for kind in ScaleKind::ALL {
            let s = Scale::new(NoteName::parse(root).unwrap(), kind);
            let notes = s.notes();
            assert_eq!(notes.len(), kind.intervals().len(), "{s}");
            assert_eq!(notes[0], s.root(), "{s} starts on its root");
            // Pitch classes ascend through one octave without repeating.
            let mut previous = 0;
            for (i, interval) in kind.intervals().iter().enumerate() {
                let semitones = interval.semitones();
                assert!((0..12).contains(&semitones), "{s}");
                if i > 0 {
                    assert!(semitones > previous, "{s} ascends");
                }
                previous = semitones;
                assert_eq!(notes[i].pitch_class(), s.root().pitch_class().transpose(semitones), "{s}");
            }
            // Seven-note scales name each letter exactly once.
            if notes.len() == 7 {
                let letters: BTreeSet<_> = notes.iter().map(|n| n.letter).collect();
                assert_eq!(letters.len(), 7, "{s} is spelled {notes:?}");
            }
        }
    }
}
