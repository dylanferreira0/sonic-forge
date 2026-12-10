//! The Standard MIDI File reader and writer. Every file here is written by our own
//! writer or byte by byte in the test (no downloaded or third-party file).

use sf_midi::smf::{read, write, Event, Message, MidiError, Smf, Track};

fn ev(tick: u64, message: Message) -> Event {
    Event { tick, message }
}

/// A file with every kind of event the reader knows.
fn every_kind() -> Smf {
    let conductor = Track {
        events: vec![
            ev(0, Message::TrackName("Every kind".to_owned())),
            ev(0, Message::Tempo { micros_per_quarter: 500_000 }),
            ev(0, Message::TimeSignature { numerator: 3, denominator_power: 2, clocks: 24, thirty_seconds: 8 }),
            ev(960, Message::Tempo { micros_per_quarter: 400_000 }),
            ev(960, Message::Meta { kind: 0x01, data: b"a text".to_vec() }),
        ],
        end_tick: 1920,
    };
    let notes = Track {
        events: vec![
            ev(0, Message::TrackName("Keys \u{e9}".to_owned())),
            ev(0, Message::Program { channel: 2, program: 4 }),
            ev(0, Message::Controller { channel: 2, controller: 101, value: 0 }),
            ev(0, Message::Controller { channel: 2, controller: 100, value: 0 }),
            ev(0, Message::Controller { channel: 2, controller: 6, value: 12 }),
            ev(0, Message::NoteOn { channel: 2, key: 60, velocity: 100 }),
            ev(0, Message::NoteOn { channel: 2, key: 64, velocity: 90 }),
            ev(120, Message::PitchBend { channel: 2, value: 9000 }),
            ev(120, Message::KeyPressure { channel: 2, key: 60, pressure: 30 }),
            ev(240, Message::ChannelPressure { channel: 2, pressure: 50 }),
            ev(300, Message::SysEx { escape: false, data: vec![0x7E, 0x7F, 0x09, 0x01, 0xF7] }),
            ev(480, Message::NoteOff { channel: 2, key: 60, velocity: 64 }),
            ev(480, Message::NoteOff { channel: 2, key: 64, velocity: 0 }),
            ev(500, Message::NoteOn { channel: 9, key: 36, velocity: 127 }),
            ev(560, Message::NoteOff { channel: 9, key: 36, velocity: 64 }),
            ev(600, Message::SysEx { escape: true, data: vec![0xF3, 0x01] }),
        ],
        end_tick: 1000,
    };
    Smf { format: 1, ppq: 480, tracks: vec![conductor, notes] }
}

#[test]
fn a_written_file_reads_back_the_same() {
    let smf = every_kind();
    let bytes = write(&smf);
    assert_eq!(&bytes[..4], b"MThd");
    assert_eq!(read(&bytes).expect("our own file reads"), smf);
    // A format 0 file too.
    let single = Smf { format: 0, ppq: 96, tracks: vec![every_kind().tracks[1].clone()] };
    assert_eq!(read(&write(&single)).unwrap(), single);
}

/// `MThd`, then `MTrk` chunks around each body.
fn file(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&format.to_be_bytes());
    out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
    out.extend_from_slice(&division.to_be_bytes());
    for body in tracks {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
    }
    out
}

#[test]
fn running_status_is_read() {
    // A note-on, then a note-on with velocity 0 (a note-off) and another note-on, both without a
    // status byte; then a controller and two more of it the same way.
    let body = [
        0x00, 0x90, 0x3C, 0x64, // note-on 60
        0x60, 0x3C, 0x00, // (running) note-on 60 velocity 0: a note-off
        0x00, 0x3E, 0x50, // (running) note-on 62
        0x10, 0xB0, 0x40, 0x7F, // sustain down
        0x10, 0x40, 0x00, // (running) sustain up
        0x40, 0x80, 0x3E, 0x40, // note-off 62
        0x00, 0xFF, 0x2F, 0x00,
    ];
    let smf = read(&file(0, 96, &[&body])).expect("reads");
    assert_eq!(smf.format, 0);
    assert_eq!(smf.ppq, 96);
    let got: Vec<(u64, Message)> = smf.tracks[0].events.iter().map(|e| (e.tick, e.message.clone())).collect();
    assert_eq!(
        got,
        vec![
            (0, Message::NoteOn { channel: 0, key: 60, velocity: 100 }),
            (96, Message::NoteOff { channel: 0, key: 60, velocity: 0 }),
            (96, Message::NoteOn { channel: 0, key: 62, velocity: 80 }),
            (112, Message::Controller { channel: 0, controller: 64, value: 127 }),
            (128, Message::Controller { channel: 0, controller: 64, value: 0 }),
            (192, Message::NoteOff { channel: 0, key: 62, velocity: 64 }),
        ]
    );
    assert_eq!(smf.tracks[0].end_tick, 192);
}

#[test]
fn the_writer_uses_running_status_and_ends_every_track() {
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![Track {
            events: vec![
                ev(0, Message::NoteOn { channel: 1, key: 60, velocity: 100 }),
                ev(0, Message::NoteOn { channel: 1, key: 64, velocity: 100 }),
                ev(480, Message::NoteOff { channel: 1, key: 60, velocity: 64 }),
                ev(480, Message::NoteOff { channel: 1, key: 64, velocity: 64 }),
            ],
            end_tick: 960,
        }],
    };
    let expected = file(
        0,
        480,
        &[&[
            0x00, 0x91, 0x3C, 0x64, //
            0x00, 0x40, 0x64, // running status
            0x83, 0x60, 0x81, 0x3C, 0x40, // 480 = 0x83 0x60
            0x00, 0x40, 0x40, //
            0x83, 0x60, 0xFF, 0x2F, 0x00, // End of Track at 960
        ]],
    );
    assert_eq!(write(&smf), expected);
}

#[test]
fn formats_0_and_1_are_read() {
    let body: &[u8] = &[0x00, 0x90, 0x3C, 0x64, 0x60, 0x80, 0x3C, 0x40, 0x00, 0xFF, 0x2F, 0x00];
    assert_eq!(read(&file(0, 480, &[body])).unwrap().tracks.len(), 1);
    let conductor: &[u8] = &[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, 0x00, 0xFF, 0x2F, 0x00];
    let smf = read(&file(1, 480, &[conductor, body, body])).unwrap();
    assert_eq!(smf.format, 1);
    assert_eq!(smf.tracks.len(), 3);
    assert_eq!(smf.tracks[0].events, vec![ev(0, Message::Tempo { micros_per_quarter: 500_000 })]);
    // A chunk of another kind between tracks is skipped, as the specification asks.
    let mut odd = file(1, 480, &[conductor]);
    odd.extend_from_slice(b"XFIH");
    odd.extend_from_slice(&3u32.to_be_bytes());
    odd.extend_from_slice(&[1, 2, 3]);
    odd.extend_from_slice(b"MTrk");
    odd.extend_from_slice(&(body.len() as u32).to_be_bytes());
    odd.extend_from_slice(body);
    odd[11] = 2; // two tracks
    assert_eq!(read(&odd).unwrap().tracks.len(), 2);
}

#[test]
fn format_2_and_smpte_time_are_refused_in_words() {
    let body: &[u8] = &[0x00, 0xFF, 0x2F, 0x00];
    let format2 = read(&file(2, 480, &[body, body])).unwrap_err();
    assert!(matches!(format2, MidiError::Unsupported(_)), "{format2:?}");
    assert_eq!(
        format2.to_string(),
        "it is a format 2 MIDI file (separate patterns, one after another), which cannot be imported; only formats 0 and 1 can"
    );
    // -25 frames a second, 40 ticks a frame.
    let smpte = read(&file(1, 0xE728, &[body])).unwrap_err();
    assert_eq!(
        smpte.to_string(),
        "its time is counted in SMPTE frames (25 frames a second), which cannot be imported; only files that count in beats can"
    );
}

#[test]
fn not_a_midi_file_and_a_file_cut_short_are_refused() {
    assert_eq!(read(b"RIFF\x00\x00\x00\x00WAVEfmt ").unwrap_err(), MidiError::NotMidi);
    assert_eq!(read(b"MTh").unwrap_err(), MidiError::NotMidi);
    let body: &[u8] = &[0x00, 0x90, 0x3C, 0x64, 0x60, 0x80, 0x3C, 0x40, 0x00, 0xFF, 0x2F, 0x00];
    let whole = file(0, 480, &[body]);
    let cut = &whole[..whole.len() - 5];
    assert!(matches!(read(cut).unwrap_err(), MidiError::Truncated(_)));
    // A data byte with no status before it.
    let lost: &[u8] = &[0x00, 0x3C, 0x64, 0x00, 0xFF, 0x2F, 0x00];
    assert!(matches!(read(&file(0, 480, &[lost])).unwrap_err(), MidiError::Bad(_)));
}

#[test]
fn a_track_name_that_is_not_utf8_reads_as_latin1() {
    let body: &[u8] = &[0x00, 0xFF, 0x03, 0x04, 0x43, 0x61, 0x66, 0xE9, 0x00, 0xFF, 0x2F, 0x00];
    let smf = read(&file(0, 480, &[body])).unwrap();
    assert_eq!(smf.tracks[0].events, vec![ev(0, Message::TrackName("Caf\u{e9}".to_owned()))]);
}

#[test]
fn a_track_without_end_of_track_ends_at_its_last_event() {
    // Some writers leave End of Track out; the chunk's length still says where the track ends.
    let body: &[u8] = &[0x00, 0x90, 0x3C, 0x64, 0x60, 0x80, 0x3C, 0x40];
    let smf = read(&file(0, 480, &[body])).unwrap();
    assert_eq!(smf.tracks[0].events.len(), 2);
    assert_eq!(smf.tracks[0].end_tick, 96);
}
