//! What a MIDI file plays, as plain notes.

use std::collections::BTreeMap;

use crate::smf::{Message, MidiError, Smf, Track};

/// A bend's points may stray this far (in cents) from the file's own curve when they are thinned;
/// with the rounding to whole cents (half a cent) and a 14-bit bend's step at 48 semitones (0.3
/// of a cent each way, 0.6 at the very top of the range), a bend comes back within 4 cents.
pub const BEND_TOLERANCE_CENTS: f64 = 2.5;
/// The most points a note's bend may have (the project's limit).
pub const MAX_BEND_POINTS: usize = 256;
/// The most notes a file may bring in (a dense orchestral piece has some tens of thousands).
pub const MAX_NOTES: usize = 100_000;
/// The most bend points the reading may gather before thinning, every note together (each pitch
/// bend message adds one to every note sounding on its channel).
pub const MAX_RAW_BEND_POINTS: usize = 4_000_000;
/// The bend range of a channel no RPN 0 has set: 2 semitones, as General MIDI says.
pub const DEFAULT_BEND_RANGE_CENTS: f64 = 200.0;
/// An MPE member channel's bend range until an RPN 0 sets it: 48 semitones.
pub const MPE_MEMBER_BEND_RANGE_CENTS: f64 = 4800.0;
/// Two pitch bends further apart than this (ticks at 480 a quarter) are a step: the first value
/// holds until just before the second. Closer ones are a slide, joined by a straight line.
pub const HOLD_GAP: u64 = 24;

/// What a file plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub format: u16,
    /// The file's own ticks per quarter note (everything here is rescaled to 480).
    pub ppq: u16,
    /// The file's first tempo, in quarter notes a minute; `None` when it has none.
    pub tempo_bpm: Option<f64>,
    /// Tempo events after the first that change it.
    pub tempo_changes: usize,
    /// The file's first time signature, as (beats, note value): (3, 4) for 3/4.
    pub meter: Option<(u8, u8)>,
    /// Time signatures after the first that change it.
    pub meter_changes: usize,
    /// In the order of the file's tracks, then by channel.
    pub parts: Vec<Part>,
    /// Notes whose bend needed more than the usual tolerance to fit in 256 points.
    pub bends_simplified: usize,
}

/// One track's notes on one channel (or a whole MPE zone).
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The track's name from the file (" (channel N)" added when the track holds several parts).
    pub name: Option<String>,
    /// 0 to 15. An MPE part's is its zone's manager channel.
    pub channel: u8,
    /// The first program change of the part's channel (any of its zone's channels for MPE).
    pub program: Option<u8>,
    /// General MIDI's drum channel (channel 10).
    pub drums: bool,
    /// An MPE zone: every channel of it is one part, each note with its own bend.
    pub mpe: bool,
    /// At 480 ticks a quarter, by start then key.
    pub notes: Vec<Note>,
    /// Where its track ends, at 480 ticks a quarter.
    pub end_tick: u64,
}

/// A note, at 480 ticks a quarter note from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub start: u64,
    /// At least 1.
    pub length: u64,
    pub key: u8,
    /// 1 to 127.
    pub velocity: u8,
    /// Points of (ticks from the note's start, cents), joined by straight lines; empty for none.
    pub bend: Vec<(u32, i16)>,
}

/// Reads a file's bytes and what it plays.
pub fn read_song(bytes: &[u8]) -> Result<Song, MidiError> {
    song(&crate::smf::read(bytes)?)
}

/// What `smf` plays.
pub fn song(smf: &Smf) -> Result<Song, MidiError> {
    let ppq = u64::from(smf.ppq.max(1));
    let scale = Scale(ppq);
    // The tempo and meter over every track, in time order (a tie keeps the track order).
    let mut tempos: Vec<(u64, u32)> = Vec::new();
    let mut meters: Vec<(u64, (u8, u8))> = Vec::new();
    for track in &smf.tracks {
        for event in &track.events {
            match event.message {
                Message::Tempo { micros_per_quarter } if micros_per_quarter > 0 => {
                    tempos.push((event.tick, micros_per_quarter))
                }
                Message::TimeSignature { numerator, denominator_power, .. }
                    if numerator > 0 && denominator_power <= 7 =>
                {
                    meters.push((event.tick, (numerator, 1u8 << denominator_power)))
                }
                _ => {}
            }
        }
    }
    tempos.sort_by_key(|(tick, _)| *tick);
    meters.sort_by_key(|(tick, _)| *tick);
    let changes = |values: Vec<u64>| values.windows(2).filter(|pair| pair[0] != pair[1]).count();
    let tempo_changes = changes(tempos.iter().map(|(_, us)| u64::from(*us)).collect());
    let meter_changes = changes(meters.iter().map(|(_, (n, d))| u64::from(*n) << 8 | u64::from(*d)).collect());
    let mut budget = Budget::default();
    let mut parts = Vec::new();
    for track in &smf.tracks {
        parts.extend(parts_of(track, scale, &mut budget)?);
    }
    Ok(Song {
        format: smf.format,
        ppq: smf.ppq,
        tempo_bpm: tempos.first().map(|(_, us)| 60_000_000.0 / f64::from(*us)),
        tempo_changes,
        meter: meters.first().map(|(_, meter)| *meter),
        meter_changes,
        parts,
        bends_simplified: budget.simplified,
    })
}

/// The file's ticks to ours (480 a quarter), rounded to the nearest.
#[derive(Clone, Copy)]
struct Scale(u64);

impl Scale {
    fn at(self, tick: u64) -> u64 {
        let ppq = self.0;
        (tick.saturating_mul(480) + ppq / 2) / ppq
    }
}

/// An MPE zone a track sets up with its MPE Configuration Message: its manager channel and its
/// member channels.
#[derive(Debug, Clone, Copy)]
struct Zone {
    manager: u8,
    first: u8,
    last: u8,
}

impl Zone {
    fn holds(&self, channel: u8) -> bool {
        channel == self.manager || (self.first..=self.last).contains(&channel)
    }

    fn member(&self, channel: u8) -> bool {
        (self.first..=self.last).contains(&channel)
    }
}

/// The first MPE Configuration Message in `track` (RPN 6 on channel 1 or 16, more than 0 members).
fn zone_of(track: &Track) -> Option<Zone> {
    let mut rpn = [(127u8, 127u8); 16];
    for event in &track.events {
        if let Message::Controller { channel, controller, value } = event.message {
            let ch = usize::from(channel & 0x0F);
            match controller {
                101 => rpn[ch].0 = value,
                100 => rpn[ch].1 = value,
                98 | 99 => rpn[ch] = (127, 127),
                6 if rpn[ch] == (0, 6) && value > 0 && (channel == 0 || channel == 15) => {
                    let members = value.min(15);
                    return Some(if channel == 0 {
                        Zone { manager: 0, first: 1, last: members }
                    } else {
                        Zone { manager: 15, first: 15 - members, last: 14 }
                    });
                }
                _ => {}
            }
        }
    }
    None
}

/// What one channel is doing.
#[derive(Debug, Clone, Copy)]
struct Channel {
    sustain: bool,
    /// The RPN selected (MSB, LSB); (127, 127) is none.
    rpn: (u8, u8),
    range_cents: f64,
    bend_cents: f64,
}

/// A note still sounding (held by its key or the pedal).
#[derive(Debug)]
struct Sounding {
    channel: u8,
    key: u8,
    velocity: u8,
    start: u64,
    /// Note-offs still to come for it (a second note-on of its key before the first note-off).
    pending: u32,
    held_by_pedal: bool,
    /// (ticks from its start, cents), as the bends came.
    raw: Vec<(u64, f64)>,
}

/// The notes sounding, one at most per channel and key, found at once by both (a file holding
/// every key down never makes each later event look through all of them).
struct Board {
    slots: Vec<Option<Sounding>>,
    /// Each channel's keys sounding, in the order they began.
    keys: [Vec<u8>; 16],
}

impl Board {
    fn new() -> Board {
        Board { slots: (0..16 * 128).map(|_| None).collect(), keys: Default::default() }
    }

    fn slot(channel: u8, key: u8) -> usize {
        usize::from(channel & 0x0F) * 128 + usize::from(key & 0x7F)
    }

    fn get_mut(&mut self, channel: u8, key: u8) -> Option<&mut Sounding> {
        self.slots[Board::slot(channel, key)].as_mut()
    }

    fn take(&mut self, channel: u8, key: u8) -> Option<Sounding> {
        let note = self.slots[Board::slot(channel, key)].take();
        if note.is_some() {
            self.keys[usize::from(channel & 0x0F)].retain(|k| *k != key);
        }
        note
    }

    fn put(&mut self, note: Sounding) {
        self.keys[usize::from(note.channel & 0x0F)].push(note.key);
        let at = Board::slot(note.channel, note.key);
        self.slots[at] = Some(note);
    }

    /// The channel's notes (only those the pedal holds, with `held_only`), taken off the board.
    fn take_channel(&mut self, channel: u8, held_only: bool) -> Vec<Sounding> {
        let keys = self.keys[usize::from(channel & 0x0F)].clone();
        let mut out = Vec::new();
        for key in keys {
            let held = self.slots[Board::slot(channel, key)].as_ref().is_some_and(|n| n.held_by_pedal);
            if !held_only || held {
                out.extend(self.take(channel, key));
            }
        }
        out
    }

    /// Every note still sounding, taken off the board.
    fn take_all(&mut self) -> Vec<Sounding> {
        (0..16).flat_map(|channel| self.take_channel(channel, false)).collect::<Vec<_>>()
    }
}

/// What reading a file has used of its limits, every track together, and how many notes' bends
/// had to be thinned past the usual tolerance.
#[derive(Default)]
struct Budget {
    notes: usize,
    raw_points: usize,
    simplified: usize,
}

/// The notes of each part of a track, by the part's key (its channel; an MPE zone's manager).
#[derive(Default)]
struct Gathered {
    notes: Vec<Note>,
    program: Option<u8>,
}

/// One track's reading: its parts so far, against the file's budget.
struct Reading<'a> {
    zone: Option<Zone>,
    gathered: BTreeMap<u8, Gathered>,
    budget: &'a mut Budget,
}

impl Reading<'_> {
    fn part_key(&self, channel: u8) -> u8 {
        match self.zone {
            Some(z) if z.holds(channel) => z.manager,
            _ => channel,
        }
    }

    /// A note ends at `end`: its bend made, it goes into its part. Past `MAX_NOTES` the file is refused.
    fn finish(&mut self, note: Sounding, end: u64) -> Result<(), MidiError> {
        self.budget.notes += 1;
        if self.budget.notes > MAX_NOTES {
            return Err(MidiError::TooBig(format!(
                "it holds more than {} notes, the most a MIDI file brings in",
                crate::smf::grouped(MAX_NOTES)
            )));
        }
        let length = end.saturating_sub(note.start).max(1);
        let (bend, thinned) = note_bend(&note.raw, length);
        if thinned {
            self.budget.simplified += 1;
        }
        let key = self.part_key(note.channel);
        self.gathered.entry(key).or_default().notes.push(Note {
            start: note.start,
            length,
            key: note.key,
            velocity: note.velocity,
            bend,
        });
        Ok(())
    }

    fn finish_all(&mut self, notes: Vec<Sounding>, end: u64) -> Result<(), MidiError> {
        for note in notes {
            self.finish(note, end)?;
        }
        Ok(())
    }

    /// One more raw bend point: past `MAX_RAW_BEND_POINTS` the file is refused.
    fn spend_point(&mut self) -> Result<(), MidiError> {
        self.budget.raw_points += 1;
        if self.budget.raw_points > MAX_RAW_BEND_POINTS {
            return Err(MidiError::TooBig(format!(
                "its pitch bend would give its notes more than {} bend points, far more than a song needs",
                crate::smf::grouped(MAX_RAW_BEND_POINTS)
            )));
        }
        Ok(())
    }
}

fn parts_of(track: &Track, scale: Scale, budget: &mut Budget) -> Result<Vec<Part>, MidiError> {
    let zone = zone_of(track);
    let mut channels =
        [Channel { sustain: false, rpn: (127, 127), range_cents: DEFAULT_BEND_RANGE_CENTS, bend_cents: 0.0 }; 16];
    if let Some(z) = zone {
        for ch in z.first..=z.last {
            channels[usize::from(ch)].range_cents = MPE_MEMBER_BEND_RANGE_CENTS;
        }
    }
    let mut reading = Reading { zone, gathered: BTreeMap::new(), budget };
    let mut board = Board::new();
    let mut name: Option<String> = None;
    // The cents a note on `channel` is bent by now: its channel's, plus its zone's manager's.
    let cents_for = |channels: &[Channel; 16], channel: u8| {
        let own = channels[usize::from(channel)].bend_cents;
        match zone {
            Some(z) if z.member(channel) => own + channels[usize::from(z.manager)].bend_cents,
            _ => own,
        }
    };
    for event in &track.events {
        let tick = scale.at(event.tick);
        match &event.message {
            Message::TrackName(text) if name.is_none() => name = Some(text.clone()),
            Message::NoteOn { channel, key, velocity } => {
                let (channel, key) = (*channel & 0x0F, *key & 0x7F);
                let mut pending = 1;
                // Overlapping notes of one key are split: the earlier ends here.
                if let Some(earlier) = board.take(channel, key) {
                    pending += earlier.pending;
                    reading.finish(earlier, tick)?;
                }
                let cents = cents_for(&channels, channel);
                let part = reading.part_key(channel);
                reading.gathered.entry(part).or_default();
                board.put(Sounding {
                    channel,
                    key,
                    velocity: (*velocity).clamp(1, 127),
                    start: tick,
                    pending,
                    held_by_pedal: false,
                    raw: vec![(0, cents)],
                });
            }
            Message::NoteOff { channel, key, .. } => {
                let (channel, key) = (*channel & 0x0F, *key & 0x7F);
                let sustain = channels[usize::from(channel)].sustain;
                let ends = match board.get_mut(channel, key) {
                    Some(note) if !note.held_by_pedal => {
                        note.pending = note.pending.saturating_sub(1);
                        if note.pending == 0 && sustain {
                            note.held_by_pedal = true;
                        }
                        note.pending == 0 && !sustain
                    }
                    _ => false,
                };
                if ends {
                    if let Some(note) = board.take(channel, key) {
                        reading.finish(note, tick)?;
                    }
                }
            }
            Message::Controller { channel, controller, value } => {
                let (channel, value) = (*channel & 0x0F, *value);
                let state = &mut channels[usize::from(channel)];
                match controller {
                    64 => {
                        state.sustain = value >= 64;
                        if !state.sustain {
                            let held = board.take_channel(channel, true);
                            reading.finish_all(held, tick)?;
                        }
                    }
                    101 => state.rpn.0 = value,
                    100 => state.rpn.1 = value,
                    98 | 99 => state.rpn = (127, 127),
                    6 if state.rpn == (0, 0) => state.range_cents = f64::from(value) * 100.0,
                    38 if state.rpn == (0, 0) => {
                        state.range_cents = (state.range_cents / 100.0).floor() * 100.0 + f64::from(value)
                    }
                    // All sound off, all notes off: everything on the channel ends here.
                    120 | 123 => {
                        let all = board.take_channel(channel, false);
                        reading.finish_all(all, tick)?;
                    }
                    _ => {}
                }
            }
            Message::PitchBend { channel, value } => {
                let channel = *channel & 0x0F;
                let state = &mut channels[usize::from(channel)];
                state.bend_cents = (f64::from(*value) - 8192.0) / 8192.0 * state.range_cents;
                // A zone's manager bends every note of the zone; any other channel its own.
                let bent: Vec<u8> = match zone {
                    Some(z) if z.manager == channel => (0..16u8).filter(|c| z.holds(*c)).collect(),
                    _ => vec![channel],
                };
                for ch in bent {
                    let cents = cents_for(&channels, ch);
                    let Board { slots, keys } = &mut board;
                    for key in &keys[usize::from(ch)] {
                        let Some(note) = slots[Board::slot(ch, *key)].as_mut() else { continue };
                        let at = tick.saturating_sub(note.start);
                        match note.raw.last_mut() {
                            Some(last) if last.0 == at => last.1 = cents,
                            _ => {
                                reading.spend_point()?;
                                note.raw.push((at, cents));
                            }
                        }
                    }
                }
            }
            Message::Program { channel, program } => {
                let part = reading.part_key(*channel & 0x0F);
                reading.gathered.entry(part).or_default().program.get_or_insert(*program);
            }
            _ => {}
        }
    }
    let end = scale.at(track.end_tick);
    for note in board.take_all() {
        let end = end.max(note.start + 1);
        reading.finish(note, end)?;
    }
    let with_notes: Vec<(u8, Gathered)> = reading.gathered.into_iter().filter(|(_, g)| !g.notes.is_empty()).collect();
    let several = with_notes.len() > 1;
    Ok(with_notes
        .into_iter()
        .map(|(channel, mut g)| {
            g.notes.sort_by(|a, b| a.start.cmp(&b.start).then(a.key.cmp(&b.key)));
            let last = g.notes.iter().map(|n| n.start.saturating_add(n.length)).max().unwrap_or(0);
            Part {
                name: name.as_ref().filter(|n| !n.trim().is_empty()).map(|n| {
                    if several {
                        format!("{} (channel {})", n.trim(), channel + 1)
                    } else {
                        n.trim().to_owned()
                    }
                }),
                channel,
                program: g.program,
                drums: channel == 9 && zone.is_none_or(|z| !z.holds(9)),
                mpe: zone.is_some_and(|z| z.manager == channel),
                notes: g.notes,
                end_tick: end.max(last),
            }
        })
        .collect())
}

/// A note's bend from its raw (tick, cents) pairs: points past its end dropped; two bends further
/// apart than `HOLD_GAP` held as a step; thinned within `BEND_TOLERANCE_CENTS` (more, until it fits
/// in `MAX_BEND_POINTS`, and then the second value is true); whole cents; empty when it never bends.
fn note_bend(raw: &[(u64, f64)], length: u64) -> (Vec<(u32, i16)>, bool) {
    let mut points: Vec<(u64, f64)> = Vec::with_capacity(raw.len() + 4);
    for &(at, cents) in raw.iter().filter(|(at, _)| *at == 0 || *at < length) {
        let cents = cents.clamp(-4800.0, 4800.0);
        if let Some(&(before, held)) = points.last() {
            if at == before {
                if let Some(last) = points.last_mut() {
                    last.1 = cents;
                }
                continue;
            }
            if at - before > HOLD_GAP && at - 1 > before {
                points.push((at - 1, held));
            }
        }
        points.push((at, cents));
    }
    if points.iter().all(|(_, cents)| cents.round() == 0.0) {
        return (Vec::new(), false);
    }
    let mut tolerance = BEND_TOLERANCE_CENTS;
    let mut thinned = thin(&points, tolerance);
    let mut simplified = false;
    while thinned.len() > MAX_BEND_POINTS {
        simplified = true;
        tolerance *= 2.0;
        thinned = thin(&points, tolerance);
        if tolerance > 20_000.0 {
            // Cannot happen within ±4800 cents; kept so the loop always ends.
            let step = thinned.len().div_ceil(MAX_BEND_POINTS);
            thinned = thinned.into_iter().step_by(step).collect();
        }
    }
    let bend =
        thinned.into_iter().map(|(at, cents)| (u32::try_from(at).unwrap_or(u32::MAX), cents.round() as i16)).collect();
    (bend, simplified)
}

/// The fewest of `points` (the first and last always kept) whose straight lines stay within
/// `tolerance` cents of every point left out: from each point kept, the furthest one whose line
/// misses none of those in between. Each point passed narrows the slopes a line from the kept point
/// may have and still pass within `tolerance` of it, so one pass is linear in the points.
fn thin(points: &[(u64, f64)], tolerance: f64) -> Vec<(u64, f64)> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut kept = vec![points[0]];
    let mut anchor = 0;
    while anchor < points.len() - 1 {
        let (ta, ca) = points[anchor];
        let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut reach = anchor + 1;
        while reach + 1 < points.len() {
            let (t, c) = points[reach];
            let span = (t - ta) as f64;
            low = low.max((c - tolerance - ca) / span);
            high = high.min((c + tolerance - ca) / span);
            let (tn, cn) = points[reach + 1];
            let slope = (cn - ca) / (tn - ta) as f64;
            if slope < low || slope > high {
                break;
            }
            reach += 1;
        }
        kept.push(points[reach]);
        anchor = reach;
    }
    kept
}
