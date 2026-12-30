mod common;

use bitcoin_consensus_encoding::{decode_from_slice_with_decoder, ArrayDecoder, Decoder2};

const BINARY: &str = "../bazel-bin/differential/fields/fields";
const MAX_MONEY: u64 = 21_000_000 * 100_000_000;
const THRESHOLD: u32 = 500_000_000;
const FINAL: u32 = u32::MAX;
const CORE_OUTPOINT: &[u8; 36] = include_bytes!("../../vectors/fields/outpoint.bin");

// The test process takes big-endian numbers and display-order txids.
// Uppercase encodes to the wire. Lowercase decodes and reports field predicates.
fn compare(op: u8, input: &[u8], expected: Option<&[u8]>) {
    common::compare(BINARY, op, input, expected);
}

fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

#[test]
fn amount_wire_and_money_range() {
    for sat in [
        0,
        1,
        100_000_000,
        MAX_MONEY - 1,
        MAX_MONEY,
        MAX_MONEY + 1,
        i64::MAX as u64,
        1 << 63,
        u64::MAX,
    ]
    .into_iter()
    .chain((0..64).map(|bit| 1u64 << bit))
    {
        let wire = sat.to_le_bytes();
        let decoded =
            i64::from_le_bytes(decode_from_slice_with_decoder::<ArrayDecoder<8>>(&wire).unwrap());
        let valid = (0..=MAX_MONEY as i64).contains(&decoded);
        compare(b'A', &sat.to_be_bytes(), valid.then_some(&wire));
        compare(b'a', &wire, valid.then_some(&decoded.to_be_bytes()));
    }
}

#[test]
fn amount_arithmetic() {
    let pairs = [
        (0, 0),
        (0, 1),
        (1, 0),
        (1, 1),
        (7, 3),
        (MAX_MONEY - 1, 1),
        (MAX_MONEY, 0),
        (MAX_MONEY, 1),
        (MAX_MONEY, MAX_MONEY),
        (MAX_MONEY / 2, 2),
        (MAX_MONEY / 2 + 1, 2),
        (1 << 32, 1 << 32),
        (0, u64::MAX),
        (2, u64::MAX),
        (MAX_MONEY, u64::MAX),
    ];
    for (lhs, rhs) in pairs.into_iter().chain((0..32).map(|bit| {
        (
            0x0123_4567_89ab_cdef_u64.rotate_left(bit) % MAX_MONEY,
            1u64 << bit,
        )
    })) {
        let input = [lhs.to_be_bytes(), rhs.to_be_bytes()].concat();
        let (a, b) = (u128::from(lhs), u128::from(rhs));
        for (op, result) in [
            (b'+', Some(a + b)),
            (b'-', a.checked_sub(b)),
            (b'*', Some(a * b)),
            (b'/', a.checked_div(b)),
        ] {
            let expected = result
                .filter(|&sat| sat <= u128::from(MAX_MONEY))
                .map(|sat| (sat as u64).to_be_bytes());
            compare(op, &input, expected.as_ref().map(|v| v.as_slice()));
        }
    }
}

#[test]
fn field_bits_survive_encoding_and_decoding() {
    let boundaries = [
        0,
        1,
        2,
        THRESHOLD - 1,
        THRESHOLD,
        THRESHOLD + 1,
        FINAL - 1,
        FINAL,
    ];
    for raw in boundaries
        .into_iter()
        .chain((0..32).flat_map(|bit| [1u32 << bit, 0x1234_abcd_u32.rotate_left(bit)]))
    {
        let wire = raw.to_le_bytes();
        let value =
            u32::from_le_bytes(decode_from_slice_with_decoder::<ArrayDecoder<4>>(&wire).unwrap());
        for &op in b"VSL" {
            compare(op, &raw.to_be_bytes(), Some(&wire));
        }
        compare(b'v', &wire, Some(&value.to_be_bytes()));
        let mut decoded = value.to_be_bytes().to_vec();
        decoded.push(u8::from(value == FINAL));
        compare(b's', &wire, Some(&decoded));
        decoded[4] = u8::from(value >= THRESHOLD);
        compare(b'l', &wire, Some(&decoded));
    }
}

fn check_outpoint(wire: &[u8; 36]) {
    type OutPoint = Decoder2<ArrayDecoder<32>, ArrayDecoder<4>>;
    let (mut txid, index) = decode_from_slice_with_decoder::<OutPoint>(wire).unwrap();
    txid.reverse();
    let vout = u32::from_le_bytes(index);
    let mut fields = txid.to_vec();
    fields.extend(vout.to_be_bytes());
    compare(b'O', &fields, Some(wire));
    fields.push(u8::from(txid == [0; 32] && vout == u32::MAX));
    compare(b'o', wire, Some(&fields));
}

#[test]
fn outpoint_byte_order_and_null_sentinel() {
    check_outpoint(CORE_OUTPOINT);
    for index in [0u32, 1, 0x1234_abcd, u32::MAX] {
        let mut wire = [0; 36];
        wire[32..].copy_from_slice(&index.to_le_bytes());
        check_outpoint(&wire);
        wire[..32].copy_from_slice(&CORE_OUTPOINT[..32]);
        check_outpoint(&wire);
    }
    let mut null = [0; 36];
    null[32..].fill(0xff);
    for i in 0..32 {
        let mut non_null = null;
        non_null[i] = 1;
        check_outpoint(&non_null);
    }
}

#[test]
fn malformed_widths() {
    fn reject<const N: usize>(ops: &[u8], wire: &[u8; N]) {
        let trailing = [wire.as_slice(), &[0xa5]].concat();
        for len in (0..N).chain([N + 1]) {
            let bytes = &trailing[..len];
            assert!(decode_from_slice_with_decoder::<ArrayDecoder<N>>(bytes).is_err());
            for &op in ops {
                compare(op, bytes, None);
            }
        }
    }
    reject(b"vsl", &THRESHOLD.to_le_bytes());
    reject(b"a", &MAX_MONEY.to_le_bytes());
    reject(b"o", CORE_OUTPOINT);
}

fn finality(lock: u32, height: u32, mtp: u32, sequences: &[u32], expected: bool) {
    let mut input = words(&[lock, height, mtp]);
    input.extend(words(sequences));
    compare(b'f', &input, Some(&[u8::from(expected)]));
}

#[test]
fn core_finality_and_strict_boundaries() {
    finality(100, 100, 0, &[FINAL, FINAL], true);
    finality(100, 100, 0, &[FINAL, FINAL - 1], false);
    finality(100, 100, 0, &[FINAL - 1, FINAL], false);
    finality(0, 0, 0, &[0], true);
    finality(100, 100, 0, &[], true);
    finality(100, 100, 0, &[FINAL, 0, FINAL], false);
    for lock in [1, THRESHOLD - 1, THRESHOLD, THRESHOLD + 1, u32::MAX] {
        for candidate in [lock - 1, lock, lock.saturating_add(1)] {
            let (height, mtp) = if lock < THRESHOLD {
                (candidate, u32::MAX)
            } else {
                (0, candidate)
            };
            finality(lock, height, mtp, &[FINAL - 1], lock < candidate);
            finality(lock, height, mtp, &[FINAL], true);
        }
    }
}

#[test]
fn bip65_decoded_operand() {
    for lock in [0, 1, THRESHOLD - 1, THRESHOLD, THRESHOLD + 1, u32::MAX] {
        let n = i64::from(lock);
        for operand in [
            i64::MIN,
            -1,
            0,
            n - 1,
            n,
            n + 1,
            n + (1i64 << 32), // A five-byte operand would match after truncation.
            i64::from(THRESHOLD - 1),
            i64::from(THRESHOLD),
            i64::MAX,
        ] {
            for sequence in [0, FINAL - 1, FINAL] {
                let mut input = words(&[lock, sequence]);
                input.extend(operand.to_be_bytes());
                let allowed = sequence != FINAL
                    && (0..=n).contains(&operand)
                    && (operand < i64::from(THRESHOLD)) == (lock < THRESHOLD);
                compare(b'c', &input, Some(&[u8::from(allowed)]));
            }
        }
    }
}

// Core computes the last invalid height or previous median time past.
fn relative(version: u32, sequence: u32, coinbase: bool, confirmed: [u32; 2], candidate: [u32; 2]) {
    let mut input = words(&[version, sequence, u32::from(coinbase)]);
    input.extend(words(&confirmed));
    input.extend(words(&candidate));
    if version < 2 || coinbase || sequence & 0x8000_0000 != 0 {
        compare(b'r', &input, Some(&[]));
        return;
    }
    let units = sequence as u16;
    let is_time = sequence & 0x0040_0000 != 0;
    let axis = usize::from(is_time);
    let delay = i64::from(units) * if is_time { 512 } else { 1 };
    let last_invalid = i64::from(confirmed[axis]) + delay - 1;
    let satisfied = last_invalid < i64::from(candidate[axis]);
    let [hi, lo] = units.to_be_bytes();
    compare(
        b'r',
        &input,
        Some(&[u8::from(is_time), hi, lo, u8::from(satisfied)]),
    );
}

#[test]
fn core_version_gate_and_bip68_flags() {
    for version in [0, 1, 2, 0x8000_0000, u32::MAX] {
        for height in [100, 101] {
            relative(version, 1, false, [100, 0], [height, 0]);
        }
    }
    for sequence in [0, 1, 0x0040_0001, 0x8000_0000, 0x8040_ffff, FINAL] {
        for coinbase in [false, true] {
            relative(2, sequence, coinbase, [0, 0], [0, 0]);
        }
    }
}

#[test]
fn bip68_first_valid_block_and_time() {
    for units in [0u32, 1, 2, 0x1234, 0xffff] {
        for reserved in [0, 0x7fbf_0000] {
            let blocks = reserved | units;
            let seconds = blocks | (1 << 22);
            for offset in [-1i64, 0, 1] {
                let height = (100 + i64::from(units) + offset) as u32;
                let mtp = (1_000_000 + i64::from(units) * 512 + offset) as u32;
                relative(2, blocks, false, [100, 0], [height, u32::MAX]);
                relative(2, seconds, false, [0, 1_000_000], [u32::MAX, mtp]);
            }
            for sequence in [blocks, seconds] {
                relative(2, sequence, false, [u32::MAX; 2], [u32::MAX; 2]);
            }
        }
    }
}
