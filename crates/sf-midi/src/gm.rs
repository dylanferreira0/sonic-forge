//! General MIDI Level 1's names for the drum keys (channel 10), 35 to 81.

const DRUMS: [&str; 47] = [
    "Acoustic Bass Drum",
    "Bass Drum 1",
    "Side Stick",
    "Acoustic Snare",
    "Hand Clap",
    "Electric Snare",
    "Low Floor Tom",
    "Closed Hi-Hat",
    "High Floor Tom",
    "Pedal Hi-Hat",
    "Low Tom",
    "Open Hi-Hat",
    "Low-Mid Tom",
    "Hi-Mid Tom",
    "Crash Cymbal 1",
    "High Tom",
    "Ride Cymbal 1",
    "Chinese Cymbal",
    "Ride Bell",
    "Tambourine",
    "Splash Cymbal",
    "Cowbell",
    "Crash Cymbal 2",
    "Vibraslap",
    "Ride Cymbal 2",
    "Hi Bongo",
    "Low Bongo",
    "Mute Hi Conga",
    "Open Hi Conga",
    "Low Conga",
    "High Timbale",
    "Low Timbale",
    "High Agogo",
    "Low Agogo",
    "Cabasa",
    "Maracas",
    "Short Whistle",
    "Long Whistle",
    "Short Guiro",
    "Long Guiro",
    "Claves",
    "Hi Wood Block",
    "Low Wood Block",
    "Mute Cuica",
    "Open Cuica",
    "Mute Triangle",
    "Open Triangle",
];

/// General MIDI's name for drum key `key`, or `None` outside 35 to 81.
pub fn drum_name(key: u8) -> Option<&'static str> {
    key.checked_sub(35).and_then(|i| DRUMS.get(usize::from(i))).copied()
}

/// "49 Crash Cymbal 1", or "key 90" for a key General MIDI gives no drum.
pub fn drum_words(key: u8) -> String {
    match drum_name(key) {
        Some(name) => format!("{key} {name}"),
        None => format!("key {key}"),
    }
}
