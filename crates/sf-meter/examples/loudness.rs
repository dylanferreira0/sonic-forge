//! Measures a WAV file: loudness (LUFS), true peak, dynamics and stereo, printed as JSON.
//!
//! cargo run --release -p sf-meter --example loudness -- song.wav
//!
//! Reads 16-, 24- and 32-bit PCM and 32-bit float WAV files, mono or stereo. A mono file is
//! measured as the same signal on both sides. Anything else is refused with a plain message.

use std::error::Error;

struct Wav {
    sample_rate: u32,
    left: Vec<f32>,
    right: Vec<f32>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn read_wav(bytes: &[u8]) -> Result<Wav, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file (no RIFF/WAVE header)".into());
    }
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(bytes, at + 4) as usize;
        let body = at + 8;
        let end =
            body.checked_add(size).filter(|&e| e <= bytes.len()).ok_or("a chunk runs past the end of the file")?;
        match id {
            b"fmt " if size >= 16 => {
                let mut format = u16_at(bytes, body);
                if format == 0xFFFE {
                    if size < 26 {
                        return Err("an extensible fmt chunk that is too short".into());
                    }
                    format = u16_at(bytes, body + 24);
                }
                fmt = Some((format, u16_at(bytes, body + 2), u32_at(bytes, body + 4), u16_at(bytes, body + 14)));
            }
            b"data" => data = Some(&bytes[body..end]),
            _ => {}
        }
        at = end + (size & 1);
    }
    let (format, channels, sample_rate, bits) = fmt.ok_or("no fmt chunk")?;
    let data = data.ok_or("no data chunk")?;
    if channels != 1 && channels != 2 {
        return Err(format!("{channels} channels: this example measures mono or stereo files only"));
    }
    let width = usize::from(bits / 8);
    let sample = |s: &[u8]| -> Result<f32, String> {
        Ok(match (format, bits) {
            (1, 16) => f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0,
            (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
            (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            _ => return Err(format!("format {format} at {bits} bits is not read by this example")),
        })
    };
    let frame = width * usize::from(channels);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for f in data.chunks_exact(frame) {
        let l = sample(&f[..width])?;
        let r = if channels == 2 { sample(&f[width..])? } else { l };
        left.push(l);
        right.push(r);
    }
    Ok(Wav { sample_rate, left, right })
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("give a WAV file: cargo run --release -p sf-meter --example loudness -- song.wav")?;
    let wav = read_wav(&std::fs::read(&path)?)?;
    let seconds = wav.left.len() as f64 / f64::from(wav.sample_rate);
    let report = sf_meter::measure(&wav.left, &wav.right, wav.sample_rate);
    println!("{path}: {seconds:.1} s at {} Hz", wav.sample_rate);
    println!(
        "integrated {:.1} LUFS, true peak {:.1} dBTP, loudness range {:.1} LU",
        report.integrated_lufs, report.true_peak_dbtp, report.loudness_range_lu
    );
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
