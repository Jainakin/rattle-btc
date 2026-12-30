mod common;

use bitcoin_consensus_encoding::{decode_from_slice_unbounded_with_decoder as take, ArrayDecoder};

const BINARY: &str = "../bazel-bin/differential/script/script";

fn compare(op: u8, input: &[u8], expected: Option<&[u8]>) {
    common::compare(BINARY, op, input, expected);
}

// The shortest instruction that pushes exactly these bytes.
fn push(data: &[u8]) -> Vec<u8> {
    match data {
        [] => return vec![0],
        [n @ 1..=16] => return vec![0x50 + n],
        [0x81] => return vec![0x4f],
        _ => {}
    }
    let mut script = match data.len() {
        n @ 1..=75 => vec![n as u8],
        n @ 76..=255 => vec![0x4c, n as u8],
        n @ 256..=65535 => [&[0x4d][..], &(n as u16).to_le_bytes()].concat(),
        n => [&[0x4e][..], &u32::try_from(n).unwrap().to_le_bytes()].concat(),
    };
    script.extend(data);
    script
}

// Core's GetScriptOp. Decode lengths with rust-bitcoin, then borrow the payload.
fn instruction(script: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&opcode, mut rest) = script.split_first()?;
    let size = match opcode {
        0..=75 => usize::from(opcode),
        0x4c => usize::from(take::<ArrayDecoder<1>>(&mut rest).ok()?[0]),
        0x4d => u16::from_le_bytes(take::<ArrayDecoder<2>>(&mut rest).ok()?) as usize,
        0x4e => u32::from_le_bytes(take::<ArrayDecoder<4>>(&mut rest).ok()?) as usize,
        _ => 0,
    };
    let (data, rest) = rest.split_at_checked(size)?;
    Some((opcode, data, rest))
}

fn check_script(mut script: &[u8]) {
    let original = script;
    let mut minimal = true;
    let mut push_only = true;
    while let Some((opcode, data, rest)) = instruction(script) {
        minimal &= opcode > 0x4e || script[..script.len() - rest.len()] == push(data);
        push_only &= opcode <= 0x60;
        if script.len() == original.len() {
            // The length separates literal bytes from the exact unparsed suffix.
            let mut result = vec![opcode];
            result.extend((data.len() as u64).to_be_bytes());
            result.extend(data);
            result.extend(rest);
            compare(b'i', original, Some(&result));
            compare(b'I', original, minimal.then_some(&result));
        }
        script = rest;
    }
    if script.len() == original.len() {
        compare(b'i', original, None);
        compare(b'I', original, None);
    }
    let valid = script.is_empty();
    let flags = [valid, valid && minimal, valid && push_only].map(u8::from);
    compare(b's', original, Some(&flags));
}

#[test]
fn every_opcode_and_push_only() {
    check_script(&[]);
    for op in 0u8..=255 {
        let mut script = vec![op];
        match op {
            1..=75 => script.extend(vec![0xa5; op.into()]),
            0x4c => script.extend([1, 0xff]),
            0x4d => script.extend([1, 0, 0xff]),
            0x4e => script.extend([1, 0, 0, 0, 0xff]),
            _ => {}
        }
        script.extend([0x50, 0x60]); // OP_RESERVED and OP_16 count as pushes.
        check_script(&script);
    }
    check_script(&[0x51, 0x9c]);
    check_script(&[0x50, 0x51, 0x61]);
    check_script(&[0x51, 1, 1]);
    check_script(&[0x51, 0x4d, 1]);
}

#[test]
fn push_boundaries_and_truncation() {
    let data: Vec<_> = (0..65537u32).map(|i| (i * 149 + i / 17) as u8).collect();
    for n in [
        0, 1, 2, 74, 75, 76, 77, 254, 255, 256, 257, 520, 521, 65534, 65535, 65536, 65537,
    ] {
        let mut script = push(&data[..n]);
        compare(b'P', &data[..n], Some(&script));
        for prefix in 0..script.len() - n {
            check_script(&script[..prefix]);
        }
        if n > 0 {
            check_script(&script[..script.len() - 1]);
        }
        script.extend([0x51, 0x52]);
        check_script(&script);
    }
    for byte in 0..=255 {
        compare(b'P', &[byte], Some(&push(&[byte])));
        check_script(&[1, byte]);
    }
    for bytes in [
        &[0x4c, 0][..],
        &[0x4d, 0, 0],
        &[0x4e, 0, 0, 0, 0],
        &[0x4e, 0xff, 0xff, 0xff, 0xff],
    ] {
        check_script(bytes);
    }
    for (header, len) in [
        (&[0x4c, 75][..], 75),
        (&[0x4d, 255, 0], 255),
        (&[0x4e, 255, 255, 0, 0], 65535),
    ] {
        check_script(&[header, &data[..len]].concat());
    }
}

fn script_num(n: i64) -> Option<Vec<u8>> {
    if n == 0 {
        return Some(vec![]);
    }
    let magnitude = n.unsigned_abs();
    let bits = u64::BITS - magnitude.leading_zeros();
    let width = (bits + 1).div_ceil(8) as usize;
    if width > 5 {
        return None;
    }
    let mut out = magnitude.to_le_bytes()[..width].to_vec();
    if n < 0 {
        out[width - 1] |= 0x80;
    }
    Some(out)
}

fn check_number(bytes: &[u8], limit: u8) {
    let input = [&[limit][..], bytes].concat();
    if limit > 5 || bytes.len() > usize::from(limit) {
        compare(b'n', &input, None);
        compare(b'm', &input, None);
        return;
    }
    let n = match bytes.split_last() {
        None => 0,
        Some((&high, low)) => {
            let magnitude = low
                .iter()
                .rev()
                .fold(i64::from(high & 0x7f), |a, &b| a * 256 + i64::from(b));
            if high & 0x80 != 0 {
                -magnitude
            } else {
                magnitude
            }
        }
    };
    let canonical = script_num(n).unwrap() == bytes;
    compare(b'n', &input, Some(&n.to_be_bytes()));
    compare(b'm', &input, canonical.then_some(&n.to_be_bytes()));
}

#[test]
fn signed_magnitude_and_size_limits() {
    let edges = [
        0,
        1,
        2,
        255,
        256,
        65536,
        0xff_ffff,
        0xffff_ffff,
        0x12_3456_789a,
        1 << 40,
    ];
    for n in edges
        .into_iter()
        .chain([7, 15, 23, 31, 39].into_iter().flat_map(|bit| {
            let edge = 1i64 << bit;
            [edge - 1, edge, edge + 1]
        }))
    {
        for signed in [n, -n] {
            let wire = script_num(signed);
            compare(b'N', &signed.to_be_bytes(), wire.as_deref());
            if let Some(bytes) = wire {
                for limit in 0..=6 {
                    check_number(&bytes, limit);
                }
            }
        }
    }
    for n in [i64::MIN, i64::MAX] {
        compare(b'N', &n.to_be_bytes(), None);
    }
    for len in 0..=9 {
        if len != 8 {
            compare(b'N', &vec![0xa5; len], None);
        }
    }
}

// Core script_tests.json, lines 584 to 592. Strip the push lengths.
#[test]
fn core_numeric_equality() {
    for (bytes, expected, minimal) in [
        (&[0x80, 0x00][..], 128i64, true),
        (&[0], 0, false),
        (&[0x80], 0, false),
        (&[0, 0x80], 0, false),
        (&[5, 0], 5, false),
        (&[0xff, 0x7f, 0x80], -32767, false),
        (&[0xff, 0x7f, 0], 32767, false),
        (&[0xff, 0xff, 0x7f, 0x80], -8388607, false),
        (&[0xff, 0xff, 0x7f, 0], 8388607, false),
    ] {
        let input = [&[4][..], bytes].concat();
        compare(b'n', &input, Some(&expected.to_be_bytes()));
        compare(b'm', &input, minimal.then_some(&expected.to_be_bytes()));
    }
}

#[test]
fn signed_zero_redundant_sign_and_overflow() {
    for size in 1..=6 {
        for low in [0, 1, 5, 0x7f, 0x80, 0xff] {
            for sign in [0, 0x80] {
                let mut bytes = vec![0; size];
                bytes[0] = low;
                bytes[size - 1] |= sign;
                check_number(&bytes, 4);
                check_number(&bytes, 5);
            }
        }
    }
    check_number(&[], 255);
}

fn class(script: &[u8], expected: &str) {
    compare(b'C', script, Some(expected.as_bytes()));
}

#[test]
fn core_solver_cases() {
    for row in include_str!("../../vectors/script/classes.txt").lines() {
        let (name, hex) = row.split_once(' ').unwrap();
        assert_eq!(hex.len() % 2, 0);
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        class(&bytes, name);
        check_script(&bytes);
    }
}

#[test]
fn witness_versions_and_program_lengths() {
    for version in [0, 0x4f, 0x50, 0x51, 0x52, 0x60, 0x61] {
        for size in [1, 2, 19, 20, 21, 31, 32, 33, 39, 40, 41] {
            let expected = match (version, size) {
                (0, 20) => "witness_v0_keyhash",
                (0, 32) => "witness_v0_scripthash",
                (0x51, 32) => "witness_v1_taproot",
                (0x51..=0x60, 2..=40) => "witness_unknown",
                _ => "nonstandard",
            };
            let mut script = vec![version, size];
            script.extend(vec![0xa5; size.into()]);
            class(&script, expected);
            script.pop();
            class(&script, "nonstandard");
        }
    }
    class(&[0x51, 0x4c, 2, 0x4e, 0x73], "nonstandard");
}

#[test]
fn key_templates_and_multisig_counts() {
    for len in [33, 65] {
        for prefix in 0..=8 {
            let mut key = vec![0xaa; len];
            key[0] = prefix;
            let valid = matches!((len, prefix), (33, 2 | 3) | (65, 4 | 6 | 7));
            let key_push = push(&key);
            let p2pk = [key_push.as_slice(), &[0xac]].concat();
            class(&p2pk, if valid { "pubkey" } else { "nonstandard" });
            let multisig = [&[0x51][..], &key_push, &[0x51, 0xae]].concat();
            class(&multisig, if valid { "multisig" } else { "nonstandard" });
        }
    }
    let key = push(&[2; 33]);
    for count in 1..=21 {
        let keys = key.repeat(count);
        let total = push(&[count as u8]);
        for required in [1, count, count + 1] {
            let threshold = push(&[required as u8]);
            let script = [threshold.as_slice(), &keys, &total, &[0xae]].concat();
            let valid = required <= count && count <= 20;
            class(&script, if valid { "multisig" } else { "nonstandard" });
        }
    }
}
