//! Shared by the integration tests: test signals, a reader for the stream's metadata and frames
//! (with its own bit-by-bit CRCs, independent of the crate's table-driven ones), and the
//! round trip through the test decoder (`decoder.rs`, written separately from the encoder).

#![allow(dead_code)]

mod decoder;

use sf_flac::{encode, FlacBits, FlacTags};

pub const BLOCK: usize = 4096;

/// SplitMix64: the test signals' own random numbers.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub fn bits_of(bits: FlacBits) -> u32 {
    match bits {
        FlacBits::Sixteen => 16,
        FlacBits::TwentyFour => 24,
    }
}

pub fn full_scale(bits: FlacBits) -> (i32, i32) {
    let half = 1i32 << (bits_of(bits) - 1);
    (-half, half - 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Silence,
    Square,
    Noise,
    Sines,
    Sweep,
}

pub const SIGNALS: [Signal; 5] = [Signal::Silence, Signal::Square, Signal::Noise, Signal::Sines, Signal::Sweep];

/// One channel of a test signal as integers at `bits`. Each channel gets its own variant, so
/// channels differ.
pub fn signal(kind: Signal, n: usize, rate: u32, bits: FlacBits, channel: usize) -> Vec<i32> {
    let (lo, hi) = full_scale(bits);
    let peak = f64::from(hi);
    let rate = f64::from(rate);
    let tau = std::f64::consts::TAU;
    match kind {
        Signal::Silence => vec![0; n],
        Signal::Square => {
            let period = (rate / (100.0 + 37.0 * channel as f64)).max(2.0);
            (0..n).map(|i| if (i as f64 / period).fract() < 0.5 { hi } else { lo }).collect()
        }
        Signal::Noise => {
            let mut rng = Rng::new(0xA11CE + channel as u64);
            let span = (i64::from(hi) - i64::from(lo) + 1) as u64;
            (0..n).map(|_| (i64::from(lo) + (rng.next() % span) as i64) as i32).collect()
        }
        Signal::Sines => {
            let f = [220.0 * (channel + 1) as f64, 330.0 + 11.0 * channel as f64, 1234.5];
            (0..n)
                .map(|i| {
                    let t = i as f64 / rate;
                    let v: f64 = f.iter().map(|f| (tau * f * t).sin()).sum::<f64>() * 0.3 * peak;
                    v.round() as i32
                })
                .collect()
        }
        Signal::Sweep => {
            // An exponential sine sweep from 20 Hz to near Nyquist, over at least one second.
            let (f0, f1) = (20.0, rate / 2.2);
            let length = (n as f64 / rate).max(1.0);
            let k = (f1 / f0).ln();
            let phase0 = channel as f64 * 0.7;
            (0..n)
                .map(|i| {
                    let t = i as f64 / rate;
                    let phase = tau * f0 * length / k * ((t / length * k).exp() - 1.0) + phase0;
                    (0.8 * peak * phase.sin()).round() as i32
                })
                .collect()
        }
    }
}

pub fn signals(kind: Signal, channels: usize, n: usize, rate: u32, bits: FlacBits) -> Vec<Vec<i32>> {
    (0..channels).map(|c| signal(kind, n, rate, bits, c)).collect()
}

/// A song-like stereo mix as floats in -1..1: kick, off-beat hats, a bass line, a chord pad with a
/// slow attack, a little panning and a recording's noise floor, softly limited.
pub fn song(seconds: f64, rate: u32, seed: u64) -> Vec<Vec<f32>> {
    let n = (seconds * f64::from(rate)) as usize;
    let rate = f64::from(rate);
    let tau = std::f64::consts::TAU;
    let mut rng = Rng::new(seed);
    let beat = 0.5;
    let roots = [55.0, 43.65, 49.0, 41.2];
    let chords: [[f64; 3]; 4] =
        [[220.0, 261.6, 329.6], [174.6, 220.0, 261.6], [196.0, 246.9, 293.7], [164.8, 207.7, 246.9]];
    let (mut left, mut right) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let mut hat_prev = 0.0;
    for i in 0..n {
        let t = i as f64 / rate;
        let bar = ((t / (4.0 * beat)) as usize) % 4;
        let in_beat = t % beat;
        let kick = (tau * (50.0 * in_beat + 100.0 * 0.03 * (1.0 - (-in_beat / 0.03).exp()))).sin()
            * (-in_beat / 0.15).exp()
            * 0.5;
        let half = (t + beat / 2.0) % beat;
        let white = rng.unit() * 2.0 - 1.0;
        let hat = (white - hat_prev) * (-half / 0.03).exp() * 0.06;
        hat_prev = white;
        let f = roots[bar];
        let bass: f64 = (1..=4).map(|h| (tau * f * h as f64 * t).sin() / h as f64).sum::<f64>() * 0.18;
        let attack = 1.0 - (-(t % (4.0 * beat)) / 0.4).exp();
        let mut pad_l = 0.0;
        let mut pad_r = 0.0;
        for (j, &p) in chords[bar].iter().enumerate() {
            for h in 1..=3 {
                let a = 0.03 / h as f64;
                pad_l += a * (tau * p * h as f64 * t).sin();
                pad_r += a * (tau * p * 1.003 * h as f64 * t + j as f64).sin();
            }
        }
        let floor_l = (rng.unit() - 0.5) * 2e-4;
        let floor_r = (rng.unit() - 0.5) * 2e-4;
        let l = kick + bass + attack * pad_l + hat * 0.6 + floor_l;
        let r = kick + bass + attack * pad_r + hat * 1.0 + floor_r;
        left.push((l * 1.2).tanh() as f32 * 0.9);
        right.push((r * 1.2).tanh() as f32 * 0.9);
    }
    vec![left, right]
}

// --- Reading the stream back -------------------------------------------------------------------

/// CRC-8 with polynomial x^8 + x^2 + x + 1, start 0, bit by bit.
pub fn crc8_slow(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
    }
    crc
}

/// One byte of CRC-16 with polynomial x^16 + x^15 + x^2 + 1, start 0, bit by bit.
pub fn crc16_step(mut crc: u16, b: u8) -> u16 {
    crc ^= u16::from(b) << 8;
    for _ in 0..8 {
        crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x8005 } else { crc << 1 };
    }
    crc
}

pub struct Block {
    pub kind: u8,
    pub last: bool,
    pub body: Vec<u8>,
}

pub struct StreamInfo {
    pub min_block: u32,
    pub max_block: u32,
    pub min_frame: u32,
    pub max_frame: u32,
    pub rate: u32,
    pub channels: u32,
    pub bits: u32,
    pub total: u64,
    pub md5: [u8; 16],
}

pub struct Frame {
    pub offset: usize,
    pub len: usize,
    pub number: u64,
    pub block: usize,
    pub assignment: u8,
    pub rate_code: u8,
    /// The sample rate the header itself states, when it states one.
    pub header_rate: Option<u32>,
    pub bits_code: u8,
    /// The first subframe's 6-bit type (0 constant, 1 verbatim, 8..12 fixed, 32.. LPC).
    pub first_subframe: u8,
}

pub struct Stream {
    pub blocks: Vec<Block>,
    pub info: StreamInfo,
    pub first_frame: usize,
    pub frames: Vec<Frame>,
}

fn be(b: &[u8]) -> u64 {
    b.iter().fold(0, |n, &x| (n << 8) | u64::from(x))
}

/// Reads "fLaC", every metadata block and every frame, checking the sync code, the CRC-8 of
/// each header and the CRC-16 of each frame on the way. Panics with a reason when anything is off.
pub fn parse(bytes: &[u8]) -> Stream {
    assert_eq!(&bytes[..4], b"fLaC", "the stream starts with fLaC");
    let mut at = 4;
    let mut blocks = Vec::new();
    loop {
        let head = &bytes[at..at + 4];
        let last = head[0] & 0x80 != 0;
        let kind = head[0] & 0x7F;
        let len = be(&head[1..4]) as usize;
        blocks.push(Block { kind, last, body: bytes[at + 4..at + 4 + len].to_vec() });
        at += 4 + len;
        if last {
            break;
        }
    }
    let si = &blocks[0];
    assert_eq!(si.kind, 0, "STREAMINFO comes first");
    assert_eq!(si.body.len(), 34, "STREAMINFO is 34 bytes");
    let b = &si.body;
    let packed = be(&b[10..18]);
    let info = StreamInfo {
        min_block: be(&b[0..2]) as u32,
        max_block: be(&b[2..4]) as u32,
        min_frame: be(&b[4..7]) as u32,
        max_frame: be(&b[7..10]) as u32,
        rate: (packed >> 44) as u32,
        channels: ((packed >> 41) & 7) as u32 + 1,
        bits: ((packed >> 36) & 31) as u32 + 1,
        total: packed & ((1 << 36) - 1),
        md5: b[18..34].try_into().unwrap(),
    };
    let first_frame = at;
    let mut frames = Vec::new();
    while at < bytes.len() {
        let start = at;
        assert_eq!(bytes[at], 0xFF, "frame {} at byte {at} starts with the sync code", frames.len());
        assert_eq!(
            bytes[at + 1],
            0xF8,
            "frame {} has the sync code, a zero reserved bit and fixed blocking",
            frames.len()
        );
        let size_code = bytes[at + 2] >> 4;
        let rate_code = bytes[at + 2] & 0x0F;
        let assignment = bytes[at + 3] >> 4;
        let bits_code = (bytes[at + 3] >> 1) & 7;
        assert_eq!(bytes[at + 3] & 1, 0, "the reserved bit after the sample size is zero");
        at += 4;
        // The frame number, coded like UTF-8.
        let first = bytes[at];
        let ones = first.leading_ones() as usize;
        let (count, mut number) = match ones {
            0 => (1, u64::from(first)),
            2..=7 => (ones, u64::from(first & (0x7F >> ones))),
            _ => panic!("a coded number cannot start with {first:#04x}"),
        };
        for k in 1..count {
            let c = bytes[at + k];
            assert_eq!(c & 0xC0, 0x80, "a continuation byte of the frame number");
            number = (number << 6) | u64::from(c & 0x3F);
        }
        at += count;
        let block = match size_code {
            1 => 192,
            2..=5 => 576 << (size_code - 2),
            6 => {
                at += 1;
                usize::from(bytes[at - 1]) + 1
            }
            7 => {
                at += 2;
                be(&bytes[at - 2..at]) as usize + 1
            }
            8..=15 => 256 << (size_code - 8),
            _ => panic!("block size code 0 is reserved"),
        };
        let table = [0, 88_200, 176_400, 192_000, 8000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 96_000];
        let header_rate = match rate_code {
            0 => None,
            1..=11 => Some(table[rate_code as usize]),
            12 => {
                at += 1;
                Some(u32::from(bytes[at - 1]) * 1000)
            }
            13 => {
                at += 2;
                Some(be(&bytes[at - 2..at]) as u32)
            }
            14 => {
                at += 2;
                Some(be(&bytes[at - 2..at]) as u32 * 10)
            }
            _ => panic!("sample rate code 15 is forbidden"),
        };
        assert_eq!(crc8_slow(&bytes[start..at]), bytes[at], "the CRC-8 of frame {}'s header", frames.len());
        at += 1;
        let sub = bytes[at];
        assert_eq!(sub & 0x80, 0, "a subframe starts with a zero bit");
        let first_subframe = (sub >> 1) & 0x3F;
        // The frame ends where the CRC-16 of everything so far (its own two bytes included) is
        // zero and the next frame's sync code, or the end of the file, follows.
        let mut crc = 0u16;
        for &x in &bytes[start..at] {
            crc = crc16_step(crc, x);
        }
        let end = loop {
            assert!(at < bytes.len(), "frame {} has no CRC-16 that checks out", frames.len());
            crc = crc16_step(crc, bytes[at]);
            at += 1;
            let next_is_frame =
                at == bytes.len() || (at + 1 < bytes.len() && bytes[at] == 0xFF && bytes[at + 1] & 0xFE == 0xF8);
            if crc == 0 && next_is_frame && at - start > 6 {
                break at;
            }
        };
        frames.push(Frame {
            offset: start,
            len: end - start,
            number,
            block,
            assignment,
            rate_code,
            header_rate,
            bits_code,
            first_subframe,
        });
        at = end;
    }
    Stream { blocks, info, first_frame, frames }
}

/// The VORBIS_COMMENT block's vendor string and comments.
pub fn vorbis(stream: &Stream) -> (String, Vec<String>) {
    let block = stream.blocks.iter().find(|b| b.kind == 4).expect("a VORBIS_COMMENT block");
    let b = &block.body;
    let le = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    let vendor_len = le(0);
    let vendor = String::from_utf8(b[4..4 + vendor_len].to_vec()).expect("the vendor string is UTF-8");
    let mut at = 4 + vendor_len;
    let count = le(at);
    at += 4;
    let mut comments = Vec::new();
    for _ in 0..count {
        let len = le(at);
        comments.push(String::from_utf8(b[at + 4..at + 4 + len].to_vec()).expect("a comment is UTF-8"));
        at += 4 + len;
    }
    assert_eq!(at, b.len(), "the comments fill the block exactly");
    (vendor, comments)
}

/// The interleaved little-endian bytes FLAC's MD5 is taken over, built here on the test's own path.
pub fn md5_input(channels: &[Vec<i32>], bits: FlacBits) -> Vec<u8> {
    let bytes = (bits_of(bits) / 8) as usize;
    let n = channels.first().map_or(0, Vec::len);
    let mut out = Vec::with_capacity(n * channels.len() * bytes);
    for i in 0..n {
        for c in channels {
            out.extend_from_slice(&c[i].to_le_bytes()[..bytes]);
        }
    }
    out
}

/// Decodes with the test decoder (`decoder.rs`) and scales the floats back to integers. The decoder keeps only the first
/// two channels of a file, and says how many the file has.
pub fn decode_ints(bytes: &[u8], bits: FlacBits) -> (u32, usize, Vec<Vec<i32>>) {
    let flac = decoder::decode(bytes).unwrap_or_else(|e| panic!("the test decoder could not decode the file: {e}"));
    let scale = f64::from(1u32 << (bits_of(bits) - 1));
    let ints = flac
        .channels
        .iter()
        .map(|c| {
            c.iter()
                .map(|&v| {
                    let x = f64::from(v) * scale;
                    assert_eq!(x, x.round(), "a decoded value off the integer grid");
                    x as i32
                })
                .collect()
        })
        .collect();
    (flac.sample_rate, flac.file_channels, ints)
}

/// Encodes `channels`, decodes the file again and checks every sample of every channel. The test
/// decoder returns only the first two channels, so a file with more is also encoded with its
/// channels rotated two at a time, until every channel has come back through the decoder.
/// Returns the bytes of the unrotated file.
pub fn round_trip(channels: &[Vec<i32>], rate: u32, bits: FlacBits, what: &str) -> Vec<u8> {
    let tags = FlacTags::default();
    let bytes = encode(channels, rate, bits, &tags).unwrap_or_else(|e| panic!("{what}: encode failed: {e}"));
    let count = channels.len();
    let mut rotation = 0;
    while rotation < count {
        let rotated: Vec<Vec<i32>> = (0..count).map(|c| channels[(c + rotation) % count].clone()).collect();
        let file = if rotation == 0 { bytes.clone() } else { encode(&rotated, rate, bits, &tags).unwrap() };
        let (got_rate, file_channels, got) = decode_ints(&file, bits);
        assert_eq!(got_rate, rate, "{what}: sample rate");
        assert_eq!(file_channels, count, "{what}: channel count");
        assert_eq!(got.len(), count.min(2), "{what}: channels the decoder gave back");
        for (c, decoded) in got.iter().enumerate() {
            let want = &rotated[c];
            assert_eq!(decoded.len(), want.len(), "{what}: length of channel {}", (c + rotation) % count);
            if let Some(i) = (0..want.len()).find(|&i| decoded[i] != want[i]) {
                panic!(
                    "{what}: channel {} differs first at sample {i}: {} came back as {}",
                    (c + rotation) % count,
                    want[i],
                    decoded[i]
                );
            }
        }
        rotation += 2;
    }
    bytes
}
