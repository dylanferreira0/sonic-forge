//! A small FLAC decoder used only by the tests, to read back every file the encoder writes.
//! It was written separately from the encoder, from the format's specification (RFC 9639):
//! STREAMINFO, frames with fixed and variable block sizes, constant, verbatim, fixed and LPC
//! subframes, Rice and escaped residuals, wasted bits, and the three stereo decorrelations.
//! Frame CRCs are not checked here (the encoder's own tests check them). Anything that does not
//! hold together is an error, never a panic.
#![allow(dead_code)]

/// A decoded file: its rate, and up to two channels as floats (-1 to 1).
pub struct Flac {
    pub sample_rate: u32,
    /// How many channels the file has (only the first two are kept).
    pub file_channels: usize,
    pub channels: Vec<Vec<f32>>,
}

struct Bits<'a> {
    data: &'a [u8],
    /// Next byte to load into `buf`.
    pos: usize,
    buf: u64,
    /// Bits in `buf` not yet read (the high ones).
    have: u32,
}

type R<T> = Result<T, &'static str>;

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, pos: 0, buf: 0, have: 0 }
    }

    #[inline]
    fn refill(&mut self) {
        while self.have <= 56 {
            let byte = if self.pos < self.data.len() { self.data[self.pos] } else { 0 };
            self.buf |= u64::from(byte) << (56 - self.have);
            self.pos += 1;
            self.have += 8;
        }
    }

    /// Reads `n` bits (0 to 32), high first.
    #[inline]
    fn read(&mut self, n: u32) -> R<u32> {
        if n == 0 {
            return Ok(0);
        }
        if self.have < n {
            self.refill();
        }
        if self.pos > self.data.len() + 8 {
            return Err("ran past the end");
        }
        let v = (self.buf >> (64 - n)) as u32;
        self.buf <<= n;
        self.have -= n;
        Ok(v)
    }

    #[inline]
    fn signed(&mut self, n: u32) -> R<i32> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.read(n)?;
        Ok(((v << (32 - n)) as i32) >> (32 - n))
    }

    /// Zeros before the next one bit.
    #[inline]
    fn unary(&mut self) -> R<u32> {
        let mut count = 0;
        loop {
            if self.have == 0 {
                self.refill();
            }
            let zeros = self.buf.leading_zeros().min(self.have);
            if zeros < self.have {
                count += zeros;
                // `zeros + 1` is 64 when the one is the last bit held: shifting by 64 is not a shift.
                self.buf = self.buf.checked_shl(zeros + 1).unwrap_or(0);
                self.have -= zeros + 1;
                return Ok(count);
            }
            count += self.have;
            self.buf = 0;
            self.have = 0;
            if self.pos > self.data.len() + 8 || count > 1 << 20 {
                return Err("a run of zeros too long");
            }
        }
    }

    /// Skips to the next byte boundary.
    fn align(&mut self) {
        let drop = self.have % 8;
        self.buf <<= drop;
        self.have -= drop;
    }

    /// Bytes consumed so far (at a byte boundary).
    fn byte_pos(&self) -> usize {
        self.pos - (self.have / 8) as usize
    }

    /// Goes to byte `at`.
    fn seek(&mut self, at: usize) {
        self.pos = at;
        self.buf = 0;
        self.have = 0;
    }
}

fn be24(b: &[u8]) -> usize {
    (usize::from(b[0]) << 16) | (usize::from(b[1]) << 8) | usize::from(b[2])
}

/// Decodes a whole FLAC file.
pub fn decode(bytes: &[u8]) -> R<Flac> {
    let mut at = 0;
    // An ID3v2 tag may come first.
    while bytes.len() >= at + 10 && &bytes[at..at + 3] == b"ID3" {
        let size = bytes[at + 6..at + 10].iter().fold(0usize, |n, b| (n << 7) | usize::from(b & 0x7F));
        at += 10 + size;
    }
    if bytes.get(at..at + 4) != Some(b"fLaC") {
        return Err("not a FLAC file");
    }
    at += 4;
    let mut info: Option<(u32, usize, u32, u64)> = None;
    loop {
        let header = bytes.get(at..at + 4).ok_or("cut short in its metadata")?;
        let last = header[0] & 0x80 != 0;
        let kind = header[0] & 0x7F;
        let length = be24(&header[1..4]);
        let body = bytes.get(at + 4..at + 4 + length).ok_or("cut short in its metadata")?;
        if kind == 0 && length >= 18 {
            let rate = (u32::from(body[10]) << 12) | (u32::from(body[11]) << 4) | (u32::from(body[12]) >> 4);
            let channels = usize::from((body[12] >> 1) & 7) + 1;
            let bps = ((u32::from(body[12]) & 1) << 4 | u32::from(body[13]) >> 4) + 1;
            let total = (u64::from(body[13] & 0x0F) << 32)
                | u64::from(u32::from_be_bytes([body[14], body[15], body[16], body[17]]));
            info = Some((rate, channels, bps, total));
        }
        at += 4 + length;
        if last {
            break;
        }
    }
    let (rate, file_channels, bps, total) = info.ok_or("no STREAMINFO")?;
    if rate == 0 || !(4..=32).contains(&bps) {
        return Err("a rate or sample size it cannot have");
    }
    let keep = file_channels.min(2);
    let reserve = usize::try_from(total).unwrap_or(0).min(1 << 28);
    let mut out: Vec<Vec<i32>> = (0..keep).map(|_| Vec::with_capacity(reserve)).collect();
    let mut scratch: Vec<Vec<i32>> = vec![Vec::new(); file_channels];
    let mut bits = Bits::new(&bytes[at..]);
    while bits.byte_pos() + 2 < bytes.len() - at {
        if !frame(&mut bits, rate, bps, file_channels, &mut scratch)? {
            break;
        }
        for (c, channel) in out.iter_mut().enumerate() {
            channel.extend_from_slice(&scratch[c]);
        }
        if total > 0 && out[0].len() as u64 >= total {
            break;
        }
    }
    if total > 0 {
        for channel in out.iter_mut() {
            channel.truncate(total as usize);
        }
    }
    let scale = 1.0 / (1u64 << (bps - 1)) as f32;
    Ok(Flac {
        sample_rate: rate,
        file_channels,
        channels: out.into_iter().map(|c| c.into_iter().map(|v| v as f32 * scale).collect()).collect(),
    })
}

const BLOCK_SIZES: [u32; 16] = [0, 192, 576, 1152, 2304, 4608, 0, 0, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768];

/// One frame into `channels` (each resized to the block). False at the end of the stream.
fn frame(
    bits: &mut Bits,
    stream_rate: u32,
    stream_bps: u32,
    file_channels: usize,
    channels: &mut [Vec<i32>],
) -> R<bool> {
    bits.align();
    // Frames start on a byte with the sync code 0xFFF8 (or 0xFFF9): step a byte at a time to it.
    let mut at = bits.byte_pos();
    loop {
        match bits.data.get(at..at + 2) {
            Some([0xFF, b]) if b & 0xFE == 0xF8 => break,
            Some(_) => at += 1,
            None => return Ok(false),
        }
    }
    bits.seek(at);
    bits.read(14)?;
    let _reserved = bits.read(1)?;
    let _variable = bits.read(1)?;
    let size_code = bits.read(4)? as usize;
    let rate_code = bits.read(4)?;
    let assignment = bits.read(4)?;
    let bps_code = bits.read(3)?;
    let _ = bits.read(1)?;
    // The frame or sample number, UTF-8 style.
    let first = bits.read(8)?;
    let extra = if first & 0x80 == 0 { 0 } else { (first << 24).leading_ones().saturating_sub(1) };
    for _ in 0..extra {
        bits.read(8)?;
    }
    let block = match size_code {
        6 => bits.read(8)? + 1,
        7 => bits.read(16)? + 1,
        c => BLOCK_SIZES[c],
    } as usize;
    if block == 0 {
        return Err("a block size that cannot be");
    }
    match rate_code {
        12 => {
            bits.read(8)?;
        }
        13 | 14 => {
            bits.read(16)?;
        }
        _ => {}
    }
    let _ = stream_rate;
    let bps = match bps_code {
        0 => stream_bps,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        7 => 32,
        _ => return Err("a sample size that cannot be"),
    };
    let _crc8 = bits.read(8)?;
    let count = match assignment {
        0..=7 => assignment as usize + 1,
        8..=10 => 2,
        _ => return Err("a channel layout that cannot be"),
    };
    if count != file_channels {
        return Err("a frame with another number of channels");
    }
    for (c, channel) in channels.iter_mut().enumerate().take(count) {
        // The side channel of a decorrelated pair has one bit more.
        let side = (assignment == 8 && c == 1) || (assignment == 9 && c == 0) || (assignment == 10 && c == 1);
        subframe(bits, bps + u32::from(side), block, channel)?;
    }
    match assignment {
        8 => {
            // left, side: right = left - side
            let (l, r) = channels.split_at_mut(1);
            for (a, b) in l[0].iter().zip(r[0].iter_mut()) {
                *b = a.wrapping_sub(*b);
            }
        }
        9 => {
            // side, right: left = side + right
            let (l, r) = channels.split_at_mut(1);
            for (a, b) in l[0].iter_mut().zip(r[0].iter()) {
                *a = a.wrapping_add(*b);
            }
        }
        10 => {
            // mid, side
            let (l, r) = channels.split_at_mut(1);
            for (m, s) in l[0].iter_mut().zip(r[0].iter_mut()) {
                let side = *s;
                let mid = (*m << 1) | (side & 1);
                *m = (mid.wrapping_add(side)) >> 1;
                *s = (mid.wrapping_sub(side)) >> 1;
            }
        }
        _ => {}
    }
    bits.align();
    let _crc16 = bits.read(16)?;
    Ok(true)
}

fn subframe(bits: &mut Bits, bps: u32, block: usize, out: &mut Vec<i32>) -> R<()> {
    if bits.read(1)? != 0 {
        return Err("a subframe that does not start with a zero");
    }
    let kind = bits.read(6)?;
    let wasted = if bits.read(1)? == 1 { bits.unary()? + 1 } else { 0 };
    if wasted >= bps {
        return Err("more wasted bits than bits");
    }
    let bps = bps - wasted;
    out.clear();
    out.resize(block, 0);
    match kind {
        0 => {
            let v = bits.signed(bps)?;
            out.iter_mut().for_each(|s| *s = v);
        }
        1 => {
            for s in out.iter_mut() {
                *s = bits.signed(bps)?;
            }
        }
        8..=12 => {
            let order = (kind - 8) as usize;
            if order > block {
                return Err("an order longer than the block");
            }
            for s in out.iter_mut().take(order) {
                *s = bits.signed(bps)?;
            }
            residual(bits, block, order, out)?;
            fixed(order, out);
        }
        32..=63 => {
            let order = (kind - 31) as usize;
            if order > block {
                return Err("an order longer than the block");
            }
            for s in out.iter_mut().take(order) {
                *s = bits.signed(bps)?;
            }
            let precision = bits.read(4)? + 1;
            if precision == 16 {
                return Err("a coefficient precision that cannot be");
            }
            let shift = bits.signed(5)?;
            if shift < 0 {
                return Err("a negative shift");
            }
            let mut coefs = [0i64; 32];
            for c in coefs.iter_mut().take(order) {
                *c = i64::from(bits.signed(precision)?);
            }
            residual(bits, block, order, out)?;
            for i in order..block {
                let mut sum = 0i64;
                for (j, c) in coefs.iter().take(order).enumerate() {
                    sum += c * i64::from(out[i - 1 - j]);
                }
                out[i] = out[i].wrapping_add((sum >> shift) as i32);
            }
        }
        _ => return Err("a subframe type that cannot be"),
    }
    if wasted > 0 {
        out.iter_mut().for_each(|s| *s <<= wasted);
    }
    Ok(())
}

fn fixed(order: usize, x: &mut [i32]) {
    for i in order..x.len() {
        let p = match order {
            0 => 0i64,
            1 => i64::from(x[i - 1]),
            2 => 2 * i64::from(x[i - 1]) - i64::from(x[i - 2]),
            3 => 3 * i64::from(x[i - 1]) - 3 * i64::from(x[i - 2]) + i64::from(x[i - 3]),
            _ => 4 * i64::from(x[i - 1]) - 6 * i64::from(x[i - 2]) + 4 * i64::from(x[i - 3]) - i64::from(x[i - 4]),
        };
        x[i] = x[i].wrapping_add(p as i32);
    }
}

/// Reads the residual into `out[order..]`.
fn residual(bits: &mut Bits, block: usize, order: usize, out: &mut [i32]) -> R<()> {
    let method = bits.read(2)?;
    let param_bits = match method {
        0 => 4,
        1 => 5,
        _ => return Err("a residual coding that cannot be"),
    };
    let escape = (1 << param_bits) - 1;
    let partition_order = bits.read(4)?;
    let partitions = 1usize << partition_order;
    if !block.is_multiple_of(partitions) || block / partitions < order {
        return Err("partitions that do not fit the block");
    }
    let per = block / partitions;
    let mut i = order;
    for p in 0..partitions {
        let n = if p == 0 { per - order } else { per };
        let param = bits.read(param_bits)?;
        if param == escape {
            let raw = bits.read(5)?;
            for _ in 0..n {
                out[i] = bits.signed(raw)?;
                i += 1;
            }
        } else {
            for _ in 0..n {
                let q = u64::from(bits.unary()?);
                let r = u64::from(bits.read(param)?);
                let v = ((q << param) | r) as u32;
                out[i] = ((v >> 1) as i32) ^ -((v & 1) as i32);
                i += 1;
            }
        }
    }
    Ok(())
}
