//! FLAC's two checksums (RFC 9639): CRC-8 over each frame header and CRC-16 over each whole frame.
//! Both start at zero, are not reflected and XOR nothing out, so a message followed by its own CRC
//! checks to zero.

/// x^8 + x^2 + x + 1
const POLY8: u8 = 0x07;
/// x^16 + x^15 + x^2 + 1
const POLY16: u16 = 0x8005;

const fn table8() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 0x80 != 0 { (c << 1) ^ POLY8 } else { c << 1 };
            bit += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

const fn table16() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ POLY16 } else { c << 1 };
            bit += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static TABLE8: [u8; 256] = table8();
static TABLE16: [u16; 256] = table16();

/// The frame header's CRC-8.
pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |c, &b| TABLE8[usize::from(c ^ b)])
}

/// The frame's CRC-16.
pub fn crc16(data: &[u8]) -> u16 {
    crc16_update(0, data)
}

/// Continues a CRC-16 over more bytes.
pub fn crc16_update(crc: u16, data: &[u8]) -> u16 {
    data.iter().fold(crc, |c, &b| (c << 8) ^ TABLE16[usize::from((c >> 8) as u8 ^ b)])
}

#[cfg(test)]
mod tests {
    use super::*;

    // The standard check value of each CRC is its result over the nine bytes "123456789"
    // (the catalogue of parametrised CRC algorithms: CRC-8/SMBUS, CRC-16/UMTS, also called
    // CRC-16/BUYPASS: polynomial 0x07 and 0x8005, start 0, not reflected, nothing XORed out).
    #[test]
    fn crc8_matches_the_published_check_value() {
        assert_eq!(crc8(b"123456789"), 0xF4);
        assert_eq!(crc8(b""), 0);
    }

    #[test]
    fn crc16_matches_the_published_check_value() {
        assert_eq!(crc16(b"123456789"), 0xFEE8);
        assert_eq!(crc16(b""), 0);
    }

    #[test]
    fn a_message_followed_by_its_crc_checks_to_zero() {
        let msg = b"sf-flac frame";
        let mut with8 = msg.to_vec();
        with8.push(crc8(msg));
        assert_eq!(crc8(&with8), 0);
        let mut with16 = msg.to_vec();
        with16.extend_from_slice(&crc16(msg).to_be_bytes());
        assert_eq!(crc16(&with16), 0);
    }

    #[test]
    fn the_running_form_gives_the_same_crc_as_one_call() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 3) as u8).collect();
        let mut running = 0;
        for chunk in data.chunks(37) {
            running = crc16_update(running, chunk);
        }
        assert_eq!(running, crc16(&data));
    }
}
