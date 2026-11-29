//! Deflate (RFC 1951) inside a zlib stream (RFC 1950).
//!
//! Decompresses into a buffer bounded by the caller's limit so a short input
//! cannot trigger a large allocation. Returns an error string on any malformed
//! stream and never panics.

/// Codes of up to this many bits are decoded by one table lookup; longer codes
/// are decoded a bit at a time.
const FAST_BITS: u32 = 10;

/// Decompresses a zlib stream (RFC 1950) of deflate data (RFC 1951).
///
/// Requires compression method 8, a window of at most 32,768 bytes, a valid
/// header check, no preset dictionary, no trailing bytes after the Adler-32
/// checksum, a matching Adler-32 checksum, and output of at most `limit` bytes.
pub fn zlib_decompress(input: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    if input.len() < 2 {
        return Err("the compressed data ends before its zlib header".into());
    }
    let (cmf, flg) = (input[0], input[1]);
    if cmf & 0x0f != 8 || cmf >> 4 > 7 {
        return Err("the compressed data is not deflate".into());
    }
    if (u32::from(cmf) * 256 + u32::from(flg)) % 31 != 0 {
        return Err("the zlib header fails its check".into());
    }
    if flg & 0x20 != 0 {
        return Err("the zlib stream asks for a preset dictionary".into());
    }
    let mut bits = Bits::new(&input[2..]);
    let out = inflate(&mut bits, limit)?;
    let at = bits.byte_position();
    let rest = &input[2..][at..];
    if rest.len() < 4 {
        return Err("the compressed data ends before its Adler-32 checksum".into());
    }
    if rest.len() > 4 {
        return Err("extra bytes after the compressed data".into());
    }
    let expected = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]);
    if adler32(&out) != expected {
        return Err("the compressed data fails its Adler-32 check".into());
    }
    Ok(out)
}

/// The Adler-32 checksum of `bytes`.
pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that can be summed before `b` can overflow.
    for block in bytes.chunks(5552) {
        for &byte in block {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// Bits read from the lowest bit of each byte up.
struct Bits<'a> {
    input: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(input: &'a [u8]) -> Bits<'a> {
        Bits {
            input,
            at: 0,
            buffer: 0,
            count: 0,
        }
    }

    /// Fills the buffer with whole bytes while there is room and input.
    fn refill(&mut self) {
        while self.count <= 56 && self.at < self.input.len() {
            self.buffer |= u64::from(self.input[self.at]) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    /// The next `n` bits, at most 32, as a number.
    fn take(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        if self.count < n {
            self.refill();
            if self.count < n {
                return Err(ENDS_EARLY.into());
            }
        }
        let value = (self.buffer & ((1u64 << n) - 1)) as u32;
        self.buffer >>= n;
        self.count -= n;
        Ok(value)
    }

    /// Up to `n` bits without taking them, and how many there were.
    fn peek(&mut self, n: u32) -> (u32, u32) {
        if self.count < n {
            self.refill();
        }
        let have = self.count.min(n);
        ((self.buffer & ((1u64 << have) - 1)) as u32, have)
    }

    fn skip(&mut self, n: u32) {
        self.buffer >>= n;
        self.count -= n;
    }

    /// Drops the bits left of the current byte.
    fn align(&mut self) {
        let drop = self.count % 8;
        self.skip(drop);
    }

    /// The position of the next unread byte, after `align`.
    fn byte_position(&self) -> usize {
        self.at - (self.count / 8) as usize
    }
}

const ENDS_EARLY: &str = "the compressed data ends early";
const TOO_MUCH: &str = "more pixels than the header says";

/// A canonical Huffman code: counts per bit length, symbols in code order, and
/// a lookup table for short codes.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
    /// Indexed by the next `FAST_BITS` bits: `symbol << 4 | length`, or 0
    /// where the code is longer.
    fast: Vec<u16>,
}

impl Huffman {
    /// Builds a code from bit lengths (0 means unused).
    ///
    /// When `incomplete_ok` is true, an empty code (0 symbols) or a single
    /// symbol of length 1 is permitted, as RFC 1951 allows for dynamic
    /// literal/length and distance codes.
    fn new(lengths: &[u8], incomplete_ok: bool) -> Result<Huffman, String> {
        let mut counts = [0u16; 16];
        for &length in lengths {
            if length > 15 {
                return Err("a Huffman code length is out of range".into());
            }
            counts[length as usize] += 1;
        }
        let used = lengths.len() as u16 - counts[0];
        let mut left: i32 = 1;
        for &count in &counts[1..] {
            left = left * 2 - i32::from(count);
            if left < 0 {
                return Err("a Huffman code is over-subscribed".into());
            }
        }
        if left > 0 && !(incomplete_ok && (used == 0 || (used == 1 && counts[1] == 1))) {
            return Err("a Huffman code is incomplete".into());
        }
        let mut offsets = [0u16; 16];
        for length in 1..15 {
            offsets[length + 1] = offsets[length] + counts[length];
        }
        let mut symbols = vec![0u16; used as usize];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[offsets[length as usize] as usize] = symbol as u16;
                offsets[length as usize] += 1;
            }
        }
        let mut huffman = Huffman {
            counts,
            symbols,
            fast: vec![0; 1 << FAST_BITS],
        };
        huffman.fill_fast();
        Ok(huffman)
    }

    /// Fills the table by walking the codes in order; a code's bits are read
    /// lowest first, so its table index is the code reversed.
    fn fill_fast(&mut self) {
        let mut code: u32 = 0;
        let mut index = 0usize;
        for length in 1..=FAST_BITS {
            for _ in 0..self.counts[length as usize] {
                let symbol = u32::from(self.symbols[index]);
                let reversed = code.reverse_bits() >> (32 - length);
                let mut slot = reversed;
                while slot < 1 << FAST_BITS {
                    self.fast[slot as usize] = (symbol << 4 | length) as u16;
                    slot += 1 << length;
                }
                code += 1;
                index += 1;
            }
            code <<= 1;
        }
    }

    /// Decodes the next symbol of this code.
    fn decode(&self, bits: &mut Bits) -> Result<u16, String> {
        let (peeked, have) = bits.peek(FAST_BITS);
        let entry = self.fast[peeked as usize & ((1 << FAST_BITS) - 1)];
        let length = u32::from(entry & 15);
        if entry != 0 && length <= have {
            bits.skip(length);
            return Ok(entry >> 4);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            code |= bits.take(1)? as i32;
            let count = i32::from(self.counts[length]);
            if code - count < first {
                return Ok(self.symbols[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("a code is not in its Huffman table".into())
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The order in which the lengths of the code-length code are stored.
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn inflate(bits: &mut Bits, limit: usize) -> Result<Vec<u8>, String> {
    let initial = limit.min(bits.input.len().saturating_mul(4)).min(65536);
    let mut out: Vec<u8> = Vec::with_capacity(initial);
    let mut fixed: Option<(Huffman, Huffman)> = None;
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => stored(bits, &mut out, limit)?,
            1 => {
                if fixed.is_none() {
                    fixed = Some(fixed_codes()?);
                }
                let (lengths, distances) = fixed.as_ref().expect("made above");
                codes(bits, &mut out, limit, lengths, distances)?;
            }
            2 => {
                let (lengths, distances) = dynamic_codes(bits)?;
                codes(bits, &mut out, limit, &lengths, &distances)?;
            }
            _ => return Err("the compressed data has a reserved block type".into()),
        }
        if last {
            bits.align();
            return Ok(out);
        }
    }
}

fn stored(bits: &mut Bits, out: &mut Vec<u8>, limit: usize) -> Result<(), String> {
    bits.align();
    let length = bits.take(16)? as usize;
    let complement = bits.take(16)? as usize;
    if length != !complement & 0xffff {
        return Err("a stored block fails its length check".into());
    }
    if length > limit - out.len() {
        return Err(TOO_MUCH.into());
    }
    let mut left = length;
    while left > 0 && bits.count >= 8 {
        out.push(bits.take(8)? as u8);
        left -= 1;
    }
    let start = bits.at;
    let end = start
        .checked_add(left)
        .filter(|&end| end <= bits.input.len());
    let Some(end) = end else {
        return Err(ENDS_EARLY.into());
    };
    out.extend_from_slice(&bits.input[start..end]);
    bits.at = end;
    Ok(())
}

fn fixed_codes() -> Result<(Huffman, Huffman), String> {
    let mut lengths = [0u8; 288];
    lengths[..144].fill(8);
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    lengths[280..].fill(8);
    Ok((
        Huffman::new(&lengths, false)?,
        Huffman::new(&[5; 32], false)?,
    ))
}

fn dynamic_codes(bits: &mut Bits) -> Result<(Huffman, Huffman), String> {
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let code_lengths = bits.take(4)? as usize + 4;
    if literals > 286 || distances > 30 {
        return Err("too many codes in a deflate block".into());
    }
    let mut order = [0u8; 19];
    for &symbol in &CODE_LENGTH_ORDER[..code_lengths] {
        order[symbol] = bits.take(3)? as u8;
    }
    let length_code = Huffman::new(&order, false)?;
    let mut lengths = [0u8; 316];
    let mut at = 0;
    while at < literals + distances {
        let symbol = length_code.decode(bits)?;
        let (value, repeat) = match symbol {
            0..=15 => (symbol as u8, 1),
            16 => {
                if at == 0 {
                    return Err("a code-length repeat with nothing before it".into());
                }
                (lengths[at - 1], 3 + bits.take(2)? as usize)
            }
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        if at + repeat > literals + distances {
            return Err("code lengths run past their count".into());
        }
        lengths[at..at + repeat].fill(value);
        at += repeat;
    }
    if lengths[256] == 0 {
        return Err("a deflate block has no end code".into());
    }
    let length_huffman = Huffman::new(&lengths[..literals], true)?;
    let distance_huffman = Huffman::new(&lengths[literals..literals + distances], true)?;
    Ok((length_huffman, distance_huffman))
}

fn codes(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    limit: usize,
    lengths: &Huffman,
    distances: &Huffman,
) -> Result<(), String> {
    loop {
        let symbol = lengths.decode(bits)? as usize;
        if symbol < 256 {
            if out.len() >= limit {
                return Err(TOO_MUCH.into());
            }
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Ok(());
        }
        let index = symbol - 257;
        if index >= 29 {
            return Err("a deflate length code is out of range".into());
        }
        let length =
            usize::from(LENGTH_BASE[index]) + bits.take(u32::from(LENGTH_EXTRA[index]))? as usize;
        let code = distances.decode(bits)? as usize;
        if code >= 30 {
            return Err("a deflate distance code is out of range".into());
        }
        let distance =
            usize::from(DISTANCE_BASE[code]) + bits.take(u32::from(DISTANCE_EXTRA[code]))? as usize;
        if distance > out.len() {
            return Err("a deflate distance reaches before the start".into());
        }
        if length > limit - out.len() {
            return Err(TOO_MUCH.into());
        }
        let from = out.len() - distance;
        if distance >= length {
            out.extend_from_within(from..from + length);
        } else {
            for i in 0..length {
                out.push(out[from + i]);
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn stored_zlib(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(65535).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let length = block.len() as u16;
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_blocks_round_trip() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        assert_eq!(
            zlib_decompress(&stored_zlib(&data), data.len()).unwrap(),
            data
        );
    }

    #[test]
    fn empty_stored_block() {
        assert_eq!(zlib_decompress(&stored_zlib(b""), 0).unwrap(), b"");
    }

    #[test]
    fn a_limit_stops_the_output() {
        let data = vec![0u8; 1000];
        let error = zlib_decompress(&stored_zlib(&data), 999).unwrap_err();
        assert_eq!(error, TOO_MUCH);
    }

    #[test]
    fn adler_of_wikipedia() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn fixed_block_with_a_copy() {
        let stream = [
            0x78, 0x5e, 0x4b, 0x4c, 0x4a, 0x4e, 0x84, 0x21, 0x00, 0x1d, 0xe0, 0x04, 0x99,
        ];
        assert_eq!(zlib_decompress(&stream, 100).unwrap(), b"abcabcabcabc");
    }

    #[test]
    fn rejects_trailing_bytes() {
        let mut stream = stored_zlib(b"hello");
        stream.push(0);
        let error = zlib_decompress(&stream, 100).unwrap_err();
        assert!(error.contains("extra bytes"), "{error}");
    }

    #[test]
    fn rejects_fdict() {
        // CMF = 0x78, FLG = 0x20: (0x78 * 256 + 0x20) = 30752 = 31 * 992, with FDICT set.
        let stream = [0x78, 0x20, 0, 0, 0, 0, 0x01, 0, 0, 0xff, 0xff, 0, 0, 0, 1];
        let error = zlib_decompress(&stream, 100).unwrap_err();
        assert!(error.contains("preset dictionary"), "{error}");
    }

    #[test]
    fn rejects_bad_zlib_header() {
        // Bad compression method.
        assert!(zlib_decompress(&[0x79, 0x00], 10).is_err());
        // Window over 32,768 bytes (CINFO = 8).
        assert!(zlib_decompress(&[0x88, 0x00], 10).is_err());
        // Bad FCHECK.
        assert!(zlib_decompress(&[0x78, 0x02], 10).is_err());
        // Too short.
        assert!(zlib_decompress(&[0x78], 10).is_err());
    }

    #[test]
    fn rejects_bad_adler32() {
        let mut stream = stored_zlib(b"hello");
        *stream.last_mut().unwrap() ^= 1;
        let error = zlib_decompress(&stream, 100).unwrap_err();
        assert!(error.contains("Adler-32"), "{error}");
    }

    #[test]
    fn rejects_bad_stored_length_complement() {
        let mut stream = stored_zlib(b"hello");
        stream[5] ^= 0xff;
        let error = zlib_decompress(&stream, 100).unwrap_err();
        assert!(error.contains("stored block"), "{error}");
    }

    #[test]
    fn rejects_reserved_block_type() {
        // BFINAL = 1, BTYPE = 3 -> 0b111 = 0x07.
        let stream = [0x78, 0x01, 0x07, 0, 0, 0, 1];
        let error = zlib_decompress(&stream, 100).unwrap_err();
        assert!(error.contains("reserved block type"), "{error}");
    }

    #[test]
    fn dynamic_block_with_empty_distance_tree() {
        // A minimal dynamic block with HLIT=257 (only EOB symbol 256, length 1)
        // and HDIST=1 (one distance symbol, length 0 — empty distance tree).
        struct BitWriter {
            bytes: Vec<u8>,
            buf: u64,
            count: u32,
        }
        impl BitWriter {
            fn push(&mut self, value: u32, n: u32) {
                self.buf |= u64::from(value) << self.count;
                self.count += n;
                while self.count >= 8 {
                    self.bytes.push(self.buf as u8);
                    self.buf >>= 8;
                    self.count -= 8;
                }
            }
            fn flush(&mut self) {
                if self.count > 0 {
                    self.bytes.push(self.buf as u8);
                    self.buf = 0;
                    self.count = 0;
                }
            }
        }
        let mut w = BitWriter {
            bytes: vec![0x78, 0x01],
            buf: 0,
            count: 0,
        };
        w.push(1, 1); // BFINAL = 1
        w.push(2, 2); // BTYPE = 2 (dynamic)
        w.push(0, 5); // HLIT = 257
        w.push(0, 5); // HDIST = 1
        // HCLEN: need code-length symbols 18 (index 2), 0 (index 3), 1 (index 17).
        // Index 17 requires 18 code-length entries -> HCLEN = 18 - 4 = 14.
        w.push(14, 4);
        // Assign length 1 to symbol 18 (code 0), length 2 to symbol 0 (code 10),
        // length 2 to symbol 1 (code 11).
        let mut cl = [0u32; 19];
        cl[18] = 1;
        cl[0] = 2;
        cl[1] = 2;
        for &sym in &CODE_LENGTH_ORDER[..18] {
            w.push(cl[sym], 3);
        }
        // Emit 256 zeros using two symbol-18 runs: 138 + 118 = 256.
        // Symbol 18 -> code 0 (1 bit).
        w.push(0, 1);
        w.push(138 - 11, 7);
        w.push(0, 1);
        w.push(118 - 11, 7);
        // Symbol 256 (EOB): length 1 -> code-length symbol 1 = code 11 (MSB first -> 0b11).
        w.push(0b11, 2);
        // Distance symbol 0: length 0 -> code-length symbol 0 = code 10 (MSB first -> 0b01 LSB first).
        w.push(0b01, 2);
        // Now emit EOB (symbol 256, code 0 of length 1).
        w.push(0, 1);
        w.flush();
        w.bytes.extend_from_slice(&adler32(b"").to_be_bytes());
        assert_eq!(zlib_decompress(&w.bytes, 10).unwrap(), b"");
    }
}
