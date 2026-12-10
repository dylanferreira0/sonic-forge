# Changelog

## 0.1.0

First public release.

- Read Standard MIDI Files (formats 0 and 1, running status); format 2 and SMPTE time are refused in words.
- Write format 0 or 1 files with running status.
- `import`: the notes a file plays, per track or channel, with the sustain pedal as held lengths and pitch bend as bend points.
- `export`: notes to a file, with bent notes written as MPE (lower zone, 15 member channels).
- Hardened against broken and hostile files: no panics, no allocations from unchecked lengths, limits on events and notes.
