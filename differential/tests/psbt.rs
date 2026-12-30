mod common;

use std::collections::BTreeSet;

use bitcoin_consensus_encoding::{
    decode_from_slice_unbounded_with_decoder as read, CompactSizeDecoder, CompactSizeEncoder,
    CompactSizeU64Decoder, EncoderByteIter,
};

const BINARY: &str = "../bazel-bin/differential/psbt/psbt";
const BIPS: &str = include_str!("../../vectors/psbt/bips.csv");
const MAGIC: &[u8] = b"psbt\xff";

fn field<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = read::<CompactSizeDecoder>(bytes).ok()?;
    let (data, rest) = bytes.split_at_checked(n)?;
    *bytes = rest;
    Some(data)
}

// Check the wire grammar independently. The BIPs supply the typed-field verdicts.
fn framing(bytes: &[u8], map_count: usize) -> Option<()> {
    let mut rest = bytes.strip_prefix(MAGIC)?;
    for _ in 0..map_count {
        let mut keys = BTreeSet::new();
        loop {
            let key = field(&mut rest)?;
            if key.is_empty() {
                break;
            }
            if !keys.insert(key) {
                return None;
            }
            let mut data = key;
            if read::<CompactSizeU64Decoder>(&mut data).ok()? == 0xfc {
                field(&mut data)?;
                read::<CompactSizeU64Decoder>(&mut data).ok()?;
            }
            field(&mut rest)?;
        }
    }
    rest.is_empty().then_some(())
}

fn accept(bytes: &[u8], info: [u32; 3]) {
    let [_, inputs, outputs] = info;
    framing(bytes, (1 + inputs + outputs) as usize).expect("valid PSBT framing");
    common::compare(BINARY, b'B', bytes, Some(bytes));
    common::compare(
        BINARY,
        b'I',
        bytes,
        Some(&info.map(u32::to_le_bytes).concat()),
    );
}

fn reject(bytes: &[u8]) {
    common::compare(BINARY, b'B', bytes, None);
}

fn reject_framing(bytes: &[u8], maps: usize) {
    assert!(framing(bytes, maps).is_none());
    reject(bytes);
}

// Convert the published Base64 strings to bytes. Each was checked against its BIP hex.
fn fixture_bytes(text: &str) -> Vec<u8> {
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

#[test]
fn bip174_and_bip370_binary_and_base64() {
    let mut totals = [0; 2];
    for row in BIPS.lines().skip(1) {
        let [bip, line, case, v, i, o, text]: [&str; 7] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        println!("BIP{bip} line {line} ({case})");
        let bytes = fixture_bytes(text);
        totals[usize::from(case == "invalid")] += 1;
        if case == "invalid" {
            reject(&bytes);
            common::compare(BINARY, b'D', text.as_bytes(), None);
            common::compare(BINARY, b'E', &bytes, None);
            common::compare(BINARY, b'I', &bytes, None);
        } else {
            accept(&bytes, [v, i, o].map(|s| s.parse().unwrap()));
            common::compare(BINARY, b'D', text.as_bytes(), Some(&bytes));
            common::compare(BINARY, b'E', &bytes, Some(text.as_bytes()));
        }
    }
    assert_eq!(totals, [51, 44]);
}

fn compact(n: u64) -> Vec<u8> {
    EncoderByteIter::new(CompactSizeEncoder::new_u64(n)).collect()
}

fn pair(key: &[u8], value: &[u8]) -> Vec<u8> {
    [
        &compact(key.len() as u64),
        key,
        &compact(value.len() as u64),
        value,
    ]
    .concat()
}

fn v2_global(version: u32, inputs: &[u8], outputs: &[u8]) -> Vec<u8> {
    [
        pair(&[0xfb], &version.to_le_bytes()),
        pair(&[5], outputs),
        pair(&[4], inputs),
        pair(&[2], &2i32.to_le_bytes()),
    ]
    .concat()
}

fn maps(version: u32, inputs: u32, outputs: u32) -> Vec<Vec<u8>> {
    let mut maps = vec![vec![]; (1 + inputs + outputs) as usize];
    if version == 0 {
        maps[0].extend(pair(&[0xfb], &version.to_le_bytes()));
        let mut tx = 2i32.to_le_bytes().to_vec();
        tx.extend(compact(inputs.into()));
        for i in 0..inputs {
            tx.extend([0x81; 32]);
            tx.extend(i.to_le_bytes());
            tx.extend([0; 5]); // Empty scriptSig and sequence zero.
        }
        tx.extend(compact(outputs.into()));
        for _ in 0..outputs {
            tx.extend([0; 9]); // Zero satoshis and empty scriptPubKey.
        }
        tx.extend([0; 4]);
        maps[0].extend(pair(&[0], &tx));
    } else {
        maps[0] = v2_global(version, &compact(inputs.into()), &compact(outputs.into()));
        for i in 0..inputs {
            let input = &mut maps[1 + i as usize];
            input.extend(pair(&[0x0f], &i.to_le_bytes()));
            input.extend(pair(&[0x0e], &[0x81; 32]));
        }
        for output in &mut maps[1 + inputs as usize..] {
            output.extend(pair(&[4], &[]));
            output.extend(pair(&[3], &[0; 8]));
        }
    }
    maps
}

fn wire(maps: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    for map in maps {
        bytes.extend(map);
        bytes.push(0);
    }
    bytes
}

#[test]
fn counts_magic_truncation_and_exhaustion() {
    for version in [0, 2] {
        for (inputs, outputs) in [(0, 0), (0, 1), (1, 0), (252, 253), (253, 252)] {
            let raw = wire(&maps(version, inputs, outputs));
            accept(&raw, [version, inputs, outputs]);
        }
        let mut raw = wire(&maps(version, 1, 1));
        accept(&raw, [version, 1, 1]);
        for i in 0..MAGIC.len() {
            raw[i] ^= 1;
            reject_framing(&raw, 3);
            raw[i] ^= 1;
        }
        for end in 0..raw.len() {
            reject_framing(&raw[..end], 3);
        }
        raw.push(0);
        reject_framing(&raw, 3);
    }
}

fn reject_in_each_map(valid: &[Vec<u8>], invalid: &[u8]) {
    for scope in 0..valid.len() {
        let mut bad = valid.to_vec();
        bad[scope].extend(invalid);
        reject_framing(&wire(&bad), valid.len());
    }
}

#[test]
fn nonadjacent_duplicate_keys_are_local_to_each_map() {
    for version in [0, 2] {
        let mut valid = maps(version, 1, 1);
        let unknown = [0xf0, 0xff];
        let proprietary = [0xfc, 1, b'x', 3, 0];
        for map in &mut valid {
            map.extend(pair(&unknown, &[1]));
            map.extend(pair(&proprietary, &[]));
            map.extend(pair(&[0xf0], &[1]));
            map.extend(pair(&[0xfc, 1, b'x', 3, 1], &[2]));
        }
        accept(&wire(&valid), [version, 1, 1]);
        for key in [unknown.as_slice(), &proprietary] {
            for value in [&[1][..], &[]] {
                reject_in_each_map(&valid, &pair(key, value));
            }
        }
    }
}

#[test]
fn compact_size_lengths() {
    for size in [1, 252, 253, 65535, 65536] {
        let mut valid = maps(0, 1, 1);
        valid[0].extend(pair(&vec![0xf0; size], &vec![0x5a; size]));
        let mut proprietary = vec![0xfc];
        proprietary.extend(compact(size as u64));
        proprietary.extend(vec![b'x'; size]);
        proprietary.push(0);
        valid[1].extend(pair(&proprietary, &[]));
        accept(&wire(&valid), [0, 1, 1]);
    }
}

// Use the same integer as an unknown type and as a proprietary subtype.
fn keys(number: &[u8]) -> [Vec<u8>; 2] {
    [number.to_vec(), [&[0xfc, 0][..], number].concat()]
}

#[test]
fn type_and_subtype_are_integers_independent_of_length_limits() {
    for version in [0, 2] {
        let empty = maps(version, 1, 1);
        let mut valid = empty.clone();
        for n in [
            253,
            65535,
            65536,
            33_554_432,
            33_554_433,
            u32::MAX as u64,
            1 << 32,
            u64::MAX,
        ] {
            for key in keys(&compact(n)) {
                for map in &mut valid {
                    map.extend(pair(&key, &[0xff, 0]));
                }
            }
        }
        accept(&wire(&valid), [version, 1, 1]);
        for n in [33_554_432, 33_554_433, u64::MAX] {
            let mut encoded = compact(n);
            for key in keys(&encoded) {
                reject_in_each_map(&valid, &pair(&key, &[]));
            }
            encoded.pop();
            for key in keys(&encoded) {
                reject_in_each_map(&empty, &pair(&key, &[]));
            }
            if n <= u32::MAX as u64 {
                let overlong = [&[0xff][..], &n.to_le_bytes()].concat();
                for key in keys(&overlong) {
                    reject_in_each_map(&empty, &pair(&key, &[]));
                }
            }
        }
    }
}

#[test]
fn malformed_lengths_types_and_proprietary_keys() {
    for invalid in [
        vec![0xfd, 0, 0], // Nonminimal map terminator.
        vec![0xfd, 1, 0, 0xf0, 0],
        vec![1, 0xf0, 0xfe, 1, 0, 0, 0, 7],
        vec![0xfe, 1, 0, 0, 2],
        vec![0xff; 9],
        vec![1, 0xf0, 0xfe, 1, 0, 0, 2],
        pair(&[0xfd], &[]),
        pair(&[0xfd, 0xf0, 0], &[]),
        pair(&[0xfc], &[]),
        pair(&[0xfc, 0], &[]),
        pair(&[0xfc, 2, 1], &[]),
        pair(&[0xfc, 0xfd, 1, 0, 1, 2], &[]),
        pair(&[0xfc, 0, 0xfd, 1], &[]),
        pair(&[0xfc, 0, 0xfd, 1, 0], &[]),
    ] {
        for version in [0, 2] {
            reject_in_each_map(&maps(version, 1, 1), &invalid);
        }
    }
}

#[test]
fn version_count_and_locktime_fields() {
    let mut bad = maps(2, 1, 1);
    let required = [
        pair(&[2], &2i32.to_le_bytes()),
        pair(&[4], &[1]),
        pair(&[5], &[1]),
    ]
    .concat();
    for version in [
        vec![],
        pair(&[0xfb], &[2]),
        pair(&[0xfb, 0], &2u32.to_le_bytes()),
    ] {
        bad[0] = [version.as_slice(), &required].concat();
        reject(&wire(&bad));
    }
    for version in [1, 3, u32::MAX] {
        bad[0] = v2_global(version, &[1], &[1]);
        reject(&wire(&bad));
    }
    for count in [
        &[][..],
        &[0],
        &[2],
        &[1, 0],
        &[0xfd, 1],
        &[0xfd, 1, 0],
        &[0xff; 9],
    ] {
        bad[0] = v2_global(2, count, &[1]);
        reject(&wire(&bad));
        bad[0] = v2_global(2, &[1], count);
        reject(&wire(&bad));
    }
    for (kind, value) in [(0x11, 500_000_000u32), (0x12, 499_999_999), (0x12, 1)] {
        let mut valid = maps(2, 1, 1);
        valid[1].extend(pair(&[kind], &value.to_le_bytes()));
        accept(&wire(&valid), [2, 1, 1]);
    }
    for (scope, kind, width) in [(0, 3, 4), (0, 6, 1), (1, 3, 4), (1, 0x10, 4)] {
        let mut valid = maps(2, 1, 1);
        valid[scope].extend(pair(&[kind], &vec![1; width]));
        accept(&wire(&valid), [2, 1, 1]);
        for len in [width - 1, width + 1] {
            let mut bad = maps(2, 1, 1);
            bad[scope].extend(pair(&[kind], &vec![1; len]));
            reject(&wire(&bad));
        }
    }
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn input_preimages_must_match_the_full_digest() {
    let digests = include_str!("../../vectors/hashes/digests.csv");
    for (kind, name) in [
        (0x0a, "ripemd160"),
        (0x0b, "sha256"),
        (0x0c, "hash160"),
        (0x0d, "sha256d"),
    ] {
        let prefix = format!("{name},,");
        let row = digests.lines().find(|s| s.starts_with(&prefix)).unwrap();
        let [_, _, input, digest]: [&str; 4] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        let message = unhex(input);
        let mut key = vec![kind];
        key.extend(unhex(digest));
        let mut changed = message.clone();
        changed.push(1);
        for version in [0, 2] {
            let mut valid = maps(version, 1, 1);
            valid[1].extend(pair(&key, &message));
            accept(&wire(&valid), [version, 1, 1]);
            for invalid in [pair(&key, &changed), pair(&key[..key.len() - 1], &message)] {
                let mut bad = maps(version, 1, 1);
                bad[1].extend(invalid);
                reject(&wire(&bad));
            }
        }
    }
}

#[test]
fn base64_requires_the_standard_alphabet_and_canonical_padding() {
    for suffix in ["A=", "A=="] {
        let row = BIPS
            .lines()
            .find(|s| s.contains(",valid,") && s.ends_with(suffix))
            .unwrap();
        let text = row.rsplit_once(',').unwrap().1.as_bytes();
        let mut pad_bits = text.to_vec();
        pad_bits[text.len() - suffix.len()] = b'B';
        for n in 1..suffix.len() {
            common::compare(BINARY, b'D', &text[..text.len() - n], None);
        }
        for bad in [
            pad_bits,
            [text, b"="].concat(),
            [text, b"\n"].concat(),
            [b"    ", text].concat(),
            [&text[..4], b"====", &text[4..]].concat(),
            [&text[..4], b"\x00", &text[4..]].concat(),
        ] {
            common::compare(BINARY, b'D', &bad, None);
        }
    }
    let row = BIPS
        .lines()
        .find(|s| s.contains(",valid,") && s.contains('+') && s.contains('/'))
        .unwrap();
    let url = row
        .rsplit_once(',')
        .unwrap()
        .1
        .replace('+', "-")
        .replace('/', "_");
    common::compare(BINARY, b'D', url.as_bytes(), None);
}
