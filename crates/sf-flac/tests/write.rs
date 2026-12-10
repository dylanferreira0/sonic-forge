//! Writing files: a whole file or none, and never over an existing one.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::thread;

use common::*;
use sf_flac::{encode, quantize, write, write_pcm, FlacBits, FlacError, FlacTags};

/// A folder of this test's own under the temp folder, emptied first.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sf-flac-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The temporary name the first version used for every write to `path`.
fn partial(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".partial");
    PathBuf::from(name)
}

fn audio() -> Vec<Vec<f32>> {
    song(1.0, 44_100, 11)
}

/// Everything in a folder, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn write_creates_the_file_encode_would_make() {
    let dir = folder("creates");
    let tags = FlacTags { title: Some("Test".into()), ..FlacTags::default() };
    for (bits, name) in [(FlacBits::Sixteen, "a16.flac"), (FlacBits::TwentyFour, "a24.flac")] {
        let path = dir.join(name);
        write(&path, &audio(), 44_100, bits, &tags, 77).unwrap();
        let bytes = fs::read(&path).unwrap();
        let want = encode(&quantize(&audio(), bits, 77).unwrap(), 44_100, bits, &tags).unwrap();
        assert!(bytes == want, "the file is quantize and encode, byte for byte");
        let (_, _, got) = decode_ints(&bytes, bits);
        assert_eq!(got, quantize(&audio(), bits, 77).unwrap());
    }
    assert_eq!(names(&dir), ["a16.flac", "a24.flac"], "only the two files, no temporary one left");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn write_never_overwrites_an_existing_file() {
    let dir = folder("exists");
    let path = dir.join("original.flac");
    fs::write(&path, b"the original, untouched").unwrap();
    let got = write(&path, &audio(), 44_100, FlacBits::TwentyFour, &FlacTags::default(), 1);
    assert_eq!(got, Err(FlacError::Exists(path.clone())));
    assert_eq!(fs::read(&path).unwrap(), b"the original, untouched");
    assert_eq!(names(&dir), ["original.flac"], "nothing else written");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_io_error_leaves_no_file_at_the_path() {
    let dir = folder("io");
    // A folder that is not there.
    let missing = dir.join("no such folder").join("song.flac");
    match write(&missing, &audio(), 44_100, FlacBits::Sixteen, &FlacTags::default(), 1) {
        Err(FlacError::Io(_)) => {}
        other => panic!("expected an I/O error, got {other:?}"),
    }
    assert!(!missing.exists());
    // A file where a folder should be, so the temporary file cannot be made, after every other
    // check has passed.
    let not_a_folder = dir.join("not a folder");
    fs::write(&not_a_folder, b"x").unwrap();
    let under = not_a_folder.join("song.flac");
    match write(&under, &audio(), 44_100, FlacBits::Sixteen, &FlacTags::default(), 1) {
        Err(FlacError::Io(_)) => {}
        other => panic!("expected an I/O error, got {other:?}"),
    }
    // A name Windows refuses.
    if cfg!(windows) {
        match write(&dir.join("song?.flac"), &audio(), 44_100, FlacBits::Sixteen, &FlacTags::default(), 1) {
            Err(FlacError::Io(_)) => {}
            other => panic!("expected an I/O error, got {other:?}"),
        }
    }
    assert_eq!(names(&dir), ["not a folder"], "nothing written");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bad_audio_writes_nothing() {
    let dir = folder("bad");
    let path = dir.join("song.flac");
    let mut x = audio();
    x[1][100] = f32::NAN;
    assert_eq!(
        write(&path, &x, 44_100, FlacBits::Sixteen, &FlacTags::default(), 1),
        Err(FlacError::NotFinite { channel: 1, index: 100 })
    );
    assert_eq!(write(&path, &audio(), 0, FlacBits::Sixteen, &FlacTags::default(), 1), Err(FlacError::BadSampleRate(0)));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing written");
    fs::remove_dir_all(&dir).unwrap();
}

/// A file or folder that happens to be named like a temporary file (`<name>.partial`, the name
/// the first version used) belongs to someone else: a write neither opens nor moves it.
#[test]
fn a_file_named_like_a_partial_is_never_touched() {
    let dir = folder("bystander");
    let path = dir.join("song.flac");
    fs::write(partial(&path), b"someone else's file").unwrap();
    let other = dir.join("other.flac");
    fs::create_dir(partial(&other)).unwrap();
    write(&path, &audio(), 44_100, FlacBits::TwentyFour, &FlacTags::default(), 1).unwrap();
    write(&other, &audio(), 44_100, FlacBits::TwentyFour, &FlacTags::default(), 1).unwrap();
    assert_eq!(fs::read(partial(&path)).unwrap(), b"someone else's file");
    assert!(partial(&other).is_dir());
    let want = quantize(&audio(), FlacBits::TwentyFour, 1).unwrap();
    for p in [&path, &other] {
        assert_eq!(decode_ints(&fs::read(p).unwrap(), FlacBits::TwentyFour).2, want);
    }
    assert_eq!(names(&dir), ["other.flac", "other.flac.partial", "song.flac", "song.flac.partial"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// Two writes to one path at the same moment: exactly one succeeds, the other is refused, and
/// the file holds the winner's samples, whole. Several rounds, since the timing varies.
#[test]
fn two_writes_to_one_path_at_once_leave_one_whole_file() {
    let dir = folder("race");
    let bits = FlacBits::TwentyFour;
    let a = song(6.0, 44_100, 1);
    let b = song(6.0, 44_100, 2);
    let want = [quantize(&a, bits, 0).unwrap(), quantize(&b, bits, 0).unwrap()];
    let rounds = 8;
    for round in 0..rounds {
        let path = dir.join(format!("song {round}.flac"));
        let start = Barrier::new(2);
        let results: Vec<Result<(), FlacError>> = thread::scope(|s| {
            let writers: Vec<_> = [&a, &b]
                .into_iter()
                .map(|x| {
                    let (start, path) = (&start, &path);
                    s.spawn(move || {
                        start.wait();
                        write(path, x, 44_100, bits, &FlacTags::default(), 0)
                    })
                })
                .collect();
            writers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        let winners: Vec<usize> = (0..2).filter(|&i| results[i].is_ok()).collect();
        assert_eq!(winners.len(), 1, "round {round}: exactly one write succeeds: {results:?}");
        let winner = winners[0];
        assert_eq!(results[1 - winner], Err(FlacError::Exists(path.clone())), "round {round}: the other is refused");
        let bytes = fs::read(&path).unwrap();
        let (_, _, got) = decode_ints(&bytes, bits);
        assert!(got == want[winner], "round {round}: the file does not hold the winner's samples");
        let encoded = encode(&want[winner], 44_100, bits, &FlacTags::default()).unwrap();
        assert!(bytes == encoded, "round {round}: the file is the winner's, byte for byte");
    }
    let mut expected: Vec<String> = (0..rounds).map(|r| format!("song {r}.flac")).collect();
    expected.sort();
    assert_eq!(names(&dir), expected, "no temporary files left");
    fs::remove_dir_all(&dir).unwrap();
}

/// Integers in, the same integers out: no dither, so a 16-bit source stays exact at 16 bits.
#[test]
fn write_pcm_stores_integers_exactly() {
    let dir = folder("pcm");
    for bits in [FlacBits::Sixteen, FlacBits::TwentyFour] {
        let b = bits_of(bits);
        let mut x = signals(Signal::Sweep, 2, 3 * 4096 + 17, 44_100, bits);
        x[1] = signal(Signal::Noise, x[0].len(), 44_100, bits, 1);
        let tags = FlacTags { album: Some("PCM".into()), ..FlacTags::default() };
        let path = dir.join(format!("pcm {b}.flac"));
        write_pcm(&path, &x, 44_100, bits, &tags).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(
            bytes == encode(&x, 44_100, bits, &tags).unwrap(),
            "{b} bit: the file is what encode makes, byte for byte"
        );
        let (_, _, got) = decode_ints(&bytes, bits);
        assert!(got == x, "{b} bit: every sample comes back as it went in");
    }
    // The same rules as `write`.
    let t = FlacTags::default();
    let existing = dir.join("pcm 16.flac");
    let before = fs::read(&existing).unwrap();
    assert_eq!(
        write_pcm(&existing, &[vec![1, 2, 3]], 44_100, FlacBits::Sixteen, &t),
        Err(FlacError::Exists(existing.clone()))
    );
    assert_eq!(fs::read(&existing).unwrap(), before);
    let refused = dir.join("refused.flac");
    assert_eq!(
        write_pcm(&refused, &[vec![0, 40_000]], 44_100, FlacBits::Sixteen, &t),
        Err(FlacError::OutOfRange { channel: 0, index: 1 })
    );
    assert_eq!(write_pcm(&refused, &[vec![0; 4]], 0, FlacBits::Sixteen, &t), Err(FlacError::BadSampleRate(0)));
    assert_eq!(names(&dir), ["pcm 16.flac", "pcm 24.flac"], "nothing else written");
    fs::remove_dir_all(&dir).unwrap();
}

/// Windows' usual limit is 259 characters. std reaches past it, and so must the rename.
#[test]
fn a_path_longer_than_260_characters_works() {
    let dir = folder("long");
    let mut deep = dir.clone();
    while deep.as_os_str().len() < 300 {
        deep = deep.join("a folder with a long name for this test");
    }
    fs::create_dir_all(&deep).unwrap();
    let path = deep.join("song.flac");
    assert!(path.as_os_str().len() > 300);
    write(&path, &audio(), 44_100, FlacBits::TwentyFour, &FlacTags::default(), 1).unwrap();
    let (_, _, got) = decode_ints(&fs::read(&path).unwrap(), FlacBits::TwentyFour);
    assert_eq!(got, quantize(&audio(), FlacBits::TwentyFour, 1).unwrap());
    assert_eq!(names(&deep), ["song.flac"], "no temporary file left");
    // And it is still never written over.
    let again = write(&path, &audio(), 44_100, FlacBits::TwentyFour, &FlacTags::default(), 1);
    assert_eq!(again, Err(FlacError::Exists(path.clone())));
    fs::remove_dir_all(&dir).unwrap();
}

/// `write_new` puts any bytes (a WAV file, say) at a path the
/// same way: whole, never over a file, no temporary file left either way.
#[test]
fn write_new_puts_bytes_in_place_and_never_over_a_file() {
    let dir = folder("write-new");
    let path = dir.join("copy.wav");
    sf_flac::write_new(&path, b"RIFF and the rest").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"RIFF and the rest");
    assert_eq!(sf_flac::write_new(&path, b"other bytes"), Err(FlacError::Exists(path.clone())));
    assert_eq!(fs::read(&path).unwrap(), b"RIFF and the rest");
    assert_eq!(names(&dir), vec!["copy.wav".to_owned()]);
    let missing = dir.join("no such folder").join("x.wav");
    assert!(matches!(sf_flac::write_new(&missing, b"x"), Err(FlacError::Io(_))));
    assert_eq!(names(&dir), vec!["copy.wav".to_owned()]);
    fs::remove_dir_all(&dir).unwrap();
}
