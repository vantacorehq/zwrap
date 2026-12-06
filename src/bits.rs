use crate::error::Error;

/// LSB-first bit reader. Huffman codes are assembled by the caller, MSB first.
pub struct BitIn<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BitIn<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn bit(&mut self) -> Result<u32, Error> {
        let byte = self.pos / 8;
        if byte >= self.data.len() {
            return Err(Error::Truncated);
        }
        let shift = self.pos % 8;
        let bit = (self.data[byte] >> shift) & 1;
        self.pos += 1;
        Ok(bit as u32)
    }

    pub fn bits(&mut self, n: u32) -> Result<u32, Error> {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.bit()? << i;
        }
        Ok(v)
    }

    pub fn align(&mut self) {
        let remainder = self.pos % 8;
        if remainder != 0 {
            // Bit positions are bounded by the size of an allocated input
            // slice, so advancing to the next byte cannot overflow.
            self.pos += 8 - remainder;
        }
    }

    pub fn byte_pos(&self) -> usize {
        let whole_bytes = self.pos / 8;
        if self.pos % 8 == 0 {
            whole_bytes
        } else {
            whole_bytes + 1
        }
    }
}

/// LSB-first bit writer. `put_code` emits a Huffman code MSB first.
pub struct BitOut {
    pub buf: Vec<u8>,
    acc: u32,
    n: u8,
}

impl BitOut {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            acc: 0,
            n: 0,
        }
    }

    pub fn put(&mut self, v: u32, n: u8) {
        if n == 0 {
            return;
        }
        debug_assert!(n <= 16);
        debug_assert!(self.n as u16 + n as u16 <= 32);
        let mask = (1u32 << n) - 1;
        self.acc |= (v & mask) << self.n;
        self.n += n;
        while self.n >= 8 {
            self.buf.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    pub fn put_code(&mut self, code: u32, len: u8) {
        if len == 0 {
            return;
        }
        let mut rev = 0u32;
        for i in 0..len {
            rev |= ((code >> i) & 1) << (len - 1 - i);
        }
        self.put(rev, len);
    }

    pub fn bit_len(&self) -> usize {
        self.buf.len() * 8 + self.n as usize
    }

    pub fn append_bits(&mut self, other: &BitOut) {
        for &b in &other.buf {
            self.put(b as u32, 8);
        }
        if other.n > 0 {
            self.put(other.acc, other.n);
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.buf.push(self.acc as u8);
        }
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_order_roundtrip() {
        let mut w = BitOut::new();
        w.put(0b101, 3);
        w.put(0b11, 2);
        let bytes = w.finish();
        assert_eq!(bytes, vec![0b0001_1101]);
        let mut r = BitIn::new(&bytes);
        assert_eq!(r.bits(3).unwrap(), 0b101);
        assert_eq!(r.bits(2).unwrap(), 0b11);
    }
}
