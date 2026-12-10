//! Files for checking with a decoder from outside this repo (ffmpeg, flac -t, a player), which
//! the tests do not depend on. Ignored by default. Run:
//!
//! `SF_FLAC_OUT_DIR=<folder> cargo test -p sf-flac --test outside -- --ignored`
//!
//! For each case it writes `<name>.flac`, `<name>.pcm` (the samples interleaved, little-endian,
//! 2 or 3 bytes each: exactly what the decoder should give back) and `<name>.txt` (channels,
//! bits, rate and the STREAMINFO MD5 in hex).

mod common;

use std::fs;
use std::path::PathBuf;

use common::*;
use sf_flac::{encode, quantize, FlacBits, FlacTags};

#[test]
#[ignore = "writes files for an outside decoder; set SF_FLAC_OUT_DIR"]
fn write_files_for_an_outside_decoder() {
    let dir = PathBuf::from(std::env::var("SF_FLAC_OUT_DIR").expect("set SF_FLAC_OUT_DIR to a folder"));
    fs::create_dir_all(&dir).unwrap();
    let mut cases: Vec<(String, Vec<Vec<i32>>, u32, FlacBits)> = Vec::new();
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let b = bits_of(bits);
        cases.push((format!("song-{b}"), quantize(&song(20.0, 44_100, 5), bits, 3).unwrap(), 44_100, bits));
        for (kind, name) in
            [(Signal::Sines, "sines"), (Signal::Sweep, "sweep"), (Signal::Noise, "noise"), (Signal::Square, "square")]
        {
            cases.push((format!("{name}-mono-{b}"), signals(kind, 1, 3 * 4096 + 17, 48_000, bits), 48_000, bits));
            cases.push((format!("{name}-stereo-{b}"), signals(kind, 2, 3 * 4096 + 17, 96_000, bits), 96_000, bits));
        }
        let six: Vec<Vec<i32>> = (0..6).map(|c| signal(SIGNALS[c % 5], 5 * 4096 + 3, 48_000, bits, c)).collect();
        cases.push((format!("six-{b}"), six, 48_000, bits));
        let eight: Vec<Vec<i32>> =
            (0..8).map(|c| signal(SIGNALS[(c + 1) % 5], 2 * 4096 + 9, 44_100, bits, c)).collect();
        cases.push((format!("eight-{b}"), eight, 44_100, bits));
        cases.push((format!("one-sample-{b}"), signals(Signal::Sines, 2, 1, 44_100, bits), 44_100, bits));
        cases.push((format!("rate-12345-{b}"), signals(Signal::Sines, 2, 5000, 12_345, bits), 12_345, bits));
        cases.push((format!("rate-655349-{b}"), signals(Signal::Sweep, 1, 5000, 655_349, bits), 655_349, bits));
        let wasted: Vec<Vec<i32>> = signals(Signal::Sines, 2, 9000, 44_100, FlacBits::Sixteen)
            .into_iter()
            .map(|c| {
                if b == 24 {
                    c.into_iter().map(|v| v << 8).collect()
                } else {
                    c.into_iter().map(|v| v & !0xF).collect()
                }
            })
            .collect();
        cases.push((format!("wasted-bits-{b}"), wasted, 44_100, bits));
    }
    // Raw PCM from elsewhere (for example a song turned into s16le or s24le by ffmpeg):
    // SF_FLAC_PCM=<file> and SF_FLAC_PCM_FORMAT=<channels>,<bits>,<rate>.
    if let (Ok(file), Ok(format)) = (std::env::var("SF_FLAC_PCM"), std::env::var("SF_FLAC_PCM_FORMAT")) {
        let f: Vec<u32> = format.split(',').map(|v| v.trim().parse().unwrap()).collect();
        let (channels, b, rate) = (f[0] as usize, f[1], f[2]);
        let bits = if b == 16 { FlacBits::Sixteen } else { FlacBits::TwentyFour };
        let raw = fs::read(&file).unwrap();
        let width = (b / 8) as usize;
        let frames = raw.len() / (width * channels);
        let x: Vec<Vec<i32>> = (0..channels)
            .map(|c| {
                (0..frames)
                    .map(|i| {
                        let at = (i * channels + c) * width;
                        // The sample's bytes at the top of an i32, then shifted down with its sign.
                        let mut v = [0u8; 4];
                        v[4 - width..].copy_from_slice(&raw[at..at + width]);
                        i32::from_le_bytes(v) >> (32 - b)
                    })
                    .collect()
            })
            .collect();
        let start = std::time::Instant::now();
        let bytes = encode(&x, rate, bits, &FlacTags::default()).unwrap();
        println!(
            "PCM file: {frames} frames, {} bytes of PCM, FLAC {} bytes ({:.2}%) in {:.2} s",
            frames * width * channels,
            bytes.len(),
            100.0 * bytes.len() as f64 / (frames * width * channels) as f64,
            start.elapsed().as_secs_f64()
        );
        cases.push(("pcm-file".into(), x, rate, bits));
    }
    let tags =
        FlacTags { title: Some("Outside check — ü 夜".into()), artist: Some("sf-flac tests".into()), album: None };
    for (name, x, rate, bits) in cases {
        let bytes = encode(&x, rate, bits, &tags).unwrap();
        let md5: String = parse(&bytes).info.md5.iter().map(|b| format!("{b:02x}")).collect();
        fs::write(dir.join(format!("{name}.flac")), &bytes).unwrap();
        fs::write(dir.join(format!("{name}.pcm")), md5_input(&x, bits)).unwrap();
        fs::write(dir.join(format!("{name}.txt")), format!("{} {} {rate} {md5}\n", x.len(), bits_of(bits))).unwrap();
        println!("{name}: {} bytes", bytes.len());
    }
}
