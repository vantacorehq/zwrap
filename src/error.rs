use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Truncated,
    BadHeader,
    BadBlock,
    BadHuffman,
    BadDistance,
    BadLength,
    Checksum,
    TooLarge,
    Dictionary,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::Truncated => "truncated stream",
            Error::BadHeader => "bad wrapper header",
            Error::BadBlock => "bad deflate block",
            Error::BadHuffman => "bad huffman code",
            Error::BadDistance => "distance out of range",
            Error::BadLength => "stored length mismatch",
            Error::Checksum => "checksum mismatch",
            Error::TooLarge => "output exceeds the limit",
            Error::Dictionary => "preset dictionary is not supported",
        })
    }
}

impl std::error::Error for Error {}
