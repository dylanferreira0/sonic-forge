//! A Standard MIDI File as it is written: a header and tracks of timed events.

use std::fmt;

/// A Standard MIDI File.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Smf {
    /// 0 (one track) or 1 (several tracks played together).
    pub format: u16,
    /// Ticks per quarter note.
    pub ppq: u16,
    pub tracks: Vec<Track>,
}

/// One track (an `MTrk` chunk).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    /// In the order they are in the file; ticks from the start of the file, never going back.
    pub events: Vec<Event>,
    /// Where its End of Track is: at or after its last event.
    pub end_tick: u64,
}

/// One event of a track, at a tick from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub tick: u64,
    pub message: Message,
}

/// What an event says. Channels count from 0 (General MIDI's channel 10 is 9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// A note-on with velocity 0 is read as a note-off with velocity 0.
    NoteOff {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    /// Velocity 1 to 127.
    NoteOn {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    KeyPressure {
        channel: u8,
        key: u8,
        pressure: u8,
    },
    Controller {
        channel: u8,
        controller: u8,
        value: u8,
    },
    Program {
        channel: u8,
        program: u8,
    },
    ChannelPressure {
        channel: u8,
        pressure: u8,
    },
    /// 0 to 16383; 8192 is no bend.
    PitchBend {
        channel: u8,
        value: u16,
    },
    /// Microseconds a quarter note.
    Tempo {
        micros_per_quarter: u32,
    },
    /// `numerator` beats of 1/2^`denominator_power`; MIDI clocks a click; 32nd notes a quarter.
    TimeSignature {
        numerator: u8,
        denominator_power: u8,
        clocks: u8,
        thirty_seconds: u8,
    },
    /// Meta event 3: the track's name (the sequence's in a format 0 file or a format 1 file's first
    /// track). Read as UTF-8, or byte by byte as Latin-1 when it is not UTF-8.
    TrackName(String),
    /// Any other meta event but End of Track, as read.
    Meta {
        kind: u8,
        data: Vec<u8>,
    },
    /// A system exclusive message (`F0`), or an escape (`F7`), its bytes as read.
    SysEx {
        escape: bool,
        data: Vec<u8>,
    },
}

/// Why a file could not be read, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiError {
    /// Not a Standard MIDI File (no `MThd` header).
    NotMidi,
    /// The file ends inside something.
    Truncated(&'static str),
    /// A file of a kind that is not imported (format 2, SMPTE time).
    Unsupported(String),
    /// Something in the file that cannot be read.
    Bad(String),
    /// More than a song needs (`MAX_EVENTS` events; the import's note and bend limits): refused so a
    /// broken or hostile file cannot build a huge song or hold the app up.
    TooBig(String),
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MidiError::NotMidi => write!(f, "it is not a MIDI file (it does not start with a MIDI header)"),
            MidiError::Truncated(what) => write!(f, "the file is cut short ({what})"),
            MidiError::Unsupported(what) | MidiError::Bad(what) | MidiError::TooBig(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for MidiError {}

/// The largest delta time a file can hold (four bytes of seven bits).
const MAX_DELTA: u64 = 0x0FFF_FFFF;
/// The most events (of every kind, every track together) a file may hold: a long, dense song has a
/// few tens of thousands. Past it the file is refused in words before more is read.
pub const MAX_EVENTS: usize = 1_000_000;

/// Reads a Standard MIDI File of format 0 or 1. Chunks of other kinds are skipped, as the
/// specification asks; running status is taken for channel messages (also after a meta event or a
/// system exclusive, which some writers rely on). A track without End of Track ends at its last
/// event.
pub fn read(bytes: &[u8]) -> Result<Smf, MidiError> {
    if bytes.len() < 14 || &bytes[..4] != b"MThd" {
        return Err(MidiError::NotMidi);
    }
    let header_len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if header_len < 6 {
        return Err(MidiError::Bad("its header is too short to be a MIDI file's".to_owned()));
    }
    let header_end = 8usize
        .checked_add(header_len)
        .filter(|end| *end <= bytes.len())
        .ok_or(MidiError::Truncated("in its header"))?;
    let format = u16::from_be_bytes([bytes[8], bytes[9]]);
    let declared = u16::from_be_bytes([bytes[10], bytes[11]]);
    let division = u16::from_be_bytes([bytes[12], bytes[13]]);
    match format {
        0 | 1 => {}
        2 => {
            return Err(MidiError::Unsupported(
                "it is a format 2 MIDI file (separate patterns, one after another), which cannot be imported; only formats 0 and 1 can".to_owned(),
            ))
        }
        other => return Err(MidiError::Unsupported(format!("it says it is a MIDI file of format {other}, which does not exist; only formats 0 and 1 can be imported"))),
    }
    if division & 0x8000 != 0 {
        let fps = -i16::from((division >> 8) as u8 as i8);
        return Err(MidiError::Unsupported(format!(
            "its time is counted in SMPTE frames ({fps} frames a second), which cannot be imported; only files that count in beats can"
        )));
    }
    if division == 0 {
        return Err(MidiError::Bad("it gives 0 ticks a quarter note".to_owned()));
    }
    // Nothing is allocated from a length or count the file gives before it is checked against the
    // bytes really there: tracks and events grow as they are read, and a slice is taken only once
    // its length fits.
    let mut tracks = Vec::new();
    let mut events_read = 0usize;
    let mut at = header_end;
    while tracks.len() < usize::from(declared) && at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let length = u32::from_be_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        let start = at + 8;
        let end = start.checked_add(length).filter(|end| *end <= bytes.len());
        if id == b"MTrk" {
            let end = end.ok_or(MidiError::Truncated("in a track"))?;
            tracks.push(read_track(&bytes[start..end], &mut events_read)?);
        }
        at = match end {
            Some(end) => end,
            None => break,
        };
    }
    if tracks.is_empty() && declared > 0 {
        return Err(MidiError::Truncated("before its first track"));
    }
    Ok(Smf { format, ppq: division, tracks })
}

/// Reads a file's bytes one by one.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn more(&self) -> bool {
        self.at < self.bytes.len()
    }

    fn byte(&mut self) -> Result<u8, MidiError> {
        let byte = *self.bytes.get(self.at).ok_or(MidiError::Truncated("in a track"))?;
        self.at += 1;
        Ok(byte)
    }

    fn data(&mut self) -> Result<u8, MidiError> {
        let byte = self.byte()?;
        if byte & 0x80 != 0 {
            return Err(MidiError::Bad(format!(
                "a note or controller has a byte ({byte:#04X}) where a value of 0 to 127 belongs"
            )));
        }
        Ok(byte)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], MidiError> {
        let end =
            self.at.checked_add(n).filter(|end| *end <= self.bytes.len()).ok_or(MidiError::Truncated("in a track"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    /// A variable-length quantity: seven bits a byte, at most four bytes.
    fn vlq(&mut self) -> Result<u64, MidiError> {
        let mut value = 0u64;
        for _ in 0..4 {
            let byte = self.byte()?;
            value = (value << 7) | u64::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(MidiError::Bad("a time or length runs past four bytes".to_owned()))
    }
}

/// Text from a meta event: UTF-8 when it is, else each byte as Latin-1. Trailing NULs (some
/// writers pad names) are dropped.
fn text(data: &[u8]) -> String {
    let words =
        std::str::from_utf8(data).map(str::to_owned).unwrap_or_else(|_| data.iter().map(|&b| char::from(b)).collect());
    words.trim_end_matches('\0').to_owned()
}

fn meta(kind: u8, data: &[u8]) -> Message {
    match (kind, data.len()) {
        (0x03, _) => Message::TrackName(text(data)),
        (0x51, 3) => Message::Tempo { micros_per_quarter: u32::from_be_bytes([0, data[0], data[1], data[2]]) },
        (0x58, 4) => Message::TimeSignature {
            numerator: data[0],
            denominator_power: data[1],
            clocks: data[2],
            thirty_seconds: data[3],
        },
        _ => Message::Meta { kind, data: data.to_vec() },
    }
}

/// A channel message whose status byte is `status` and whose first data byte is `first`.
fn channel_message(status: u8, first: u8, r: &mut Reader<'_>) -> Result<Message, MidiError> {
    let channel = status & 0x0F;
    Ok(match status & 0xF0 {
        0x80 => Message::NoteOff { channel, key: first, velocity: r.data()? },
        0x90 => match r.data()? {
            0 => Message::NoteOff { channel, key: first, velocity: 0 },
            velocity => Message::NoteOn { channel, key: first, velocity },
        },
        0xA0 => Message::KeyPressure { channel, key: first, pressure: r.data()? },
        0xB0 => Message::Controller { channel, controller: first, value: r.data()? },
        0xC0 => Message::Program { channel, program: first },
        0xD0 => Message::ChannelPressure { channel, pressure: first },
        _ => Message::PitchBend { channel, value: u16::from(first) | (u16::from(r.data()?) << 7) },
    })
}

/// "1,000,000".
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Reads one track's events; `events_read` counts every track's together, against `MAX_EVENTS`.
fn read_track(body: &[u8], events_read: &mut usize) -> Result<Track, MidiError> {
    let mut r = Reader { bytes: body, at: 0 };
    let mut tick = 0u64;
    let mut running: Option<u8> = None;
    let mut events = Vec::new();
    let mut end_tick = None;
    while r.more() {
        // At most 28 bits a delta: in 64 bits the sum cannot overflow inside any file, and it
        // saturates rather than wraps all the same.
        tick = tick.saturating_add(r.vlq()?);
        let first = r.byte()?;
        let message = match first {
            0xFF => {
                let kind = r.byte()?;
                let length = r.vlq()? as usize;
                let data = r.take(length)?;
                if kind == 0x2F {
                    end_tick = Some(tick);
                    break;
                }
                meta(kind, data)
            }
            0xF0 | 0xF7 => {
                let length = r.vlq()? as usize;
                Message::SysEx { escape: first == 0xF7, data: r.take(length)?.to_vec() }
            }
            0x80..=0xEF => {
                running = Some(first);
                let data = r.data()?;
                channel_message(first, data, &mut r)?
            }
            0xF1..=0xFE => {
                return Err(MidiError::Bad(format!(
                    "it holds a message ({first:#04X}) that has no place in a MIDI file"
                )))
            }
            _ => {
                let status = running
                    .ok_or_else(|| MidiError::Bad("a note or controller has no status byte before it".to_owned()))?;
                channel_message(status, first, &mut r)?
            }
        };
        *events_read += 1;
        if *events_read > MAX_EVENTS {
            return Err(MidiError::TooBig(format!(
                "it holds more than {} events (notes, controllers and the like), far more than a song needs",
                grouped(MAX_EVENTS)
            )));
        }
        events.push(Event { tick, message });
    }
    let last = events.last().map_or(0, |e: &Event| e.tick);
    Ok(Track { events, end_tick: end_tick.unwrap_or(tick).max(last) })
}

fn put_vlq(out: &mut Vec<u8>, value: u64) {
    let value = value.min(MAX_DELTA);
    let mut groups = [0u8; 4];
    let mut n = 0;
    let mut rest = value;
    loop {
        groups[n] = (rest & 0x7F) as u8;
        n += 1;
        rest >>= 7;
        if rest == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        out.push(groups[i] | if i > 0 { 0x80 } else { 0 });
    }
}

/// A channel message's status byte and data bytes.
fn channel_bytes(message: &Message) -> Option<(u8, [u8; 2], usize)> {
    let d = |x: u8| x & 0x7F;
    Some(match *message {
        Message::NoteOff { channel, key, velocity } => (0x80 | (channel & 0x0F), [d(key), d(velocity)], 2),
        Message::NoteOn { channel, key, velocity } => (0x90 | (channel & 0x0F), [d(key), d(velocity)], 2),
        Message::KeyPressure { channel, key, pressure } => (0xA0 | (channel & 0x0F), [d(key), d(pressure)], 2),
        Message::Controller { channel, controller, value } => (0xB0 | (channel & 0x0F), [d(controller), d(value)], 2),
        Message::Program { channel, program } => (0xC0 | (channel & 0x0F), [d(program), 0], 1),
        Message::ChannelPressure { channel, pressure } => (0xD0 | (channel & 0x0F), [d(pressure), 0], 1),
        Message::PitchBend { channel, value } => {
            (0xE0 | (channel & 0x0F), [(value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8], 2)
        }
        _ => return None,
    })
}

fn put_meta(out: &mut Vec<u8>, kind: u8, data: &[u8]) {
    out.extend_from_slice(&[0xFF, kind]);
    put_vlq(out, data.len() as u64);
    out.extend_from_slice(data);
}

/// Writes `smf` as a Standard MIDI File, with running status (channel messages only: a meta event
/// or a system exclusive always comes before a full status byte again) and an End of Track per
/// track, at its `end_tick` or its last event, whichever is later.
pub fn write(smf: &Smf) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&smf.format.to_be_bytes());
    out.extend_from_slice(&(smf.tracks.len().min(usize::from(u16::MAX)) as u16).to_be_bytes());
    out.extend_from_slice(&smf.ppq.to_be_bytes());
    for track in smf.tracks.iter().take(usize::from(u16::MAX)) {
        let mut body = Vec::new();
        let mut at = 0u64;
        let mut running: Option<u8> = None;
        for event in &track.events {
            put_vlq(&mut body, event.tick.saturating_sub(at));
            at = at.max(event.tick);
            if let Some((status, data, n)) = channel_bytes(&event.message) {
                if running != Some(status) {
                    body.push(status);
                    running = Some(status);
                }
                body.extend_from_slice(&data[..n]);
                continue;
            }
            running = None;
            match &event.message {
                Message::Tempo { micros_per_quarter } => {
                    put_meta(&mut body, 0x51, &micros_per_quarter.min(&0x00FF_FFFF).to_be_bytes()[1..])
                }
                Message::TimeSignature { numerator, denominator_power, clocks, thirty_seconds } => {
                    put_meta(&mut body, 0x58, &[*numerator, *denominator_power, *clocks, *thirty_seconds])
                }
                Message::TrackName(name) => put_meta(&mut body, 0x03, name.as_bytes()),
                Message::Meta { kind, data } => put_meta(&mut body, *kind, data),
                Message::SysEx { escape, data } => {
                    body.push(if *escape { 0xF7 } else { 0xF0 });
                    put_vlq(&mut body, data.len() as u64);
                    body.extend_from_slice(data);
                }
                _ => unreachable!("channel messages are written above"),
            }
        }
        put_vlq(&mut body, track.end_tick.max(at) - at);
        body.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
    }
    out
}
