//! Prints the notes a MIDI file plays, part by part.
//!
//! cargo run -p sf-midi --example notes -- song.mid

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("give a .mid file: cargo run -p sf-midi --example notes -- song.mid")?;
    let bytes = std::fs::read(&path)?;
    let song = sf_midi::import::read_song(&bytes)?;

    let tempo = song.tempo_bpm.map_or("not given".to_owned(), |bpm| format!("{bpm:.1} BPM"));
    let meter = song.meter.map_or("not given".to_owned(), |(n, d)| format!("{n}/{d}"));
    println!("{path}: format {}, tempo {tempo}, meter {meter}, {} part(s)", song.format, song.parts.len());

    for (i, part) in song.parts.iter().enumerate() {
        let name = part.name.clone().unwrap_or_else(|| format!("part {}", i + 1));
        let kind = if part.drums {
            "drums"
        } else if part.mpe {
            "MPE"
        } else {
            "notes"
        };
        println!("\n{name} (channel {}, {kind}, {} notes)", part.channel + 1, part.notes.len());
        for note in part.notes.iter().take(16) {
            let beat = note.start as f64 / f64::from(sf_midi::PPQ);
            let bend = if note.bend.is_empty() { String::new() } else { format!(", {} bend points", note.bend.len()) };
            println!(
                "  beat {beat:7.2}  key {:3}  velocity {:3}  length {} ticks{bend}",
                note.key, note.velocity, note.length
            );
        }
        if part.notes.len() > 16 {
            println!("  ... and {} more", part.notes.len() - 16);
        }
    }
    Ok(())
}
