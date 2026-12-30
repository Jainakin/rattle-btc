use bitcoin_consensus_encoding::{
    decode_from_slice_unbounded_with_decoder as read, CompactSizeDecoder, CompactSizeEncoder,
    EncoderByteIter,
};

pub const BINARY: &str = "../bazel-bin/differential/psbt/psbt";
pub const BIPS: &str = include_str!("../../../vectors/psbt/bips.csv");
pub const MAGIC: &[u8] = b"psbt\xff";

pub fn field<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = read::<CompactSizeDecoder>(bytes).ok()?;
    let (data, rest) = bytes.split_at_checked(n)?;
    *bytes = rest;
    Some(data)
}

// Convert the published Base64 strings to bytes. Each was checked against its BIP hex.
pub fn fixture_bytes(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::new();
    let (mut acc, mut bits) = (0u16, 0);
    for c in text.trim_end_matches('=').bytes() {
        let digit = ALPHABET.iter().position(|&a| a == c).unwrap();
        acc = (acc << 6) | digit as u16;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    bytes
}

pub fn compact(n: u64) -> Vec<u8> {
    EncoderByteIter::new(CompactSizeEncoder::new_u64(n)).collect()
}

pub fn pair(key: &[u8], value: &[u8]) -> Vec<u8> {
    [
        &compact(key.len() as u64),
        key,
        &compact(value.len() as u64),
        value,
    ]
    .concat()
}

pub fn wire(maps: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    for map in maps {
        bytes.extend(map);
        bytes.push(0);
    }
    bytes
}

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}
