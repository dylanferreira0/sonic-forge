# sf-flac

A lossless FLAC encoder in pure Rust, with **no dependencies**. Float or integer samples go in,
and a `.flac` file comes out that decodes back sample for sample.

- 16 or 24 bit, 1 to 8 channels, 1 Hz to 655,350 Hz.
- Float input is quantised for you, with TPDF dither at 16 bits. Integer input is kept exactly.
- Files are written whole or not at all, and **never over an existing file**.
- Vorbis comment tags (title, artist, album) in UTF-8, plus 4 KiB of padding so tags can be
  edited later.

Written from the format's specification (RFC 9639) and RFC 1321 (MD5). It was made for
[Sonic Forge](https://github.com/dylanferreira0/sonic-forge), a music app, where it writes the
app's FLAC exports.

## Install

```toml
[dependencies]
sf-flac = "0.1"
```

Or straight from GitHub:

```toml
[dependencies]
sf-flac = { git = "https://github.com/dylanferreira0/sonic-forge" }
```

## Use

```rust,no_run
use sf_flac::{encode, quantize, write, write_pcm, FlacBits, FlacTags};
use std::path::Path;

// A second of a 440 Hz sine, one Vec per channel, floats from -1 to 1.
let tone: Vec<f32> = (0..48_000).map(|i| 0.5 * (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin()).collect();
let channels = vec![tone.clone(), tone];
let tags = FlacTags { title: Some("A 440".into()), ..FlacTags::default() };

// Floats to a file, whole or not at all, never over an existing one. The last number seeds the
// dither, so the same seed always gives the same file.
write(Path::new("tone.flac"), &channels, 48_000, FlacBits::TwentyFour, &tags, 1)?;

// Integers (a decoded 16-bit WAV, say) to a file exactly: no dither.
let ints: Vec<Vec<i32>> = vec![vec![0, 1000, -1000, 0]; 2];
write_pcm(Path::new("pcm.flac"), &ints, 44_100, FlacBits::Sixteen, &FlacTags::default())?;

// Or in two steps, in memory.
let ints = quantize(&channels, FlacBits::Sixteen, 1)?;
let bytes: Vec<u8> = encode(&ints, 48_000, FlacBits::Sixteen, &tags)?;
# Ok::<(), sf_flac::FlacError>(())
```

- **`quantize`**: 24-bit is `x × 2^23`, rounded to the nearest step and clamped, with no dither,
  so values on the 24-bit grid come out exactly. 16-bit is `x × 2^15` plus TPDF dither (two
  uniform randoms one step wide each), rounded and clamped. The dither comes from SplitMix64,
  seeded with your seed and the channel's number, so each channel gets its own noise. A NaN or an
  infinity is the error `NotFinite { channel, index }`.
- **`encode`**: integers (each within the bit depth) to a complete file in memory.
- **`write`**: `quantize` and `encode`, then a temporary file of this write's own, opened with
  `create_new` and synced to disk, moved onto the path only if nothing is there.
  - **Never over a file:** an existing path is the error `Exists`. So is one that appears while
    encoding. Of two writes to one path at once, exactly one succeeds.
  - **Never another's file:** a file it did not create is never opened, changed or moved.
  - **Nothing left behind:** on any error there is nothing at the path, and no temporary file.
  - **Long paths on Windows:** paths over Windows' usual 259 characters work (`MoveFileExW` in
    verbatim `\\?\` form). On other systems the final move is a hard link, so it can't replace a
    file either.
- **`write_pcm`**: integers to a file, exactly, by the same rules as `write`.
- **`write_new`**: any bytes (a WAV you made, say) to a file by the same rules.
- **Errors** read as plain sentences (`Display`) and implement `std::error::Error`.

## How small are the files?

Each frame of 4096 samples tries CONSTANT, VERBATIM and FIXED predictors of orders 0 to 4 and
keeps the smallest. It strips wasted bits (16-bit audio stored as 24-bit), picks the smallest of
independent, left/side, right/side and mid/side stereo, and searches every Rice partition order
that fits the block.

| Signal (stereo, 10 s, 44.1 kHz) | 16-bit, % of PCM | 24-bit, % of PCM |
| --- | --- | --- |
| three sines | 27.4 | 42.1 |
| song-like mix (kick, hats, bass, pad, noise floor) | 41.1 | 60.6 |
| white noise (stored VERBATIM) | 100.06 | 100.04 |

On the song-like mix the frames are slightly smaller than ffmpeg's with fixed predictors only.
ffmpeg with LPC is 3 to 8% smaller: LPC is the next thing to add. Speed in a release build is
about 10 minutes of stereo 24-bit 48 kHz audio in 4 to 6 seconds, on one thread.

## Tests

`cargo test` checks the following:
- **Round trips.** Every file decodes back exactly through a separate decoder in the tests
  (`tests/common/decoder.rs`, written apart from the encoder). This covers 16 and 24 bits, 1 to 8
  channels, silence, full-scale square waves, noise, sines and sweeps, awkward lengths (1, 4095,
  4096, 4097) and unusual rates.
- **The stream itself.** The tests read every stream back: STREAMINFO (total samples, MD5, block
  and frame sizes), each frame's CRC-8 and CRC-16 (checked with a bit-by-bit CRC of the tests'
  own), frame numbers, the stereo layouts, tags and padding.
- **Reference values.** The CRCs against their standard check values, and MD5 against the RFC
  1321 test suite.
- **Outside decoders.** `tests/outside.rs` (ignored by default; set `SF_FLAC_OUT_DIR`) writes
  sample files for checking with other decoders. ffmpeg with strict error detection decoded all
  30 of them to the exact samples.

## Examples

```sh
cargo run -p sf-flac --example sine -- sine.flac    # two seconds of a 440 Hz sine, 24-bit stereo
```

## Limits

- Fixed block size of 4096; no variable block sizes, no LPC yet.
- The temporary file's name is the file's own plus about 20 characters, so a file name within
  about 20 characters of the file system's 255-character limit fails with `Io`, leaving nothing.
- One thread.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as
above, without any additional terms or conditions.
