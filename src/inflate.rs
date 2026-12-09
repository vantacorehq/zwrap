use crate::bits::BitIn;
use crate::error::Error;
use crate::huff::Decoder;
use crate::tables::{
    fixed_dist_lengths, fixed_lit_lengths, CL_ORDER, DIST_BASE, DIST_EXTRA, LEN_BASE, LEN_EXTRA,
};

pub fn inflate(data: &[u8], max_output: usize) -> Result<Vec<u8>, Error> {
    let (out, end) = inflate_until(data, max_output)?;
    if end != data.len() {
        return Err(Error::BadBlock);
    }
    Ok(out)
}

/// Decode one raw DEFLATE stream. The `usize` is the number of bytes consumed,
/// including the padding bits in the last byte. Bytes after that are left for
/// the wrapper (Adler-32, CRC, or the next gzip member).
pub fn inflate_until(data: &[u8], max_output: usize) -> Result<(Vec<u8>, usize), Error> {
    inflate_until_with_window(data, max_output, 32_768)
}

/// Decode raw DEFLATE while enforcing the wrapper's advertised history window.
pub fn inflate_until_with_window(
    data: &[u8],
    max_output: usize,
    max_distance: usize,
) -> Result<(Vec<u8>, usize), Error> {
    let mut bits = BitIn::new(data);
    let out = inflate_blocks(&mut bits, max_output, max_distance)?;
    bits.align();
    let end = bits.byte_pos();
    if end > data.len() {
        return Err(Error::Truncated);
    }
    Ok((out, end))
}

fn inflate_blocks(
    bits: &mut BitIn<'_>,
    max_output: usize,
    max_distance: usize,
) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    loop {
        let bfinal = bits.bit()?;
        match bits.bits(2)? {
            0 => stored(bits, &mut out, max_output)?,
            1 => {
                let lit = Decoder::from_lengths(&fixed_lit_lengths())?;
                let dist = Decoder::from_lengths(&fixed_dist_lengths())?;
                coded(bits, &lit, &dist, &mut out, max_output, max_distance)?;
            }
            2 => dynamic(bits, &mut out, max_output, max_distance)?,
            _ => return Err(Error::BadBlock),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

fn fits(out_len: usize, add: usize, max_output: usize) -> Result<(), Error> {
    if add > max_output.saturating_sub(out_len) {
        Err(Error::TooLarge)
    } else {
        Ok(())
    }
}

fn stored(bits: &mut BitIn<'_>, out: &mut Vec<u8>, max_output: usize) -> Result<(), Error> {
    bits.align();
    let len = bits.bits(16)? as usize;
    let nlen = bits.bits(16)? as usize;
    if nlen != (!len & 0xffff) {
        return Err(Error::BadLength);
    }
    fits(out.len(), len, max_output)?;
    for _ in 0..len {
        out.push(bits.bits(8)? as u8);
    }
    Ok(())
}

fn coded(
    bits: &mut BitIn<'_>,
    lit: &Decoder,
    dist: &Decoder,
    out: &mut Vec<u8>,
    max_output: usize,
    max_distance: usize,
) -> Result<(), Error> {
    loop {
        let sym = lit.decode(|| bits.bit())?;
        if sym < 256 {
            fits(out.len(), 1, max_output)?;
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else if (257..=285).contains(&sym) {
            let idx = (sym - 257) as usize;
            let extra = bits.bits(u32::from(LEN_EXTRA[idx]))?;
            let len = LEN_BASE[idx] as usize + extra as usize;
            if !(3..=258).contains(&len) {
                return Err(Error::BadLength);
            }
            let dsym = dist.decode(|| bits.bit())? as usize;
            if dsym >= DIST_BASE.len() {
                return Err(Error::BadDistance);
            }
            let dextra = bits.bits(u32::from(DIST_EXTRA[dsym]))?;
            let distance = DIST_BASE[dsym] as usize + dextra as usize;
            if distance == 0 || distance > out.len() || distance > max_distance {
                return Err(Error::BadDistance);
            }
            fits(out.len(), len, max_output)?;
            for _ in 0..len {
                let b = out[out.len() - distance];
                out.push(b);
            }
        } else {
            return Err(Error::BadBlock);
        }
    }
}

fn dynamic(
    bits: &mut BitIn<'_>,
    out: &mut Vec<u8>,
    max_output: usize,
    max_distance: usize,
) -> Result<(), Error> {
    let nlit = bits.bits(5)? as usize + 257;
    let ndist = bits.bits(5)? as usize + 1;
    let nclen = bits.bits(4)? as usize + 4;
    if nlit > 286 || ndist > 32 || nclen > 19 {
        return Err(Error::BadBlock);
    }
    let mut cl_lens = [0u8; 19];
    for i in 0..nclen {
        cl_lens[CL_ORDER[i]] = bits.bits(3)? as u8;
    }
    let cl = Decoder::from_lengths(&cl_lens)?;
    let mut lens = vec![0u8; nlit + ndist];
    let mut i = 0;
    while i < lens.len() {
        match cl.decode(|| bits.bit())? {
            sym @ 0..=15 => {
                lens[i] = sym as u8;
                i += 1;
            }
            16 => {
                if i == 0 {
                    return Err(Error::BadHuffman);
                }
                let n = bits.bits(2)? as usize + 3;
                if i + n > lens.len() {
                    return Err(Error::BadHuffman);
                }
                let prev = lens[i - 1];
                for _ in 0..n {
                    lens[i] = prev;
                    i += 1;
                }
            }
            17 => {
                let n = bits.bits(3)? as usize + 3;
                if i + n > lens.len() {
                    return Err(Error::BadHuffman);
                }
                i += n;
            }
            18 => {
                let n = bits.bits(7)? as usize + 11;
                if i + n > lens.len() {
                    return Err(Error::BadHuffman);
                }
                i += n;
            }
            _ => return Err(Error::BadHuffman),
        }
    }
    let (lit, dist) = dynamic_decoders(&lens, nlit, ndist)?;
    coded(bits, &lit, &dist, out, max_output, max_distance)
}

fn dynamic_decoders(lens: &[u8], nlit: usize, ndist: usize) -> Result<(Decoder, Decoder), Error> {
    // RFC 1951 requires the end-of-block symbol in every literal/length tree.
    // Without it, a malformed stream can never terminate its compressed block.
    if lens.get(256).copied().unwrap_or(0) == 0 {
        return Err(Error::BadHuffman);
    }
    let distance_lengths = lens
        .get(nlit..nlit.saturating_add(ndist))
        .ok_or(Error::BadHuffman)?;
    if distance_lengths.iter().all(|&length| length == 0) {
        return Err(Error::BadHuffman);
    }
    let lit = Decoder::from_lengths(&lens[..nlit])?;
    let dist = Decoder::from_lengths(&lens[nlit..nlit + ndist])?;
    Ok((lit, dist))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_tree_requires_end_of_block_symbol() {
        let mut lengths = vec![0u8; 257 + 1];
        lengths[65] = 1;
        lengths[257] = 1;
        assert!(matches!(
            dynamic_decoders(&lengths, 257, 1),
            Err(Error::BadHuffman)
        ));

        lengths[256] = 1;
        assert!(dynamic_decoders(&lengths, 257, 1).is_ok());
    }

    #[test]
    fn dynamic_tree_requires_at_least_one_distance_code() {
        let mut lengths = vec![0u8; 258];
        lengths[256] = 1;
        assert!(matches!(
            dynamic_decoders(&lengths, 257, 1),
            Err(Error::BadHuffman)
        ));

        lengths[257] = 1;
        assert!(dynamic_decoders(&lengths, 257, 1).is_ok());
    }

    #[test]
    fn stored_byte() {
        // BFINAL=1, BTYPE=00, LEN=1, NLEN=~1, data='A'.
        let raw = [0x01, 0x01, 0x00, 0xfe, 0xff, b'A'];
        assert_eq!(inflate(&raw, 16).unwrap(), b"A");
    }

    #[test]
    fn stored_bad_nlen() {
        let raw = [0x01, 0x01, 0x00, 0x00, 0x00, b'A'];
        assert_eq!(inflate(&raw, 16).unwrap_err(), Error::BadLength);
    }

    #[test]
    fn stored_cap() {
        let raw = [0x01, 0x01, 0x00, 0xfe, 0xff, b'A'];
        assert_eq!(inflate(&raw, 0).unwrap_err(), Error::TooLarge);
    }
}
