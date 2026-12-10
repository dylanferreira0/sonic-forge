# sf-theory

Deterministic music theory in pure Rust: the exact musical arithmetic a program (or an AI
assistant) should call instead of guessing. Pure Rust, **no audio and no
dependencies**, so it is safe anywhere and cannot touch the real-time audio path.

Where an answer is genuinely ambiguous, the functions return **several scored candidates**
(ranked, each with a confidence), never one forced answer.

Conventions: middle C is `C4` = MIDI 60. Times are in beats (quarter notes) unless a grid says
otherwise. Everything fallible returns `Result<_, TheoryError>`, and nothing panics on bad input.

It was made for [Sonic Forge](https://github.com/dylanferreira0/sonic-forge), a music app, where
it does the theory behind chords, keys and its AI assistant's musical choices.

## Install

```toml
[dependencies]
sf-theory = "0.1"
```

Or straight from GitHub:

```toml
[dependencies]
sf-theory = { git = "https://github.com/dylanferreira0/sonic-forge" }
```

```sh
cargo run -p sf-theory --example key -- C E G A F D B   # the likely key of some notes, and a chord reading
```

## API summary

Everything is re-exported from the crate root (`use sf_theory::*;`). A runnable tour is in the
crate docs (`src/lib.rs`) and is tested as a doc-test.

| Area | What you get |
| --- | --- |
| **Notes** (`note`) | `Note::parse("C#4")`, `.midi()`, `Note::from_midi(61, Accidentals::Flats)` → `Db4`, `name_to_midi`, `midi_to_name`, `NoteName` (spelled: `C#` ≠ `Db`, `is_enharmonic_with`), `PitchClass` (wraps mod 12). Accepts `#` `b` `♯` `♭` and double accidentals, any letter case. Outside C-1…G9 (0…127) is an error, never a wrap. |
| **Intervals** (`interval`) | `Interval` = quality + number (`m3`, `P5`, `A4` ≠ `d5`, `M9`…up to 22). `parse`, `semitones()`, `between(a, b)`, `simple()`, `invert()`, `name()`, `Interval::from_semitones(n)`. `NoteName::transpose(interval)` spells correctly: `E + M3 = G#`, `D# + M3 = F##`. |
| **Scales** (`scale`) | 13 kinds: the seven modes (major/Ionian, Dorian, Phrygian, Lydian, Mixolydian, natural minor/Aeolian, Locrian), harmonic minor, melodic minor (ascending), major and minor pentatonic, blues and major blues. `Scale::parse("F# harmonic minor")`, `.notes()` (seven-note scales use each letter once: F# major ends in `E#`), `.pitch_classes()`, `.degree_of()`, `.midi_notes(lo, hi)`. |
| **Chords** (`chord`) | `Chord::parse("Bbmaj9")`, `.notes()`, `.symbol()` (normalised: `Cmin7/Bb` → `Cm7/Bb`), `.inversion(n)` / `.inversions()`, `.midi_notes(root_octave, inversion)`, `.voicing(root_octave)` (honours a slash bass), `.transpose(interval)` / `.transpose_semitones(n, prefer)`. Table of **42 qualities** (`chord_types()`) with aliases (`min` `-` `M7` `Δ` `ø` `o` `+` `sus`…), alterations (`7(b9,#11)`, `add9`, `no5`) and slash chords (`C/E`, `C/D`). |
| **Recognition** (`recognize`) | `recognize_midi(&[u8])`, `recognize_notes(&[Note])` (keeps your spelling), `recognize_pitch_classes(pcs, bass, opts)`. Returns `Vec<ChordCandidate { chord, fit, confidence, missing }>`, best first. Lowest note = bass, so inversions come back as `C/E`. |
| **Roman numerals** (`numeral`) | `Numeral::parse("bVII")`, `parse_numerals("i - VI | III, VII")`. Case gives the triad, `b`/`#` move the root, suffixes add sevenths and colours (`7` `maj7` `°` `°7` `ø7` `+` `5` `9` `maj9` `11` `6` `add9` `sus2` `sus4` `7sus4`); anything else is an error. `root_offset(mode)` counts from the key's own scale (natural minor in minor: `VI` in A minor is F, the leading-tone chord `#vii°`). `in_mode(mode)` spells the chord as a stack of thirds on the root's letter, so F-Ab-C (vi) is outside A minor though Ab sounds as the G# minor may raise; minor's raised seventh is its own (V, V7, #vii°, III+). `chord(&key)` spells it in a key (`bVII` in C is `Bb`). Canonical text round-trips (`Display`). |
| **Key estimation** (`key`) | `estimate_key(&[TimedNote])` → all 24 keys as `KeyCandidate { key, correlation, confidence }`, best first (Krumhansl-Schmuckler, notes weighted by duration). `estimate_key_from_histogram`, `pitch_class_histogram`. `Key` has `parse`, `signature()`, `relative()`, `parallel()`, `scale()`. |
| **Transpose / quantise** (`transform`) | `transpose_notes(&[TimedNote], semitones)` (all-or-nothing; out of range is an error). `quantize(&notes, &QuantizeOptions::new(grid::SIXTEENTH).with_swing(2.0/3.0).with_strength(0.8))`. Start times only; durations, pitch and velocity are untouched. |
| **Sung pitches** (`sung`) | For turning a sung (fractional) pitch into a playable note; thresholds are parameters. `Key::admits(pc)` (the scale, plus the raised seventh in minor). `snap_to_key(60.4, &key, keep_cents)` → `Snap { pitch, kind: InKey / KeptOutOfKey / SnappedIntoKey { from }, cents_off }`: the nearest semitone if the key admits it, else kept when sung within `keep_cents` of it, else the key note it leans towards. `chord_tone_choice(sung, &chord, ambiguity_cents, allowed)`: the chord tone of the two neighbouring semitones when the pitch is at least `ambiguity_cents` from both. `estimate_tuning(&[(pitch, weight)])` → `Tuning { cents, agreement }`: the weighted circular median of the offsets from the nearest semitones (+48 and -48 cents are 4 apart), and the length of their mean direction. `estimate_swing(&starts, grid)` → `SwingEstimate { swing, off_beats }`: the median off-beat position, or `None` with fewer than four off-beats or when they disagree. |

`TimedNote { pitch: u8, start: f64, duration: f64, velocity: f32 }` is the shared note type
(velocity 0 to 1).

### How the scores work

* **Chord `fit`** (0 to 1): how completely the chord's own tones are present. A missing fifth
  costs 12%, a missing inner extension 6%. A candidate may not drop a defining tone (third,
  seventh, top extension) and may not contain notes the chord lacks, except a bass note (a
  slash chord). Sixth chords may not drop their fifth, so `C E A` is `Am/C`, not a bare `C6`.
* **Chord `confidence`**: each reading's weight is `fit × position × how common the chord type
  is` (position: root in the bass 1.0, an inversion 0.4, a foreign bass note 0.2). Confidence is
  its share of the total weight, scaled by the best `fit`. Two equal readings split it evenly.
  - `A C E G` with A lowest → `Am7` 0.73, `C6/A` 0.27. With no bass given → `Am7` 0.52, `C6` 0.48.
  - `C Eb Gb A` (a diminished seventh) → `Cdim7` 0.45 plus three equal inversions 0.18 each.
  - To keep the list honest, inversions and slash chords need at least three chord tones, a
    slash chord needs the whole chord, and a slash reading is dropped when the same root already
    has an inversion with a core bass tone (so `C/A` never sits beside `C6/A`).
* **Key `correlation`** is the Pearson correlation with the Krumhansl-Kessler probe-tone profile
  (Krumhansl & Kessler, 1982). **`confidence`** is a softmax over the 24 correlations
  (sharpness 10), flattened further when the passage has fewer than seven different pitch
  classes, because two notes cannot settle a key whatever they correlate with. The 24
  confidences always add up to 1.
  - `C G Am F` → C major 0.69, A minor 0.24. A bare C+G drone → C major only 0.22.
* **Swing** uses the drum-machine convention: 0.5 straight, 2/3 triplet shuffle (2:1), 0.75 hard
  dotted. It delays every second grid step; each note snaps to the nearest step of the swung
  grid. Halfway between two steps goes to the earlier one. `strength` moves a note part-way.

## Tests

`cargo test` runs:

| Suite | Tests | What it covers |
| --- | ---: | --- |
| `tests/notes.rs` | 16 | C4 = 60, 11 known MIDI numbers, all 128 notes round-trip in both spellings, sharps/flats, `B#3` = 60, `Cb4` = 59, double accidentals, range errors |
| `tests/intervals.rs` | 10 | semitone sizes, `A4` ≠ `d5`, invalid quality/number pairs, `between`, correctly spelled transposition (`D# + M3 = F##`), inversion, compound intervals |
| `tests/scales.rs` | 12 | all 7 modes of C and on C, minor family, pentatonics and blues, aliases, 13 kinds × 16 roots well-formed (seven letters once each) |
| `tests/chords.rs` | 17 | common symbols, dozens of chords spelled note by note, aliases, alterations, slash chords, bad symbols, inversions, MIDI voicings, every chord type on 14 roots round-trips |
| `tests/recognize.rs` | 21 | every chord type recognised on 6 roots, inversions, ambiguity (Am7/C6, dim7), omitted notes, spelling, 18 progression chords at 3 octaves |
| `tests/keys.rs` | 23 | pop loop, relative-key ambiguity, minor cadence, ii-V-I, blues, Ode to Joy, Twinkle, Für Elise, drone, transposition invariance, empty/degenerate input |
| `tests/transform.rs` | 22 | transposition limits and round trips, grid/triplet/swing/strength, idempotence, jittered hi-hat pattern, bad options |
| `tests/numerals.rs` | 7 | case and mode give the root, every suffix's intervals, canonical round trips, bad numerals refused, spelling in a key, diatonic against borrowed in both modes, separators |
| `tests/pipeline.rs` | 1 | a loosely played C-G-Am-F: quantise → key → transpose → recognise as D-A-Bm-G |
| `tests/sung.rs` | 29 | which pitch classes a key admits, the keep zone either side of its threshold, leaning up and down, MIDI edges, chord tones (both, neither, ruled out, the zone), tuning (flat take, the wrap at ±50, scatter, weights, a minority sung far off), swing (straight, shuffle, sixteenths, loose playing, too few or disagreeing off-beats, the clamp) |
| doc-test (`src/lib.rs`) | 1 | the quick tour |
| **Total** | **159** | **0 failed** |

`cargo clippy -p sf-theory --all-targets` and `cargo fmt -p sf-theory -- --check` are clean
(`rustfmt.toml` here sets 120 columns, matching the rest of the repo, which does not use the
default width).

## Not covered (yet), and limits

Not built yet: voice leading, harmonic function analysis, syncopation, substitutions, secondary
dominants, modal interchange, counterpoint and genre patterns.

Limits worth knowing:

* **One key per call.** Krumhansl-Schmuckler assumes the whole passage is in one key. There is
  no modulation tracking; feed it a window at a time. It also ignores order, so `Am F C G` and
  `C G Am F` give identical answers (both correctly show C major and A minor).
* Key and chord confidences are **hand-set heuristics, not calibrated probabilities**. The
  weights (inversion 0.4, slash 0.2, omitted fifth 0.88, sharpness 10…) are named constants at the
  top of `recognize.rs` / `key.rs`. They were checked against the cases in the tests, not
  trained on data.
* Chord recognition has no rootless voicings and no "alt" chords; unknown qualities (`C7alt`)
  fail to parse with an error instead of being guessed. `13` chords omit the 11th by convention.
* Melodic minor is the ascending form only. Quantising moves start times only, not note ends.
* Results are plain Rust structs with no `serde` (kept dependency-free on purpose).

## Third-party material

No third-party code and no dependencies. The two 12-number key profiles in `key.rs` are the
published probe-tone ratings from Krumhansl & Kessler (1982), cited in the source; the chord
table, scale tables and all algorithms are original.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
