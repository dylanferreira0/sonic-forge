# sf-midi

Read and write Standard MIDI Files in pure Rust, with **no dependencies**.

- **Read** formats 0 and 1, running status included: notes, controllers, pitch bend, program
  changes, tempo, meter and track names. Anything else is kept exactly as it was read.
- **Get the notes a file plays** (`import`). You get one part per track (or per channel, for a
  format 0 file). The sustain pedal becomes held note lengths, and pitch bend becomes bend points
  on each note.
- **Write** format 0 or 1 files, or build one from plain notes (`export`). A part with any pitch
  bend is written as **MPE**, so each bent note gets its own channel and bends on its own.
- **Safe on any input.** A broken or hostile file gives a plain error, never a panic or a hang.
  The tests run every truncation of real files, 9,000 random mutations and hand-made hostile
  headers.

Written from the Standard MIDI File 1.0 and MPE (MIDI Polyphonic Expression 1.0)
specifications. It was made for [Sonic Forge](https://github.com/dylanferreira0/sonic-forge), a
music app, where it imports and exports MIDI files.

## Install

```toml
[dependencies]
sf-midi = "0.1"
```

Or straight from GitHub:

```toml
[dependencies]
sf-midi = { git = "https://github.com/dylanferreira0/sonic-forge" }
```

## Read the notes of a file

```rust,no_run
let bytes = std::fs::read("song.mid")?;
let song = sf_midi::import::read_song(&bytes)?;

println!("tempo: {:?} BPM, meter: {:?}", song.tempo_bpm, song.meter);
for part in &song.parts {
    println!("{:?}: {} notes (drums: {})", part.name, part.notes.len(), part.drums);
    for note in &part.notes {
        // Ticks are rescaled to sf_midi::PPQ (480) per quarter note.
        println!("  tick {} key {} velocity {} length {}", note.start, note.key, note.velocity, note.length);
    }
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Write notes as a file

```rust,no_run
use sf_midi::export::{build, Layout, OutNote, OutPart, OutSong};

let note = |start, key| OutNote { start, length: 480, key, velocity: 100, bend: Vec::new() };
let song = OutSong {
    name: "Riff".into(),
    tempo_bpm: 120.0,
    meter: (4, 4),
    length: 4 * 480,
    parts: vec![OutPart {
        name: "Bass".into(),
        layout: Layout::Plain { channel: 0, program: Some(33) },
        notes: vec![note(0, 36), note(480, 39), note(960, 43), note(1440, 41)],
    }],
};
std::fs::write("riff.mid", sf_midi::write(&build(&song).smf))?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

A note's `bend` is a list of `(ticks from the note's start, cents)` points, joined by straight
lines. Give any note in a part a bend and write the part with `Layout::Mpe`, so each note can bend
on its own.

## The raw file

`sf_midi::read` and `sf_midi::write` work on the file itself (`Smf`: format, ticks per quarter
note, tracks of timed events) when you want the events rather than notes.

## Examples

```sh
cargo run -p sf-midi --example notes -- song.mid     # print the notes a file plays
cargo run -p sf-midi --example scale -- scale.mid    # write a C major scale, the last note bent
```

## What it does with real-world files

- Text in a file (track names and the like) is read as UTF-8 when it is valid UTF-8, and
  otherwise as Latin-1, which older files often use.
- A track without an End of Track event ends at its last event.
- Format 2 files and SMPTE time division are refused with a plain error.
- Limits: 1,000,000 events and 100,000 notes per file, and 4,000,000 bend points before they are
  thinned, so a hostile file can't eat all the memory.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
