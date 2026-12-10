//! A song's notes as a format 1 file: a conductor track with the tempo and meter, then one track
//! per part. A part with any bend is written as MPE (MIDI Polyphonic Expression 1.0): the MPE Configuration
//! Message for a lower zone of 15 member channels, RPN 0 = 48 semitones on each member, every note
//! on a channel of its own (2 to 16) with its bend sent as pitch bend at 5 ms steps (and at each
//! point of the bend, so its corners come back exactly).

use crate::smf::{Event, Message, Smf, Track};

/// How a part's notes are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// On one channel (0 to 15; 9 is General MIDI's drums), with a program change first if given.
    Plain { channel: u8, program: Option<u8> },
    /// MPE, lower zone: channel 1 manages, each note on one of channels 2 to 16. A program is sent
    /// on all sixteen.
    Mpe { program: Option<u8> },
}

/// One part to write.
#[derive(Debug, Clone, PartialEq)]
pub struct OutPart {
    pub name: String,
    pub layout: Layout,
    /// Ticks at 480 a quarter from the start of the file.
    pub notes: Vec<OutNote>,
}

/// A note to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutNote {
    pub start: u64,
    /// At least 1.
    pub length: u64,
    pub key: u8,
    /// 1 to 127.
    pub velocity: u8,
    /// Points of (ticks from the note's start, cents), joined by straight lines; empty for none.
    pub bend: Vec<(u32, i16)>,
}

/// A song to write.
#[derive(Debug, Clone, PartialEq)]
pub struct OutSong {
    /// The conductor track's name.
    pub name: String,
    pub tempo_bpm: f64,
    /// (beats, note value): (4, 4).
    pub meter: (u8, u8),
    /// Where the conductor track ends (the song's or the range's length), in ticks.
    pub length: u64,
    pub parts: Vec<OutPart>,
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub smf: Smf,
    /// Per part: notes that ended early because more than 15 notes sounded at once on an MPE
    /// part, so a new note took the channel of the oldest one sounding.
    pub cut_short: Vec<usize>,
}

/// How long a pitch bend step is: 5 ms.
const BEND_STEP_SECONDS: f64 = 0.005;
/// MPE's member channels in a lower zone of 15: MIDI channels 2 to 16.
const MEMBERS: std::ops::RangeInclusive<u8> = 1..=15;

/// The pitch bend's step, in ticks at 480 a quarter: 5 ms at `bpm`, at least one tick.
pub fn bend_step_ticks(bpm: f64) -> u64 {
    let ticks = f64::from(crate::PPQ) * bpm / 60.0 * BEND_STEP_SECONDS;
    if ticks.is_finite() {
        (ticks.round() as u64).max(1)
    } else {
        1
    }
}

/// The file for `song`.
pub fn build(song: &OutSong) -> Built {
    let mut tracks = vec![conductor(song)];
    let mut cut_short = Vec::with_capacity(song.parts.len());
    let step = bend_step_ticks(song.tempo_bpm);
    for part in &song.parts {
        let (track, cut) = match part.layout {
            Layout::Plain { channel, program } => (plain(part, channel & 0x0F, program), 0),
            Layout::Mpe { program } => mpe(part, program, step),
        };
        tracks.push(track);
        cut_short.push(cut);
    }
    Built { smf: Smf { format: 1, ppq: crate::PPQ, tracks }, cut_short }
}

fn conductor(song: &OutSong) -> Track {
    let micros = (60_000_000.0 / song.tempo_bpm.max(1.0)).round().clamp(1.0, f64::from(0x00FF_FFFFu32)) as u32;
    let (numerator, denominator) = song.meter;
    let power = if denominator.is_power_of_two() { denominator.trailing_zeros() as u8 } else { 2 };
    Track {
        events: vec![
            Event { tick: 0, message: Message::TrackName(song.name.clone()) },
            Event { tick: 0, message: Message::Tempo { micros_per_quarter: micros } },
            Event {
                tick: 0,
                message: Message::TimeSignature {
                    numerator: numerator.max(1),
                    denominator_power: power,
                    clocks: 24,
                    thirty_seconds: 8,
                },
            },
        ],
        end_tick: song.length,
    }
}

/// Where an event goes among others at its tick: the name and setup first, then note-offs (so a
/// note ending where another of its key starts is let go first), then controllers, programs and
/// pitch bends (a note's own bend before its note-on), then note-ons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Setup,
    Off,
    Bend,
    On,
}

/// Events gathered in any order and put in the file's order.
#[derive(Default)]
struct Timeline(Vec<(u64, Rank, usize, Message)>);

impl Timeline {
    fn push(&mut self, tick: u64, rank: Rank, message: Message) {
        let seq = self.0.len();
        self.0.push((tick, rank, seq, message));
    }

    fn track(mut self) -> Track {
        self.0.sort_by_key(|(tick, rank, seq, _)| (*tick, *rank, *seq));
        Track { events: self.0.into_iter().map(|(tick, _, _, message)| Event { tick, message }).collect(), end_tick: 0 }
    }
}

fn velocity(note: &OutNote) -> u8 {
    note.velocity.clamp(1, 127)
}

fn plain(part: &OutPart, channel: u8, program: Option<u8>) -> Track {
    let mut line = Timeline::default();
    line.push(0, Rank::Setup, Message::TrackName(part.name.clone()));
    if let Some(program) = program {
        line.push(0, Rank::Setup, Message::Program { channel, program: program & 0x7F });
    }
    for note in &part.notes {
        let key = note.key & 0x7F;
        line.push(note.start, Rank::On, Message::NoteOn { channel, key, velocity: velocity(note) });
        line.push(note.start + note.length.max(1), Rank::Off, Message::NoteOff { channel, key, velocity: 64 });
    }
    line.track()
}

fn controller(channel: u8, controller: u8, value: u8) -> Message {
    Message::Controller { channel, controller, value }
}

/// The cents a bend's points give `tick` ticks into its note: straight lines between them, the
/// first value before the first, the last after the last.
pub fn cents_at(points: &[(u32, i16)], tick: u64) -> f64 {
    let Some(first) = points.first() else { return 0.0 };
    if tick <= u64::from(first.0) {
        return f64::from(first.1);
    }
    for pair in points.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if tick <= u64::from(b) {
            let span = f64::from(b) - f64::from(a);
            if span <= 0.0 {
                return f64::from(cb);
            }
            return f64::from(ca) + (f64::from(cb) - f64::from(ca)) * (tick as f64 - f64::from(a)) / span;
        }
    }
    f64::from(points[points.len() - 1].1)
}

/// Cents as a pitch bend at MPE's 48 semitones: 8192 is none, 0.59 of a cent a step.
fn bend_value(cents: f64) -> u16 {
    (8192.0 + cents / 4800.0 * 8192.0).round().clamp(0.0, 16383.0) as u16
}

/// A note of an MPE part with its channel and where it ends (earlier when its channel was taken).
struct Placed<'a> {
    note: &'a OutNote,
    channel: u8,
    end: u64,
}

fn mpe(part: &OutPart, program: Option<u8>, step: u64) -> (Track, usize) {
    let mut line = Timeline::default();
    line.push(0, Rank::Setup, Message::TrackName(part.name.clone()));
    // The MPE Configuration Message: RPN 6 on the manager channel, 15 members; then RPN null.
    for (cc, value) in [(101, 0), (100, 6), (6, 15), (101, 127), (100, 127)] {
        line.push(0, Rank::Setup, controller(0, cc, value));
    }
    // Each member's pitch bend range: RPN 0 = 48 semitones and 0 cents; then RPN null.
    for channel in MEMBERS {
        for (cc, value) in [(101, 0), (100, 0), (6, 48), (38, 0), (101, 127), (100, 127)] {
            line.push(0, Rank::Setup, controller(channel, cc, value));
        }
    }
    if let Some(program) = program {
        for channel in 0..16 {
            line.push(0, Rank::Setup, Message::Program { channel, program: program & 0x7F });
        }
    }
    // Each note on a channel of its own: the free one let go longest ago; with none free, the one
    // whose note started first, which ends there.
    let mut order: Vec<&OutNote> = part.notes.iter().collect();
    order.sort_by(|a, b| a.start.cmp(&b.start).then(a.key.cmp(&b.key)));
    let mut placed: Vec<Placed<'_>> = Vec::with_capacity(order.len());
    // Per member: the note on it (index into `placed`), and when it was last let go.
    let mut holder: [Option<usize>; 16] = [None; 16];
    let mut released = [0u64; 16];
    let mut cut = 0;
    for note in order {
        let start = note.start;
        for channel in MEMBERS {
            if let Some(i) = holder[usize::from(channel)] {
                if placed[i].end <= start {
                    released[usize::from(channel)] = placed[i].end;
                    holder[usize::from(channel)] = None;
                }
            }
        }
        let free =
            MEMBERS.filter(|ch| holder[usize::from(*ch)].is_none()).min_by_key(|ch| (released[usize::from(*ch)], *ch));
        let channel = match free {
            Some(channel) => channel,
            None => {
                let oldest = MEMBERS
                    .min_by_key(|ch| (holder[usize::from(*ch)].map_or(0, |i| placed[i].note.start), *ch))
                    .unwrap_or(1);
                if let Some(i) = holder[usize::from(oldest)] {
                    placed[i].end = start;
                    cut += 1;
                }
                oldest
            }
        };
        holder[usize::from(channel)] = Some(placed.len());
        placed.push(Placed { note, channel, end: start + note.length.max(1) });
    }
    for Placed { note, channel, end } in &placed {
        let (channel, key, start) = (*channel, note.key & 0x7F, note.start);
        let length = end.saturating_sub(start).max(1);
        let mut last = bend_value(cents_at(&note.bend, 0));
        line.push(start, Rank::Bend, Message::PitchBend { channel, value: last });
        line.push(start, Rank::On, Message::NoteOn { channel, key, velocity: velocity(note) });
        // The bend at every 5 ms step where it changes, at each of its points (its corners), and
        // on the note's last tick where it changed (a slide that runs to the note's end).
        let mut corners: Vec<u64> =
            note.bend.iter().map(|(at, _)| u64::from(*at)).filter(|at| *at > 0 && *at < length).collect();
        corners.sort_unstable();
        corners.dedup();
        let ending = (length > 1).then_some(length - 1);
        let mut times: Vec<u64> = (1..)
            .map(|k| k * step)
            .take_while(|at| *at < length)
            .chain(corners.iter().copied())
            .chain(ending)
            .collect();
        times.sort_unstable();
        times.dedup();
        for at in times {
            let value = bend_value(cents_at(&note.bend, at));
            if value != last || corners.binary_search(&at).is_ok() {
                line.push(start + at, Rank::Bend, Message::PitchBend { channel, value });
                last = value;
            }
        }
        line.push(start + length, Rank::Off, Message::NoteOff { channel, key, velocity: 64 });
    }
    (line.track(), cut)
}
