use sf_theory::grid;
use sf_theory::{quantize, quantize_time, transpose_notes, transpose_pitch, QuantizeOptions, TimedNote};

fn starts(notes: &[TimedNote]) -> Vec<f64> {
    notes.iter().map(|n| n.start).collect()
}

fn at(times: &[f64]) -> Vec<TimedNote> {
    times.iter().map(|&t| TimedNote::new(60, t, 0.2)).collect()
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 1e-9, "{actual:?} vs {expected:?}");
    }
}

// ---- transposition ----------------------------------------------------------------------

#[test]
fn a_pitch_moves_by_semitones() {
    assert_eq!(transpose_pitch(60, 7).unwrap(), 67);
    assert_eq!(transpose_pitch(60, -12).unwrap(), 48);
    assert_eq!(transpose_pitch(60, 0).unwrap(), 60);
    assert_eq!(transpose_pitch(0, 127).unwrap(), 127);
    assert_eq!(transpose_pitch(127, -127).unwrap(), 0);
}

#[test]
fn a_pitch_that_would_leave_the_midi_range_is_an_error_not_a_wrap() {
    assert!(transpose_pitch(127, 1).is_err());
    assert!(transpose_pitch(0, -1).is_err());
    assert!(transpose_pitch(60, 100).is_err());
    assert!(transpose_pitch(60, i32::MAX).is_err());
    assert!(transpose_pitch(60, i32::MIN).is_err());
    assert!(transpose_pitch(200, 0).is_err()); // not a MIDI note to begin with
}

#[test]
fn transposing_notes_keeps_everything_but_pitch() {
    let notes = vec![
        TimedNote::new(60, 0.0, 1.0).with_velocity(0.5),
        TimedNote::new(64, 1.5, 0.25).with_velocity(0.9),
        TimedNote::new(67, 2.0, 4.0),
    ];
    let up = transpose_notes(&notes, 2).unwrap();
    assert_eq!(up.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![62, 66, 69]);
    for (before, after) in notes.iter().zip(&up) {
        assert_eq!((before.start, before.duration, before.velocity), (after.start, after.duration, after.velocity));
    }
    assert_eq!(transpose_notes(&up, -2).unwrap(), notes);
    assert_eq!(transpose_notes(&notes, 0).unwrap(), notes);
    assert!(transpose_notes(&[], 5).unwrap().is_empty());
}

#[test]
fn transposing_is_all_or_nothing() {
    let notes = vec![TimedNote::new(60, 0.0, 1.0), TimedNote::new(125, 1.0, 1.0)];
    let error = transpose_notes(&notes, 5).unwrap_err().to_string();
    assert!(error.contains("125"), "the message should name the note: {error}");
    assert!(transpose_notes(&notes, 2).is_ok());
}

#[test]
fn every_legal_shift_round_trips() {
    let notes: Vec<TimedNote> = (0..=127u8).step_by(5).map(|p| TimedNote::new(p, p as f64, 1.0)).collect();
    for shift in -12..=12 {
        match transpose_notes(&notes, shift) {
            Ok(moved) => assert_eq!(transpose_notes(&moved, -shift).unwrap(), notes, "shift {shift}"),
            Err(_) => assert!(notes.iter().any(|n| (n.pitch as i32 + shift) < 0 || (n.pitch as i32 + shift) > 127)),
        }
    }
}

// ---- quantisation -----------------------------------------------------------------------

#[test]
fn notes_snap_to_the_nearest_sixteenth() {
    let q = quantize(&at(&[0.02, 0.27, 0.49, 0.77, 1.12]), &QuantizeOptions::new(grid::SIXTEENTH)).unwrap();
    close(&starts(&q), &[0.0, 0.25, 0.5, 0.75, 1.0]);
}

#[test]
fn only_start_times_change() {
    let notes = vec![
        TimedNote::new(60, 0.02, 0.9).with_velocity(0.3),
        TimedNote::new(72, 0.52, 0.1).with_velocity(1.0),
        TimedNote::new(48, 0.97, 2.0),
    ];
    let q = quantize(&notes, &QuantizeOptions::new(grid::EIGHTH)).unwrap();
    assert_eq!(q.len(), notes.len());
    for (before, after) in notes.iter().zip(&q) {
        assert_eq!((before.pitch, before.duration, before.velocity), (after.pitch, after.duration, after.velocity));
    }
    close(&starts(&q), &[0.0, 0.5, 1.0]);
}

#[test]
fn a_note_halfway_between_two_steps_goes_to_the_earlier_one() {
    let q = quantize(&at(&[0.25, 0.75, 1.25]), &QuantizeOptions::new(grid::EIGHTH)).unwrap();
    close(&starts(&q), &[0.0, 0.5, 1.0]);
}

#[test]
fn eighth_triplets_divide_the_beat_in_three() {
    let q = quantize(&at(&[0.31, 0.69, 1.02]), &QuantizeOptions::new(grid::EIGHTH_TRIPLET)).unwrap();
    close(&starts(&q), &[1.0 / 3.0, 2.0 / 3.0, 1.0]);
}

#[test]
fn straight_swing_changes_nothing() {
    let times = [0.0, 0.5, 1.0, 1.5, 2.1];
    let straight = quantize(&at(&times), &QuantizeOptions::new(grid::EIGHTH)).unwrap();
    let explicit = quantize(&at(&times), &QuantizeOptions::new(grid::EIGHTH).with_swing(0.5)).unwrap();
    assert_eq!(straight, explicit);
}

#[test]
fn two_thirds_swing_delays_every_off_beat_to_a_triplet() {
    let options = QuantizeOptions::new(grid::EIGHTH).with_swing(2.0 / 3.0);
    let q = quantize(&at(&[0.0, 0.5, 1.0, 1.5, 2.0, 2.5]), &options).unwrap();
    close(&starts(&q), &[0.0, 2.0 / 3.0, 1.0, 1.0 + 2.0 / 3.0, 2.0, 2.0 + 2.0 / 3.0]);
    // The swung off-beat sits twice as far from the next beat as from the last: a 2:1 shuffle.
    let on_to_off = q[1].start - q[0].start;
    let off_to_on = q[2].start - q[1].start;
    assert!((on_to_off / off_to_on - 2.0).abs() < 1e-9);
}

#[test]
fn a_note_played_near_a_swung_off_beat_snaps_to_the_swung_position() {
    let options = QuantizeOptions::new(grid::EIGHTH).with_swing(2.0 / 3.0);
    let q = quantize(&at(&[0.62, 0.9, 1.7, 1.45]), &options).unwrap();
    close(&starts(&q), &[2.0 / 3.0, 1.0, 1.0 + 2.0 / 3.0, 1.0 + 2.0 / 3.0]);
}

#[test]
fn swing_on_sixteenths_swings_within_each_eighth() {
    let options = QuantizeOptions::new(grid::SIXTEENTH).with_swing(0.6);
    let q = quantize(&at(&[0.0, 0.25, 0.5, 0.75]), &options).unwrap();
    close(&starts(&q), &[0.0, 0.3, 0.5, 0.8]);
}

#[test]
fn the_hardest_swing_is_a_dotted_feel() {
    let options = QuantizeOptions::new(grid::EIGHTH).with_swing(0.75);
    let q = quantize(&at(&[0.0, 0.5]), &options).unwrap();
    close(&starts(&q), &[0.0, 0.75]);
}

#[test]
fn partial_strength_moves_a_note_part_of_the_way() {
    let half = QuantizeOptions::new(grid::SIXTEENTH).with_strength(0.5);
    // 0.1 snaps to 0.0 and moves halfway there; 0.4 snaps to 0.5 and moves halfway there.
    close(&starts(&quantize(&at(&[0.1, 0.4]), &half).unwrap()), &[0.05, 0.45]);
    let none = QuantizeOptions::new(grid::SIXTEENTH).with_strength(0.0);
    close(&starts(&quantize(&at(&[0.1, 0.4]), &none).unwrap()), &[0.1, 0.4]);
}

#[test]
fn early_notes_can_snap_to_a_step_before_zero() {
    let options = QuantizeOptions::new(grid::SIXTEENTH);
    close(&starts(&quantize(&at(&[-0.03, -0.2, -0.13]), &options).unwrap()), &[0.0, -0.25, -0.25]);
}

#[test]
fn far_from_zero_the_snapping_is_just_as_accurate() {
    let options = QuantizeOptions::new(grid::SIXTEENTH);
    close(&starts(&quantize(&at(&[1000.0 + 0.27, 5000.0 + 0.49]), &options).unwrap()), &[1000.25, 5000.5]);
}

#[test]
fn quantising_twice_changes_nothing_more() {
    let times = [0.03, 0.31, 0.48, 0.77, 1.02, 1.49, 2.2, 2.62];
    for options in [
        QuantizeOptions::new(grid::SIXTEENTH),
        QuantizeOptions::new(grid::EIGHTH).with_swing(2.0 / 3.0),
        QuantizeOptions::new(grid::SIXTEENTH).with_swing(0.58),
        QuantizeOptions::new(grid::EIGHTH_TRIPLET),
    ] {
        let once = quantize(&at(&times), &options).unwrap();
        let twice = quantize(&once, &options).unwrap();
        close(&starts(&twice), &starts(&once));
    }
}

#[test]
fn a_loosely_played_hi_hat_pattern_snaps_back_to_the_grid() {
    // Sixteenth notes with deterministic jitter of up to +/- 0.06 of a beat.
    let mut seed = 12345u32;
    let mut jitter = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5) * 0.12
    };
    let exact: Vec<f64> = (0..64).map(|i| i as f64 * 0.25).collect();
    let played: Vec<TimedNote> = exact.iter().map(|&t| TimedNote::new(42, t + jitter(), 0.1)).collect();
    let tight = quantize(&played, &QuantizeOptions::new(grid::SIXTEENTH)).unwrap();
    close(&starts(&tight), &exact);
}

#[test]
fn quantize_time_works_on_a_single_time() {
    let options = QuantizeOptions::new(0.5);
    assert!((quantize_time(0.62, &options).unwrap() - 0.5).abs() < 1e-12);
    assert!((quantize_time(0.8, &options.with_swing(2.0 / 3.0)).unwrap() - 2.0 / 3.0).abs() < 1e-12);
}

#[test]
fn bad_options_are_errors() {
    let notes = at(&[0.1]);
    for grid_size in [0.0, -0.25, f64::NAN, f64::INFINITY] {
        assert!(quantize(&notes, &QuantizeOptions::new(grid_size)).is_err(), "grid {grid_size}");
    }
    for swing in [0.49, 0.76, 1.0, f64::NAN, -0.5] {
        assert!(quantize(&notes, &QuantizeOptions::new(0.25).with_swing(swing)).is_err(), "swing {swing}");
    }
    for strength in [-0.1, 1.1, f64::NAN] {
        assert!(quantize(&notes, &QuantizeOptions::new(0.25).with_strength(strength)).is_err(), "strength {strength}");
    }
    assert!(quantize(&at(&[0.1, f64::NAN]), &QuantizeOptions::new(0.25)).is_err());
    assert!(quantize(&at(&[f64::INFINITY]), &QuantizeOptions::new(0.25)).is_err());
    assert!(quantize(&[], &QuantizeOptions::new(0.25)).unwrap().is_empty());
}

#[test]
fn grid_names_are_the_right_sizes() {
    assert_eq!(grid::QUARTER, 1.0);
    assert_eq!(grid::EIGHTH * 2.0, grid::QUARTER);
    assert_eq!(grid::SIXTEENTH * 4.0, grid::QUARTER);
    assert_eq!(grid::THIRTY_SECOND * 8.0, grid::QUARTER);
    assert!((grid::EIGHTH_TRIPLET * 3.0 - 1.0).abs() < 1e-12);
    assert!((grid::SIXTEENTH_TRIPLET * 6.0 - 1.0).abs() < 1e-12);
}
