//! The stream itself: STREAMINFO, the metadata blocks, every frame's checks, the tags, the sizes
//! and the inputs encode refuses.

mod common;

use common::*;
use sf_flac::{encode, quantize, FlacBits, FlacError, FlacTags};

#[test]
fn streaminfo_tells_the_truth_about_the_stream() {
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        for channels in [1usize, 2, 6] {
            for n in [1usize, 4095, 4096, 4097, 3 * 4096 + 17, 10 * 4096 + 1000] {
                let what = format!("{channels} ch, {n} samples, {} bit", bits_of(bits));
                let x: Vec<Vec<i32>> =
                    (0..channels).map(|c| signal(SIGNALS[(c + n) % 5], n, 48_000, bits, c)).collect();
                let bytes = encode(&x, 48_000, bits, &FlacTags::default()).unwrap();
                let s = parse(&bytes);
                let info = &s.info;
                assert_eq!(info.total, n as u64, "{what}: total samples");
                assert_eq!(info.rate, 48_000, "{what}");
                assert_eq!(info.channels as usize, channels, "{what}");
                assert_eq!(info.bits, bits_of(bits), "{what}");
                assert_eq!(info.md5, sf_flac::md5::digest(&md5_input(&x, bits)), "{what}: the MD5 of the samples");
                // A fixed block size of 4096: the spec counts only blocks before the last for the minimum.
                assert_eq!((info.min_block, info.max_block), (4096, 4096), "{what}: block sizes");
                let lens: Vec<u32> = s.frames.iter().map(|f| f.len as u32).collect();
                assert_eq!(info.min_frame, *lens.iter().min().unwrap(), "{what}: the smallest frame");
                assert_eq!(info.max_frame, *lens.iter().max().unwrap(), "{what}: the largest frame");
                // The frames follow each other, are numbered from 0, hold 4096 samples each but the
                // last, and add up to the whole stream.
                let mut at = s.first_frame;
                for (i, f) in s.frames.iter().enumerate() {
                    assert_eq!(f.offset, at, "{what}: frame {i} starts where the last ended");
                    assert_eq!(f.number, i as u64, "{what}: frame number");
                    let want = if i + 1 < s.frames.len() { 4096 } else { n - 4096 * i };
                    assert_eq!(f.block, want, "{what}: block size of frame {i}");
                    assert_eq!(f.bits_code, if bits == FlacBits::Sixteen { 4 } else { 6 }, "{what}: sample size code");
                    at += f.len;
                }
                assert_eq!(at, bytes.len(), "{what}: nothing after the last frame");
                assert_eq!(s.frames.iter().map(|f| f.block).sum::<usize>(), n, "{what}");
            }
        }
    }
}

/// The reader the other tests use really checks the CRCs: one flipped bit in a frame's body or
/// in its header is caught.
#[test]
fn a_damaged_frame_fails_the_checks() {
    let x = signals(Signal::Sines, 2, 3 * 4096, 44_100, FlacBits::Sixteen);
    let bytes = encode(&x, 44_100, FlacBits::Sixteen, &FlacTags::default()).unwrap();
    let s = parse(&bytes);
    let f = &s.frames[1];
    for (what, at) in
        [("the body", f.offset + f.len / 2), ("the header", f.offset + 4), ("the CRC-16", f.offset + f.len - 1)]
    {
        let mut bad = bytes.clone();
        bad[at] ^= 0x10;
        let caught = std::panic::catch_unwind(|| parse(&bad)).is_err();
        assert!(caught, "a bit flipped in {what} of frame 1 went unnoticed");
    }
}

#[test]
fn the_metadata_is_streaminfo_then_tags_then_4096_bytes_of_padding() {
    let x = signals(Signal::Sines, 2, 5000, 44_100, FlacBits::Sixteen);
    let bytes = encode(&x, 44_100, FlacBits::Sixteen, &FlacTags::default()).unwrap();
    let s = parse(&bytes);
    let kinds: Vec<u8> = s.blocks.iter().map(|b| b.kind).collect();
    assert_eq!(kinds, [0, 4, 1], "STREAMINFO, VORBIS_COMMENT, PADDING");
    let lasts: Vec<bool> = s.blocks.iter().map(|b| b.last).collect();
    assert_eq!(lasts, [false, false, true], "only the padding is marked last");
    let padding = &s.blocks[2].body;
    assert_eq!(padding.len(), 4096);
    assert!(padding.iter().all(|&b| b == 0), "padding is zeros");
    let (vendor, comments) = vorbis(&s);
    assert_eq!(vendor, "sf-flac");
    assert!(comments.is_empty(), "no tags given, none written: {comments:?}");
}

#[test]
fn tags_read_back_from_the_vorbis_comment_block() {
    let x = signals(Signal::Sines, 1, 100, 48_000, FlacBits::TwentyFour);
    let tags = FlacTags {
        title: Some("Night Drive (café mix) — 夜のドライブ 🎵".into()),
        artist: Some("Test Artist".into()),
        album: Some("Ünïcødé Sessions".into()),
    };
    let bytes = encode(&x, 48_000, FlacBits::TwentyFour, &tags).unwrap();
    let (vendor, comments) = vorbis(&parse(&bytes));
    assert_eq!(vendor, "sf-flac");
    assert_eq!(
        comments,
        ["TITLE=Night Drive (café mix) — 夜のドライブ 🎵", "ARTIST=Test Artist", "ALBUM=Ünïcødé Sessions"]
    );
    // Only the tags given are written.
    let only_title = FlacTags { title: Some("Just a title".into()), ..FlacTags::default() };
    let bytes = encode(&x, 48_000, FlacBits::TwentyFour, &only_title).unwrap();
    assert_eq!(vorbis(&parse(&bytes)).1, ["TITLE=Just a title"]);
    // And the audio is unaffected by the tags.
    round_trip(&x, 48_000, FlacBits::TwentyFour, "tagged mono");
}

#[test]
fn tags_too_long_for_a_metadata_block_are_refused() {
    let x = vec![vec![0i32; 10]];
    let huge = FlacTags { title: Some("x".repeat(1 << 24)), ..FlacTags::default() };
    assert_eq!(encode(&x, 48_000, FlacBits::Sixteen, &huge), Err(FlacError::TagsTooLong));
}

fn pcm_bytes(channels: usize, n: usize, bits: FlacBits) -> usize {
    channels * n * (bits_of(bits) / 8) as usize
}

#[test]
fn music_and_sines_are_smaller_than_pcm_and_noise_barely_grows() {
    let rate = 44_100;
    let n = 10 * rate as usize;
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let b = bits_of(bits);
        let sines = signals(Signal::Sines, 2, n, rate, bits);
        let song = quantize(&song(10.0, rate, 3), bits, 1).unwrap();
        let noise = signals(Signal::Noise, 2, n, rate, bits);
        for (name, x) in [("sines", &sines), ("song-like mix", &song)] {
            let flac = encode(x, rate, bits, &FlacTags::default()).unwrap();
            let pcm = pcm_bytes(2, n, bits);
            println!(
                "{b}-bit {name}: {} bytes, {:.1}% of PCM ({pcm} bytes)",
                flac.len(),
                100.0 * flac.len() as f64 / pcm as f64
            );
            assert!(flac.len() < pcm, "{b}-bit {name}: {} bytes is not smaller than PCM's {pcm}", flac.len());
        }
        let flac = encode(&noise, rate, bits, &FlacTags::default()).unwrap();
        let headers = parse(&flac).first_frame;
        let pcm = pcm_bytes(2, n, bits);
        println!(
            "{b}-bit white noise: {} bytes, {:.2}% of PCM plus the {headers} bytes of metadata",
            flac.len(),
            100.0 * flac.len() as f64 / (pcm + headers) as f64
        );
        assert!(
            flac.len() as f64 <= 1.01 * pcm as f64 + headers as f64,
            "{b}-bit white noise grew to {} bytes against {pcm} of PCM",
            flac.len()
        );
    }
}

#[test]
fn encode_refuses_what_flac_cannot_hold() {
    let t = FlacTags::default();
    let b = FlacBits::Sixteen;
    assert_eq!(encode(&[], 48_000, b, &t), Err(FlacError::NoChannels));
    assert_eq!(encode(&vec![vec![0; 4]; 9], 48_000, b, &t), Err(FlacError::TooManyChannels(9)));
    assert_eq!(encode(&[vec![0; 4], vec![0; 5]], 48_000, b, &t), Err(FlacError::ChannelLengthsDiffer));
    assert_eq!(encode(&[vec![0; 4]], 0, b, &t), Err(FlacError::BadSampleRate(0)));
    assert_eq!(encode(&[vec![0; 4]], 655_351, b, &t), Err(FlacError::BadSampleRate(655_351)));
    assert!(encode(&[vec![0; 4]], 655_350, b, &t).is_ok());
    assert!(encode(&[vec![0; 4]], 1, b, &t).is_ok());
    // Integers outside the bit depth would not come back as they went in.
    assert_eq!(
        encode(&[vec![0, 0], vec![0, 32_768]], 48_000, b, &t),
        Err(FlacError::OutOfRange { channel: 1, index: 1 })
    );
    assert_eq!(encode(&[vec![0, -32_769]], 48_000, b, &t), Err(FlacError::OutOfRange { channel: 0, index: 1 }));
    assert!(encode(&[vec![-32_768, 32_767]], 48_000, b, &t).is_ok());
    let b24 = FlacBits::TwentyFour;
    assert_eq!(encode(&[vec![1 << 23]], 48_000, b24, &t), Err(FlacError::OutOfRange { channel: 0, index: 0 }));
    assert_eq!(encode(&[vec![-(1 << 23) - 1]], 48_000, b24, &t), Err(FlacError::OutOfRange { channel: 0, index: 0 }));
    assert!(encode(&[vec![-(1 << 23), (1 << 23) - 1]], 48_000, b24, &t).is_ok());
}
