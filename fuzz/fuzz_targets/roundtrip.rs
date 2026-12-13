#![no_main]

use libfuzzer_sys::fuzz_target;

const MAX_INPUT: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_INPUT {
        return;
    }

    let raw = zwrap::deflate(data);
    assert_eq!(zwrap::inflate_max(&raw, MAX_INPUT).unwrap(), data);

    let zlib = zwrap::zlib_compress(data);
    assert_eq!(zwrap::zlib_decompress_max(&zlib, MAX_INPUT).unwrap(), data);

    let gzip = zwrap::gzip_compress(data);
    assert_eq!(zwrap::gzip_decompress_max(&gzip, MAX_INPUT).unwrap(), data);
});
