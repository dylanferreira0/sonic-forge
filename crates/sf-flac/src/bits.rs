//! Writing bits high first, as FLAC stores them.

pub(crate) struct BitWriter {
    pub bytes: Vec<u8>,
    /// Bits not yet in `bytes`: the low `pending` bits of `acc`.
    acc: u64,
    pending: u32,
}

impl BitWriter {
    /// Continues after `bytes` (which end on a byte boundary).
    pub fn after(bytes: Vec<u8>) -> BitWriter {
        BitWriter { bytes, acc: 0, pending: 0 }
    }

    /// The low `n` bits of `value` (0 to 32 of them).
    #[inline]
    pub fn put(&mut self, value: u32, n: u32) {
        debug_assert!(n <= 32);
        debug_assert!(n == 32 || value >> n == 0, "{value} does not fit in {n} bits");
        if n == 0 {
            return;
        }
        self.acc = (self.acc << n) | u64::from(value);
        self.pending += n;
        if self.pending >= 32 {
            self.pending -= 32;
            self.bytes.extend_from_slice(&((self.acc >> self.pending) as u32).to_be_bytes());
        }
    }

    /// A signed value in `n` bits, two's complement.
    #[inline]
    pub fn put_signed(&mut self, value: i32, n: u32) {
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        self.put(value as u32 & mask, n);
    }

    /// `zeros` zero bits, then a one.
    pub fn put_unary(&mut self, mut zeros: u32) {
        while zeros >= 32 {
            self.put(0, 32);
            zeros -= 32;
        }
        self.put(1, zeros + 1);
    }

    /// A zigzagged residual `u` as a Rice code with parameter `k`: `u >> k` in unary, then the low `k` bits.
    #[inline]
    pub fn put_rice(&mut self, u: u32, k: u32) {
        let q = u >> k;
        if q + 1 + k <= 32 {
            // The quotient's zeros, its one and the low bits are one number in q + 1 + k bits.
            let low = if k == 0 { 0 } else { u & ((1 << k) - 1) };
            self.put((1 << k) | low, q + 1 + k);
        } else {
            self.put_unary(q);
            self.put(if k == 0 { 0 } else { u & ((1 << k) - 1) }, k);
        }
    }

    /// Bits written so far, `bytes` included.
    #[cfg(test)]
    pub fn bit_len(&self) -> u64 {
        self.bytes.len() as u64 * 8 + u64::from(self.pending)
    }

    /// Zeros to the next byte boundary, and everything into `bytes`.
    pub fn finish(mut self) -> Vec<u8> {
        let spare = self.pending % 8;
        if spare != 0 {
            self.put(0, 8 - spare);
        }
        while self.pending >= 8 {
            self.pending -= 8;
            self.bytes.push((self.acc >> self.pending) as u8);
        }
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_go_in_high_first_and_pad_with_zeros() {
        let mut w = BitWriter::after(vec![0xAB]);
        w.put(0b101, 3);
        w.put(0, 0);
        w.put(0xFFFF_FFFF, 32);
        w.put_signed(-2, 4);
        w.put_unary(3);
        w.put_rice(13, 2); // 13 = 0b11_01: three zeros, a one, then 01
        let bytes = w.finish();
        // 101 1111...(32 ones) 1110 0001 0001 01 then padding
        let mut want = String::from("101");
        want.push_str(&"1".repeat(32));
        want.push_str("1110");
        want.push_str("0001");
        want.push_str("000101");
        while !want.len().is_multiple_of(8) {
            want.push('0');
        }
        let got: String = bytes[1..].iter().map(|b| format!("{b:08b}")).collect();
        assert_eq!(bytes[0], 0xAB);
        assert_eq!(got, want);
    }

    #[test]
    fn long_unary_runs_and_wide_rice_codes() {
        let mut w = BitWriter::after(Vec::new());
        w.put_unary(70);
        w.put_rice(3 << 30, 30);
        let bytes = w.finish();
        let got: String = bytes.iter().map(|b| format!("{b:08b}")).collect();
        let mut want = "0".repeat(70) + "1" + "0001" + &"0".repeat(30);
        while !want.len().is_multiple_of(8) {
            want.push('0');
        }
        assert_eq!(got, want);
    }
}
