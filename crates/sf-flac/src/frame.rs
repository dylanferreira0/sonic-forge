//! One frame (RFC 9639 section 9): its header, then for each channel the smallest of CONSTANT,
//! VERBATIM and the FIXED predictors of order 0 to 4, each residual in partitioned Rice codes.
//! A stereo pair is stored whichever of independent, left/side, right/side and mid/side is
//! smallest. Sizes are counted exactly before choosing; only the Rice parameter of each
//! partition is picked from an estimate (see `choose`).

use crate::bits::BitWriter;
use crate::crc::{crc16, crc8};

/// Samples per frame; the last frame holds what is left.
pub(crate) const BLOCK: usize = 4096;
/// FIXED predictors go up to order 4.
const MAX_ORDER: usize = 4;
/// The FLAC subset allows Rice partition orders up to 8 (256 partitions).
const MAX_PARTITION_ORDER: u32 = 8;

/// How one partition of a residual is stored.
#[derive(Clone, Copy, Debug)]
struct Part {
    /// The Rice parameter, when not escaped.
    k: u8,
    /// Above zero: escaped, each residual stored raw in this many bits.
    raw: u8,
}

#[derive(Debug)]
struct Residual {
    /// 0: 4-bit Rice parameters (up to 14). 1: 5-bit ones (up to 30).
    method: u32,
    partition_order: u32,
    parts: Vec<Part>,
}

#[derive(Debug)]
enum Kind {
    Constant(i32),
    Verbatim,
    Fixed { order: usize, residual: Residual },
}

/// What a subframe will be and its exact size in bits.
#[derive(Debug)]
struct Plan {
    kind: Kind,
    /// Low zero bits every sample shares ("wasted bits"), shifted out before coding.
    wasted: u32,
    bits: u64,
}

#[inline]
fn zigzag(r: i32) -> u32 {
    ((r << 1) ^ (r >> 31)) as u32
}

/// Buffers reused from subframe to subframe.
#[derive(Default)]
struct Scratch {
    /// The (shifted) samples, then their differences: the residual of the order being tried.
    e: Vec<i32>,
    /// That residual zigzagged to unsigned.
    u: Vec<u32>,
    /// Per partition, at every partition order: the sum of `u` and the OR of `u`.
    sums: Vec<u64>,
    ors: Vec<u32>,
}

/// Turns `e` (samples) into the order-`order` FIXED residual in place, one difference at a time:
/// the residual of order k is the first difference of the residual of order k - 1. Entries
/// before `order` are left as they were (they are the warm-up samples' business).
#[inline]
fn difference(e: &mut [i32], from: usize) {
    for i in (from..e.len()).rev() {
        e[i] -= e[i - 1];
    }
}

/// An estimate of the bits `len` values with zigzag sum `sum` take as Rice codes with parameter
/// `k`: each costs k + 1 bits and its quotient. The quotients add up to `sum >> k` less the low
/// bits the shift drops, which average (2^k - 1) / 2^(k + 1) a value.
#[inline]
fn rice_estimate(sum: u64, len: u64, k: u32) -> u64 {
    let dropped = (len * ((1u64 << k) - 1)) >> (k + 1);
    len * (u64::from(k) + 1) + (sum >> k).saturating_sub(dropped)
}

/// The cheapest way to store one partition with parameters up to `kmax`: the Rice parameters
/// around log2 of the mean (the only ones that can be best) by estimate, against the exact
/// cost of escaping to raw values. Returns the estimated bits, parameter field not included.
#[inline]
fn choose(sum: u64, or: u32, len: u64, kmax: u32) -> (u64, Part) {
    let raw = (32 - or.leading_zeros()).max(1);
    let escaped = 5 + len * u64::from(raw);
    let mean = sum / len;
    let k0 = if mean == 0 { 0 } else { 63 - mean.leading_zeros() }.min(kmax);
    let mut best = (u64::MAX, 0);
    for k in k0.saturating_sub(1)..=(k0 + 1).min(kmax) {
        let est = rice_estimate(sum, len, k);
        if est < best.0 {
            best = (est, k);
        }
    }
    if escaped < best.0 {
        (escaped, Part { k: 0, raw: raw as u8 })
    } else {
        (best.0, Part { k: best.1 as u8, raw: 0 })
    }
}

impl Scratch {
    /// The residual in `self.u` (block samples `order..n`): the partition order and method that
    /// look smallest, and the exact bits they take.
    fn plan_residual(&mut self, n: usize, order: usize) -> (u64, Residual) {
        // The finest partitioning allowed: the block splits evenly, and every partition is longer
        // than the predictor order (the first one gives up `order` samples to the warm-up).
        let mut top = 0;
        while top < MAX_PARTITION_ORDER && n.is_multiple_of(1 << (top + 1)) && (n >> (top + 1)) > order {
            top += 1;
        }
        // Level p's partitions sit at [2^p - 1, 2^(p+1) - 1).
        let levels = (1usize << (top + 1)) - 1;
        self.sums.clear();
        self.sums.resize(levels, 0);
        self.ors.clear();
        self.ors.resize(levels, 0);
        let finest = 1usize << top;
        let per = n >> top;
        let mut start = 0;
        for j in 0..finest {
            let end = (j + 1) * per - order;
            let (mut s, mut o) = (0u64, 0u32);
            for &v in &self.u[start..end] {
                s += u64::from(v);
                o |= v;
            }
            self.sums[finest - 1 + j] = s;
            self.ors[finest - 1 + j] = o;
            start = end;
        }
        for p in (0..top).rev() {
            let (here, below) = ((1usize << p) - 1, (1usize << (p + 1)) - 1);
            for j in 0..1usize << p {
                self.sums[here + j] = self.sums[below + 2 * j] + self.sums[below + 2 * j + 1];
                self.ors[here + j] = self.ors[below + 2 * j] | self.ors[below + 2 * j + 1];
            }
        }
        let len_of = |p: u32, j: usize| ((n >> p) - if j == 0 { order } else { 0 }) as u64;
        // (estimated bits, partition order, method)
        let mut best = (u64::MAX, 0u32, 0u32);
        for p in 0..=top {
            let count = 1usize << p;
            let (mut four, mut five) = (0u64, 0u64);
            for j in 0..count {
                let (s, o, len) = (self.sums[count - 1 + j], self.ors[count - 1 + j], len_of(p, j));
                four += 4 + choose(s, o, len, 14).0;
                five += 5 + choose(s, o, len, 30).0;
            }
            for (bits, method) in [(four, 0), (five, 1)] {
                if bits < best.0 {
                    best = (bits, p, method);
                }
            }
        }
        let (_, p, method) = best;
        let count = 1usize << p;
        let kmax = if method == 0 { 14 } else { 30 };
        let parts: Vec<Part> = (0..count)
            .map(|j| choose(self.sums[count - 1 + j], self.ors[count - 1 + j], len_of(p, j), kmax).1)
            .collect();
        // The exact size of that choice.
        let mut bits = 2 + 4;
        let mut start = 0;
        for (j, part) in parts.iter().enumerate() {
            let end = start + len_of(p, j) as usize;
            bits += 4 + u64::from(method);
            if part.raw > 0 {
                bits += 5 + (end - start) as u64 * u64::from(part.raw);
            } else {
                let k = u32::from(part.k);
                let quotients: u64 = self.u[start..end].iter().map(|&v| u64::from(v >> k)).sum();
                bits += (end - start) as u64 * (u64::from(k) + 1) + quotients;
            }
            start = end;
        }
        (bits, Residual { method, partition_order: p, parts })
    }

    /// The smallest subframe for `x`, whose samples fit in `bps` bits.
    fn plan(&mut self, x: &[i32], bps: u32) -> Plan {
        let n = x.len();
        let first = x[0];
        if x.iter().all(|&v| v == first) {
            return Plan { kind: Kind::Constant(first), wasted: 0, bits: 8 + u64::from(bps) };
        }
        // Not all equal, so not all zero: some bit is set, and below bit `bps`.
        let wasted = x.iter().fold(0, |a, &v| a | v).trailing_zeros();
        let width = bps - wasted;
        // The header byte, and the wasted-bit count in unary after it.
        let head = 8 + u64::from(wasted);
        let mut best = Plan { kind: Kind::Verbatim, wasted, bits: head + n as u64 * u64::from(width) };
        self.e.clear();
        self.e.extend(x.iter().map(|&v| v >> wasted));
        for order in 0..=MAX_ORDER.min(n - 1) {
            if order > 0 {
                difference(&mut self.e, order);
            }
            self.u.clear();
            self.u.extend(self.e[order..].iter().map(|&r| zigzag(r)));
            let (residual_bits, residual) = self.plan_residual(n, order);
            let bits = head + order as u64 * u64::from(width) + residual_bits;
            if bits < best.bits {
                best = Plan { kind: Kind::Fixed { order, residual }, wasted, bits };
            }
        }
        best
    }

    fn write(&mut self, w: &mut BitWriter, x: &[i32], bps: u32, plan: &Plan) {
        let wasted = plan.wasted;
        let width = bps - wasted;
        let header = |w: &mut BitWriter, kind: u32| {
            w.put((kind << 1) | u32::from(wasted > 0), 8);
            if wasted > 0 {
                w.put_unary(wasted - 1);
            }
        };
        match &plan.kind {
            Kind::Constant(v) => {
                header(w, 0);
                w.put_signed(*v, bps);
            }
            Kind::Verbatim => {
                header(w, 1);
                for &v in x {
                    w.put_signed(v >> wasted, width);
                }
            }
            Kind::Fixed { order, residual } => {
                let order = *order;
                header(w, 8 + order as u32);
                self.e.clear();
                self.e.extend(x.iter().map(|&v| v >> wasted));
                for &v in &self.e[..order] {
                    w.put_signed(v, width);
                }
                for o in 1..=order {
                    difference(&mut self.e, o);
                }
                w.put(residual.method, 2);
                w.put(residual.partition_order, 4);
                let (param_bits, escape) = if residual.method == 0 { (4, 15) } else { (5, 31) };
                let per = x.len() >> residual.partition_order;
                let mut start = order;
                for (j, part) in residual.parts.iter().enumerate() {
                    let end = (j + 1) * per;
                    let values = &self.e[start..end];
                    if part.raw > 0 {
                        let raw = u32::from(part.raw);
                        w.put(escape, param_bits);
                        w.put(raw, 5);
                        for &r in values {
                            w.put_signed(r, raw);
                        }
                    } else {
                        let k = u32::from(part.k);
                        w.put(k, param_bits);
                        for &r in values {
                            w.put_rice(zigzag(r), k);
                        }
                    }
                    start = end;
                }
            }
        }
    }
}

/// Block size codes: the table's sizes, else 8 or 16 bits of size - 1 after the header.
fn block_size_code(n: usize) -> u8 {
    match n {
        192 => 1,
        576 => 2,
        1152 => 3,
        2304 => 4,
        4608 => 5,
        256 => 8,
        512 => 9,
        1024 => 10,
        2048 => 11,
        4096 => 12,
        8192 => 13,
        16384 => 14,
        32768 => 15,
        n if n <= 256 => 6,
        _ => 7,
    }
}

/// Sample rate codes: the table's rates, else the rate in kHz (8 bits), in Hz or in tens of Hz
/// (16 bits) after the header, else 0: only in STREAMINFO.
pub(crate) fn rate_code(rate: u32) -> u8 {
    match rate {
        88_200 => 1,
        176_400 => 2,
        192_000 => 3,
        8_000 => 4,
        16_000 => 5,
        22_050 => 6,
        24_000 => 7,
        32_000 => 8,
        44_100 => 9,
        48_000 => 10,
        96_000 => 11,
        r if r % 1000 == 0 && r / 1000 <= 255 => 12,
        r if r <= 65_535 => 13,
        r if r % 10 == 0 && r / 10 <= 65_535 => 14,
        _ => 0,
    }
}

/// The frame number, coded like UTF-8 (extended to 36 bits in up to 7 bytes).
fn coded_number(out: &mut Vec<u8>, v: u64) {
    if v < 0x80 {
        out.push(v as u8);
        return;
    }
    let significant = 64 - v.leading_zeros();
    // Bytes: 2 hold 11 bits, then 5 more for each further byte, to 7 bytes for 36.
    let bytes = match significant {
        0..=11 => 2,
        12..=16 => 3,
        17..=21 => 4,
        22..=26 => 5,
        27..=31 => 6,
        _ => 7,
    };
    out.push((0xFF00u16 >> bytes) as u8 | (v >> (6 * (bytes - 1))) as u8);
    for i in (0..bytes - 1).rev() {
        out.push(0x80 | ((v >> (6 * i)) & 0x3F) as u8);
    }
}

/// Encodes frame after frame, keeping its buffers.
#[derive(Default)]
pub(crate) struct Encoder {
    scratch: Scratch,
    mid: Vec<i32>,
    side: Vec<i32>,
}

impl Encoder {
    /// Appends frame `number` (`channels`: one slice per channel, all the block's length) to `out`.
    pub fn frame(&mut self, out: Vec<u8>, channels: &[&[i32]], number: u64, rate: u32, bps: u32) -> Vec<u8> {
        let n = channels[0].len();
        let (assignment, plans): (u8, Vec<Plan>) = if channels.len() == 2 {
            let (l, r) = (channels[0], channels[1]);
            self.mid.clear();
            self.mid.extend(l.iter().zip(r).map(|(&a, &b)| (a + b) >> 1));
            self.side.clear();
            self.side.extend(l.iter().zip(r).map(|(&a, &b)| a - b));
            let pl = self.scratch.plan(l, bps);
            let pr = self.scratch.plan(r, bps);
            let pm = self.scratch.plan(&self.mid, bps);
            // The side channel needs a bit more than the samples.
            let ps = self.scratch.plan(&self.side, bps + 1);
            let options =
                [(1u8, pl.bits + pr.bits), (8, pl.bits + ps.bits), (9, ps.bits + pr.bits), (10, pm.bits + ps.bits)];
            let mut best = options[0];
            for option in options {
                if option.1 < best.1 {
                    best = option;
                }
            }
            match best.0 {
                1 => (1, vec![pl, pr]),
                8 => (8, vec![pl, ps]),
                9 => (9, vec![ps, pr]),
                _ => (10, vec![pm, ps]),
            }
        } else {
            let plans = channels.iter().map(|c| self.scratch.plan(c, bps)).collect();
            ((channels.len() - 1) as u8, plans)
        };

        let mut out = out;
        let start = out.len();
        let size_code = block_size_code(n);
        let rate_code = rate_code(rate);
        out.push(0xFF);
        // The rest of the sync code, a reserved zero, and 0 for a fixed block size.
        out.push(0xF8);
        out.push((size_code << 4) | rate_code);
        let bits_code = if bps == 16 { 4 } else { 6 };
        out.push((assignment << 4) | (bits_code << 1));
        coded_number(&mut out, number);
        match size_code {
            6 => out.push((n - 1) as u8),
            7 => out.extend_from_slice(&((n - 1) as u16).to_be_bytes()),
            _ => {}
        }
        match rate_code {
            12 => out.push((rate / 1000) as u8),
            13 => out.extend_from_slice(&(rate as u16).to_be_bytes()),
            14 => out.extend_from_slice(&((rate / 10) as u16).to_be_bytes()),
            _ => {}
        }
        let check = crc8(&out[start..]);
        out.push(check);

        let mut w = BitWriter::after(out);
        for (c, plan) in plans.iter().enumerate() {
            // Which signal this subframe stores, and its bit depth.
            let (x, bits): (&[i32], u32) = match (assignment, c) {
                (8, 1) | (9, 0) | (10, 1) => (&self.side, bps + 1),
                (10, 0) => (&self.mid, bps),
                _ => (channels[c], bps),
            };
            self.scratch.write(&mut w, x, bits, plan);
        }
        let mut out = w.finish();
        let check = crc16(&out[start..]);
        out.extend_from_slice(&check.to_be_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_numbers_are_coded_like_utf8() {
        let cases: [(u64, &[u8]); 7] = [
            (0, &[0x00]),
            (0x7F, &[0x7F]),
            (0x80, &[0xC2, 0x80]),
            (0x7FF, &[0xDF, 0xBF]),
            (0x800, &[0xE0, 0xA0, 0x80]),
            (0x10_FFFF, &[0xF4, 0x8F, 0xBF, 0xBF]),
            ((1 << 36) - 1, &[0xFE, 0xBF, 0xBF, 0xBF, 0xBF, 0xBF, 0xBF]),
        ];
        for (v, want) in cases {
            let mut out = Vec::new();
            coded_number(&mut out, v);
            assert_eq!(out, want, "{v:#x}");
        }
        // The same as Rust's own UTF-8 where UTF-8 reaches.
        for v in [0x41u32, 0xE9, 0x20AC, 0x1F3B5] {
            let mut out = Vec::new();
            coded_number(&mut out, u64::from(v));
            assert_eq!(out, char::from_u32(v).unwrap().to_string().into_bytes());
        }
    }

    /// The choice between subframe kinds is only as good as the sizes it compares: every plan's
    /// size must be exactly what writing it takes.
    #[test]
    fn a_plan_s_size_is_exactly_what_it_writes() {
        let mut seed = 99u64;
        let mut rand = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as i64
        };
        let mut scratch = Scratch::default();
        let mut kinds = [0usize; 3];
        for bps in [16u32, 17, 24, 25] {
            let peak = (1i64 << (bps - 1)) - 1;
            for n in [1usize, 2, 5, 16, 17, 100, 4095, 4096] {
                let signals: Vec<Vec<i32>> = vec![
                    vec![-7; n],
                    (0..n).map(|_| (rand() % (2 * peak + 1) - peak) as i32).collect(),
                    (0..n).map(|i| ((i as f64 * 0.05).sin() * peak as f64 * 0.7) as i32).collect(),
                    (0..n).map(|i| (((i as f64 * 0.01).sin() * 3000.0) as i32 + (rand() % 9) as i32) << 3).collect(),
                    (0..n).map(|i| if i % 50 == 0 { peak as i32 } else { (rand() % 5) as i32 }).collect(),
                ];
                for x in signals {
                    let plan = scratch.plan(&x, bps);
                    kinds[match plan.kind {
                        Kind::Constant(_) => 0,
                        Kind::Verbatim => 1,
                        Kind::Fixed { .. } => 2,
                    }] += 1;
                    let mut w = BitWriter::after(Vec::new());
                    scratch.write(&mut w, &x, bps, &plan);
                    assert_eq!(w.bit_len(), plan.bits, "{bps} bits, {n} samples: {plan:?}");
                }
            }
        }
        assert!(kinds.iter().all(|&k| k > 0), "every kind came up: {kinds:?}");
    }

    #[test]
    fn the_estimate_of_a_rice_partition_is_close_to_its_exact_size() {
        // Geometric-ish values around 300.
        let mut x = 12345u64;
        let values: Vec<u32> = (0..4096)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((x >> 33) % 600) as u32
            })
            .collect();
        let sum: u64 = values.iter().map(|&v| u64::from(v)).sum();
        for k in 4..12 {
            let exact: u64 = values.iter().map(|&v| u64::from(v >> k) + 1 + u64::from(k)).sum();
            let est = rice_estimate(sum, values.len() as u64, k);
            let off = (est as f64 - exact as f64).abs() / exact as f64;
            assert!(off < 0.01, "k {k}: estimate {est} against exact {exact}");
        }
    }
}
