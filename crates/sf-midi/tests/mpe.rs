//! A song's notes written as a file, bent notes as MPE (MIDI Polyphonic Expression 1.0), and
//! read back. The golden file is written out byte by byte below.

use sf_midi::export::{bend_step_ticks, build, Layout, OutNote, OutPart, OutSong};
use sf_midi::import;
use sf_midi::smf::{read, write, Message};

fn out(start: u64, length: u64, key: u8, bend: &[(u32, i16)]) -> OutNote {
    OutNote { start, length, key, velocity: 100, bend: bend.to_vec() }
}

fn song(bpm: f64, parts: Vec<OutPart>) -> OutSong {
    OutSong { name: "Song".to_owned(), tempo_bpm: bpm, meter: (4, 4), length: 1920, parts }
}

fn mpe(name: &str, notes: Vec<OutNote>) -> OutPart {
    OutPart { name: name.to_owned(), layout: Layout::Mpe { program: None }, notes }
}

/// The cents a bend's points give `tick` ticks into its note.
fn cents_at(points: &[(u32, i16)], tick: f64) -> f64 {
    let Some(first) = points.first() else { return 0.0 };
    if tick <= f64::from(first.0) {
        return f64::from(first.1);
    }
    for pair in points.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if tick <= f64::from(b) {
            return f64::from(ca)
                + (f64::from(cb) - f64::from(ca)) * (tick - f64::from(a)) / (f64::from(b) - f64::from(a));
        }
    }
    f64::from(points[points.len() - 1].1)
}

#[test]
fn the_bend_step_is_5_ms() {
    assert_eq!(bend_step_ticks(120.0), 5); // 4.8 ticks
    assert_eq!(bend_step_ticks(60.0), 2); // 2.4
    assert_eq!(bend_step_ticks(300.0), 12);
    assert_eq!(bend_step_ticks(20.0), 1); // 0.8: never 0
}

#[test]
fn a_golden_mpe_file() {
    // One note on middle C, 20 ticks long, sliding up 100 cents over its first 10 ticks, at 120
    // BPM (the bend's step is 5 ticks).
    let built = build(&song(120.0, vec![mpe("Lead", vec![out(0, 20, 60, &[(0, 0), (10, 100)])])]));
    assert_eq!(built.cut_short, vec![0]);
    let mut lead: Vec<u8> = vec![0x00, 0xFF, 0x03, 0x04, b'L', b'e', b'a', b'd'];
    // The MPE Configuration Message on channel 1 (RPN 6 = 15 member channels), then RPN null.
    lead.extend_from_slice(&[
        0x00, 0xB0, 0x65, 0x00, 0x00, 0x64, 0x06, 0x00, 0x06, 0x0F, 0x00, 0x65, 0x7F, 0x00, 0x64, 0x7F,
    ]);
    // Each member channel, 2 to 16: RPN 0 = 48 semitones 0 cents, then RPN null.
    for channel in 1u8..=15 {
        lead.extend_from_slice(&[
            0x00,
            0xB0 | channel,
            0x65,
            0x00,
            0x00,
            0x64,
            0x00,
            0x00,
            0x06,
            0x30,
            0x00,
            0x26,
            0x00,
            0x00,
            0x65,
            0x7F,
            0x00,
            0x64,
            0x7F,
        ]);
    }
    lead.extend_from_slice(&[
        0x00, 0xE1, 0x00, 0x40, // channel 2: no bend at the note-on (8192)
        0x00, 0x91, 0x3C, 0x64, // note-on C4, velocity 100
        0x05, 0xE1, 0x55, 0x40, // tick 5: +50 cents = 8277
        0x05, 0x2B, 0x41, // tick 10 (running status): +100 cents = 8363; tick 15 is the same, not sent
        0x0A, 0x81, 0x3C, 0x40, // tick 20: note-off
        0x00, 0xFF, 0x2F, 0x00,
    ]);
    let conductor: Vec<u8> = vec![
        0x00, 0xFF, 0x03, 0x04, b'S', b'o', b'n', b'g', //
        0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 500,000 µs a quarter: 120 BPM
        0x00, 0xFF, 0x58, 0x04, 0x04, 0x02, 0x18, 0x08, // 4/4
        0x8F, 0x00, 0xFF, 0x2F, 0x00, // ends at 1920
    ];
    let mut expected = b"MThd".to_vec();
    expected.extend_from_slice(&[0, 0, 0, 6, 0, 1, 0, 2, 0x01, 0xE0]);
    for body in [&conductor, &lead] {
        expected.extend_from_slice(b"MTrk");
        expected.extend_from_slice(&(body.len() as u32).to_be_bytes());
        expected.extend_from_slice(body);
    }
    assert_eq!(write(&built.smf), expected);
}

#[test]
fn bends_come_back_within_4_cents_after_export_and_import() {
    let vibrato: Vec<(u32, i16)> = (0..=120)
        .map(|k| (k * 8, (40.0 * (f64::from(k * 8) / 960.0 * 5.5 * std::f64::consts::TAU).sin()).round() as i16))
        .collect();
    let notes = vec![
        out(0, 480, 60, &[(0, -120), (36, -8), (150, 0)]),   // a scoop in
        out(480, 600, 62, &[(0, 0), (200, 0), (541, -791)]), // a fall of 791 cents over 355 ms
        out(1200, 960, 64, &vibrato),                        // 5.5 Hz, ±40 cents
        out(2400, 480, 65, &[(0, 45)]),                      // a pitch between two semitones
        out(2400, 200, 69, &[(0, 4800), (100, -4800)]),      // the whole range, at the same time
        out(3000, 480, 67, &[]),                             // no bend
    ];
    for bpm in [120.0, 93.0, 174.0] {
        let built = build(&song(bpm, vec![mpe("Voice", notes.clone())]));
        let back = import::read_song(&write(&built.smf)).expect("our own file reads");
        assert_eq!(back.parts.len(), 1, "an MPE file comes back as one part");
        let part = &back.parts[0];
        assert!(part.mpe);
        assert_eq!(part.name.as_deref(), Some("Voice"));
        assert_eq!(part.notes.len(), notes.len());
        for wanted in &notes {
            let got = part.notes.iter().find(|n| n.key == wanted.key).unwrap();
            assert_eq!(
                (got.start, got.length, got.velocity),
                (wanted.start, wanted.length, wanted.velocity),
                "{bpm} BPM, key {}",
                wanted.key
            );
            assert!(got.bend.len() <= 256);
            if wanted.bend.is_empty() {
                assert!(got.bend.is_empty(), "{bpm} BPM: key {} came back bent: {:?}", wanted.key, got.bend);
            }
            for t in 0..wanted.length {
                let error = (cents_at(&got.bend, t as f64) - cents_at(&wanted.bend, t as f64)).abs();
                assert!(
                    error <= 4.0,
                    "{bpm} BPM, key {}: {error:.2} cents off at tick {t}\nwanted {:?}\ngot {:?}",
                    wanted.key,
                    wanted.bend,
                    got.bend
                );
            }
        }
    }
}

#[test]
fn past_15_overlapping_bent_notes_the_oldest_channel_is_taken() {
    // 17 bent notes start 10 ticks apart and all last 2000 ticks: the 16th takes the channel of
    // the first (which ends there), the 17th the second's.
    let notes: Vec<OutNote> = (0..17).map(|i| out(i * 10, 2000, 40 + i as u8, &[(0, 50)])).collect();
    let built = build(&song(120.0, vec![mpe("Pad", notes)]));
    assert_eq!(built.cut_short, vec![2]);
    let part = &import::read_song(&write(&built.smf)).unwrap().parts[0];
    let lengths: Vec<(u8, u64)> = part.notes.iter().map(|n| (n.key, n.length)).collect();
    assert_eq!(lengths[0], (40, 150));
    assert_eq!(lengths[1], (41, 150));
    assert!(lengths[2..].iter().all(|(_, length)| *length == 2000), "{lengths:?}");
    assert!(part.notes.iter().all(|n| n.bend == vec![(0, 50)]), "{:?}", part.notes);
    // 15 at once fit.
    let fifteen: Vec<OutNote> = (0..15).map(|i| out(i * 10, 2000, 40 + i as u8, &[(0, 50)])).collect();
    assert_eq!(build(&song(120.0, vec![mpe("Pad", fifteen)])).cut_short, vec![0]);
}

#[test]
fn a_plain_part_is_on_its_channel_with_its_program_and_drums_on_channel_10() {
    let parts = vec![
        OutPart {
            name: "Keys".to_owned(),
            layout: Layout::Plain { channel: 0, program: Some(4) },
            notes: vec![out(0, 480, 60, &[]), out(0, 480, 64, &[])],
        },
        OutPart {
            name: "Drums".to_owned(),
            layout: Layout::Plain { channel: 9, program: None },
            notes: vec![out(0, 60, 36, &[]), out(480, 60, 38, &[])],
        },
    ];
    let built = build(&song(100.0, parts));
    let smf = read(&write(&built.smf)).unwrap();
    assert_eq!((smf.format, smf.ppq, smf.tracks.len()), (1, 480, 3));
    assert_eq!(smf.tracks[0].events[1].message, Message::Tempo { micros_per_quarter: 600_000 });
    let keys: Vec<&Message> = smf.tracks[1].events.iter().map(|e| &e.message).collect();
    assert_eq!(keys[0], &Message::TrackName("Keys".to_owned()));
    assert_eq!(keys[1], &Message::Program { channel: 0, program: 4 });
    let drums: Vec<u8> = smf.tracks[2]
        .events
        .iter()
        .filter_map(|e| match e.message {
            Message::NoteOn { channel, .. } | Message::NoteOff { channel, .. } => Some(channel),
            _ => None,
        })
        .collect();
    assert_eq!(drums, vec![9, 9, 9, 9]);
    let back = import::song(&smf).unwrap();
    assert_eq!(back.parts.len(), 2);
    assert!(back.parts[1].drums && !back.parts[0].mpe);
    assert_eq!(back.parts[0].program, Some(4));
}

#[test]
fn an_mpe_part_sends_its_program_on_every_channel() {
    let built = build(&song(
        120.0,
        vec![OutPart {
            name: "Strings".to_owned(),
            layout: Layout::Mpe { program: Some(48) },
            notes: vec![out(0, 480, 60, &[(0, 10)])],
        }],
    ));
    let programs: Vec<u8> = built.smf.tracks[1]
        .events
        .iter()
        .filter_map(|e| match e.message {
            Message::Program { channel, program: 48 } => Some(channel),
            _ => None,
        })
        .collect();
    assert_eq!(programs, (0..16).collect::<Vec<u8>>());
    let back = import::song(&built.smf).unwrap();
    assert_eq!(back.parts[0].program, Some(48));
}
