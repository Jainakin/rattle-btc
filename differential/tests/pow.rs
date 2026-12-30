mod common;

const BINARY: &str = "../bazel-bin/differential/pow/pow";

// Core's full, big-endian powLimit values, including the low bits lost by GetCompact.
const LIMITS: [&str; 4] = [
    "00000000ffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "00000000ffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "00000377ae000000000000000000000000000000000000000000000000000000",
    "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
];

// Assign each base-256 digit its position in a big-endian 256-bit integer.
// Reject nonzero digits to the left. Discard fractional digits to the right.
fn target(bits: u32, network: u8) -> Option<[u8; 32]> {
    let [exponent, high, middle, low] = bits.to_be_bytes();
    if high & 0x80 != 0 {
        return None;
    }
    let mut value = [0; 32];
    for (offset, byte) in [high, middle, low].into_iter().enumerate() {
        let index = 32 + offset as i16 - i16::from(exponent);
        if index < 0 && byte != 0 {
            return None;
        }
        if (0..32).contains(&index) {
            value[index as usize] = byte;
        }
    }
    let hex = LIMITS.get(usize::from(network))?;
    let limit = std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap());
    (value != [0; 32] && value <= limit).then_some(value)
}

fn compare(network: u8, bits: u32, mut hash: [u8; 32]) {
    let expected = target(bits, network).map(|bound| {
        let mut bytes: Vec<_> = bound.iter().copied().rev().collect();
        bytes.push(u8::from(hash <= bound));
        bytes
    });
    hash.reverse();
    let input = [&bits.to_le_bytes()[..], &hash].concat();
    common::compare(BINARY, network, &input, expected.as_deref());
}

#[test]
fn core_setcompact_examples() {
    // arith_uint256_tests.cpp, bignum_SetCompact. DeriveTarget rejects negative
    // and zero values even where SetCompact returns a magnitude.
    for (bits, value) in [
        (0x01123456, 0x12u32),
        (0x02123456, 0x1234),
        (0x03123456, 0x123456),
        (0x04123456, 0x12345600),
        (0x05009234, 0x92340000),
    ] {
        let mut bytes = [0; 32];
        bytes[28..].copy_from_slice(&value.to_be_bytes());
        assert_eq!(target(bits, 0), Some(bytes));
        compare(0, bits, bytes);
    }
    for bits in [
        0, 0x00123456, 0x01003456, 0x02000056, 0x03000000, 0x04000000, 0x01803456, 0x01fedcba,
        0x04923456, 0xff123456,
    ] {
        assert_eq!(target(bits, 3), None);
        compare(3, bits, [0; 32]);
    }
}

#[test]
fn network_limits_and_hash_order() {
    for (network, bits) in [
        (0, 0x1d00ffff),
        (1, 0x1d00ffff),
        (2, 0x1e0377ae),
        (3, 0x207fffff),
    ] {
        let equal = target(bits, network).unwrap();
        compare(network, bits, equal);
        let mut above = equal;
        above[31] = 1;
        compare(network, bits, above);
        let mut below = equal;
        let last = below.iter().rposition(|&b| b != 0).unwrap();
        below[last] -= 1;
        below[last + 1..].fill(0xff);
        compare(network, bits, below);
        for candidate in [0x1d010000, 0x1e0377ae, 0x1e0377af, 0x207fffff, 0x21008000] {
            compare(network, candidate, [0; 32]);
        }
    }
}

#[test]
fn exponent_sign_and_overflow() {
    for exponent in 0..=255 {
        compare(3, exponent << 24 | 0x123456, [0; 32]);
    }
    // At exponents 33 and 34 a leading zero can still fit. Include encodings
    // that a wrapping decoder would truncate to a valid nonzero target.
    for exponent in [0, 1, 2, 3, 32, 33, 34, 35] {
        for word in [
            0, 1, 0x7f, 0x80, 0xff, 0x100, 0x101, 0x7fff, 0x8000, 0xffff, 0x10000, 0x10001,
            0x7fffff, 0x800000, 0x810000, 0xffffff,
        ] {
            compare(3, exponent << 24 | word, [0; 32]);
        }
    }
}

#[test]
fn request_length_and_network() {
    let valid = [&0x1d00ffffu32.to_le_bytes()[..], &[0; 32]].concat();
    common::compare(BINARY, 0, &valid[..35], None);
    common::compare(BINARY, 0, &[&valid[..], &[0]].concat(), None);
    common::compare(BINARY, 4, &valid, None);
}
