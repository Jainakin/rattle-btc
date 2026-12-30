use std::io::Write;
use std::process::{Command, Stdio};

const BINARY: &str = "../bazel-bin/differential/signatures/signatures";
const BIP340: &str = include_str!("../../vectors/signatures/bip340.csv");
const BIP143: &str = include_str!("../../vectors/signatures/bip143.csv");
const N: &str = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";

// Signing cases use published test keys. Omit the request and response from all diagnostics.
#[track_caller]
fn compare(case: usize, op: u8, fields: &[&[u8]], expected: Option<&[u8]>) {
    let mut child = Command::new(BINARY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start signatures process");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&[op]).unwrap();
    for field in fields {
        stdin.write_all(field).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let code = if expected.is_some() { 0 } else { 2 };
    assert_eq!(
        output.status.code(),
        Some(code),
        "operation {} case {case}",
        char::from(op)
    );
    assert!(
        output.stdout == expected.unwrap_or_default(),
        "operation {} case {case} differs",
        char::from(op)
    );
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn bip340_all_signatures_and_verdicts() {
    let mut signed = 0;
    let mut checked = 0;
    for row in BIP340.lines().skip(1) {
        let fields: Vec<_> = row.split(',').collect();
        let [index, secret, key, aux, message, signature, verdict] = fields[..] else {
            panic!("bad BIP340 vector")
        };
        let case: usize = index.parse().unwrap();
        assert_eq!(case, checked);
        checked += 1;
        let key = unhex(key);
        let message = unhex(message);
        let mut signature = unhex(signature);
        let valid = match verdict {
            "TRUE" => 1,
            "FALSE" => 0,
            _ => panic!("bad BIP340 verdict"),
        };
        compare(case, b'v', &[&key, &signature, &message], Some(&[valid]));
        if !secret.is_empty() {
            signed += 1;
            compare(
                case,
                b's',
                &[&unhex(secret), &unhex(aux), &message],
                Some(&signature),
            );
        }
        if valid == 1 {
            compare(case, b'v', &[&key, &signature, &message, &[1]], Some(&[0]));
            signature[63] ^= 1;
            compare(case, b'v', &[&key, &signature, &message], Some(&[0]));
        }
    }
    assert_eq!((checked, signed), (19, 8));
}

#[test]
fn bip143_rfc6979_and_high_s_verification() {
    let mut signed = 0;
    let mut high_s = 0;
    for row in BIP143.lines().skip(1) {
        let fields: Vec<_> = row.split(',').collect();
        let [line, secret, key, digest, signature] = fields[..] else {
            panic!("bad BIP143 vector")
        };
        let case = line.parse().unwrap();
        let key = unhex(key);
        let mut digest = unhex(digest);
        let mut signature = unhex(signature);
        compare(case, b'V', &[&key, &signature, &digest], Some(&[1]));
        if secret.is_empty() {
            // BIP143's preselected high-S signature at line 584 has no signing key.
            assert_eq!(case, 583);
            assert!(signature[32] >= 128);
            high_s += 1;
        } else {
            signed += 1;
            compare(case, b'S', &[&unhex(secret), &digest], Some(&signature));
        }
        digest[31] ^= 1;
        compare(case, b'V', &[&key, &signature, &digest], Some(&[0]));
        digest[31] ^= 1;
        signature[0] ^= 1;
        compare(case, b'V', &[&key, &signature, &digest], Some(&[0]));
    }
    assert_eq!((signed, high_s), (12, 1));
}

#[test]
fn scalar_and_encoding_boundaries() {
    let fields: Vec<_> = BIP143.lines().nth(1).unwrap().split(',').collect();
    let key = unhex(fields[2]);
    let digest = unhex(fields[3]);
    let signature = unhex(fields[4]);
    for (case, bad) in [vec![0; 32], unhex(N), vec![255; 32]].iter().enumerate() {
        compare(case, b'S', &[bad, &digest], None);
        compare(case, b's', &[bad, &[0; 32], &digest], None);
        for offset in [0, 32] {
            let mut rejected = signature.clone();
            rejected[offset..offset + 32].copy_from_slice(bad);
            compare(case, b'V', &[&key, &rejected, &digest], Some(&[0]));
        }
    }
    compare(3, b'V', &[&key, &signature, &digest[..31]], None);
    compare(4, b'V', &[&key, &signature, &digest, &[0]], None);
    compare(5, b'v', &[&key[1..], &signature[..63]], None);
    compare(6, b's', &[&[1; 63]], None);
}
