//! Writes two seconds of a 440 Hz sine as a 24-bit stereo FLAC file.
//!
//! cargo run -p sf-flac --example sine -- sine.flac

use sf_flac::{write, FlacBits, FlacTags};
use std::error::Error;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let path =
        std::env::args().nth(1).ok_or("give the output path: cargo run -p sf-flac --example sine -- sine.flac")?;
    let rate = 48_000u32;
    let tone: Vec<f32> =
        (0..rate * 2).map(|i| 0.5 * (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin()).collect();
    let tags = FlacTags { title: Some("A 440".into()), artist: None, album: None };
    write(Path::new(&path), &[tone.clone(), tone], rate, FlacBits::TwentyFour, &tags, 1)?;
    let size = std::fs::metadata(&path)?.len();
    println!(
        "wrote {path}: {size} bytes ({:.1}% of the raw PCM)",
        100.0 * size as f64 / (rate as f64 * 2.0 * 2.0 * 3.0)
    );
    Ok(())
}
