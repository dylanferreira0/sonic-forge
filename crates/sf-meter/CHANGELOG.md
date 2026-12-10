# Changelog

## 0.1.0

First public release.

- `measure` for a finished buffer and a streaming `Meter` that never allocates after `new`.
- BS.1770 loudness (momentary, short-term, gated integrated), EBU Tech 3342 loudness range, 4x oversampled true peak, sample peak, RMS, crest factor, correlation, width and a 10-band octave spectrum.
- Checked against the EBU Tech 3341 reference signals.
