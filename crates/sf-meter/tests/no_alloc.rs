//! The meter must not allocate after `new` (it runs on the audio thread).
//!
//! Only the test's own thread is counted: the test
//! harness's main thread allocates now and then while a test runs, and under load that landed
//! inside the measured loop (208 against 206 in a workspace run, never alone).
use sf_meter::Meter;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

fn note_alloc() {
    if WATCHING.try_with(Cell::get).unwrap_or(false) {
        ALLOCS.fetch_add(1, Ordering::SeqCst);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note_alloc();
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note_alloc();
        System.realloc(p, l, n)
    }
}
#[global_allocator]
static A: Counting = Counting;

#[test]
fn process_and_read_do_not_allocate() {
    let mut m = Meter::new(48000);
    let l: Vec<f32> = (0..512).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
    let r: Vec<f32> = (0..512).map(|i| (i as f32 * 0.07).sin() * 0.2).collect();
    let before = ALLOCS.load(Ordering::SeqCst);
    WATCHING.with(|w| w.set(true));
    for _ in 0..2000 {
        // about 21 seconds of audio
        m.process(&l, &r);
        let _ = (
            m.momentary_lufs(),
            m.short_term_lufs(),
            m.integrated_lufs(),
            m.loudness_range_lu(),
            m.true_peak_dbtp(),
            m.sample_peak_dbfs(),
            m.rms_dbfs(),
            m.crest_factor_db(),
            m.correlation(),
            m.width(),
            m.spectrum_db(),
        );
    }
    WATCHING.with(|w| w.set(false));
    assert_eq!(ALLOCS.load(Ordering::SeqCst), before);
}
