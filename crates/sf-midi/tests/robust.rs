//! A broken or hostile file never crashes or holds up the reader.
//! Every cut-off length of three good files, thousands of seeded random changes to them, and
//! hand-made hostile files must each read (Ok) or be refused in words, never panic, and finish
//! quickly. Every file here is made in the test.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use sf_midi::export::{build, Layout, OutNote, OutPart, OutSong};
use sf_midi::import::{self, MAX_NOTES, MAX_RAW_BEND_POINTS};
use sf_midi::smf::{self, Event, Message, MidiError, Smf, Track, MAX_EVENTS};

/// How long one small file may take to read, even in a debug build on a busy PC.
const QUICK: Duration = Duration::from_millis(500);
/// How long a big hostile file may take.
const BIG_QUICK: Duration = Duration::from_secs(2);

/// Reads `bytes` as the app does (the file, then its notes). Never panics, and a refusal has words.
fn probe(bytes: &[u8], what: &str) -> Duration {
    let started = Instant::now();
    let outcome = catch_unwind(AssertUnwindSafe(|| import::read_song(bytes)));
    let took = started.elapsed();
    match outcome {
        Err(_) => {
            panic!("{what}: the reader panicked on {} bytes: {:02X?}", bytes.len(), &bytes[..bytes.len().min(64)])
        }
        Ok(Err(error)) => assert!(!error.to_string().trim().is_empty(), "{what}: a refusal without words"),
        Ok(Ok(_)) => {}
    }
    took
}

/// `MThd` then `MTrk` chunks around each body.
fn file(format: u16, declared: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&format.to_be_bytes());
    out.extend_from_slice(&declared.to_be_bytes());
    out.extend_from_slice(&division.to_be_bytes());
    for body in tracks {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
    }
    out
}

/// A format 0 file written byte by byte: a name, tempo, meter, a program, RPN 0, notes on two
/// channels with running status, the pedal, pitch bends, a text and a system exclusive.
fn format0() -> Vec<u8> {
    let body: Vec<u8> = vec![
        0x00, 0xFF, 0x03, 0x04, b'S', b'o', b'n', b'g', //
        0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, //
        0x00, 0xFF, 0x58, 0x04, 0x03, 0x02, 0x18, 0x08, //
        0x00, 0xC0, 0x21, //
        0x00, 0xB0, 0x65, 0x00, 0x00, 0x64, 0x00, 0x00, 0x06, 0x0C, //
        0x00, 0x90, 0x3C, 0x64, 0x00, 0x40, 0x50, // running status
        0x00, 0x99, 0x24, 0x7F, //
        0x30, 0xE0, 0x00, 0x50, 0x10, 0x00, 0x60, // bends, running status
        0x10, 0xB0, 0x40, 0x7F, //
        0x20, 0x80, 0x3C, 0x40, 0x00, 0x40, 0x40, //
        0x00, 0x89, 0x24, 0x40, //
        0x10, 0xFF, 0x01, 0x03, b'a', b'b', b'c', //
        0x00, 0xF0, 0x05, 0x7E, 0x7F, 0x09, 0x01, 0xF7, //
        0x40, 0xB0, 0x40, 0x00, //
        0x00, 0xFF, 0x2F, 0x00,
    ];
    file(0, 1, 96, &[&body])
}

/// A format 1 file from our own writer: a conductor and two tracks, one with bends.
fn format1() -> Vec<u8> {
    let ev = |tick, message| Event { tick, message };
    let conductor = Track {
        events: vec![
            ev(0, Message::Tempo { micros_per_quarter: 600_000 }),
            ev(0, Message::TimeSignature { numerator: 4, denominator_power: 2, clocks: 24, thirty_seconds: 8 }),
        ],
        end_tick: 1920,
    };
    let mut lead =
        vec![ev(0, Message::TrackName("Lead".to_owned())), ev(0, Message::Program { channel: 0, program: 81 })];
    for i in 0..8u64 {
        lead.push(ev(i * 240, Message::NoteOn { channel: 0, key: 60 + i as u8, velocity: 90 }));
        lead.push(ev(i * 240 + 60, Message::PitchBend { channel: 0, value: 8192 + (i as u16) * 500 }));
        lead.push(ev(i * 240 + 200, Message::NoteOff { channel: 0, key: 60 + i as u8, velocity: 64 }));
    }
    let drums = vec![
        ev(0, Message::NoteOn { channel: 9, key: 36, velocity: 120 }),
        ev(60, Message::NoteOff { channel: 9, key: 36, velocity: 0 }),
    ];
    let smf = Smf {
        format: 1,
        ppq: 480,
        tracks: vec![conductor, Track { events: lead, end_tick: 1920 }, Track { events: drums, end_tick: 1920 }],
    };
    smf::write(&smf)
}

/// An MPE file from our own writer: overlapping bent notes, one slide, one vibrato.
fn mpe() -> Vec<u8> {
    let note =
        |start, length, key, bend: &[(u32, i16)]| OutNote { start, length, key, velocity: 100, bend: bend.to_vec() };
    let notes = vec![
        note(0, 480, 60, &[(0, -120), (36, 0)]),
        note(120, 600, 64, &[(0, 0), (200, 0), (541, -791)]),
        note(240, 240, 67, &[(0, 45)]),
        note(240, 960, 48, &[]),
    ];
    let song = OutSong {
        name: "Golden".to_owned(),
        tempo_bpm: 120.0,
        meter: (4, 4),
        length: 1920,
        parts: vec![OutPart { name: "Voice".to_owned(), layout: Layout::Mpe { program: Some(52) }, notes }],
    };
    smf::write(&build(&song).smf)
}

/// xorshift64*: the same changes for the same seed, every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// `good` with a few random changes: bytes set, a telling byte put in, bytes cut out or put in, a
/// huge length or a long time written over some.
fn mutate(good: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = good.to_vec();
    for _ in 0..1 + rng.below(3) {
        let at = rng.below(bytes.len());
        match rng.below(6) {
            0 => {
                for _ in 0..1 + rng.below(4) {
                    let i = rng.below(bytes.len());
                    bytes[i] = rng.next() as u8;
                }
            }
            1 => bytes[at] = [0x00, 0x7F, 0x80, 0xFF, 0xF0, 0xF7, 0x2F, 0x90, 0xE0][rng.below(9)],
            2 => {
                let n = (1 + rng.below(4)).min(bytes.len() - at);
                bytes.drain(at..at + n);
                if bytes.is_empty() {
                    bytes.push(0);
                }
            }
            3 => {
                for _ in 0..1 + rng.below(4) {
                    let byte = rng.next() as u8;
                    bytes.insert(at, byte);
                }
            }
            4 => {
                for (i, byte) in [0xFF, 0xFF, 0xFF, 0xFF].iter().enumerate() {
                    if at + i < bytes.len() {
                        bytes[at + i] = *byte;
                    }
                }
            }
            _ => {
                for (i, byte) in [0x8F, 0xFF, 0xFF, 0x7F].iter().enumerate() {
                    if at + i < bytes.len() {
                        bytes[at + i] = *byte;
                    }
                }
            }
        }
    }
    bytes
}

#[test]
fn every_cut_off_length_of_three_good_files_reads_or_is_refused_in_words_quickly() {
    for (name, good) in [("format 0", format0()), ("format 1", format1()), ("MPE", mpe())] {
        assert!(import::read_song(&good).is_ok(), "{name} is a good file");
        let mut slowest = Duration::ZERO;
        for length in 0..=good.len() {
            slowest = slowest.max(probe(&good[..length], &format!("{name} cut to {length} bytes")));
        }
        assert!(slowest < QUICK, "{name}: the slowest cut-off file took {slowest:?}");
    }
}

#[test]
fn thousands_of_seeded_random_changes_read_or_are_refused_in_words_quickly() {
    let mut cases = 0;
    for (name, good) in [("format 0", format0()), ("format 1", format1()), ("MPE", mpe())] {
        for seed in [0x9E37_79B9_7F4A_7C15u64, 0xD1B5_4A32_D192_ED03, 0x2545_F491_4F6C_DD1D] {
            let mut rng = Rng(seed);
            let mut slowest = Duration::ZERO;
            for case in 0..1000 {
                let bytes = mutate(&good, &mut rng);
                slowest = slowest.max(probe(&bytes, &format!("{name}, seed {seed:#x}, change {case}")));
                cases += 1;
            }
            assert!(slowest < QUICK, "{name}, seed {seed:#x}: the slowest changed file took {slowest:?}");
        }
    }
    assert_eq!(cases, 9000);
}

#[test]
fn hostile_headers_and_lengths_are_refused_without_reading_past_the_bytes_there() {
    let end: &[u8] = &[0x00, 0xFF, 0x2F, 0x00];
    // A track chunk that says it is 4 GB long.
    let mut huge = file(1, 1, 480, &[]);
    huge.extend_from_slice(b"MTrk");
    huge.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    huge.extend_from_slice(end);
    assert!(matches!(smf::read(&huge), Err(MidiError::Truncated(_))), "{:?}", smf::read(&huge));
    // A header that says it is 4 GB long.
    let mut header = huge.clone();
    header[4..8].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    assert!(matches!(smf::read(&header), Err(MidiError::Truncated(_))));
    // A header claiming 65,535 tracks, with one there: that one is read.
    let many = file(1, 65_535, 480, &[end]);
    assert_eq!(smf::read(&many).unwrap().tracks.len(), 1);
    // A time longer than four bytes.
    let long: &[u8] = &[0x81, 0x81, 0x81, 0x81, 0x01, 0x90, 0x3C, 0x64];
    assert_eq!(smf::read(&file(0, 1, 480, &[long])).unwrap_err().to_string(), "a time or length runs past four bytes");
    // A meta event and a system exclusive whose lengths run past the end of the file.
    let meta: &[u8] = &[0x00, 0xFF, 0x03, 0x8F, 0xFF, 0xFF, 0x7F, b'a'];
    assert!(matches!(smf::read(&file(0, 1, 480, &[meta])), Err(MidiError::Truncated(_))));
    let sysex: &[u8] = &[0x00, 0xF0, 0x8F, 0xFF, 0xFF, 0x7F, 0x7E];
    assert!(matches!(smf::read(&file(0, 1, 480, &[sysex])), Err(MidiError::Truncated(_))));
    // The largest delta time again and again: ticks count up exactly (in 64 bits a sum of
    // 28-bit deltas cannot overflow inside any file), and the notes are read.
    let mut far = Vec::new();
    for _ in 0..2000 {
        far.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F, 0x90, 0x3C, 0x64]);
        far.extend_from_slice(&[0x00, 0x80, 0x3C, 0x40]);
    }
    far.extend_from_slice(end);
    let smf = smf::read(&file(0, 1, 1, &[&far])).unwrap();
    assert_eq!(smf.tracks[0].events.last().unwrap().tick, 2000 * 0x0FFF_FFFF);
    assert!(smf.tracks[0].events.windows(2).all(|pair| pair[0].tick <= pair[1].tick));
    let song = import::song(&smf).unwrap();
    assert_eq!(song.parts[0].notes.len(), 2000);
    for bytes in [huge, header, many] {
        assert!(probe(&bytes, "hostile header") < QUICK);
    }
}

/// A format 0 file of one track built from raw event bytes (each with its delta).
fn one_track(events: &[u8]) -> Vec<u8> {
    let mut body = events.to_vec();
    body.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    file(0, 1, 480, &[&body])
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let started = Instant::now();
    let value = work();
    (value, started.elapsed())
}

#[test]
fn past_a_million_events_the_file_is_refused_in_words() {
    // A note, then a million and one controllers in running status.
    let mut events = vec![0x00, 0x90, 0x3C, 0x64, 0x00, 0xB0, 0x07, 0x64];
    for _ in 0..MAX_EVENTS {
        events.extend_from_slice(&[0x00, 0x07, 0x64]);
    }
    let (read, took) = timed(|| import::read_song(&one_track(&events)));
    assert_eq!(
        read.unwrap_err().to_string(),
        "it holds more than 1,000,000 events (notes, controllers and the like), far more than a song needs"
    );
    assert!(took < BIG_QUICK, "{took:?}");
}

#[test]
fn past_100000_notes_the_file_is_refused_in_words() {
    let mut events = Vec::new();
    for i in 0..=MAX_NOTES {
        events.extend_from_slice(&[0x00, 0x90, (i % 128) as u8, 0x64, 0x01, 0x80, (i % 128) as u8, 0x40]);
    }
    let (read, took) = timed(|| import::read_song(&one_track(&events)));
    assert_eq!(read.unwrap_err().to_string(), "it holds more than 100,000 notes, the most a MIDI file brings in");
    assert!(took < BIG_QUICK, "{took:?}");
}

#[test]
fn pitch_bend_that_would_make_millions_of_bend_points_is_refused_in_words_quickly() {
    // 128 notes held on one channel, then 32,000 pitch bends: each would go onto every one of them.
    let mut events = Vec::new();
    for key in 0..128u8 {
        events.extend_from_slice(&[0x00, 0x90, key, 0x64]);
    }
    for i in 0..32_000u32 {
        let value = (i * 997) % 16_384;
        events.extend_from_slice(&[0x01, 0xE0, (value & 0x7F) as u8, (value >> 7) as u8]);
    }
    const { assert!(128 * 32_000 > MAX_RAW_BEND_POINTS) };
    let (read, took) = timed(|| import::read_song(&one_track(&events)));
    assert_eq!(
        read.unwrap_err().to_string(),
        "its pitch bend would give its notes more than 4,000,000 bend points, far more than a song needs"
    );
    assert!(took < BIG_QUICK, "{took:?}");
}

#[test]
fn a_note_bent_by_tens_of_thousands_of_tiny_steps_is_thinned_quickly() {
    // One note and 40,000 bends a tick apart, a cent up and down (41 steps of 14 bits at 2
    // semitones): one line of the thinning spans them all, which once took time growing with the
    // square of their number.
    let mut events = vec![0x00, 0x90, 0x3C, 0x64];
    for i in 0..40_000u32 {
        let value = 8192 + 41 * (i % 2);
        events.extend_from_slice(&[0x01, 0xE0, (value & 0x7F) as u8, (value >> 7) as u8]);
    }
    events.extend_from_slice(&[0x01, 0x80, 0x3C, 0x40]);
    let (read, took) = timed(|| import::read_song(&one_track(&events)));
    let song = read.unwrap();
    let bend = &song.parts[0].notes[0].bend;
    assert!(!bend.is_empty() && bend.len() <= 3, "a line within 4 cents of the wobble: {bend:?}");
    assert!(bend.iter().all(|(_, cents)| cents.abs() <= 4), "{bend:?}");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn thousands_of_held_notes_do_not_slow_every_event_down() {
    // 2,047 notes held (every key of every channel but one), then 90,000 short notes on the last.
    let mut events = Vec::new();
    for channel in 0..16u8 {
        for key in 0..128u8 {
            if (channel, key) != (15, 127) {
                events.extend_from_slice(&[0x00, 0x90 | channel, key, 0x64]);
            }
        }
    }
    for _ in 0..90_000 {
        events.extend_from_slice(&[0x01, 0x9F, 0x7F, 0x64, 0x01, 0x8F, 0x7F, 0x40]);
    }
    let (read, took) = timed(|| import::read_song(&one_track(&events)));
    let song = read.unwrap();
    assert_eq!(song.parts.iter().map(|p| p.notes.len()).sum::<usize>(), 2047 + 90_000);
    assert!(took < BIG_QUICK, "{took:?}");
}
