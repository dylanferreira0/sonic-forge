//! The pieces working together on one loosely played progression.

use sf_theory::{estimate_key, grid, quantize, recognize_midi, transpose_notes, Chord, QuantizeOptions, TimedNote};

/// Plays I-V-vi-IV in C, one chord per bar, with each chord a little early or late and each
/// note of a chord slightly spread, as a human would.
fn loosely_played_pop_loop() -> Vec<TimedNote> {
    let jitter = [0.03, -0.04, 0.05, -0.02, 0.04, -0.05, 0.02, -0.03];
    let mut notes = Vec::new();
    let mut i = 0;
    for (bar, symbol) in ["C", "G", "Am", "F"].iter().enumerate() {
        for pitch in Chord::parse(symbol).unwrap().voicing(3).unwrap() {
            let start = bar as f64 * 4.0 + jitter[i % jitter.len()];
            notes.push(TimedNote::new(pitch, start.max(0.0), 3.9));
            i += 1;
        }
    }
    notes
}

/// Groups notes that start together and names each group's chord.
fn chords_by_onset(notes: &[TimedNote]) -> Vec<String> {
    let mut onsets: Vec<f64> = notes.iter().map(|n| n.start).collect();
    onsets.sort_by(f64::total_cmp);
    onsets.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    onsets
        .iter()
        .map(|&onset| {
            let pitches: Vec<u8> = notes.iter().filter(|n| (n.start - onset).abs() < 1e-9).map(|n| n.pitch).collect();
            recognize_midi(&pitches)[0].symbol()
        })
        .collect()
}

#[test]
fn quantise_then_estimate_then_transpose_then_recognise() {
    let played = loosely_played_pop_loop();
    assert!(played.iter().any(|n| n.start.fract().abs() > 1e-6), "the input really is off the grid");

    // 1. Tighten it to the bar lines; the chords stay put and each chord's notes now start together.
    let tight = quantize(&played, &QuantizeOptions::new(grid::QUARTER)).unwrap();
    assert_eq!(chords_by_onset(&tight), vec!["C", "G", "Am", "F"]);

    // 2. The key is C major, with A minor as the runner-up.
    let key = estimate_key(&tight);
    assert_eq!(key[0].key.to_string(), "C major");
    assert_eq!(key[1].key.to_string(), "A minor");

    // 3. Up a tone, it is D major and the chords are D A Bm G.
    let up = transpose_notes(&tight, 2).unwrap();
    assert_eq!(estimate_key(&up)[0].key.to_string(), "D major");
    assert_eq!(chords_by_onset(&up), vec!["D", "A", "Bm", "G"]);

    // 4. Quantising a swung feel changes only the start times.
    let swung = quantize(&tight, &QuantizeOptions::new(grid::QUARTER).with_swing(0.6)).unwrap();
    assert_eq!(swung.iter().map(|n| n.pitch).collect::<Vec<_>>(), tight.iter().map(|n| n.pitch).collect::<Vec<_>>());
}
