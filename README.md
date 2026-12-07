<p align="center">
  <img src="banner.svg" alt="zwrap — DEFLATE, zlib and gzip" width="100%">
</p>

# zwrap

**A dependency-free Rust implementation of DEFLATE with zlib and gzip wrappers.**

The crate implements the raw DEFLATE bitstream (RFC 1951), zlib framing (RFC 1950), and gzip framing (RFC 1952). No C compression library or crates.io dependency sits underneath it.

## API

```rust
let source = b"hello hello hello";

let encoded = zwrap::zlib_compress(source);
let decoded = zwrap::zlib_decompress(&encoded).unwrap();

assert_eq!(decoded, source);
```

The command-line interface reads stdin and writes stdout:

```sh
zwrap zlib < input.bin > input.bin.z
zwrap zlib -d < input.bin.z > output.bin
zwrap gzip < input.bin > input.bin.gz
zwrap gzip -d < input.bin.gz > output.bin
zwrap raw < input.bin > input.deflate
zwrap raw -d < input.deflate > output.bin
```

The CLI input/output cap is 32 MiB.

## Compression and decoding

The compressor chooses the smaller valid representation between stored blocks and LZ77 plus Huffman coding. Huffman blocks use dynamic trees when code lengths fit the 15-bit limit; otherwise the fixed trees defined by the RFC are used.

- 32 KiB DEFLATE window.
- Overlapping match copies are supported (including distance-one repetition).
- Inputs larger than 64 KiB are split into multiple blocks in one stream; matches do not reach into a previous block.
- Decoder accepts stored, fixed, and dynamic blocks.
- zlib validates CMF/FLG and Adler-32.
- gzip validates CRC-32 and ISIZE, skips extra fields, file name, comment, and header CRC, and accepts concatenated members.
- Preset dictionaries (`FDICT`) are rejected.

The decoder output is capped at 32 MiB by default. Use `zlib_decompress_max`, `gzip_decompress_max`, or `inflate_max` to supply a different explicit limit.

## Compatibility checks

Tests include streams produced by CPython's `zlib` and `gzip` at two compression levels, plus gzip members with a file name and concatenated members. The reverse direction is checked by decoding this crate's output with Python's standard library.

Compressed bytes are not expected to match another compressor byte-for-byte; DEFLATE permits multiple valid encodings of the same input.

## Build and test

Requires Rust 1.70 or later.

```bash
cargo test --locked
```

## Scope and safety

- This is not a ZIP or TAR reader.
- The API is not a streaming `Read`/`Write` adapter.
- The implementation is not concurrent.
- No speed advantage over another compressor is claimed.
- Random or incompressible input may produce a larger stream.
- Do not set an untrusted-input decompression limit to an unbounded value.

## License

See [LICENSE](LICENSE).
