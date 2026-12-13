#![no_main]

use libfuzzer_sys::fuzz_target;

const MAX_OUTPUT: usize = 1 << 20;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_OUTPUT {
        return;
    }

    let _ = zwrap::inflate_max(data, MAX_OUTPUT);
    let _ = zwrap::zlib_decompress_max(data, MAX_OUTPUT);
    let _ = zwrap::gzip_decompress_max(data, MAX_OUTPUT);
});
