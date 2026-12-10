//! DEFLATE (RFC 1951), plus the zlib (RFC 1950) and gzip (RFC 1952) wrappers.
//!
//! One buffer in, one buffer out. There is no stream object and no preset
//! dictionary. The decoder stops at [`DEFAULT_MAX_OUTPUT`] unless a `*_max`
//! function is used.
//!
//! ```
//! let src = b"hello hello hello";
//! let wrapped = zwrap::zlib_compress(src);
//! assert_eq!(zwrap::zlib_decompress(&wrapped).unwrap(), src);
//! ```

#![forbid(unsafe_code)]

mod bits;
mod checksum;
mod deflate;
mod error;
mod huff;
mod inflate;
mod tables;

pub use error::Error;

/// Decoder output cap used by the functions that do not take one.
pub const DEFAULT_MAX_OUTPUT: usize = 32 * 1024 * 1024;

/// Raw DEFLATE. No zlib header, no gzip header.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    deflate::compress(data)
}

/// Inverse of [`deflate`].
pub fn inflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    inflate_max(data, DEFAULT_MAX_OUTPUT)
}

pub fn inflate_max(data: &[u8], max_output: usize) -> Result<Vec<u8>, Error> {
    inflate::inflate(data, max_output)
}

/// Zlib wrapper: CMF/FLG, raw DEFLATE, Adler-32.
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let raw = deflate::compress(data);
    let cmf = 0x78u8;
    let flg = zlib_flg(cmf);
    let mut out = Vec::with_capacity(raw.len() + 6);
    out.push(cmf);
    out.push(flg);
    out.extend_from_slice(&raw);
    out.extend_from_slice(&checksum::adler32(data).to_be_bytes());
    out
}

pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, Error> {
    zlib_decompress_max(data, DEFAULT_MAX_OUTPUT)
}

pub fn zlib_decompress_max(data: &[u8], max_output: usize) -> Result<Vec<u8>, Error> {
    if data.len() < 6 {
        return Err(Error::Truncated);
    }
    let cmf = data[0];
    let flg = data[1];
    if (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err(Error::BadHeader);
    }
    if cmf & 0x0f != 8 || cmf >> 4 > 7 {
        return Err(Error::BadHeader);
    }
    if flg & 0x20 != 0 {
        return Err(Error::Dictionary);
    }
    let window = 1usize << (usize::from(cmf >> 4) + 8);
    let (out, end) = inflate::inflate_until_with_window(&data[2..], max_output, window)?;
    let rest = data.len() - 2;
    if rest < end + 4 {
        return Err(Error::Truncated);
    }
    if rest != end + 4 {
        return Err(Error::BadBlock);
    }
    let mut sum = [0u8; 4];
    sum.copy_from_slice(&data[2 + end..2 + end + 4]);
    if u32::from_be_bytes(sum) != checksum::adler32(&out) {
        return Err(Error::Checksum);
    }
    Ok(out)
}

/// Gzip wrapper. No file name, mtime 0, OS byte 255.
pub fn gzip_compress(data: &[u8]) -> Vec<u8> {
    let raw = deflate::compress(data);
    let mut out = Vec::with_capacity(raw.len() + 18);
    out.extend_from_slice(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255]);
    out.extend_from_slice(&raw);
    out.extend_from_slice(&checksum::crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

pub fn gzip_decompress(data: &[u8]) -> Result<Vec<u8>, Error> {
    gzip_decompress_max(data, DEFAULT_MAX_OUTPUT)
}

pub fn gzip_decompress_max(data: &[u8], max_output: usize) -> Result<Vec<u8>, Error> {
    if data.is_empty() {
        return Err(Error::Truncated);
    }
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < data.len() {
        let part = gzip_member(&data[pos..], max_output.saturating_sub(out.len()))?;
        pos += part.consumed;
        out.extend_from_slice(&part.bytes);
    }
    Ok(out)
}

struct Member {
    bytes: Vec<u8>,
    consumed: usize,
}

fn gzip_member(data: &[u8], max_output: usize) -> Result<Member, Error> {
    if data.len() < 18 {
        return Err(Error::Truncated);
    }
    if data[0] != 0x1f || data[1] != 0x8b || data[2] != 8 {
        return Err(Error::BadHeader);
    }
    let flg = data[3];
    if flg & 0xe0 != 0 {
        return Err(Error::BadHeader);
    }
    let mut pos = 10;
    if flg & 4 != 0 {
        if data.len() - pos < 2 {
            return Err(Error::Truncated);
        }
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if data.len() - pos < xlen {
            return Err(Error::Truncated);
        }
        pos += xlen;
    }
    if flg & 8 != 0 {
        pos = skip_cstr(data, pos)?;
    }
    if flg & 16 != 0 {
        pos = skip_cstr(data, pos)?;
    }
    if flg & 2 != 0 {
        if data.len() - pos < 2 {
            return Err(Error::Truncated);
        }
        let expected = u16::from_le_bytes([data[pos], data[pos + 1]]);
        if expected != checksum::crc32(&data[..pos]) as u16 {
            return Err(Error::Checksum);
        }
        pos += 2;
    }
    let (bytes, used) = inflate::inflate_until(&data[pos..], max_output)?;
    pos += used;
    if data.len() - pos < 8 {
        return Err(Error::Truncated);
    }
    let mut crc_b = [0u8; 4];
    let mut isz_b = [0u8; 4];
    crc_b.copy_from_slice(&data[pos..pos + 4]);
    isz_b.copy_from_slice(&data[pos + 4..pos + 8]);
    pos += 8;
    if u32::from_le_bytes(crc_b) != checksum::crc32(&bytes)
        || u32::from_le_bytes(isz_b) != bytes.len() as u32
    {
        return Err(Error::Checksum);
    }
    Ok(Member {
        bytes,
        consumed: pos,
    })
}

fn skip_cstr(data: &[u8], mut pos: usize) -> Result<usize, Error> {
    while pos < data.len() {
        let b = data[pos];
        pos += 1;
        if b == 0 {
            return Ok(pos);
        }
    }
    Err(Error::Truncated)
}

fn zlib_flg(cmf: u8) -> u8 {
    // FLEVEL = 2, FDICT = 0. FCHECK makes the 16-bit header divisible by 31.
    for fcheck in 0..32u16 {
        let flg = 0x80 | fcheck as u8;
        if (u16::from(cmf) * 256 + u16::from(flg)) % 31 == 0 {
            return flg;
        }
    }
    0x9c
}

#[cfg(test)]
mod limit_tests {
    use super::*;

    #[test]
    fn output_limit_is_enforced_at_exact_boundary_for_all_wrappers() {
        let plain = b"bounded decompression across wrapper formats";
        let raw = deflate(plain);
        let zlib = zlib_compress(plain);
        let gzip = gzip_compress(plain);
        let cap = plain.len();

        assert_eq!(inflate_max(&raw, cap).unwrap(), plain);
        assert_eq!(zlib_decompress_max(&zlib, cap).unwrap(), plain);
        assert_eq!(gzip_decompress_max(&gzip, cap).unwrap(), plain);
        assert_eq!(inflate_max(&raw, cap - 1), Err(Error::TooLarge));
        assert_eq!(zlib_decompress_max(&zlib, cap - 1), Err(Error::TooLarge));
        assert_eq!(gzip_decompress_max(&gzip, cap - 1), Err(Error::TooLarge));
    }

    #[test]
    fn concatenated_gzip_members_share_one_output_budget() {
        let first = gzip_compress(b"first");
        let second = gzip_compress(b"second");
        let mut stream = first;
        stream.extend_from_slice(&second);

        assert_eq!(gzip_decompress_max(&stream, 11).unwrap(), b"firstsecond");
        assert_eq!(gzip_decompress_max(&stream, 10), Err(Error::TooLarge));
    }
}
