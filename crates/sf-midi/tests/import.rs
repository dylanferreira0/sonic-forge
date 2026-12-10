//! What a MIDI file plays, as plain notes. Every file here is built in the
//! test (no downloaded or third-party file).

use sf_midi::import::{self, Note, Part, MAX_BEND_POINTS};
use sf_midi::smf::{Event, Message, Smf, Track};

fn ev(tick: u64, message: Message) -> Event {
    Event { tick, message }
}

fn on(tick: u64, channel: u8, key: u8, velocity: u8) -> Event {
    ev(tick, Message::NoteOn { channel, key, velocity })
}

fn off(tick: u64, channel: u8, key: u8) -> Event {
    ev(tick, Message::NoteOff { channel, key, velocity: 64 })
}

fn cc(tick: u64, channel: u8, controller: u8, value: u8) -> Event {
    ev(tick, Message::Controller { channel, controller, value })
}

fn bend(tick: u64, channel: u8, value: u16) -> Event {
    ev(tick, Message::PitchBend { channel, value })
}

fn track(events: Vec<Event>) -> Track {
    let end_tick = events.iter().map(|e| e.tick).max().unwrap_or(0);
    Track { events, end_tick }
}

fn note(start: u64, length: u64, key: u8, velocity: u8) -> Note {
    Note { start, length, key, velocity, bend: Vec::new() }
}

fn plain(part: &Part) -> Vec<(u64, u64, u8)> {
    part.notes.iter().map(|n| (n.start, n.length, n.key)).collect()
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
fn a_format_0_file_gives_one_part_per_channel_and_channel_10_is_drums() {
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![
            ev(0, Message::TrackName("My song".to_owned())),
            on(0, 0, 40, 100),
            on(0, 9, 36, 120),
            off(240, 9, 36),
            on(480, 9, 38, 110),
            off(720, 9, 38),
            off(960, 0, 40),
        ])],
    };
    let song = import::song(&smf).unwrap();
    assert_eq!(song.parts.len(), 2);
    let (bass, drums) = (&song.parts[0], &song.parts[1]);
    assert_eq!((bass.channel, bass.drums, drums.channel, drums.drums), (0, false, 9, true));
    assert_eq!(plain(bass), vec![(0, 960, 40)]);
    assert_eq!(plain(drums), vec![(0, 240, 36), (480, 240, 38)]);
    // A track that holds several parts names each by its channel.
    assert_eq!(bass.name.as_deref(), Some("My song (channel 1)"));
    assert_eq!(drums.name.as_deref(), Some("My song (channel 10)"));
    assert_eq!(bass.notes[0].velocity, 100);
}

#[test]
fn a_format_1_file_gives_one_part_per_track_with_its_name() {
    let smf = Smf {
        format: 1,
        ppq: 480,
        tracks: vec![
            track(vec![
                ev(0, Message::TrackName("Song".to_owned())),
                ev(0, Message::Tempo { micros_per_quarter: 600_000 }),
            ]),
            track(vec![ev(0, Message::TrackName("Bass".to_owned())), on(0, 0, 40, 100), off(480, 0, 40)]),
            // No notes: no part.
            track(vec![ev(0, Message::TrackName("Empty".to_owned())), cc(0, 1, 7, 100)]),
            track(vec![on(0, 1, 60, 90), off(480, 1, 60)]),
        ],
    };
    let song = import::song(&smf).unwrap();
    let names: Vec<Option<&str>> = song.parts.iter().map(|p| p.name.as_deref()).collect();
    assert_eq!(names, vec![Some("Bass"), None]);
    assert_eq!(song.tempo_bpm, Some(100.0));
}

#[test]
fn ticks_are_rescaled_to_480_a_quarter_note() {
    let smf = Smf {
        format: 0,
        ppq: 96,
        tracks: vec![track(vec![on(96, 0, 60, 100), off(144, 0, 60), on(145, 0, 62, 100), off(146, 0, 62)])],
    };
    let song = import::song(&smf).unwrap();
    assert_eq!(song.ppq, 96);
    // 96 ticks a quarter is 5 of ours each; a 1-tick note stays at least 1 long.
    assert_eq!(plain(&song.parts[0]), vec![(480, 240, 60), (725, 5, 62)]);
    let fine = Smf { format: 0, ppq: 960, tracks: vec![track(vec![on(1, 0, 60, 100), off(2, 0, 60)])] };
    assert_eq!(plain(&import::song(&fine).unwrap().parts[0]), vec![(1, 1, 60)]);
}

#[test]
fn the_sustain_pedal_becomes_held_lengths() {
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![
            on(0, 0, 60, 100),
            cc(100, 0, 64, 127),
            off(200, 0, 60), // held by the pedal
            on(300, 0, 64, 100),
            off(400, 0, 64),   // held too
            cc(900, 0, 64, 0), // both end here
            on(1000, 0, 67, 100),
            off(1100, 0, 67), // pedal up: ends at its own note-off
        ])],
    };
    assert_eq!(plain(&import::song(&smf).unwrap().parts[0]), vec![(0, 900, 60), (300, 600, 64), (1000, 100, 67)]);
}

#[test]
fn a_note_left_on_ends_at_its_tracks_end() {
    let mut t = track(vec![on(0, 0, 60, 100), on(480, 0, 62, 100), off(960, 0, 62)]);
    t.end_tick = 3840;
    let smf = Smf { format: 0, ppq: 480, tracks: vec![t] };
    let part = &import::song(&smf).unwrap().parts[0];
    assert_eq!(plain(part), vec![(0, 3840, 60), (480, 480, 62)]);
    assert_eq!(part.end_tick, 3840);
}

#[test]
fn overlapping_notes_of_one_key_are_split() {
    // Two note-ons of 60 before either note-off: the first ends where the second starts, and the
    // second sounds until the last note-off.
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![on(0, 0, 60, 100), on(100, 0, 60, 80), off(200, 0, 60), off(300, 0, 60)])],
    };
    let part = &import::song(&smf).unwrap().parts[0];
    assert_eq!(part.notes, vec![note(0, 100, 60, 100), note(100, 200, 60, 80)]);
    // A note-on of a key held by the pedal ends the held one too.
    let pedal = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![
            cc(0, 0, 64, 127),
            on(0, 0, 60, 100),
            off(50, 0, 60),
            on(100, 0, 60, 90),
            off(150, 0, 60),
            cc(400, 0, 64, 0),
        ])],
    };
    assert_eq!(plain(&import::song(&pedal).unwrap().parts[0]), vec![(0, 100, 60), (100, 300, 60)]);
}

#[test]
fn the_first_program_tempo_and_meter_are_read_and_their_changes_counted() {
    let smf = Smf {
        format: 1,
        ppq: 480,
        tracks: vec![
            track(vec![
                ev(0, Message::Tempo { micros_per_quarter: 612_245 }), // 98 BPM
                ev(0, Message::TimeSignature { numerator: 3, denominator_power: 2, clocks: 24, thirty_seconds: 8 }),
                ev(1440, Message::Tempo { micros_per_quarter: 612_245 }), // the same: not a change
                ev(2880, Message::Tempo { micros_per_quarter: 500_000 }),
                ev(4320, Message::Tempo { micros_per_quarter: 400_000 }),
                ev(4320, Message::TimeSignature { numerator: 6, denominator_power: 3, clocks: 24, thirty_seconds: 8 }),
            ]),
            track(vec![
                ev(0, Message::Program { channel: 0, program: 33 }),
                on(0, 0, 40, 100),
                off(480, 0, 40),
                ev(480, Message::Program { channel: 0, program: 81 }),
            ]),
            track(vec![on(0, 1, 60, 100), off(480, 1, 60)]),
        ],
    };
    let song = import::song(&smf).unwrap();
    assert!((song.tempo_bpm.unwrap() - 98.0).abs() < 0.01, "{:?}", song.tempo_bpm);
    assert_eq!(song.tempo_changes, 2);
    assert_eq!(song.meter, Some((3, 4)));
    assert_eq!(song.meter_changes, 1);
    assert_eq!(song.parts[0].program, Some(33));
    assert_eq!(song.parts[1].program, None);
    let none = Smf { format: 0, ppq: 480, tracks: vec![track(vec![on(0, 0, 60, 100), off(480, 0, 60)])] };
    let song = import::song(&none).unwrap();
    assert_eq!((song.tempo_bpm, song.tempo_changes, song.meter, song.meter_changes), (None, 0, None, 0));
}

#[test]
fn pitch_bend_goes_onto_every_note_sounding_on_its_channel() {
    // Channel 1 at the default range of 2 semitones; channel 2 set to 12 semitones by RPN 0.
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![
            cc(0, 1, 101, 0),
            cc(0, 1, 100, 0),
            cc(0, 1, 6, 12),
            cc(0, 1, 38, 0),
            on(0, 0, 60, 100),
            on(0, 0, 64, 100),
            on(0, 1, 48, 100),
            bend(240, 0, 8192 + 4096), // +100 cents on channel 1, held: a step
            bend(240, 1, 8192 - 2048), // -300 cents on channel 2
            off(480, 0, 64),
            off(960, 0, 60),
            off(960, 1, 48),
            on(960, 0, 67, 100), // starts bent: the channel is still at +100
            off(1200, 0, 67),
            on(1440, 2, 72, 100), // another channel: never bent
            off(1920, 2, 72),
        ])],
    };
    let song = import::song(&smf).unwrap();
    let ch1 = &song.parts[0];
    let held_step = |points: &[(u32, i16)]| {
        (cents_at(points, 0.0), cents_at(points, 238.0), cents_at(points, 240.0), cents_at(points, 470.0))
    };
    for n in &ch1.notes[..2] {
        let (start, before, at, later) = held_step(&n.bend);
        assert_eq!((start, before, at, later), (0.0, 0.0, 100.0, 100.0), "{:?}", n.bend);
    }
    assert_eq!(ch1.notes[2].bend, vec![(0, 100)], "a note that starts bent keeps it");
    let ch2 = &song.parts[1];
    assert_eq!(held_step(&ch2.notes[0].bend), (0.0, 0.0, -300.0, -300.0), "{:?}", ch2.notes[0].bend);
    assert!(song.parts[2].notes[0].bend.is_empty());
}

#[test]
fn a_dense_bend_is_thinned_within_4_cents() {
    // A slide sent every tick for a beat: +100 cents, then back down in a curve.
    let mut events = vec![on(0, 0, 60, 100)];
    let curve =
        |t: u64| if t < 240 { t as f64 / 240.0 * 100.0 } else { 100.0 * (1.0 - ((t - 240) as f64 / 240.0).powi(2)) };
    for t in 0..480 {
        events.push(bend(t, 0, (8192.0 + curve(t) / 200.0 * 8192.0).round() as u16));
    }
    events.push(off(480, 0, 60));
    let song = import::song(&Smf { format: 0, ppq: 480, tracks: vec![track(events)] }).unwrap();
    let points = &song.parts[0].notes[0].bend;
    assert!(points.len() < 40, "{} points", points.len());
    for t in 0..480 {
        let error = (cents_at(points, t as f64) - curve(t)).abs();
        assert!(error <= 4.0, "{error} cents off at tick {t}: {points:?}");
    }
    assert_eq!(song.bends_simplified, 0);
}

#[test]
fn a_bend_never_has_more_than_256_points() {
    // Ten seconds of a wide, fast vibrato sent every tick: it needs more than 256 points within
    // 4 cents, so it is thinned further, and the song says how many notes were.
    let mut events = vec![on(0, 0, 60, 100)];
    for t in 0..9600u64 {
        let cents = 190.0 * (t as f64 / 960.0 * 7.0 * std::f64::consts::TAU).sin();
        events.push(bend(t, 0, (8192.0 + cents / 200.0 * 8192.0).round().min(16383.0) as u16));
    }
    events.push(off(9600, 0, 60));
    let song = import::song(&Smf { format: 0, ppq: 480, tracks: vec![track(events)] }).unwrap();
    let points = &song.parts[0].notes[0].bend;
    assert!(points.len() <= MAX_BEND_POINTS && points.len() > 100, "{} points", points.len());
    assert_eq!(song.bends_simplified, 1);
}

#[test]
fn a_bend_back_at_zero_is_no_bend() {
    let smf = Smf {
        format: 0,
        ppq: 480,
        tracks: vec![track(vec![bend(0, 0, 8192), on(0, 0, 60, 100), bend(100, 0, 8192), off(480, 0, 60)])],
    };
    assert!(import::song(&smf).unwrap().parts[0].notes[0].bend.is_empty());
}
