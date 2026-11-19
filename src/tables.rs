/// Length bases for symbols 257..=285. RFC 1951.
pub const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

pub const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

pub const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

pub const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

pub const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

pub fn fixed_lit_lengths() -> [u8; 288] {
    let mut l = [0u8; 288];
    let mut i = 0;
    while i <= 143 {
        l[i] = 8;
        i += 1;
    }
    while i <= 255 {
        l[i] = 9;
        i += 1;
    }
    while i <= 279 {
        l[i] = 7;
        i += 1;
    }
    while i <= 287 {
        l[i] = 8;
        i += 1;
    }
    l
}

pub fn fixed_dist_lengths() -> [u8; 32] {
    [5u8; 32]
}

pub fn length_code(len: usize) -> (u16, u32, u8) {
    let mut i = 0;
    while i + 1 < LEN_BASE.len() && (LEN_BASE[i + 1] as usize) <= len {
        i += 1;
    }
    let extra = (len - LEN_BASE[i] as usize) as u32;
    ((257 + i) as u16, extra, LEN_EXTRA[i])
}

pub fn dist_code(dist: usize) -> (u16, u32, u8) {
    let mut i = 0;
    while i + 1 < DIST_BASE.len() && (DIST_BASE[i + 1] as usize) <= dist {
        i += 1;
    }
    let extra = (dist - DIST_BASE[i] as usize) as u32;
    (i as u16, extra, DIST_EXTRA[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        assert_eq!(length_code(3).0, 257);
        assert_eq!(length_code(10), (264, 0, 0));
        assert_eq!(length_code(11), (265, 0, 1));
        assert_eq!(length_code(12), (265, 1, 1));
        assert_eq!(length_code(258).0, 285);
        assert_eq!(length_code(257), (284, 30, 5));
        assert_eq!(dist_code(1), (0, 0, 0));
        assert_eq!(dist_code(4), (3, 0, 0));
        assert_eq!(dist_code(5), (4, 0, 1));
        assert_eq!(dist_code(32768), (29, 8191, 13));
    }
}
