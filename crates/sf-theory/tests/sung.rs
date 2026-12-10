//! The rules that turn a sung (fractional) pitch into a note an instrument can play, and the
//! song-level estimates they lean on (how out of tune a whole take is, how much a song swings).

use sf_theory::{
    chord_tone_choice, estimate_swing, estimate_tuning, snap_to_key, Key, PitchClass, SnapKind, TheoryError,
};

fn key(text: &str) -> Key {
    Key::parse(text).unwrap()
}

fn pcs(values: &[i32]) -> Vec<PitchClass> {
    values.iter().map(|v| PitchClass::new(*v)).collect()
}

// ---- which pitch classes a key admits --------------------------------------------------------

#[test]
fn a_major_key_admits_its_seven_scale_notes_only() {
    let c = key("C major");
    let admitted: Vec<u8> = (0..12).filter(|pc| c.admits(PitchClass::new(*pc))).map(|pc| pc as u8).collect();
    assert_eq!(admitted, [0, 2, 4, 5, 7, 9, 11]);
}

#[test]
fn a_minor_key_also_admits_its_raised_seventh() {
    // A minor: A B C D E F G, plus G# (the leading tone of the E major chord).
    let a = key("A minor");
    let admitted: Vec<u8> = (0..12).filter(|pc| a.admits(PitchClass::new(*pc))).map(|pc| pc as u8).collect();
    assert_eq!(admitted, [0, 2, 4, 5, 7, 8, 9, 11]);
}

// ---- snapping a sung pitch to the key --------------------------------------------------------

#[test]
fn a_note_whose_nearest_semitone_is_in_key_is_that_semitone() {
    let c = key("C major");
    for sung in [60.0, 60.3, 59.7, 64.45, 63.55] {
        let snap = snap_to_key(sung, &c, 20.0).unwrap();
        assert_eq!(snap.pitch, sung.round() as u8, "{sung}");
        assert_eq!(snap.kind, SnapKind::InKey, "{sung}");
    }
}

#[test]
fn a_clearly_sung_out_of_key_note_is_kept() {
    // F# in C major, sung within 20 cents of F#: the singer meant it.
    let c = key("C major");
    for sung in [66.0, 66.15, 65.85, 66.2, 65.8] {
        let snap = snap_to_key(sung, &c, 20.0).unwrap();
        assert_eq!(snap.pitch, 66, "{sung}");
        assert_eq!(snap.kind, SnapKind::KeptOutOfKey, "{sung}");
    }
}

#[test]
fn an_ambiguous_out_of_key_note_goes_to_the_key_note_it_leans_towards() {
    let c = key("C major");
    // 66.3 is nearest F# but leans up towards G (in key).
    let up = snap_to_key(66.3, &c, 20.0).unwrap();
    assert_eq!(up.pitch, 67);
    assert_eq!(up.kind, SnapKind::SnappedIntoKey { from: 66 });
    // 65.65 leans down towards F (in key).
    let down = snap_to_key(65.65, &c, 20.0).unwrap();
    assert_eq!(down.pitch, 65);
    assert_eq!(down.kind, SnapKind::SnappedIntoKey { from: 66 });
}

#[test]
fn the_keep_threshold_decides_between_keeping_and_snapping() {
    let c = key("C major");
    assert_eq!(snap_to_key(61.25, &c, 30.0).unwrap().pitch, 61, "25 cents off is inside a 30-cent keep zone");
    assert_eq!(snap_to_key(61.25, &c, 20.0).unwrap().pitch, 62, "but outside a 20-cent one");
    // A keep zone of 50 cents keeps every out-of-key note; 0 snaps every one.
    assert_eq!(snap_to_key(61.45, &c, 50.0).unwrap().pitch, 61);
    assert_eq!(snap_to_key(61.02, &c, 0.0).unwrap().pitch, 62);
    assert_eq!(snap_to_key(60.98, &c, 0.0).unwrap().pitch, 60, "61 - 2 cents leans down to C");
}

#[test]
fn snapping_reports_how_far_the_sung_pitch_is_from_the_chosen_note() {
    let snap = snap_to_key(66.3, &key("C major"), 20.0).unwrap();
    assert!((snap.cents_off - -70.0).abs() < 1e-6, "{}", snap.cents_off);
}

#[test]
fn a_minor_key_keeps_the_raised_seventh() {
    // G# in A minor is admitted, so 68.3 rounds to G# without any snapping.
    let snap = snap_to_key(68.3, &key("A minor"), 20.0).unwrap();
    assert_eq!(snap.pitch, 68);
    assert_eq!(snap.kind, SnapKind::InKey);
}

#[test]
fn snapping_refuses_pitches_outside_midi_and_bad_thresholds() {
    let c = key("C major");
    assert!(matches!(snap_to_key(f64::NAN, &c, 20.0), Err(TheoryError::Invalid(_))));
    assert!(matches!(snap_to_key(130.0, &c, 20.0), Err(TheoryError::OutOfRange(_))));
    assert!(matches!(snap_to_key(-3.0, &c, 20.0), Err(TheoryError::OutOfRange(_))));
    assert!(matches!(snap_to_key(60.0, &c, -1.0), Err(TheoryError::Invalid(_))));
    assert!(matches!(snap_to_key(60.0, &c, 51.0), Err(TheoryError::Invalid(_))));
}

#[test]
fn snapping_at_the_edges_of_midi_stays_inside_it() {
    // 127 is G9; G is in C major.
    assert_eq!(snap_to_key(127.3, &key("C major"), 20.0).unwrap().pitch, 127);
    // 127 in C# major is not admitted (G is not in C# major) and there is no 128 to lean to.
    let snap = snap_to_key(126.9, &key("C# major"), 0.0).unwrap();
    assert!(snap.pitch <= 127);
    assert!(key("C# major").admits(PitchClass::new(snap.pitch as i32)));
}

// ---- preferring chord tones -----------------------------------------------------------------

#[test]
fn a_pitch_between_two_notes_goes_to_the_one_in_the_chord() {
    // 64.5 is halfway between E and F, both in C major. Over C major (C E G) it is E, over F (F A C) it is F.
    let ok = |_: u8| true;
    assert_eq!(chord_tone_choice(64.5, &pcs(&[0, 4, 7]), 25.0, ok), Some(64));
    assert_eq!(chord_tone_choice(64.5, &pcs(&[5, 9, 0]), 25.0, ok), Some(65));
}

#[test]
fn a_pitch_close_to_one_note_is_not_pulled_to_a_chord_tone() {
    // 64.15 is clearly an E: an F chord does not pull it up. 64.8 is clearly an F.
    let ok = |_: u8| true;
    assert_eq!(chord_tone_choice(64.15, &pcs(&[5, 9, 0]), 25.0, ok), None);
    assert_eq!(chord_tone_choice(64.8, &pcs(&[0, 4, 7]), 25.0, ok), None);
}

#[test]
fn when_both_or_neither_neighbour_is_a_chord_tone_there_is_no_preference() {
    let ok = |_: u8| true;
    assert_eq!(chord_tone_choice(64.5, &pcs(&[4, 5]), 25.0, ok), None);
    assert_eq!(chord_tone_choice(64.5, &pcs(&[2, 7, 11]), 25.0, ok), None);
    assert_eq!(chord_tone_choice(64.5, &[], 25.0, ok), None);
}

#[test]
fn a_chord_tone_the_caller_rules_out_is_not_chosen() {
    // Over a chord holding F#, 65.5 would go to F#, but the caller (say, the key) does not allow it.
    let not_f_sharp = |p: u8| p != 66;
    assert_eq!(chord_tone_choice(65.5, &pcs(&[2, 6, 9]), 25.0, not_f_sharp), None);
}

#[test]
fn the_ambiguity_zone_sets_how_close_to_halfway_a_pitch_must_be() {
    let ok = |_: u8| true;
    let c_chord = pcs(&[0, 4, 7]);
    // 64.7 is 30 cents from F and 70 from E: inside a 30-cent zone (both neighbours at least 30 away) it is ambiguous.
    assert_eq!(chord_tone_choice(64.7, &c_chord, 30.0, ok), Some(64));
    assert_eq!(chord_tone_choice(64.7, &c_chord, 35.0, ok), None);
}

// ---- how out of tune a whole take is ---------------------------------------------------------

#[test]
fn a_take_sung_consistently_flat_is_measured_as_flat() {
    let notes: Vec<(f64, f64)> = [60.0, 62.0, 64.0, 65.0, 67.0, 69.0].iter().map(|p| (p - 0.3, 1.0)).collect();
    let tuning = estimate_tuning(&notes).unwrap();
    assert!((tuning.cents - -30.0).abs() < 0.5, "{}", tuning.cents);
    assert!(tuning.agreement > 0.99, "{}", tuning.agreement);
}

#[test]
fn tuning_wraps_around_the_semitone() {
    // 48 cents sharp of one note and 48 cents flat of another are 4 cents apart, not 96: the take
    // sits about halfway between semitones, and the notes agree on that.
    let notes = [(60.48, 1.0), (62.52, 1.0), (64.48, 1.0), (66.52, 1.0)];
    let tuning = estimate_tuning(&notes).unwrap();
    assert!((tuning.cents.abs() - 50.0).abs() < 0.5, "{}", tuning.cents);
    assert!(tuning.agreement > 0.99, "{}", tuning.agreement);
}

#[test]
fn scattered_pitches_give_low_agreement() {
    let notes: Vec<(f64, f64)> = (0..10).map(|i| (60.0 + i as f64 * 1.1, 1.0)).collect();
    let tuning = estimate_tuning(&notes).unwrap();
    assert!(tuning.agreement < 0.3, "{}", tuning.agreement);
}

#[test]
fn heavier_notes_count_more_in_the_tuning() {
    // A weighted median: the note with more than half the weight decides.
    let notes = [(60.2, 9.0), (62.0, 1.0)];
    let tuning = estimate_tuning(&notes).unwrap();
    assert!((tuning.cents - 20.0).abs() < 1.0, "{}", tuning.cents);
}

#[test]
fn a_minority_sung_far_off_does_not_drag_the_tuning() {
    // Ten notes about 25 cents sharp and four sung 55 sharp (45 flat of the note above). A mean
    // is pulled to about 31; the median stays with the ten.
    let mut notes: Vec<(f64, f64)> = [0.27, 0.23, 0.22, 0.28, 0.25, 0.26, 0.24, 0.22, 0.28, 0.25]
        .iter()
        .enumerate()
        .map(|(i, off)| (60.0 + i as f64 + off, 1.0))
        .collect();
    notes.extend([(70.55, 1.0), (71.55, 1.0), (72.55, 1.0), (73.55, 1.0)]);
    // The median of fourteen sits between the seventh and eighth (26 and 27 cents): inside the
    // ten's range, where a mean would be about 31.
    let tuning = estimate_tuning(&notes).unwrap();
    assert!((22.0..=28.0).contains(&tuning.cents), "{}", tuning.cents);
}

#[test]
fn no_usable_notes_give_no_tuning() {
    assert!(estimate_tuning(&[]).is_none());
    assert!(estimate_tuning(&[(60.0, 0.0), (f64::NAN, 1.0), (61.0, -1.0)]).is_none());
}

// ---- how much a song swings ------------------------------------------------------------------

/// Hi-hat eighths over `bars` bars of 4/4, every off-beat delayed to `swing` of the pair.
fn hats(bars: usize, swing: f64) -> Vec<f64> {
    (0..bars * 4).flat_map(|beat| [beat as f64, beat as f64 + 2.0 * 0.5 * swing]).collect()
}

#[test]
fn straight_eighths_are_straight() {
    let found = estimate_swing(&hats(4, 0.5), 0.5).unwrap();
    assert!((found.swing - 0.5).abs() < 1e-9);
    assert_eq!(found.off_beats, 16);
}

#[test]
fn shuffled_eighths_measure_as_two_thirds() {
    let found = estimate_swing(&hats(4, 2.0 / 3.0), 0.5).unwrap();
    assert!((found.swing - 2.0 / 3.0).abs() < 1e-6, "{}", found.swing);
}

#[test]
fn swing_is_found_on_a_sixteenth_grid_too() {
    let sixteenths: Vec<f64> = (0..32).flat_map(|k| [k as f64 * 0.5, k as f64 * 0.5 + 0.5 * 0.6]).collect();
    let found = estimate_swing(&sixteenths, 0.25).unwrap();
    assert!((found.swing - 0.6).abs() < 1e-6, "{}", found.swing);
}

#[test]
fn a_loosely_played_shuffle_still_measures_near_its_swing() {
    let mut times = hats(8, 2.0 / 3.0);
    for (i, t) in times.iter_mut().enumerate() {
        *t += [0.01, -0.012, 0.004, -0.006, 0.0, 0.008][i % 6];
    }
    let found = estimate_swing(&times, 0.5).unwrap();
    assert!((found.swing - 2.0 / 3.0).abs() < 0.02, "{}", found.swing);
}

#[test]
fn too_few_off_beats_say_nothing_about_swing() {
    // Only on-beat quarter notes: nothing to measure.
    let quarters: Vec<f64> = (0..16).map(|b| b as f64).collect();
    assert!(estimate_swing(&quarters, 0.5).is_none());
    // Three off-beats are not enough.
    assert!(estimate_swing(&[0.0, 0.66, 1.0, 1.66, 2.0, 2.66], 0.5).is_none());
}

#[test]
fn off_beats_that_disagree_say_nothing_about_swing() {
    // Off-beats scattered all over the second half of each pair: no consistent feel.
    let times: Vec<f64> =
        (0..12).flat_map(|b| [b as f64, b as f64 + [0.42, 0.62, 0.5, 0.7, 0.45, 0.66][b % 6]]).collect();
    assert!(estimate_swing(&times, 0.5).is_none());
}

#[test]
fn swing_is_clamped_to_what_quantising_accepts() {
    let found = estimate_swing(&hats(4, 0.8), 0.5).unwrap();
    assert!((found.swing - 0.75).abs() < 1e-9, "{}", found.swing);
}

#[test]
fn a_bad_grid_gives_no_swing() {
    assert!(estimate_swing(&hats(4, 0.6), 0.0).is_none());
    assert!(estimate_swing(&hats(4, 0.6), f64::NAN).is_none());
}
