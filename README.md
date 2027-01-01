# zwrap

[![CI](https://github.com/vantacorehq/zwrap/actions/workflows/ci.yml/badge.svg)](https://github.com/vantacorehq/zwrap/actions/workflows/ci.yml) ![Rust 1.70+](https://img.shields.io/badge/Rust-1.70%2B-DEA584?logo=rust&logoColor=white) ![License: MIT](https://img.shields.io/badge/License-MIT-8A7BDA)

<p align="center">
  <img src="docs/architecture.svg" alt="DEFLATE wrapper pipeline" width="100%">
</p>
A dependency-free Rust implementation of DEFLATE, zlib, and gzip.

The crate implements raw DEFLATE (RFC 1951), zlib framing (RFC 1950), and gzip framing (RFC 1952) without a C compression library or crates.io runtime dependency.

## Library API

```rust
let source = b"hello hello hello";

let encoded = zwrap::zlib_compress(source);
let decoded = zwrap::zlib_decompress(&encoded)?;

assert_eq!(decoded, source);
# Ok::<(), zwrap::Error>(())
```

The decoder accepts stored, fixed-Huffman, and dynamic-Huffman DEFLATE blocks. The compressor compares stored blocks with LZ77/Huffman output and chooses the smaller valid representation.

## Command-line interface

The CLI reads standard input and writes standard output:

```sh
zwrap zlib < input.bin > input.bin.z
zwrap zlib -d < input.bin.z > output.bin
zwrap gzip < input.bin > input.bin.gz
zwrap gzip -d < input.bin.gz > output.bin
zwrap raw < input.bin > input.deflate
zwrap raw -d < input.deflate > output.bin
```

The CLI input and output cap is 32 MiB.

## Format behavior

- 32 KiB DEFLATE window.
- Overlapping LZ77 copies are supported, including distance-one repetition.
- Inputs larger than 64 KiB are split into multiple blocks; matches do not reach into a previous block.
- zlib validates CMF/FLG and Adler-32.
- gzip validates CRC-32 and ISIZE, skips extra fields, file name, comment, and header CRC, and accepts concatenated members.
- Preset dictionaries (`FDICT`) are rejected.
- Decoder output is capped at 32 MiB by default. Use `zlib_decompress_max`, `gzip_decompress_max`, or `inflate_max` to set an explicit limit.

## Parser fuzzing

Two libFuzzer targets exercise untrusted-input handling and compressor round trips:

- `decompress` feeds arbitrary bounded byte streams to the raw DEFLATE, zlib, and gzip decoders. Panics and sanitizer findings become fuzz failures.
- `roundtrip` generates bounded payloads and checks all three encoder/decoder pairs preserve every byte.

Install `cargo-fuzz`, then run:

```sh
cargo fuzz run decompress
cargo fuzz run roundtrip
```

CI formats and compiles both fuzz targets on every change. Fuzzing campaigns are run locally or by a dedicated fuzzing service.

## Compatibility

Tests include streams produced by CPython's `zlib` and `gzip` modules at multiple compression levels. The reverse direction decodes this crate's output with Python's standard library.

Compressed bytes are not expected to match another compressor byte-for-byte; DEFLATE permits multiple valid encodings of the same input.

## Build and test

Requires Rust 1.70 or later.

```bash
cargo test --locked
```

## Scope

- This is not a ZIP or TAR reader.
- The API is not a streaming `Read`/`Write` adapter.
- The implementation is not concurrent.
- No speed advantage over another compressor is claimed.
- Random or incompressible input may produce a larger stream.
- Do not use an unbounded decompression limit for untrusted input.

## License

See [LICENSE](LICENSE).
