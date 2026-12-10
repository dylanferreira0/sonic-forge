//! The likely key of some notes, and the best chord readings of them played together.
//!
//! cargo run -p sf-theory --example key -- C E G A F D B
//!
//! Give note names without an octave (C, F#, Bb...). Each one is placed in octave 4 and played as
//! one beat, in the order given; the first note is the lowest when they are read as a chord.

use sf_theory::{estimate_key, recognize_midi, NoteName, TimedNote};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let names: Vec<String> = std::env::args().skip(1).collect();
    if names.is_empty() {
        return Err("give some note names: cargo run -p sf-theory --example key -- C E G A F D B".into());
    }
    let mut midi = Vec::new();
    for name in &names {
        midi.push(60 + NoteName::parse(name)?.pitch_class().value());
    }
    // Played in order, one beat each, for the key; stacked with the first note lowest for chords.
    let notes: Vec<TimedNote> = midi.iter().enumerate().map(|(i, &p)| TimedNote::new(p, i as f64, 1.0)).collect();

    println!("Keys, best first:");
    for candidate in estimate_key(&notes).iter().take(3) {
        println!("  {:<10} confidence {:.2}", candidate.key.to_string(), candidate.confidence);
    }

    let mut stacked: Vec<u16> = midi.iter().map(|&p| u16::from(p)).collect();
    for i in 1..stacked.len() {
        while stacked[i] <= stacked[i - 1] {
            stacked[i] += 12;
        }
    }
    if stacked.last().is_some_and(|&top| top > 127) {
        return Err("stacked from the first note up, these notes go past MIDI's top note (127); give fewer".into());
    }
    let stacked: Vec<u8> = stacked.iter().map(|&p| p as u8).collect();
    let readings = recognize_midi(&stacked);
    if readings.is_empty() {
        println!("As a chord: no reading fits these notes.");
    } else {
        println!("As a chord, best first:");
        for reading in readings.iter().take(3) {
            println!("  {:<10} confidence {:.2}", reading.symbol(), reading.confidence);
        }
    }
    Ok(())
}
