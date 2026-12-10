//! Checks against signals with known answers (ITU-R BS.1770 / EBU Tech 3341 / 3342).
use sf_meter::{kweight, measure, Meter};
use std::f64::consts::PI;

fn sine(freq: f64, peak_db: f64, secs: f64, sr: u32, phase: f64) -> Vec<f32> {
    let a = 10f64.powf(peak_db / 20.0);
    (0..(secs * sr as f64) as usize)
        .map(|n| (a * (2.0 * PI * freq * n as f64 / sr as f64 + phase).sin()) as f32)
        .collect()
}
fn cat(parts: &[Vec<f32>]) -> Vec<f32> {
    parts.concat()
}
fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: got {a}, want {b} +/- {tol}");
}

#[test]
fn k_weighting_matches_standard_table_at_48k() {
    let s1 = kweight::stage1(48000.0);
    close(s1.b[0], 1.53512485958697, 1e-9, "b0");
    close(s1.b[1], -2.69169618940638, 1e-9, "b1");
    close(s1.b[2], 1.19839281085285, 1e-9, "b2");
    close(s1.a[0], -1.69065929318241, 1e-9, "a1");
    close(s1.a[1], 0.73248077421585, 1e-9, "a2");
    let s2 = kweight::stage2(48000.0);
    close(s2.a[0], -1.99004745483398, 1e-6, "hp a1");
    close(s2.a[1], 0.99007225036621, 1e-6, "hp a2");
}

#[test]
fn ebu_test1_and_2_steady_tones() {
    for sr in [48000u32, 44100] {
        for level in [-23.0, -33.0] {
            let x = sine(1000.0, level, 20.0, sr, 0.0);
            let r = measure(&x, &x, sr);
            close(r.integrated_lufs, level, 0.1, "integrated");
            close(r.momentary_lufs, level, 0.1, "momentary");
            close(r.short_term_lufs, level, 0.1, "short");
        }
    }
}

#[test]
fn ebu_test3_relative_gate() {
    let sr = 48000;
    let x = cat(&[
        sine(1000.0, -36.0, 10.0, sr, 0.0),
        sine(1000.0, -23.0, 60.0, sr, 0.0),
        sine(1000.0, -36.0, 10.0, sr, 0.0),
    ]);
    close(measure(&x, &x, sr).integrated_lufs, -23.0, 0.1, "test3");
}

#[test]
fn ebu_test4_absolute_gate() {
    let sr = 48000;
    let x = cat(&[
        sine(1000.0, -72.0, 10.0, sr, 0.0),
        sine(1000.0, -36.0, 10.0, sr, 0.0),
        sine(1000.0, -23.0, 60.0, sr, 0.0),
        sine(1000.0, -36.0, 10.0, sr, 0.0),
        sine(1000.0, -72.0, 10.0, sr, 0.0),
    ]);
    close(measure(&x, &x, sr).integrated_lufs, -23.0, 0.1, "test4");
}

#[test]
fn ebu_3342_loudness_range_of_20_and_30() {
    let sr = 48000;
    let x = cat(&[sine(1000.0, -20.0, 20.0, sr, 0.0), sine(1000.0, -30.0, 20.0, sr, 0.0)]);
    close(measure(&x, &x, sr).loudness_range_lu, 10.0, 1.0, "LRA");
}

#[test]
fn one_channel_only_is_3db_quieter() {
    let sr = 48000;
    let x = sine(1000.0, -23.0, 10.0, sr, 0.0);
    let z = vec![0.0f32; x.len()];
    close(measure(&x, &z, sr).integrated_lufs, -26.0, 0.1, "one channel only");
}

#[test]
fn true_peak_sees_between_samples() {
    let sr = 48000;
    // fs/4 sine at 45 degrees: every sample is 0.707 of the true peak.
    let x = sine(12000.0, -6.0, 1.0, sr, PI / 4.0);
    let r = measure(&x, &x, sr);
    close(r.sample_peak_dbfs, -9.0, 0.1, "sample peak");
    close(r.true_peak_dbtp, -6.0, 0.4, "true peak");
    let y = sine(997.0, -6.0, 1.0, sr, 0.3);
    close(measure(&y, &y, sr).true_peak_dbtp, -6.0, 0.1, "997 Hz true peak");
    assert!(r.true_peak_dbtp >= r.sample_peak_dbfs);
}

#[test]
fn rms_and_crest_factor_of_a_sine() {
    let sr = 44100;
    let x = sine(440.0, -6.0, 2.0, sr, 0.0);
    let r = measure(&x, &x, sr);
    close(r.rms_dbfs, -9.01, 0.05, "rms");
    close(r.crest_factor_db, 3.01, 0.1, "crest");
}

#[test]
fn stereo_correlation_and_width() {
    let sr = 48000;
    let x = sine(300.0, -12.0, 2.0, sr, 0.0);
    let neg: Vec<f32> = x.iter().map(|v| -v).collect();
    let mono = measure(&x, &x, sr);
    close(mono.correlation, 1.0, 1e-6, "mono corr");
    close(mono.width, 0.0, 1e-6, "mono width");
    let anti = measure(&x, &neg, sr);
    close(anti.correlation, -1.0, 1e-6, "anti corr");
    close(anti.width, 1.0, 1e-6, "anti width");
    let quad = sine(300.0, -12.0, 2.0, sr, PI / 2.0);
    close(measure(&x, &quad, sr).correlation, 0.0, 1e-3, "quadrature corr");
}

#[test]
fn silence_is_quiet_and_finite() {
    let z = vec![0.0f32; 48000 * 5];
    let r = measure(&z, &z, 48000);
    for v in [r.integrated_lufs, r.short_term_lufs, r.momentary_lufs, r.true_peak_dbtp, r.sample_peak_dbfs, r.rms_dbfs]
    {
        assert!(v.is_finite() && v <= -100.0, "{v}");
    }
    assert_eq!(r.correlation, 0.0);
    assert_eq!(r.loudness_range_lu, 0.0);
    serde_json::to_string(&r).unwrap();
}

#[test]
fn spectrum_puts_a_tone_in_its_octave() {
    let sr = 48000;
    let x = sine(1000.0, -12.0, 3.0, sr, 0.0);
    let r = measure(&x, &x, sr);
    assert_eq!(r.spectrum.len(), 10);
    let (i, top) =
        r.spectrum.iter().enumerate().max_by(|a, b| a.1.level_db.partial_cmp(&b.1.level_db).unwrap()).unwrap();
    assert_eq!(top.center_hz, 1000.0, "band {i}");
    assert!(top.share > 0.9, "share {}", top.share);
    let total: f64 = r.spectrum.iter().map(|b| b.share).sum();
    close(total, 1.0, 1e-6, "shares sum");
}

#[test]
fn report_survives_json_round_trip() {
    let x = sine(1000.0, -20.0, 5.0, 48000, 0.0);
    let r = measure(&x, &x, 48000);
    let back: sf_meter::Report = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(back.spectrum.len(), 10);
    close(back.integrated_lufs, r.integrated_lufs, 1e-9, "round trip");
}

#[test]
fn streaming_agrees_with_one_shot_for_any_block_size() {
    let sr = 44100;
    let l = cat(&[sine(220.0, -18.0, 4.0, sr, 0.0), sine(3000.0, -30.0, 4.0, sr, 0.0)]);
    let r: Vec<f32> = l.iter().enumerate().map(|(i, v)| if i % 3 == 0 { *v } else { v * 0.5 }).collect();
    let one = serde_json::to_string(&measure(&l, &r, sr)).unwrap();
    for block in [1usize, 7, 64, 480, 4410, 50000] {
        let mut m = Meter::new(sr);
        for (cl, cr) in l.chunks(block).zip(r.chunks(block)) {
            m.process(cl, cr);
        }
        assert_eq!(serde_json::to_string(&m.report()).unwrap(), one, "block {block}");
    }
}
