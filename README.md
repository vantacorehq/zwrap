![zwrap](banner.svg)

# zwrap

DEFLATE, in Rust, with the two wrappers that actually carry it.

Raw blocks are RFC 1951. The zlib wrapper is RFC 1950 (CMF/FLG and Adler-32). The gzip wrapper is RFC 1952 (header, CRC-32, isize, and a second member if one follows). There is no C library under this and no crates.io dependency.

```rust
let src = b"hello hello hello";
let wrapped = zwrap::zlib_compress(src);
assert_eq!(zwrap::zlib_decompress(&wrapped).unwrap(), src);
```

The command line reads stdin and writes stdout. The cap is 32 MiB either way.

```
zwrap zlib < file > file.z
zwrap zlib -d < file.z > file
zwrap gzip [-d]
zwrap raw [-d]
```

## Build

Rust 1.70 or later. C++ is not involved.

```
cargo test --locked
```

## What the bytes go through

The compressor picks the smaller of two valid streams: stored blocks, or LZ77 plus Huffman. Huffman blocks are dynamic when the code lengths fit in 15 bits, otherwise the fixed trees from the RFC. A match copies overlapping bytes (`dist = 1` repeats a byte). The window is 32 KiB. Input larger than 64 KiB is several blocks in one stream; a match does not reach into the previous block.

The decoder accepts stored, fixed, and dynamic blocks. Gzip extra fields, a file name, a comment, and a header CRC are skipped. A preset dictionary (`FDICT`) is rejected. Output stops at 32 MiB unless `zlib_decompress_max`, `gzip_decompress_max`, or `inflate_max` is called with another limit.

Tests include streams written by CPython's `zlib` and `gzip`, at two compression levels, plus a gzip member that carries a file name and two members stuck together. The other direction was checked here by feeding this crate's output back into that same Python. The files are not byte-identical to zlib's and they are not supposed to be.

## What this is not

Not a zip reader. Not a tar tool. Not a streaming `Read`/`Write` object. Not concurrent. Not a claim about speed. Random input can get larger. Do not point `*_max` at an untrusted buffer with a huge cap.
