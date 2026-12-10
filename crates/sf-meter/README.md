# sf-meter

Deterministic audio measurements in pure Rust: **loudness** per ITU-R BS.1770 / EBU R128
(momentary, short-term, integrated, loudness range), **true peak**, RMS, crest factor, **stereo**
correlation and width, and a 10-band spectrum balance. The only dependency is `serde`, so reports
serialise straight to JSON. The filter maths is written from the public ITU-R BS.1770 and EBU Tech
3341 / 3342 descriptions, with no third-party DSP code.

The streaming `Meter` never allocates after `new`, so it can run on a real-time audio thread.
It was made for [Sonic Forge](https://github.com/dylanferreira0/sonic-forge), a music app, where
it runs the mixer's meters and the mix checks.

## Install

```toml
[dependencies]
sf-meter = "0.1"
```

Or straight from GitHub:

```toml
[dependencies]
sf-meter = { git = "https://github.com/dylanferreira0/sonic-forge" }
```

## Use

```rust,ignore
let report = sf_meter::measure(&left, &right, 48_000); // serde-serialisable Report

let mut meter = sf_meter::Meter::new(48_000);          // allocates here, once
meter.process(&left_block, &right_block);              // any block size, no allocation
meter.momentary_lufs(); meter.true_peak_dbtp();        // scalar readers never allocate
```

## What it measures

| Field | Meaning |
|---|---|
| `integrated_lufs` | BS.1770-4 programme loudness, absolute gate -70 LUFS, relative gate -10 LU |
| `momentary_lufs` / `_max` | last 400 ms (100 ms hop) |
| `short_term_lufs` / `_max` | last 3 s (100 ms hop) |
| `loudness_range_lu` | EBU Tech 3342 LRA (10th to 95th percentile, relative gate -20 LU) |
| `true_peak_dbtp` | 4x oversampled peak, 96-tap Kaiser sinc; never below `sample_peak_dbfs` |
| `rms_dbfs`, `crest_factor_db` | both channels together; crest = sample peak minus RMS |
| `dynamic_range_db` | peak-to-loudness ratio: true peak minus integrated loudness |
| `correlation` | -1 to 1 (0 for silence) |
| `width` | side/(mid+side) by RMS: 0 mono, 0.5 uncorrelated, 1 out of phase |
| `spectrum` | 10 octave bands, 31.25 Hz to 16 kHz, on (L+R)/2: `level_db` and `share` of total |

Silence or "not enough audio yet" is reported as `FLOOR_DB` (-120), never infinity, so reports
always serialise to JSON.

## Behaviour to know

- `measure` is just a `Meter` fed once, so the streaming meter and one-shot agree exactly for any
  block size (tested with blocks of 1 to 50000).
- Before a full 400 ms / 3 s window exists, momentary / short-term read the audio so far. Their
  `_max` values and the gated statistics only count full windows.
- Gating uses a 0.01 LU histogram, so the gate threshold is quantised to 0.01 LU (mean values
  stay exact). Memory: about 190 KB per meter, allocated in `new`.
- `report()` allocates the spectrum `Vec`; use the scalar readers, `spectrum_db()` and
  `spectrum_share()` on the audio thread.
- Sub-blocks are `round(0.1 * sample_rate)` samples, exact at 44.1 and 48 kHz.

## Examples

```sh
cargo run -p sf-meter --example loudness -- song.wav   # loudness, true peak and stereo of a WAV file
```

## Limits

- Stereo only (L and R, weight 1). No 5.1 channel weights.
- Spectrum bands are 4th-order band-passes, so neighbouring bands overlap (a pure tone puts about
  3% of the energy in each adjacent octave). It is a balance indicator, not an analyser.
- True peak is accurate to about 0.1 dB up to 6 kHz and reads within 0.1 dB at fs/4; very close
  to Nyquist it can under-read by more. Start-up reads include the filter's warm-up.
- Reference tone checks cover the BS.1770 / Tech 3341 tone tests (1, 2, 3, 4) and a Tech 3342
  LRA tone pair, not the full conformance suite (pink noise, 5.1 and the true-peak sweep files).

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
