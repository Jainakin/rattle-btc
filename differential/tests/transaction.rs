mod common;

use bitcoin_consensus_encoding::{CompactSizeEncoder, EncoderByteIter};
use bitcoin_hashes::sha256d;

const BINARY: &str = "../bazel-bin/differential/transaction/transaction";
const MAX_MONEY: u64 = 2_100_000_000_000_000;

fn check(stripped: &[u8], full: &[u8]) {
    let weight = 3 * stripped.len() + full.len();
    let vsize = weight.div_ceil(4);
    let mut expected = Vec::new();
    expected.extend_from_slice(&sha256d::Hash::hash(stripped).to_byte_array());
    expected.extend_from_slice(&sha256d::Hash::hash(full).to_byte_array());
    expected.extend_from_slice(&(weight as u64).to_be_bytes());
    expected.extend_from_slice(&(vsize as u64).to_be_bytes());
    expected.extend_from_slice(stripped);
    expected.extend_from_slice(full);
    common::compare(BINARY, b'T', full, Some(&expected));
}

fn reject(bytes: &[u8]) {
    common::compare(BINARY, b'T', bytes, None);
}

#[test]
fn core_transactions() {
    // Missing outputs fail CheckTransaction but still have a wire encoding.
    for bytes in [
        include_bytes!("../../vectors/transaction/legacy.bin").as_slice(),
        include_bytes!("../../vectors/transaction/no-outputs.bin"),
    ] {
        check(bytes, bytes);
    }
    for (full, witness_start) in [
        (
            include_bytes!("../../vectors/transaction/p2wpkh.bin").as_slice(),
            83,
        ),
        (include_bytes!("../../vectors/transaction/mixed.bin"), 222),
    ] {
        assert_eq!(&full[4..6], &[0, 1]);
        let base = [&full[..4], &full[6..witness_start], &full[full.len() - 4..]].concat();
        check(&base, full);
        check(&base, &base);
    }
    reject(include_bytes!("../../vectors/transaction/negative.bin"));
    reject(include_bytes!(
        "../../vectors/transaction/above-maximum.bin"
    ));
}

fn count(n: usize) -> Vec<u8> {
    EncoderByteIter::new(CompactSizeEncoder::new(n)).collect()
}

fn field(size: usize, seed: u8) -> Vec<u8> {
    let mut field = count(size);
    field.extend((0..size).map(|i| seed.wrapping_add((i * 73) as u8)));
    field
}

#[test]
fn generated_across_compact_size_boundaries() {
    for (seed, size) in [0, 1, 2, 3, 4, 75, 76, 252, 253, 254, 65535, 65536]
        .into_iter()
        .enumerate()
    {
        let version = u32::MAX.rotate_right(seed as u32) ^ seed as u32;
        let mut body = count(2);
        for (id, seq) in [(0x12, u32::MAX), (0xf7, 0x8040_0000)] {
            body.extend([id; 32]);
            body.extend((seed as u32).to_le_bytes());
            body.extend(field(size, id));
            body.extend(seq.to_le_bytes());
        }
        body.extend(count(2));
        for amount in [0, MAX_MONEY] {
            body.extend(amount.to_le_bytes());
            body.extend(field(size, 0x51));
        }
        let start = version.to_le_bytes();
        let end = (500_000_000 + seed as u32).to_le_bytes();
        let stripped = [start.as_slice(), &body, &end].concat();
        check(&stripped, &stripped);
        // One empty stack, then two items. The first item has length zero.
        let witness = [count(0), count(2), field(0, 0), field(size, 0x9e)].concat();
        let full = [start.as_slice(), &[0, 1], &body, &witness, &end].concat();
        check(&stripped, &full);
    }
}

#[test]
fn multi_byte_vector_counts() {
    for size in [252, 253] {
        let mut body = count(size);
        for i in 0..size {
            body.extend([i as u8; 36]);
            body.extend([0; 5]);
        }
        body.extend(count(size));
        body.extend(vec![0; 9 * size]);
        let mut stacks = count(size);
        stacks.extend(vec![0; size]); // Empty items on input zero.
        stacks.extend(vec![0; size - 1]); // Empty stacks on the remaining inputs.
        let stripped = [&[2, 0, 0, 0][..], &body, &[0; 4]].concat();
        let full = [&[2, 0, 0, 0, 0, 1][..], &body, &stacks, &[0; 4]].concat();
        check(&stripped, &full);
    }
}

#[test]
fn reject_truncated_noncanonical_and_superfluous_witness() {
    check(&[0; 10], &[0; 10]);
    let mut base = [0; 60];
    base[4] = 1;
    base[46] = 1;
    let full = [&base[..4], &[0, 1], &base[4..56], &[1, 0], &base[56..]].concat();
    check(&base, &full);
    for bytes in [base.as_slice(), full.as_slice()] {
        for prefix in 0..bytes.len() {
            reject(&bytes[..prefix]);
        }
        reject(&[bytes, &[0]].concat());
    }
    // Reject an all-empty stack and any optional flag other than 1.
    reject(&[&full[..58], &[0], &base[56..]].concat());
    for flag in [0, 2, 3, 128, 255] {
        let mut bad = full.clone();
        bad[5] = flag;
        reject(&bad);
    }
    // CompactSize locations: inputs, scriptSig, outputs, scriptPubKey,
    // witness count, and the length of its first item.
    for i in [6, 43, 48, 57, 58, 59] {
        for prefix in [
            &[253, full[i], 0][..],
            &[254, full[i], 0, 0, 0],
            &[254, 1, 0, 0, 2],
            &[255; 9],
        ] {
            reject(&[&full[..i], prefix, &full[i + 1..]].concat());
        }
    }
}

#[test]
fn complete_transactions_at_the_wire_limit() {
    // One input, one output and a five-byte script length cost 64 bytes.
    for n in [4_000_000 - 64, 4_000_001 - 64] {
        let mut bytes = vec![0; 55];
        bytes[4] = 1;
        bytes[46] = 1;
        bytes.extend(field(n, 0x51));
        bytes.extend([0; 4]);
        let response = (n as u64).to_be_bytes();
        common::compare(
            BINARY,
            b'B',
            &bytes,
            (bytes.len() == 4_000_000).then_some(&response),
        );
    }
}
