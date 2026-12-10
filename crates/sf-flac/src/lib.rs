//! A lossless FLAC encoder, original code from the format's specification (RFC 9639).
//!
//! `quantize` turns the mix's floats into integers (24-bit: rounded; 16-bit: TPDF-dithered),
//! `encode` makes a complete .flac file in memory, and `write` does both and puts the file on disk
//! whole or not at all, never over an existing file. `write_pcm` does the same for integers,
//! with no dither, so integer audio is stored exactly at either depth.
//!
//! The stream: "fLaC", STREAMINFO (block and frame sizes, the sample count and the MD5 of the
//! audio), a VORBIS_COMMENT block (vendor "sf-flac" and any title, artist and album), 4096
//! bytes of PADDING so tags can be edited later without rewriting the file, then frames of 4096
//! samples (the last one shorter). See `frame` for how each frame is made as small as it can be.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

mod bits;
pub mod crc;
mod frame;
pub mod md5;

use frame::BLOCK;

/// The bit depth of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlacBits {
    Sixteen,
    TwentyFour,
}

impl FlacBits {
    pub fn bits(self) -> u32 {
        match self {
            FlacBits::Sixteen => 16,
            FlacBits::TwentyFour => 24,
        }
    }

    /// The smallest and largest sample at this depth.
    fn range(self) -> (i32, i32) {
        let half = 1i32 << (self.bits() - 1);
        (-half, half - 1)
    }
}

/// Tags written to the VORBIS_COMMENT block. `None` and empty strings are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlacTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlacError {
    NoChannels,
    TooManyChannels(usize),
    ChannelLengthsDiffer,
    BadSampleRate(u32),
    /// A NaN or infinite float; both counted from 0.
    NotFinite {
        channel: usize,
        index: usize,
    },
    /// An integer given to `encode` that the bit depth cannot hold; both counted from 0.
    OutOfRange {
        channel: usize,
        index: usize,
    },
    /// 2^36 samples or more: STREAMINFO counts them in 36 bits.
    TooLong,
    /// The tags do not fit in one metadata block (16 MiB).
    TagsTooLong,
    Exists(PathBuf),
    Io(String),
}

impl fmt::Display for FlacError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlacError::NoChannels => write!(f, "There is no audio to write: no channels were given."),
            FlacError::TooManyChannels(n) => write!(f, "FLAC holds 1 to 8 channels, and this audio has {n}."),
            FlacError::ChannelLengthsDiffer => {
                write!(f, "The channels have different lengths, and each needs the same number of samples.")
            }
            FlacError::BadSampleRate(r) => write!(f, "FLAC cannot store a sample rate of {r} Hz; it takes 1 to 655350 Hz."),
            FlacError::NotFinite { channel, index } => write!(
                f,
                "Sample {index} of channel {channel} (both counted from 0) is not a number or is infinite, so it cannot be written."
            ),
            FlacError::OutOfRange { channel, index } => write!(
                f,
                "Sample {index} of channel {channel} (both counted from 0) is outside the range its bit depth can hold."
            ),
            FlacError::TooLong => {
                write!(f, "The audio is too long for FLAC, which counts at most 68719476735 samples per channel.")
            }
            FlacError::TagsTooLong => write!(f, "The title, artist and album together are too long for the file's tag block."),
            FlacError::Exists(path) => {
                write!(f, "The file {} already exists, and sf-flac never writes over a file.", path.display())
            }
            FlacError::Io(e) => write!(f, "Writing the file failed: {e}."),
        }
    }
}

impl std::error::Error for FlacError {}

/// SplitMix64 (Steele, Lea and Flood, 2014): a 64-bit counter stepped by the golden ratio and
/// scrambled. Small, fast, and plenty for dither.
struct Dither(u64);

impl Dither {
    /// One stream per channel. The channel's number is scrambled into the seed rather than added,
    /// so no channel's stream is another's shifted by a step.
    fn new(seed: u64, channel: usize) -> Dither {
        Dither(seed ^ mix(channel as u64 + 1))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }

    /// Uniform in [-0.5, 0.5): one step wide.
    fn uniform(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / (1u64 << 53) as f64) - 0.5
    }

    /// Triangular in [-1, 1): the sum of two uniforms, one step peak.
    fn tpdf(&mut self) -> f64 {
        self.uniform() + self.uniform()
    }
}

/// SplitMix64's output function.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// f32 in -1..1 → integers at `bits`. 24-bit: × 2^23, rounded to the nearest step, clamped.
/// 16-bit: × 2^15 plus TPDF dither (two uniform randoms one step wide, so at most ±1 step, from
/// SplitMix64 seeded with `dither_seed` and the channel's number), then rounded and clamped.
/// The same seed always gives the same samples. Non-finite samples are an error, not silently
/// zeroed.
pub fn quantize(channels: &[Vec<f32>], bits: FlacBits, dither_seed: u64) -> Result<Vec<Vec<i32>>, FlacError> {
    for (channel, samples) in channels.iter().enumerate() {
        if let Some(index) = samples.iter().position(|v| !v.is_finite()) {
            return Err(FlacError::NotFinite { channel, index });
        }
    }
    let (lo, hi) = bits.range();
    let (lo, hi) = (f64::from(lo), f64::from(hi));
    let out = match bits {
        FlacBits::TwentyFour => channels
            .iter()
            .map(|c| c.iter().map(|&v| (f64::from(v) * 8_388_608.0).round().clamp(lo, hi) as i32).collect())
            .collect(),
        FlacBits::Sixteen => channels
            .iter()
            .enumerate()
            .map(|(channel, c)| {
                let mut dither = Dither::new(dither_seed, channel);
                c.iter().map(|&v| (f64::from(v) * 32_768.0 + dither.tpdf()).round().clamp(lo, hi) as i32).collect()
            })
            .collect(),
    };
    Ok(out)
}

/// STREAMINFO counts samples in 36 bits.
pub(crate) fn check_length(samples: u64) -> Result<(), FlacError> {
    if samples >= 1 << 36 {
        Err(FlacError::TooLong)
    } else {
        Ok(())
    }
}

/// The number of samples per channel, once the input is something FLAC can hold.
fn check(channels: &[Vec<i32>], sample_rate: u32, bits: FlacBits) -> Result<usize, FlacError> {
    if channels.is_empty() {
        return Err(FlacError::NoChannels);
    }
    if channels.len() > 8 {
        return Err(FlacError::TooManyChannels(channels.len()));
    }
    let n = channels[0].len();
    if channels.iter().any(|c| c.len() != n) {
        return Err(FlacError::ChannelLengthsDiffer);
    }
    if !(1..=655_350).contains(&sample_rate) {
        return Err(FlacError::BadSampleRate(sample_rate));
    }
    check_length(n as u64)?;
    let (lo, hi) = bits.range();
    for (channel, samples) in channels.iter().enumerate() {
        if let Some(index) = samples.iter().position(|&v| v < lo || v > hi) {
            return Err(FlacError::OutOfRange { channel, index });
        }
    }
    Ok(n)
}

/// A metadata block's header: the last-block flag, its type, and its length in 24 bits.
fn block_header(out: &mut Vec<u8>, kind: u8, last: bool, len: usize) {
    out.push(kind | if last { 0x80 } else { 0 });
    out.extend_from_slice(&(len as u32).to_be_bytes()[1..]);
}

fn vorbis_comment(tags: &FlacTags) -> Result<Vec<u8>, FlacError> {
    const VENDOR: &str = "sf-flac";
    let fields: Vec<String> = [("TITLE", &tags.title), ("ARTIST", &tags.artist), ("ALBUM", &tags.album)]
        .into_iter()
        .filter_map(|(name, value)| value.as_deref().filter(|v| !v.is_empty()).map(|v| format!("{name}={v}")))
        .collect();
    let len = 4 + VENDOR.len() + 4 + fields.iter().map(|f| 4 + f.len()).sum::<usize>();
    if len >= 1 << 24 {
        return Err(FlacError::TagsTooLong);
    }
    // Vorbis comments count their lengths little-endian, unlike the rest of FLAC.
    let mut body = Vec::with_capacity(len);
    body.extend_from_slice(&(VENDOR.len() as u32).to_le_bytes());
    body.extend_from_slice(VENDOR.as_bytes());
    body.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    for field in &fields {
        body.extend_from_slice(&(field.len() as u32).to_le_bytes());
        body.extend_from_slice(field.as_bytes());
    }
    Ok(body)
}

/// Bytes of PADDING after the tags.
const PADDING: usize = 4096;

/// Integer samples (each within `bits`) → a complete .flac file in memory.
pub fn encode(channels: &[Vec<i32>], sample_rate: u32, bits: FlacBits, tags: &FlacTags) -> Result<Vec<u8>, FlacError> {
    let n = check(channels, sample_rate, bits)?;
    let comment = vorbis_comment(tags)?;
    let bps = bits.bits();
    let bytes_per_sample = (bps / 8) as usize;
    let pcm_bytes = n * channels.len() * bytes_per_sample;
    let mut out = Vec::with_capacity(4 + 38 + 4 + comment.len() + 4 + PADDING + pcm_bytes * 3 / 4 + 1024);
    out.extend_from_slice(b"fLaC");
    let info_at = out.len();
    block_header(&mut out, 0, false, 34);
    out.extend_from_slice(&[0; 34]);
    block_header(&mut out, 4, false, comment.len());
    out.extend_from_slice(&comment);
    block_header(&mut out, 1, true, PADDING);
    out.resize(out.len() + PADDING, 0);

    let mut md5 = md5::Md5::new();
    let mut interleaved = Vec::with_capacity(BLOCK * channels.len() * bytes_per_sample);
    let mut encoder = frame::Encoder::default();
    let (mut min_frame, mut max_frame) = (u32::MAX, 0u32);
    for (number, start) in (0..n).step_by(BLOCK).enumerate() {
        let end = (start + BLOCK).min(n);
        let block: Vec<&[i32]> = channels.iter().map(|c| &c[start..end]).collect();
        // The MD5 is over the samples interleaved, little-endian, in whole bytes.
        interleaved.clear();
        for i in start..end {
            for c in channels {
                interleaved.extend_from_slice(&c[i].to_le_bytes()[..bytes_per_sample]);
            }
        }
        md5.update(&interleaved);
        let before = out.len();
        out = encoder.frame(out, &block, number as u64, sample_rate, bps);
        let len = (out.len() - before) as u32;
        min_frame = min_frame.min(len);
        max_frame = max_frame.max(len);
    }
    if n == 0 {
        // No frames: 0 is the spec's "not known".
        min_frame = 0;
    }

    let info = &mut out[info_at + 4..info_at + 4 + 34];
    // A fixed block size: every block holds 4096 samples but the last, which the minimum leaves
    // out (RFC 9639 8.2; both must be 16 or more, so a short stream still says 4096).
    info[0..2].copy_from_slice(&(BLOCK as u16).to_be_bytes());
    info[2..4].copy_from_slice(&(BLOCK as u16).to_be_bytes());
    info[4..7].copy_from_slice(&min_frame.to_be_bytes()[1..]);
    info[7..10].copy_from_slice(&max_frame.to_be_bytes()[1..]);
    let packed =
        (u64::from(sample_rate) << 44) | ((channels.len() as u64 - 1) << 41) | (u64::from(bps - 1) << 36) | n as u64;
    info[10..18].copy_from_slice(&packed.to_be_bytes());
    info[18..34].copy_from_slice(&md5.finish());
    Ok(out)
}

/// Writes started by this process, for temporary names no other write uses.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Creates a new, empty temporary file beside `path`: `<path>.<process>-<count>.partial`. It is
/// opened with `create_new`, so a file already there (someone else's, or one left by a crash) is
/// never opened, truncated or moved; the next name is tried instead.
fn create_partial(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    let process = std::process::id();
    for _ in 0..64 {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{process}-{}.partial", WRITES.fetch_add(1, Ordering::Relaxed)));
        let partial = PathBuf::from(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&partial) {
            Ok(file) => return Ok((partial, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "every temporary name tried was taken"))
}

/// A path as Win32 takes it, NUL-terminated. Win32 calls stop at 259 characters unless the path is
/// verbatim (`\\?\...`), so a longer one is made absolute (with GetFullPathNameW, as std does for
/// its own calls) and verbatim. A shorter one goes as it is. A NUL inside the path is refused
/// rather than cutting the path short.
#[cfg(windows)]
fn win32_path(p: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let plain: Vec<u16> = p.as_os_str().encode_wide().collect();
    if plain.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the path has a NUL character in it"));
    }
    let full: Vec<u16> = std::path::absolute(p)?.as_os_str().encode_wide().collect();
    let mut wide = if full.len() < 260 {
        plain
    } else {
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        if full.starts_with(&w(r"\\?\")) {
            full
        } else if full.starts_with(&w(r"\\.\")) {
            [w(r"\\?\"), full[4..].to_vec()].concat()
        } else if full.starts_with(&w(r"\\")) {
            [w(r"\\?\UNC\"), full[2..].to_vec()].concat()
        } else {
            [w(r"\\?\"), full].concat()
        }
    };
    wide.push(0);
    Ok(wide)
}

/// Moves `from` to `to` only if nothing is at `to`, in one step, so a file that appears there in
/// the meantime is not replaced either (`std::fs::rename` would replace it).
#[cfg(windows)]
fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let (a, b) = (win32_path(from)?, win32_path(to)?);
    // SAFETY: `win32_path` gives NUL-terminated UTF-16 with no NUL before the end, and both
    // buffers outlive the call. Flags 0 leaves out MOVEFILE_REPLACE_EXISTING, so an existing `to`
    // makes the call fail.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    // A hard link fails if `to` exists; then the temporary name goes.
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

/// What to say when the finished file could not be moved into place, always with the system's
/// own words. On Windows, a full path of 260 characters or more is past the usual limit, and the
/// message says so; if the full path cannot be worked out, that error is reported too.
fn rename_failure(path: &Path, e: &io::Error) -> String {
    if cfg!(windows) {
        match std::path::absolute(path) {
            Ok(full) => {
                let chars = full.to_string_lossy().encode_utf16().count();
                if chars >= 260 {
                    return format!("the path is {chars} characters long, more than Windows allows here ({e})");
                }
            }
            Err(absolute) => {
                return format!("could not create the file ({e}); its full path could not be worked out ({absolute})");
            }
        }
    }
    format!("could not create the file ({e})")
}

/// Puts `bytes` at `path`: into a temporary file of this write's own, synced to disk, then moved
/// onto `path` only if nothing is there. On any error our temporary file goes and nothing is left
/// at `path`.
fn put_in_place(path: &Path, bytes: &[u8]) -> Result<(), FlacError> {
    let (partial, mut file) = create_partial(path).map_err(|e| FlacError::Io(e.to_string()))?;
    // On the disk before it takes its real name.
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = fs::remove_file(&partial);
        return Err(FlacError::Io(e.to_string()));
    }
    match rename_no_replace(&partial, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&partial);
            if e.kind() == io::ErrorKind::AlreadyExists || fs::symlink_metadata(path).is_ok() {
                Err(FlacError::Exists(path.to_path_buf()))
            } else {
                Err(FlacError::Io(rename_failure(path, &e)))
            }
        }
    }
}

fn refuse_existing(path: &Path) -> Result<(), FlacError> {
    if fs::symlink_metadata(path).is_ok() {
        Err(FlacError::Exists(path.to_path_buf()))
    } else {
        Ok(())
    }
}

/// quantize + encode, then puts the file at `path` whole or not at all: it is written to a
/// temporary file of this write's own (`<path>.<process>-<count>.partial`) and moved onto `path`
/// only if nothing is there. Refuses to overwrite an existing `path` (`FlacError::Exists`), also
/// one that appears while encoding, or another write's that finishes first. Never opens, changes
/// or removes a file it did not create. On any error nothing is left at `path`, nor a temporary
/// file of ours.
///
/// 16-bit output is dithered (see `quantize`). To store integer samples exactly, use `write_pcm`.
pub fn write(
    path: &Path,
    channels: &[Vec<f32>],
    sample_rate: u32,
    bits: FlacBits,
    tags: &FlacTags,
    dither_seed: u64,
) -> Result<(), FlacError> {
    refuse_existing(path)?;
    let ints = quantize(channels, bits, dither_seed)?;
    write_pcm(path, &ints, sample_rate, bits, tags)
}

/// Integer samples (each within `bits`) → a file at `path`, exactly, with no dither: `encode`,
/// then the same temporary file, rename and no-overwrite rules as `write`.
pub fn write_pcm(
    path: &Path,
    channels: &[Vec<i32>],
    sample_rate: u32,
    bits: FlacBits,
    tags: &FlacTags,
) -> Result<(), FlacError> {
    refuse_existing(path)?;
    let bytes = encode(channels, sample_rate, bits, tags)?;
    put_in_place(path, &bytes)
}

/// Any bytes (a WAV, say) → a file at `path` by the same rules as `write`: a temporary file of
/// this write's own, moved into place only if nothing is there (`FlacError::Exists`), whole or
/// not at all.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), FlacError> {
    refuse_existing(path)?;
    put_in_place(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rename_refuses_a_file_already_at_the_destination() {
        let dir = std::env::temp_dir().join(format!("sf-flac-unit-{}-rename", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("new.partial"), dir.join("song.flac"));
        fs::write(&from, b"new").unwrap();
        fs::write(&to, b"already there").unwrap();
        let e = rename_no_replace(&from, &to).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&from).unwrap(), b"new");
        assert_eq!(fs::read(&to).unwrap(), b"already there");
        fs::remove_file(&to).unwrap();
        rename_no_replace(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"new");
        assert!(!from.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_rename_says_what_went_wrong_without_blaming_the_folder() {
        let e = io::Error::from_raw_os_error(3);
        let long = PathBuf::from(format!("C:\\{}\\song.flac", "a".repeat(300)));
        let text = rename_failure(&long, &e);
        if cfg!(windows) {
            assert!(text.contains("path is") && text.contains("characters long"), "{text}");
        } else {
            assert!(text.starts_with("could not create the file"), "only Windows has this limit: {text}");
        }
        assert!(text.contains(&e.to_string()), "the OS error is kept: {text}");
        let short = PathBuf::from("C:\\songs\\song.flac");
        let text = rename_failure(&short, &e);
        assert!(text.starts_with("could not create the file"), "{text}");
        assert!(text.contains(&e.to_string()), "{text}");
    }

    #[test]
    fn a_stream_of_2_to_the_36_samples_is_too_long() {
        assert_eq!(check_length((1 << 36) - 1), Ok(()));
        assert_eq!(check_length(1 << 36), Err(FlacError::TooLong));
        assert_eq!(check_length(u64::MAX), Err(FlacError::TooLong));
    }

    #[test]
    fn every_error_reads_as_a_plain_sentence() {
        let all = [
            FlacError::NoChannels,
            FlacError::TooManyChannels(9),
            FlacError::ChannelLengthsDiffer,
            FlacError::BadSampleRate(0),
            FlacError::NotFinite { channel: 1, index: 5 },
            FlacError::OutOfRange { channel: 0, index: 7 },
            FlacError::TooLong,
            FlacError::TagsTooLong,
            FlacError::Exists(PathBuf::from("C:\\songs\\a.flac")),
            FlacError::Io("the disk is full".into()),
        ];
        for e in all {
            let text = e.to_string();
            assert!(text.chars().next().is_some_and(char::is_uppercase), "{text:?} starts with a capital");
            assert!(text.ends_with('.'), "{text:?} ends with a full stop");
            assert!(!text.contains('{') && !text.contains("::"), "{text:?} is a sentence, not a debug dump");
        }
        assert!(FlacError::TooManyChannels(9).to_string().contains('9'));
        assert!(FlacError::BadSampleRate(700_000).to_string().contains("700000"));
        assert!(FlacError::NotFinite { channel: 1, index: 5 }.to_string().contains('5'));
        assert!(FlacError::Exists(PathBuf::from("C:\\songs\\a.flac")).to_string().contains("a.flac"));
        assert!(FlacError::Io("the disk is full".into()).to_string().contains("the disk is full"));
    }
}

// The README's code examples, compiled as tests.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
