mod common;

use bitcoin_hashes::{hash160, ripemd160, sha256, sha256d};

const BINARY: &str = "../bazel-bin/differential/hashes/hashes";

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn oracle(function: &str, tag: &[u8], input: &[u8]) -> (u8, Vec<u8>) {
    match function {
        "sha256" => (b's', sha256::Hash::hash(input).to_byte_array().to_vec()),
        "sha256d" => (b'd', sha256d::Hash::hash(input).to_byte_array().to_vec()),
        "ripemd160" => (b'r', ripemd160::Hash::hash(input).to_byte_array().to_vec()),
        "hash160" => (b'h', hash160::Hash::hash(input).to_byte_array().to_vec()),
        "tagged_hash" => {
            let prefix = sha256::Hash::hash(tag).to_byte_array();
            let hash = sha256::Hash::hash_byte_chunks([prefix.as_slice(), &prefix, input]);
            (b't', hash.to_byte_array().to_vec())
        }
        _ => panic!("unknown function {function}"),
    }
}

fn check_digest(op: u8, tag: &[u8], input: &[u8], expected: &[u8]) {
    if op == b't' {
        let mut payload = vec![u8::try_from(tag.len()).unwrap()];
        payload.extend_from_slice(tag);
        payload.extend_from_slice(input);
        common::compare(BINARY, op, &payload, Some(expected));
    } else {
        assert!(tag.is_empty());
        common::compare(BINARY, op, input, Some(expected));
    }
}

#[test]
fn core_and_bip340_vectors() {
    for line in include_str!("../../vectors/hashes/digests.csv")
        .lines()
        .skip(1)
    {
        let fields = line.split(',').collect::<Vec<_>>();
        let [function, tag, input, expected] = fields.as_slice() else {
            panic!("invalid vector {line}");
        };
        let input = unhex(input);
        let expected = unhex(expected);
        let (op, digest) = oracle(function, tag.as_bytes(), &input);
        assert_eq!(digest, expected, "Rust oracle disagrees with {line}");
        check_digest(op, tag.as_bytes(), &input, &expected);
    }
}

#[test]
fn generated_hashes_and_padding_boundaries() {
    let message: Vec<_> = (0..4096u32).map(|i| (i * 149 + i / 17) as u8).collect();
    for len in [
        0, 1, 2, 31, 32, 54, 55, 56, 57, 63, 64, 65, 80, 119, 120, 121, 127, 128, 129, 255, 256,
        257, 1024, 4095, 4096,
    ] {
        let input = &message[..len];
        for function in ["sha256", "sha256d", "ripemd160", "hash160"] {
            let (op, digest) = oracle(function, &[], input);
            check_digest(op, &[], input, &digest);
        }
        if len <= 1024 {
            let tag = &message[1..1 + len.min(255)];
            let (op, digest) = oracle("tagged_hash", tag, input);
            check_digest(op, tag, input, &digest);
        }
    }
    for tag in [
        b"".as_slice(),
        b"BIP0340/aux",
        b"BIP0340/aux\x00",
        b"\x00\xff",
    ] {
        let input = &message[..4095 - tag.len()];
        let (op, digest) = oracle("tagged_hash", tag, input);
        check_digest(op, tag, input, &digest);
    }
}

type Node = [u8; 32];

fn merkle(mut level: Vec<Node>) -> Option<Node> {
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|pair| {
                if pair.get(1) == Some(&pair[0]) {
                    return None;
                }
                let right = pair.get(1).unwrap_or(&pair[0]);
                Some(sha256d::Hash::hash_byte_chunks([&pair[0], right]).to_byte_array())
            })
            .collect::<Option<_>>()?;
    }
    Some(level.pop().unwrap_or_default())
}

fn leaves(ids: &[u8]) -> Vec<Node> {
    ids.iter()
        .map(|&id| sha256d::Hash::hash(&[id]).to_byte_array())
        .collect()
}

fn compare_tree(ids: &[u8]) {
    let nodes = leaves(ids);
    let expected = merkle(nodes.clone());
    common::compare(
        BINARY,
        b'm',
        nodes.as_flattened(),
        expected.as_ref().map(Node::as_slice),
    );
}

#[test]
fn core_merkle_examples() {
    let expected = unhex("df316ddf151a6d7f65a868df97de2168ed674371119b038bb97c9926b3f7948d");
    let six = leaves(&[1, 2, 3, 4, 5, 6]);
    let repeated = leaves(&[1, 2, 3, 4, 5, 6, 5, 6]);
    assert_eq!(merkle(six).unwrap().as_slice(), expected);
    assert_eq!(merkle(repeated), None);
    assert_eq!(merkle(vec![]), Some([0; 32]));
    assert!(merkle(leaves(&[1, 2, 2, 3])).is_some());
}

#[test]
fn odd_and_even_widths_and_repeated_subtrees() {
    let ids: Vec<_> = (1..=128).collect();
    for width in (0..=17).chain([31, 32, 33, 63, 64, 65, 127, 128]) {
        compare_tree(&ids[..width]);
    }
    for ids in [
        &[1, 1][..],
        &[1, 1, 2],
        &[1, 2, 3, 3],
        &[1, 2, 2, 3],
        &[1, 2, 1, 2],
        &[1, 2, 1, 2, 3],
        &[1, 2, 3, 4, 5, 6, 5, 6],
        &[1, 2, 3, 4, 1, 2, 3, 4],
    ] {
        compare_tree(ids);
    }
}

#[test]
fn reject_malformed_frames() {
    common::compare(BINARY, b'm', &[0; 31], None);
    common::compare(BINARY, b'm', &[0; 33], None);
    common::compare(BINARY, b't', &[], None);
    common::compare(BINARY, b't', &[2, 0], None);
    common::compare(BINARY, b's', &[0; 4097], None);
}
