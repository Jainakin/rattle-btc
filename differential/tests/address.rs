#[path = "common/base58.rs"]
mod base58;
#[path = "common/bech32.rs"]
mod bech32;
mod common;

use bitcoin_hashes::{hash160, sha256};

const BINARY: &str = "../bazel-bin/differential/address/address";
const HRP: [&[u8]; 4] = [b"bc", b"tb", b"tb", b"bcrt"];

fn compare(op: u8, net: u8, payload: &[u8], expected: Option<&[u8]>) {
    let mut request = vec![net];
    request.extend_from_slice(payload);
    common::compare(BINARY, op, &request, expected);
}

fn hex(text: &str) -> Vec<u8> {
    let (pairs, tail) = text.as_bytes().as_chunks::<2>();
    assert!(tail.is_empty());
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn witness(hrp: &[u8], version: u8, program: &[u8]) -> Vec<u8> {
    bech32::bech32(hrp, &bech32::program_words(version, program), version != 0)
}

#[test]
fn network_matrix() {
    for source in 0..4 {
        let hrp = HRP[usize::from(source)];
        for byte in [0, 0x42, 0xff] {
            let short = [byte; 20];
            let long = [byte; 32];
            for (script, text, legacy) in [
                (
                    [&[0x76, 0xa9, 20][..], &short, &[0x88, 0xac]].concat(),
                    base58::base58check(
                        &[&[if source == 0 { 0 } else { 111 }][..], &short].concat(),
                    ),
                    true,
                ),
                (
                    [&[0xa9, 20][..], &short, &[0x87]].concat(),
                    base58::base58check(
                        &[&[if source == 0 { 5 } else { 196 }][..], &short].concat(),
                    ),
                    true,
                ),
                (
                    [&[0, 20][..], &short].concat(),
                    witness(hrp, 0, &short),
                    false,
                ),
                (
                    [&[0, 32][..], &long].concat(),
                    witness(hrp, 0, &long),
                    false,
                ),
                (
                    [&[0x51, 32][..], &long].concat(),
                    witness(hrp, 1, &long),
                    false,
                ),
            ] {
                compare(b'E', source, &script, Some(&text));
                for requested in 0..4u8 {
                    let shared = if legacy {
                        (source == 0) == (requested == 0)
                    } else {
                        hrp == HRP[usize::from(requested)]
                    };
                    let expected = shared.then_some(script.as_slice());
                    compare(b'D', requested, &text, expected);
                    if !legacy {
                        compare(b'D', requested, &text.to_ascii_uppercase(), expected);
                    }
                }
                let mut broken = text;
                let last = broken.last_mut().unwrap();
                *last = if *last == b'q' { b'p' } else { b'q' };
                compare(b'D', source, &broken, None);
            }
        }
    }
}

#[test]
fn bip341_output_keys() {
    for row in include_str!("../../vectors/address/taproot.txt").lines() {
        let (script, text) = row.split_once(' ').unwrap();
        let bytes = hex(script);
        assert_eq!(witness(b"bc", 1, &bytes[2..]), text.as_bytes());
        compare(b'E', 0, &bytes, Some(text.as_bytes()));
        compare(b'D', 0, text.as_bytes(), Some(&bytes));
        compare(b'T', 0, &bytes[2..], Some(text.as_bytes()));
    }
}

#[test]
fn key_and_script_constructors() {
    let key = hex("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
    compare(b'P', 0, &key, Some(b"1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH"));
    compare(b'U', 0, &key, Some(b"1EHNa6Q4Jz2uvNExL497mE43ikXhwF6kZm"));
    compare(
        b'W',
        0,
        &key,
        Some(b"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"),
    );
    let redeem = [0x5f, 0x93, 0x60, 0x87];
    let h = hash160::Hash::hash(&redeem).to_byte_array();
    compare(
        b'S',
        0,
        &redeem,
        Some(&base58::base58check(&[&[5u8][..], &h].concat())),
    );
    let h = sha256::Hash::hash(&redeem).to_byte_array();
    compare(b'H', 3, &redeem, Some(&witness(b"bcrt", 0, &h)));
}

#[test]
fn unsupported_or_invalid() {
    for net in 0..4 {
        for text in [
            "tc1qw508d6qejxtdg4y5r3zarvary0c5xw7kg3g4ty",
            "tc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq5zuyut",
            "bC1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
            "",
            "123",
            "bc1",
            "TB1",
            "bcrt1",
        ] {
            compare(b'D', net, text.as_bytes(), None);
        }
        for (version, n) in [(1, 2), (1, 20), (1, 33), (2, 32), (16, 40)] {
            compare(
                b'D',
                net,
                &witness(HRP[usize::from(net)], version, &vec![1; n]),
                None,
            );
        }
        // The matrix covers valid 21-byte payloads, including all zeroes.
        for size in [19, 20, 22, 23] {
            compare(b'D', net, &base58::base58check(&vec![0u8; size]), None);
        }
        for version in [4u8, 6, 48, 112, 195, 197] {
            compare(b'D', net, &base58::base58check(&[version; 21]), None);
        }
        for script in [&[0x51, 2, 0x4e, 0x73][..], &[0x6a], &[0, 20, 1], &[]] {
            compare(b'E', net, script, None);
        }
    }
}
