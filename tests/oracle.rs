use zwrap::Error;

fn check(ok: bool) {
    if !ok {
        panic!("check failed");
    }
    CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

static CHECKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn test_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                0xedb8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn round(data: &[u8]) {
    let raw = zwrap::deflate(data);
    check(zwrap::inflate(&raw).unwrap() == data);
    let z = zwrap::zlib_compress(data);
    check(z.len() >= 2 && z[0] == 0x78);
    check((u16::from(z[0]) * 256 + u16::from(z[1])) % 31 == 0);
    check(zwrap::zlib_decompress(&z).unwrap() == data);
    let g = zwrap::gzip_compress(data);
    check(&g[..3] == b"\x1f\x8b\x08");
    check(zwrap::gzip_decompress(&g).unwrap() == data);
}

#[test]
fn self_roundtrip() {
    round(b"");
    round(b"a");
    round(b"hello hello hello hello");
    round(&vec![0u8; 1000]);
    round(&[b'a'; 200]);
    round(
        b"The quick brown fox jumps over the lazy dog.\n"
            .repeat(200)
            .as_slice(),
    );
    let bin: Vec<u8> = (0..4000).map(|i| ((i * 37 + 11) & 255) as u8).collect();
    round(&bin);
    round(b"xyz\x00\x00\x00xyzxyzxyz");
    let big = b"abc".repeat(30_000);
    let z = zwrap::zlib_compress(&big);
    check(z.len() * 4 < big.len());
    check(zwrap::zlib_decompress(&z).unwrap() == big);
    // Cross the 64KiB chunk boundary.
    let wide = b"0123456789".repeat(8_000);
    check(wide.len() > 64 * 1024);
    round(&wide);
}

#[test]
fn deterministic_payload_corpus_roundtrips_all_formats() {
    let mut state = 0xd1b5_4a32_d192_ed03u64;
    for case in 0..256usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let len = (state as usize) % 4097;
        let mut payload = Vec::with_capacity(len);
        for _ in 0..len {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            payload.push((state >> 24) as u8);
        }
        round(&payload);
        assert_eq!(
            zwrap::inflate(&zwrap::deflate(&payload)).unwrap(),
            payload,
            "raw DEFLATE case {case}"
        );
    }
}

#[test]
fn rejects() {
    let z = zwrap::zlib_compress(b"hello hello");
    let mut bad = z.clone();
    let n = bad.len();
    bad[n - 1] ^= 0xff;
    check(zwrap::zlib_decompress(&bad).unwrap_err() == Error::Checksum);
    check(zwrap::zlib_decompress(&[]).unwrap_err() == Error::Truncated);
    check(zwrap::zlib_decompress(&[0, 0, 0, 0, 0, 0]).unwrap_err() == Error::BadHeader);
    check(
        zwrap::inflate_max(&[0x01, 0x01, 0x00, 0xfe, 0xff, b'Z'], 0).unwrap_err()
            == Error::TooLarge,
    );
    check(zwrap::gzip_decompress(b"nope").unwrap_err() == Error::Truncated);
    check(zwrap::gzip_decompress(&[0u8; 20]).unwrap_err() == Error::BadHeader);
    // FDICT set, header still divisible by 31.
    let mut flg = 0u8;
    for fcheck in 0..32u16 {
        let candidate = 0x20 | fcheck as u8;
        if (0x78u16 * 256 + u16::from(candidate)) % 31 == 0 {
            flg = candidate;
            break;
        }
    }
    check(flg != 0);
    let dict = [0x78, flg, 0, 0, 0, 1];
    check(zwrap::zlib_decompress(&dict).unwrap_err() == Error::Dictionary);
}

#[test]
fn malformed_inputs_never_panic() {
    use std::panic::catch_unwind;

    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    for case in 0..2048usize {
        state ^= state << 7;
        state ^= state >> 9;
        state ^= state << 8;
        let len = (state as usize) & 0xff;
        let mut input = Vec::with_capacity(len);
        for _ in 0..len {
            state ^= state << 7;
            state ^= state >> 9;
            state ^= state << 8;
            input.push(state as u8);
        }

        let result = catch_unwind(|| {
            let _ = zwrap::inflate_max(&input, 4096);
            let _ = zwrap::zlib_decompress_max(&input, 4096);
            let _ = zwrap::gzip_decompress_max(&input, 4096);
        });
        assert!(
            result.is_ok(),
            "decoder panicked on deterministic input {case}"
        );
    }
}

#[test]
fn decompression_limits_apply_across_concatenated_gzip_members() {
    let first = zwrap::gzip_compress(b"one");
    let second = zwrap::gzip_compress(b"two");
    let mut concatenated = first;
    concatenated.extend_from_slice(&second);

    check(zwrap::gzip_decompress_max(&concatenated, 6).unwrap() == b"onetwo");
    check(zwrap::gzip_decompress_max(&concatenated, 5).unwrap_err() == Error::TooLarge);
}

#[test]
fn gzip_header_crc_is_verified() {
    let mut gzip = zwrap::gzip_compress(b"header checksum");
    gzip[3] |= 0x02;
    let header_crc = (test_crc32(&gzip[..10]) as u16).to_le_bytes();
    gzip.splice(10..10, header_crc);
    check(zwrap::gzip_decompress(&gzip).unwrap() == b"header checksum");

    gzip[10] ^= 0x01;
    check(zwrap::gzip_decompress(&gzip).unwrap_err() == Error::Checksum);
}

#[test]
fn python_fixtures() {
    const NAMES: &[&str] = &["empty", "a", "hello", "overlap", "text", "bin", "gap"];
    for name in NAMES {
        let plain = std::fs::read(format!("tests/fixtures/{name}.plain")).unwrap();
        let raw = std::fs::read(format!("tests/fixtures/{name}.raw")).unwrap();
        let zlib9 = std::fs::read(format!("tests/fixtures/{name}.zlib9")).unwrap();
        let zlib1 = std::fs::read(format!("tests/fixtures/{name}.zlib1")).unwrap();
        let gz = std::fs::read(format!("tests/fixtures/{name}.gz")).unwrap();
        assert_eq!(zwrap::inflate(&raw).unwrap(), plain, "raw fixture {name}");
        assert_eq!(
            zwrap::zlib_decompress(&zlib9).unwrap(),
            plain,
            "zlib level-9 fixture {name}"
        );
        assert_eq!(
            zwrap::zlib_decompress(&zlib1).unwrap(),
            plain,
            "zlib level-1 fixture {name}"
        );
        assert_eq!(
            zwrap::gzip_decompress(&gz).unwrap(),
            plain,
            "gzip fixture {name}"
        );
    }
    let plain = std::fs::read("tests/fixtures/hello.plain").unwrap();
    let named = std::fs::read("tests/fixtures/hello.name.gz").unwrap();
    check(zwrap::gzip_decompress(&named).unwrap() == plain);
    let cat = std::fs::read("tests/fixtures/hello.cat.gz").unwrap();
    check(zwrap::gzip_decompress(&cat).unwrap() == b"onetwo");
}
