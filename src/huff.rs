use crate::error::Error;

#[derive(Clone)]
pub struct Decoder {
    counts: [usize; 16],
    symbols: Vec<u16>,
    min: [i32; 16],
    max: [i32; 16],
    index: [usize; 16],
}

impl Decoder {
    pub fn from_lengths(lengths: &[u8]) -> Result<Self, Error> {
        // Symbol indices are represented as u16 throughout the decoder.
        if lengths.len() > u16::MAX as usize + 1 {
            return Err(Error::BadHuffman);
        }
        let mut counts = [0usize; 16];
        for &l in lengths {
            if l > 15 {
                return Err(Error::BadHuffman);
            }
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut left = 1i32;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= count as i32;
            if left < 0 {
                return Err(Error::BadHuffman);
            }
        }
        let total: usize = counts[1..].iter().sum();
        let mut symbols = vec![0u16; total];
        let mut index = [0usize; 16];
        for len in 1..15 {
            index[len + 1] = index[len] + counts[len];
        }
        let mut filled = index;
        let mut min = [0i32; 16];
        let mut max = [-1i32; 16];
        let mut code = 0u32;
        for len in 1..=15 {
            code = (code + counts[len - 1] as u32) << 1;
            if counts[len] > 0 {
                min[len] = code as i32;
                max[len] = code as i32 + counts[len] as i32 - 1;
            }
        }
        for (sym, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let slot = filled[l as usize];
            symbols[slot] = sym as u16;
            filled[l as usize] += 1;
        }
        Ok(Self {
            counts,
            symbols,
            min,
            max,
            index,
        })
    }

    pub fn decode(&self, mut next: impl FnMut() -> Result<u32, Error>) -> Result<u16, Error> {
        let mut code = 0i32;
        for len in 1..=15 {
            code = (code << 1) | next()? as i32;
            if self.counts[len] > 0 && code >= self.min[len] && code <= self.max[len] {
                let idx = self.index[len] + (code - self.min[len]) as usize;
                return Ok(self.symbols[idx]);
            }
        }
        Err(Error::BadHuffman)
    }
}

/// Canonical code per symbol. The integer is what the RFC numbers; the stream
/// carries it most-significant bit first.
pub fn codes_from_lengths(lengths: &[u8]) -> Result<Vec<(u16, u8)>, Error> {
    if lengths.len() > u16::MAX as usize + 1 {
        return Err(Error::BadHuffman);
    }
    let mut counts = [0usize; 16];
    for &l in lengths {
        if l > 15 {
            return Err(Error::BadHuffman);
        }
        counts[l as usize] += 1;
    }
    counts[0] = 0;
    let mut left = 1i32;
    for &count in counts.iter().skip(1) {
        left <<= 1;
        left -= i32::from(count);
        if left < 0 {
            return Err(Error::BadHuffman);
        }
    }
    let mut next = [0u32; 16];
    let mut code = 0u32;
    for len in 1..=15 {
        code = (code + counts[len - 1] as u32) << 1;
        next[len] = code;
    }
    let mut out = vec![(0u16, 0u8); lengths.len()];
    for (sym, &l) in lengths.iter().enumerate() {
        if l == 0 {
            continue;
        }
        let c = next[l as usize];
        next[l as usize] = c + 1;
        out[sym] = (c as u16, l);
    }
    Ok(out)
}

struct Node {
    sym: Option<u16>,
    left: usize,
    right: usize,
}

fn walk(nodes: &[Node], id: usize, depth: u8, lens: &mut [u8]) -> bool {
    let n = &nodes[id];
    if let Some(sym) = n.sym {
        if depth == 0 || depth > 15 {
            return false;
        }
        lens[sym as usize] = depth;
        true
    } else if depth >= 15 {
        false
    } else {
        walk(nodes, n.left, depth + 1, lens) && walk(nodes, n.right, depth + 1, lens)
    }
}

/// Optimal lengths, or `None` when a code would exceed 15 bits.
pub fn lengths_from_freq(freq: &[u32]) -> Option<Vec<u8>> {
    // The public code representation stores symbol identifiers as u16.
    if freq.len() > u16::MAX as usize + 1 {
        return None;
    }
    let mut nodes = Vec::new();
    let mut heap = std::collections::BinaryHeap::new();
    for (sym, &f) in freq.iter().enumerate() {
        if f == 0 {
            continue;
        }
        let id = nodes.len();
        nodes.push(Node {
            sym: Some(sym as u16),
            left: usize::MAX,
            right: usize::MAX,
        });
        heap.push(std::cmp::Reverse((u64::from(f), id)));
    }
    if nodes.is_empty() {
        return None;
    }
    let mut lens = vec![0u8; freq.len()];
    if nodes.len() == 1 {
        lens[nodes[0].sym.unwrap() as usize] = 1;
        return Some(lens);
    }
    while heap.len() > 1 {
        let std::cmp::Reverse((f1, a)) = heap.pop().unwrap();
        let std::cmp::Reverse((f2, b)) = heap.pop().unwrap();
        let id = nodes.len();
        nodes.push(Node {
            sym: None,
            left: a,
            right: b,
        });
        heap.push(std::cmp::Reverse((f1 + f2, id)));
    }
    let root = heap.pop().unwrap().0 .1;
    if walk(&nodes, root, 0, &mut lens) {
        Some(lens)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::{BitIn, BitOut};
    use crate::tables::fixed_lit_lengths;

    #[test]
    fn rfc_example_codes() {
        // A..H as symbols 0..7. Lengths from RFC 1951 section 3.2.2.
        let mut lens = [0u8; 8];
        for length in lens.iter_mut().take(5) {
            *length = 3;
        }
        lens[5] = 2;
        lens[6] = 4;
        lens[7] = 4;
        let codes = codes_from_lengths(&lens).unwrap();
        assert_eq!(codes[0], (0b010, 3)); // A
        assert_eq!(codes[1], (0b011, 3)); // B
        assert_eq!(codes[2], (0b100, 3)); // C
        assert_eq!(codes[3], (0b101, 3)); // D
        assert_eq!(codes[4], (0b110, 3)); // E
        assert_eq!(codes[5], (0b00, 2)); // F
        assert_eq!(codes[6], (0b1110, 4)); // G
        assert_eq!(codes[7], (0b1111, 4)); // H
        let dec = Decoder::from_lengths(&lens).unwrap();
        let mut w = BitOut::new();
        for (code, len) in codes {
            w.put_code(u32::from(code), len);
        }
        let bytes = w.finish();
        let mut r = BitIn::new(&bytes);
        for sym in 0..8 {
            assert_eq!(dec.decode(|| r.bit()).unwrap(), sym);
        }
    }

    #[test]
    fn fixed_literal_zero() {
        let codes = codes_from_lengths(&fixed_lit_lengths()).unwrap();
        assert_eq!(codes[0], (0b0011_0000, 8));
        let mut w = BitOut::new();
        let (c, l) = codes[65];
        w.put_code(u32::from(c), l);
        w.put_code(u32::from(codes[256].0), codes[256].1);
        let bytes = w.finish();
        let dec = Decoder::from_lengths(&fixed_lit_lengths()).unwrap();
        let mut r = BitIn::new(&bytes);
        assert_eq!(dec.decode(|| r.bit()).unwrap(), 65);
        assert_eq!(dec.decode(|| r.bit()).unwrap(), 256);
    }

    #[test]
    fn oversized_symbol_tables_are_rejected_without_narrowing() {
        let lengths = vec![0u8; u16::MAX as usize + 2];
        assert!(matches!(
            Decoder::from_lengths(&lengths),
            Err(Error::BadHuffman)
        ));
        assert!(matches!(
            codes_from_lengths(&lengths),
            Err(Error::BadHuffman)
        ));
        assert!(lengths_from_freq(&vec![0u32; u16::MAX as usize + 2]).is_none());
    }

    #[test]
    fn overflowing_per_length_counts_are_rejected() {
        let lengths = vec![1u8; u16::MAX as usize + 1];
        assert!(matches!(
            Decoder::from_lengths(&lengths),
            Err(Error::BadHuffman)
        ));
        assert!(matches!(
            codes_from_lengths(&lengths),
            Err(Error::BadHuffman)
        ));
    }

    #[test]
    fn maximum_u16_symbol_index_is_preserved() {
        let mut lengths = vec![0u8; u16::MAX as usize + 1];
        lengths[u16::MAX as usize] = 1;
        let codes = codes_from_lengths(&lengths).unwrap();
        assert_eq!(codes[u16::MAX as usize], (0, 1));
        let decoder = Decoder::from_lengths(&lengths).unwrap();
        let mut bits = BitOut::new();
        bits.put_code(0, 1);
        let bytes = bits.finish();
        let mut input = BitIn::new(&bytes);
        assert_eq!(decoder.decode(|| input.bit()).unwrap(), u16::MAX);
    }

    #[test]
    fn oversubscribed_rejected() {
        let lens = [1u8, 1, 1];
        assert!(codes_from_lengths(&lens).is_err());
    }
}
