# Changelog

## 0.1.0

First public release.

- `encode`: integer samples (16 or 24 bit, 1 to 8 channels) to a complete FLAC file in memory.
- `quantize`: float samples to integers, with TPDF dither at 16 bits.
- `write`, `write_pcm`, `write_new`: whole files or nothing, never over an existing file.
- FIXED predictors, partitioned Rice residuals, the four stereo decorrelations, wasted bits, Vorbis comment tags.
