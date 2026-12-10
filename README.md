# Sonic Forge

**A music studio for Windows with a producer you can talk to.**

Sonic Forge is a full music production app (a DAW) built around **Rocky**, an AI producer who
lives in his own window. You can make a song the usual way, with clips, a piano roll, a mixer and
effects. Or you can tell Rocky what you want ("put one reverb on the vocal and the snare", "make
the pad move left and right", "plan a house track at 124") and watch him do it, step by step.
Every request he does is one undo.

> **Status:** in active development, Windows only for now, not released yet. This repository shows
> the project, and holds four of its building blocks as open-source Rust libraries (below).

![The main window: arrangement, piano roll, mixer and instrument panel](images/daw-overview.png)

## What it does

**Making music**
- Arrangement, piano roll and step grid; select, copy and paste clips; quantize; per-clip mute.
- Instruments: its own synth, drum kits, SoundFont and SFZ instruments, a sampler, and CLAP and
  VST3 plugins.
- Mixer with effects, sidechain compression, sends, returns and group buses, a meter on every
  track, and drawn automation for volume, pan and any synth or effect control.
- Recording: audio takes with measured latency compensation, punch-in and loop passes; a MIDI
  keyboard with the sustain pedal; humming a tune and turning it into notes.
- Vocals: a note editor for tuning a take, live pitch correction, added harmonies, and playing
  your voice back as another instrument.
- A stem splitter that pulls vocals, drums, bass and other parts out of a finished song.
- Export WAV, FLAC or MP3, stems, or part of a song; MIDI files in and out.
- Song templates with their own sound kits, a library search over your own samples, and a
  Video Studio for sound design on motion graphics.

**Rocky, the producer**
- **Users bring their own Claude.** Each person who uses Sonic Forge connects their own Claude
  account, and the app's MCP server gives it **147 tools** to drive the app. The app comes with no
  AI account or key of its own, and any assistant that speaks the Model Context Protocol can
  connect the same way.
- Talk or type. Everything Rocky does is something you could do by hand.
- He reads the song before he acts: tempo, key, chords, sections and what each part plays.
- He shows each step as he works, can be stopped at any point, and keeps to the tracks you put
  in his "Working on" panel.
- The **Mix doctor** checks a mix against a reference and proposes fixes with the numbers behind
  them.

![Rocky's window](images/rocky-window.png)

![The Mix doctor](images/mix-doctor.png)

## How it is built

- **Engine:** Rust (35 crates), with a C++ DSP core for the synth. Real-time audio with no
  allocation, locks or unbounded loops on the audio thread, checked by tests.
- **Window:** Tauri with React and TypeScript.
- **Rocky:** each user's own Claude, connected through the app's MCP server, plus small models of
  the project's own for things like grooves and sound design.
- **Tests:** about 4,100 Rust tests, 1,500 window tests, and 21 end-to-end scripts that drive the
  real app before every release.

![The mixer with a sidechained compressor](images/mixer-effects.png)

## Open source parts

Four pieces of Sonic Forge live in this repository as open-source Rust libraries, under MIT or
Apache-2.0, ready to use in your own projects:

| Crate | What it is |
| --- | --- |
| [sf-midi](crates/sf-midi) | Read and write Standard MIDI Files, notes and pitch bends, MPE output. No dependencies. |
| [sf-flac](crates/sf-flac) | A lossless FLAC encoder, written from the spec. No dependencies. |
| [sf-meter](crates/sf-meter) | Loudness (LUFS, EBU R128), true peak, stereo and spectrum measurements. |
| [sf-theory](crates/sf-theory) | Music theory: notes, scales, chords, chord recognition, key estimation. No dependencies. |

Add one to a project straight from GitHub:

```toml
[dependencies]
sf-theory = { git = "https://github.com/dylanferreira0/sonic-forge" }
```

Each library's page has a quick start and examples you can run, such as:

```sh
cargo run -p sf-meter --release --example loudness -- song.wav   # LUFS and true peak of a WAV
cargo run -p sf-theory --example key -- A C E G                  # "Am7", and the likely key
```

The rest of the app is closed source while it is in development.

## Contact

Made by Dylan Ferreira. Questions or ideas: open an issue here.
