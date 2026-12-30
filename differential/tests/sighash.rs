mod common;

use bitcoin_hashes::{sha256, sha256d};

const BINARY: &str = "../bazel-bin/differential/sighash/sighash";

fn hex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn var(data: &[u8]) -> Vec<u8> {
    let mut bytes = if data.len() < 253 {
        vec![data.len() as u8]
    } else {
        let len = u16::try_from(data.len()).unwrap();
        [&[253][..], &len.to_le_bytes()].concat()
    };
    bytes.extend(data);
    bytes
}

fn compare(op: u8, tx: &[u8], index: u32, kind: u32, fields: &[u8], digest: Option<&[u8]>) {
    let request = [
        &index.to_le_bytes()[..],
        &kind.to_le_bytes(),
        &var(tx),
        fields,
    ]
    .concat();
    common::compare(BINARY, op, &request, digest);
}

#[test]
fn core_sighash_json() {
    let cases = include_str!("../../vectors/sighash/legacy.csv");
    assert_eq!(cases.lines().count(), 501);
    for row in cases.lines().skip(1) {
        let [tx, script, input, kind, display] = columns(row);
        let mut digest = hex(display);
        digest.reverse();
        compare(
            b'l',
            &hex(tx),
            input.parse().unwrap(),
            kind.parse::<i32>().unwrap() as u32,
            &hex(script),
            Some(&digest),
        );
    }
}

fn columns<const N: usize>(row: &str) -> [&str; N] {
    row.split(',').collect::<Vec<_>>().try_into().unwrap()
}

#[test]
fn bip143_examples() {
    let cases = include_str!("../../vectors/sighash/bip143.csv");
    assert_eq!(cases.lines().count(), 15);
    for row in cases.lines().skip(1) {
        let [tx, script, input, kind, value, digest] = columns(row);
        let amount = value.parse::<u64>().unwrap().to_le_bytes();
        let fields = [amount.as_slice(), &hex(script)].concat();
        compare(
            b'w',
            &hex(tx),
            input.parse().unwrap(),
            kind.parse().unwrap(),
            &fields,
            Some(&hex(digest)),
        );
    }
}

#[test]
fn bip341_wallet_key_paths() {
    let cases = include_str!("../../vectors/sighash/bip341.csv");
    assert_eq!(cases.lines().count(), 8);
    for row in cases.lines().skip(1) {
        let [tx, spent, input, kind, digest] = columns(row);
        let mut fields = hex(spent);
        fields.push(0);
        compare(
            b't',
            &hex(tx),
            input.parse().unwrap(),
            kind.parse().unwrap(),
            &fields,
            Some(&hex(digest)),
        );
    }
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    sha256::Hash::hash(bytes).to_byte_array()
}

fn double(bytes: &[u8]) -> [u8; 32] {
    sha256d::Hash::hash(bytes).to_byte_array()
}

// Two distinct inputs and one output. The second input has no corresponding output.
const VERSION: [u8; 4] = 2u32.to_le_bytes();
const LOCK: [u8; 4] = 70001u32.to_le_bytes();
const A: [u8; 36] = [0x31; 36];
const B: [u8; 36] = [0x92; 36];
const SEQ_A: [u8; 4] = [0xfe, 0xff, 0xff, 0xff];
const SEQ_B: [u8; 4] = [0x99, 1, 2, 3];
const AMOUNT: [u8; 8] = 100_000u64.to_le_bytes();
const OUTPUT: [u8; 10] = [0x20, 0x03, 0, 0, 0, 0, 0, 0, 1, 0x51];

fn transaction() -> Vec<u8> {
    [
        &VERSION[..],
        &[2],
        &A,
        &[1, 0xab],
        &SEQ_A,
        &B,
        &[0],
        &SEQ_B,
        &[1],
        &OUTPUT,
        &LOCK,
    ]
    .concat()
}

#[test]
fn separators_pushes_and_full_flag_word() {
    let tx = transaction();
    let flag = 0xf5000041u32;
    // GetScriptOp consumes the opcode and any complete length field before a bad push fails.
    // Core's length prefix still counts the missing instruction's unconsumed suffix.
    for (code, serialized) in [
        (
            &[0xab, 1, 0xab, 0xab, 0x4c, 1, 0xab][..],
            &[5, 1, 0xab, 0x4c, 1, 0xab][..],
        ),
        (&[0xab, 2, 0xab], &[2, 2]),
        (&[0x4d, 0xab], &[2, 0x4d]),
        (&[0x4e, 3, 0, 0, 0, 0xab, 1], &[7, 0x4e, 3, 0, 0, 0]),
    ] {
        let preimage = [
            &VERSION[..],
            &[2],
            &A,
            &[0],
            &SEQ_A,
            &B,
            serialized,
            &SEQ_B,
            &[1],
            &OUTPUT,
            &LOCK,
            &flag.to_le_bytes(),
        ]
        .concat();
        compare(b'l', &tx, 1, flag, code, Some(&double(&preimage)));
    }
    let script = [0xab; 253];
    let fields = [&AMOUNT[..], &script].concat();
    let preimage = [
        &VERSION[..],
        &double(&[A, B].concat()),
        &double(&[SEQ_A, SEQ_B].concat()),
        &B,
        &var(&script),
        &AMOUNT,
        &SEQ_B,
        &double(&OUTPUT),
        &LOCK,
        &flag.to_le_bytes(),
    ]
    .concat();
    compare(b'w', &tx, 1, flag, &fields, Some(&double(&preimage)));
}

#[test]
fn missing_single_output_is_version_specific() {
    let tx = transaction();
    let mut one = [0u8; 32];
    one[0] = 1;
    for flag in [3u32, 0x83] {
        compare(b'l', &tx, 1, flag, &[], Some(&one));
        let prevouts = if flag == 3 {
            double(&[A, B].concat())
        } else {
            [0; 32]
        };
        let preimage = [
            &VERSION[..],
            &prevouts,
            &[0; 32],
            &B,
            &[0],
            &AMOUNT,
            &SEQ_B,
            &[0; 32],
            &LOCK,
            &flag.to_le_bytes(),
        ]
        .concat();
        compare(b'w', &tx, 1, flag, &AMOUNT, Some(&double(&preimage)));
        compare(b't', &tx, 1, flag, &spent(), None);
    }
}

fn spent() -> Vec<u8> {
    [&[2][..], &OUTPUT, &AMOUNT, &[2, 0x51, 0x52], &[0]].concat()
}

#[test]
fn tapscript_annex_and_code_separator_position() {
    let tx = transaction();
    let tag = sha(b"TapSighash");
    let leaf = [0x3c; 32];
    let mut annex = vec![0x50; 253];
    annex[252] = 0x42;
    let annex_bytes = var(&annex);
    for position in [0, 257, u32::MAX] {
        let pos = position.to_le_bytes();
        let fields = [
            &[1][..],
            &AMOUNT,
            &[2, 0x51, 0x52, 1],
            &annex_bytes,
            &leaf,
            &pos,
        ]
        .concat();
        // SINGLE is invalid for this input. ANYONECANPAY | NONE commits only to B.
        let preimage = [
            &tag[..],
            &tag,
            &[0, 0x82],
            &VERSION,
            &LOCK,
            &[3],
            &B,
            &AMOUNT,
            &[2, 0x51, 0x52],
            &SEQ_B,
            &sha(&annex_bytes),
            &leaf,
            &[0],
            &pos,
        ]
        .concat();
        compare(b't', &tx, 1, 0x82, &fields, Some(&sha(&preimage)));
        let full = [&[2][..], &OUTPUT, &fields[1..]].concat();
        compare(b't', &tx, 1, 0x82, &full, Some(&sha(&preimage)));
    }

    let mut fields = spent();
    fields.extend(leaf);
    fields.extend(u32::MAX.to_le_bytes());
    let base = [
        [0, 3].as_slice(),
        &VERSION,
        &LOCK,
        &sha(&[A, B].concat()),
        &sha(&[&OUTPUT[..8], &AMOUNT].concat()),
        &sha(&[1, 0x51, 2, 0x51, 0x52]),
        &sha(&[SEQ_A, SEQ_B].concat()),
    ]
    .concat();
    let preimage = [
        &tag[..],
        &tag,
        &base,
        &[2],
        &0u32.to_le_bytes(),
        &sha(&OUTPUT),
        &leaf,
        &[0],
        &u32::MAX.to_le_bytes(),
    ]
    .concat();
    compare(b't', &tx, 0, 3, &fields, Some(&sha(&preimage)));

    let fields = [&[1][..], &OUTPUT, &[1, 1, 0x50]].concat();
    let key_path = [
        &tag[..],
        &tag,
        &[0, 0x83],
        &VERSION,
        &LOCK,
        &[1],
        &A,
        &OUTPUT,
        &SEQ_A,
        &sha(&[1, 0x50]),
        &sha(&OUTPUT),
    ]
    .concat();
    compare(b't', &tx, 0, 0x83, &fields, Some(&sha(&key_path)));
}

#[test]
fn malformed_context_and_index() {
    let tx = transaction();
    for index in [2, u32::MAX] {
        compare(b'l', &tx, index, 3, &[], None);
        compare(b'w', &tx, index, 3, &AMOUNT, None);
        compare(b't', &tx, index, 1, &spent(), None);
    }
    let fields = spent();
    for flag in [4, 0x21, 0x7f, 0x80, 0x84, 0xff] {
        compare(b't', &tx, 0, flag, &fields, None);
    }
    for annex in [vec![], vec![0], vec![0x51, 0x50]] {
        let invalid = [&fields[..fields.len() - 1], &[1], &var(&annex)].concat();
        compare(b't', &tx, 1, 1, &invalid, None);
    }
    let short = [&[1][..], &OUTPUT, &[0]].concat();
    compare(b't', &tx, 0, 0, &short, None);
    compare(b't', &tx, 0, 0x81, &[0, 0], None);
    let extra = [&[3][..], &OUTPUT, &fields[1..]].concat();
    compare(b't', &tx, 0, 0x81, &extra, None);
    compare(b't', &tx, 0, 0, &extra, None);
    compare(b'w', &tx, 0, 1, &u64::MAX.to_le_bytes(), None);
}
