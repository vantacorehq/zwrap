use crate::bits::BitOut;
use crate::huff::{codes_from_lengths, lengths_from_freq};
use crate::tables::{dist_code, fixed_dist_lengths, fixed_lit_lengths, length_code, CL_ORDER};

const WINDOW: usize = 32_768;
const MAX_MATCH: usize = 258;
const MIN_MATCH: usize = 3;
const CHAIN: usize = 64;
const CHUNK: usize = 64 * 1024;

enum Tok {
    Lit(u8),
    Match { len: u16, dist: u16 },
}

pub fn compress(data: &[u8]) -> Vec<u8> {
    let huff = compress_huffman(data);
    let stored = compress_stored(data);
    if stored.len() < huff.len() {
        stored
    } else {
        huff
    }
}

fn compress_stored(data: &[u8]) -> Vec<u8> {
    let mut w = BitOut::new();
    if data.is_empty() {
        write_stored(&mut w, &[], true);
        return w.finish();
    }
    let mut i = 0;
    while i < data.len() {
        let n = (data.len() - i).min(65535);
        let last = i + n == data.len();
        write_stored(&mut w, &data[i..i + n], last);
        i += n;
    }
    w.finish()
}

fn write_stored(w: &mut BitOut, data: &[u8], final_block: bool) {
    w.put(u32::from(final_block), 1);
    w.put(0b00, 2);
    let used = w.bit_len() % 8;
    if used != 0 {
        w.put(0, (8 - used) as u8);
    }
    let len = data.len() as u32;
    w.put(len, 16);
    w.put(!len & 0xffff, 16);
    for &b in data {
        w.put(u32::from(b), 8);
    }
}

fn compress_huffman(data: &[u8]) -> Vec<u8> {
    let mut w = BitOut::new();
    if data.is_empty() {
        w.append_bits(&encode_tokens(&[], true));
        return w.finish();
    }
    let mut i = 0;
    while i < data.len() {
        let n = (data.len() - i).min(CHUNK);
        let last = i + n == data.len();
        let tokens = lz77(&data[i..i + n]);
        w.append_bits(&encode_tokens(&tokens, last));
        i += n;
    }
    w.finish()
}

fn hash3(a: u8, b: u8, c: u8) -> usize {
    let v = (u32::from(a) << 16) ^ (u32::from(b) << 8) ^ u32::from(c);
    (v.wrapping_mul(0x1e35_a7bd) >> 17) as usize & 0x7fff
}

fn match_at(data: &[u8], earlier: usize, cur: usize) -> usize {
    let max = MAX_MATCH.min(data.len() - cur);
    let mut n = 0;
    while n < max && data[earlier + n] == data[cur + n] {
        n += 1;
    }
    n
}

fn find_match(data: &[u8], i: usize, head: &[u32], prev: &[u32]) -> (usize, usize) {
    if i + MIN_MATCH > data.len() {
        return (0, 0);
    }
    let h = hash3(data[i], data[i + 1], data[i + 2]);
    let mut cur = head[h];
    let mut best_len = 0;
    let mut best_dist = 0;
    let mut guard = 0;
    while cur != 0 && guard < CHAIN {
        let pos = cur as usize - 1;
        if pos >= i {
            break;
        }
        let dist = i - pos;
        if dist > WINDOW {
            break;
        }
        let len = match_at(data, pos, i);
        if len > best_len {
            best_len = len;
            best_dist = dist;
            if len == MAX_MATCH {
                break;
            }
        }
        cur = prev[pos];
        guard += 1;
    }
    (best_len, best_dist)
}

fn insert(data: &[u8], i: usize, head: &mut [u32], prev: &mut [u32]) {
    if i + 2 < data.len() {
        let h = hash3(data[i], data[i + 1], data[i + 2]);
        prev[i] = head[h];
        head[h] = (i as u32) + 1;
    }
}

fn lz77(data: &[u8]) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut head = vec![0u32; 1 << 15];
    let mut prev = vec![0u32; data.len()];
    let mut i = 0;
    while i < data.len() {
        let (len, dist) = find_match(data, i, &head, &prev);
        insert(data, i, &mut head, &mut prev);
        if len >= MIN_MATCH {
            out.push(Tok::Match {
                len: len as u16,
                dist: dist as u16,
            });
            let end = i + len;
            i += 1;
            while i < end {
                insert(data, i, &mut head, &mut prev);
                i += 1;
            }
        } else {
            out.push(Tok::Lit(data[i]));
            i += 1;
        }
    }
    out
}

fn encode_tokens(tokens: &[Tok], final_block: bool) -> BitOut {
    let fixed = encode_fixed(tokens, final_block);
    if let Some(dynamic) = encode_dynamic(tokens, final_block) {
        if dynamic.bit_len() <= fixed.bit_len() {
            return dynamic;
        }
    }
    fixed
}

fn write_tokens(w: &mut BitOut, tokens: &[Tok], lit: &[(u16, u8)], dist: &[(u16, u8)]) {
    for t in tokens {
        match *t {
            Tok::Lit(b) => {
                let (code, len) = lit[b as usize];
                debug_assert!(len > 0);
                w.put_code(u32::from(code), len);
            }
            Tok::Match {
                len,
                dist: distance,
            } => {
                let (ls, extra, eb) = length_code(len as usize);
                let (code, clen) = lit[ls as usize];
                debug_assert!(clen > 0);
                w.put_code(u32::from(code), clen);
                if eb > 0 {
                    w.put(extra, eb);
                }
                let (ds, dextra, db) = dist_code(distance as usize);
                let (dcode, dlen) = dist[ds as usize];
                debug_assert!(dlen > 0);
                w.put_code(u32::from(dcode), dlen);
                if db > 0 {
                    w.put(dextra, db);
                }
            }
        }
    }
    let (code, len) = lit[256];
    debug_assert!(len > 0);
    w.put_code(u32::from(code), len);
}

fn encode_fixed(tokens: &[Tok], final_block: bool) -> BitOut {
    let lit = codes_from_lengths(&fixed_lit_lengths()).expect("fixed literal tree");
    let dist = codes_from_lengths(&fixed_dist_lengths()).expect("fixed distance tree");
    let mut w = BitOut::new();
    w.put(u32::from(final_block), 1);
    w.put(0b01, 2);
    write_tokens(&mut w, tokens, &lit, &dist);
    w
}

fn rle_lengths(lens: &[u8]) -> Vec<(u8, u32, u8)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lens.len() {
        let l = lens[i];
        let mut run = 1usize;
        while i + run < lens.len() && lens[i + run] == l {
            run += 1;
        }
        if l == 0 {
            let mut left = run;
            while left >= 11 {
                let n = left.min(138);
                out.push((18, (n - 11) as u32, 7));
                left -= n;
            }
            while left >= 3 {
                let n = left.min(10);
                out.push((17, (n - 3) as u32, 3));
                left -= n;
            }
            while left > 0 {
                out.push((0, 0, 0));
                left -= 1;
            }
        } else {
            out.push((l, 0, 0));
            let mut left = run - 1;
            while left >= 3 {
                let n = left.min(6);
                out.push((16, (n - 3) as u32, 2));
                left -= n;
            }
            while left > 0 {
                out.push((l, 0, 0));
                left -= 1;
            }
        }
        i += run;
    }
    out
}

fn encode_dynamic(tokens: &[Tok], final_block: bool) -> Option<BitOut> {
    let mut lit_freq = vec![0u32; 286];
    let mut dist_freq = vec![0u32; 30];
    lit_freq[256] = 1;
    for t in tokens {
        match *t {
            Tok::Lit(b) => lit_freq[b as usize] += 1,
            Tok::Match { len, dist } => {
                let (ls, _, _) = length_code(len as usize);
                let (ds, _, _) = dist_code(dist as usize);
                lit_freq[ls as usize] += 1;
                dist_freq[ds as usize] += 1;
            }
        }
    }
    if dist_freq.iter().all(|f| *f == 0) {
        dist_freq[0] = 1;
    }
    let lit_lens = lengths_from_freq(&lit_freq)?;
    let dist_lens = lengths_from_freq(&dist_freq)?;
    let mut nlit = 257;
    for i in (257..lit_lens.len()).rev() {
        if lit_lens[i] != 0 {
            nlit = i + 1;
            break;
        }
    }
    let mut ndist = 1;
    for i in (1..dist_lens.len()).rev() {
        if dist_lens[i] != 0 {
            ndist = i + 1;
            break;
        }
    }
    let mut seq = Vec::with_capacity(nlit + ndist);
    seq.extend_from_slice(&lit_lens[..nlit]);
    seq.extend_from_slice(&dist_lens[..ndist]);
    let cl_tokens = rle_lengths(&seq);
    let mut cl_freq = [0u32; 19];
    for &(sym, _, _) in &cl_tokens {
        cl_freq[sym as usize] += 1;
    }
    let cl_lens = lengths_from_freq(&cl_freq)?;
    let mut ncl = 4usize;
    for i in (4..19).rev() {
        if cl_lens[CL_ORDER[i]] != 0 {
            ncl = i + 1;
            break;
        }
    }
    let lit_codes = codes_from_lengths(&lit_lens).ok()?;
    let dist_codes = codes_from_lengths(&dist_lens).ok()?;
    let cl_codes = codes_from_lengths(&cl_lens).ok()?;

    let mut w = BitOut::new();
    w.put(u32::from(final_block), 1);
    w.put(0b10, 2);
    w.put((nlit - 257) as u32, 5);
    w.put((ndist - 1) as u32, 5);
    w.put((ncl - 4) as u32, 4);
    for i in 0..ncl {
        w.put(u32::from(cl_lens[CL_ORDER[i]]), 3);
    }
    for &(sym, extra, extra_bits) in &cl_tokens {
        let (code, len) = cl_codes[sym as usize];
        if len == 0 {
            return None;
        }
        w.put_code(u32::from(code), len);
        if extra_bits > 0 {
            w.put(extra, extra_bits);
        }
    }
    write_tokens(&mut w, tokens, &lit_codes, &dist_codes);
    Some(w)
}


#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn zlib_window_limit_rejects_long_backreferences() {
        let tokens = (0..300)
            .map(|i| Tok::Lit((i % 251) as u8))
            .chain(std::iter::once(Tok::Match { len: 3, dist: 300 }))
            .collect::<Vec<_>>();
        let raw = encode_fixed(&tokens, true).finish();
        let expected = (0..300)
            .map(|i| (i % 251) as u8)
            .chain([0, 1, 2])
            .collect::<Vec<_>>();

        assert_eq!(
            crate::inflate::inflate(&raw, expected.len()).unwrap(),
            expected
        );
        assert_eq!(
            crate::inflate::inflate_until_with_window(&raw, expected.len(), 256)
                .unwrap_err(),
            crate::error::Error::BadDistance
        );
        assert_eq!(
            crate::inflate::inflate_until_with_window(&raw, expected.len(), 512)
                .unwrap()
                .0,
            expected
        );
        let mut zlib = vec![0x08, crate::zlib_flg(0x08)];
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&crate::checksum::adler32(&expected).to_be_bytes());
        assert_eq!(
            crate::zlib_decompress(&zlib).unwrap_err(),
            crate::error::Error::BadDistance
        );
    }
}
