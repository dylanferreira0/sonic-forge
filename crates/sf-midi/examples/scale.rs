//! Writes a C major scale, with a pitch bend on the last note, as a MIDI file. The bent part goes
//! out as MPE, so a synth that speaks MPE plays the bend on that note alone.
//!
//! cargo run -p sf-midi --example scale -- scale.mid

use sf_midi::export::{build, Layout, OutNote, OutPart, OutSong};
use sf_midi::PPQ;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let path =
        std::env::args().nth(1).ok_or("give the output path: cargo run -p sf-midi --example scale -- scale.mid")?;
    let quarter = u64::from(PPQ);
    let keys = [60u8, 62, 64, 65, 67, 69, 71, 72];
    let mut notes: Vec<OutNote> = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| OutNote { start: i as u64 * quarter, length: quarter, key, velocity: 100, bend: Vec::new() })
        .collect();
    // The last note slides up a whole tone over its length: (ticks into the note, cents).
    if let Some(last) = notes.last_mut() {
        last.bend = vec![(0, 0), (PPQ as u32, 200)];
    }

    let song = OutSong {
        name: "C major scale".into(),
        tempo_bpm: 120.0,
        meter: (4, 4),
        length: keys.len() as u64 * quarter,
        parts: vec![OutPart { name: "Lead".into(), layout: Layout::Mpe { program: Some(80) }, notes }],
    };
    let built = build(&song);
    std::fs::write(&path, sf_midi::write(&built.smf))?;
    println!("wrote {path}: {} tracks", built.smf.tracks.len());
    Ok(())
}
