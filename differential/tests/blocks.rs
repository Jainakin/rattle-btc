mod common;

use bitcoin_consensus_encoding::{CompactSizeEncoder, EncoderByteIter};
use bitcoin_hashes::sha256d;
use std::io::Write;
use std::process::{Command, Stdio};

const BINARY: &str = "../bazel-bin/differential/blocks/blocks";
const FIXTURES: &str = include_str!("../../vectors/blocks/blocks.csv");

fn count(n: usize) -> Vec<u8> {
    EncoderByteIter::new(CompactSizeEncoder::new(n)).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    sha256d::Hash::hash(bytes).to_byte_array()
}

// Compute the root even for repeated subtrees, so the mutation cases
// have the same header as their unmutated counterparts.
fn merkle(mut level: Vec<[u8; 32]>) -> [u8; 32] {
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|pair| {
                let right = pair.last().unwrap();
                sha256d::Hash::hash_byte_chunks([&pair[0], right]).to_byte_array()
            })
            .collect();
    }
    level[0]
}

fn commitments(block: &[u8], active: u8, verdict: [u8; 3]) {
    common::compare(
        BINARY,
        b'C',
        &[&[active][..], block].concat(),
        Some(&verdict),
    );
}

fn wire(block: &[u8], stripped: &[u8]) {
    let weight = u32::try_from(3 * stripped.len() + block.len()).unwrap();
    let mut reply = weight.to_le_bytes().to_vec();
    reply.extend(hash(&block[..80]));
    reply.extend(block);
    common::compare(BINARY, b'B', block, Some(&reply));
    common::compare(BINARY, b'S', block, Some(stripped));
}

#[test]
fn genesis_and_historical_blocks() {
    assert_eq!(FIXTURES.lines().skip(1).count(), 13);
    for row in FIXTURES.lines().skip(1) {
        let fields: Vec<_> = row.split(',').collect();
        let [network, active, display, offsets, raw] = fields[..] else {
            panic!("invalid fixture");
        };
        let network = match network {
            "mainnet" => 0,
            "testnet" => 1,
            _ => panic!("unknown network"),
        };
        let block = unhex(raw);
        let header = &block[..80];
        let mut expected = unhex(display);
        expected.reverse();
        assert_eq!(hash(header).as_slice(), expected);
        let mut stripped = block[..81].to_vec();
        let mut txids = Vec::new();
        let mut wtxids = Vec::new();
        let mut start = 81;
        for offset in offsets.split_ascii_whitespace() {
            let (stack, end) = offset.split_once(':').unwrap_or(("", offset));
            let end: usize = end.parse().unwrap();
            let tx = &block[start..end];
            let base_start = stripped.len();
            if stack.is_empty() {
                stripped.extend(tx);
            } else {
                let stack: usize = stack.parse().unwrap();
                assert_eq!(&tx[4..6], &[0, 1]);
                stripped.extend(&tx[..4]);
                stripped.extend(&block[start + 6..stack]);
                stripped.extend(&block[end - 4..end]);
                let mut changed = block.clone();
                changed[end - 5] ^= 1; // Last witness byte, before lock time.
                commitments(&changed, 1, [1, 0, 0]);
            }
            txids.push(hash(&stripped[base_start..]));
            wtxids.push(if wtxids.is_empty() { [0; 32] } else { hash(tx) });
            start = end;
        }
        assert_eq!(start, block.len());
        assert_eq!(count(txids.len()), &block[80..81]);
        let roots = [merkle(txids), merkle(wtxids)];
        assert_eq!(roots[0], header[36..68]);
        common::compare(BINARY, b'H', header, Some(&[header, &expected].concat()));
        common::compare(BINARY, b'P', &[&[network][..], header].concat(), Some(&[1]));
        wire(&block, &stripped);
        common::compare(BINARY, b'R', &block, Some(roots.as_flattened()));
        commitments(&block, active.parse().unwrap(), [1, 1, 1]);
        if stripped != block {
            commitments(&block, 0, [1, 0, 0]);
            commitments(&stripped, 1, [1, 0, 0]);
            commitments(&stripped, 0, [1, 1, 1]);
        }
    }
}

struct Tx {
    base: Vec<u8>,
    full: Vec<u8>,
}

// Tag zero has the coinbase outpoint. All outputs pay zero satoshis.
fn tx(tag: u8, scripts: &[&[u8]], stack: &[&[u8]]) -> Tx {
    let mut body = vec![1];
    body.extend([tag; 32]);
    body.extend([0xff; 4]);
    body.extend([2, 1, 1]);
    body.extend([0xff; 4]);
    body.extend(count(scripts.len()));
    for script in scripts {
        body.extend([0; 8]);
        body.extend(count(script.len()));
        body.extend_from_slice(script);
    }
    let version = &1u32.to_le_bytes()[..];
    let base = [version, &body, &[0; 4]].concat();
    let full = if stack.is_empty() {
        base.clone()
    } else {
        let mut items = count(stack.len());
        for item in stack {
            items.extend(count(item.len()));
            items.extend_from_slice(item);
        }
        [version, &[0, 1], &body, &items, &[0; 4]].concat()
    };
    Tx { base, full }
}

fn generated(txs: &[Tx]) -> Vec<u8> {
    let mut block = vec![0xff; 80];
    let root = merkle(txs.iter().map(|tx| hash(&tx.base)).collect());
    block[36..68].copy_from_slice(&root);
    block.extend(count(txs.len()));
    for tx in txs {
        block.extend(&tx.full);
    }
    block
}

#[test]
fn duplicate_siblings_and_subtrees() {
    for (n, repeat_from) in [(3, 2), (6, 4)] {
        let mut txs: Vec<_> = (0..n).map(|tag| tx(tag, &[&[0x51]], &[])).collect();
        let mut block = generated(&txs);
        commitments(&block, 1, [1, 1, 1]);
        block[36] ^= 1;
        commitments(&block, 1, [0, 1, 0]);
        block[36] ^= 1;
        txs.extend((repeat_from..n).map(|tag| tx(tag, &[&[0x51]], &[])));
        let duplicate = generated(&txs);
        assert_eq!(&duplicate[..80], &block[..80]);
        commitments(&duplicate, 1, [0, 1, 0]);
        common::compare(BINARY, b'R', &duplicate, None);
    }
}

#[test]
fn coinbase_position() {
    let empty = [0; 81];
    wire(&empty, &empty);
    common::compare(BINARY, b'R', &empty, Some(&[0; 64]));
    commitments(&empty, 1, [1, 0, 0]);
    commitments(&generated(&[tx(1, &[&[]], &[])]), 1, [1, 0, 0]);
    let extra = generated(&[tx(0, &[&[]], &[]), tx(0, &[&[0x51]], &[])]);
    commitments(&extra, 1, [1, 1, 0]);
}

#[test]
fn highest_matching_output_and_reserved_value() {
    let reserved = [0x42; 32];
    let mut good = vec![0x6a, 0x24, 0xaa, 0x21, 0xa9, 0xed];
    good.extend(hash(&[[0; 32], reserved].concat()));
    let mut bad = good.clone();
    bad[37] ^= 1;
    let mut extended = good.clone();
    extended.extend([0xff, 0]);
    let mut wrong_magic = bad.clone();
    wrong_magic[5] ^= 1;
    let coinbase = |scripts: &[&[u8]], stack: &[&[u8]]| generated(&[tx(0, scripts, stack)]);
    let stack: &[&[u8]] = &[&reserved];
    let valid = coinbase(&[&bad, &extended, &bad[..37], &wrong_magic], stack);
    commitments(&valid, 1, [1, 1, 1]);
    commitments(&valid, 0, [1, 0, 0]);
    commitments(&coinbase(&[&good, &bad], stack), 1, [1, 0, 0]);
    commitments(&coinbase(&[&bad[..37]], stack), 1, [1, 0, 0]);
    commitments(&coinbase(&[&good], &[]), 0, [1, 1, 1]);
    for invalid in [
        &[][..],
        &[&[][..]],
        &[&reserved[..31]],
        &[&[0x42; 33][..]],
        &[&reserved[..], &[]],
    ] {
        commitments(&coinbase(&[&good], invalid), 1, [1, 0, 0]);
    }
    let uncommitted = generated(&[tx(0, &[&[]], &[]), tx(1, &[&[]], &[&[]])]);
    commitments(&uncommitted, 1, [1, 0, 0]);
    commitments(&uncommitted, 0, [1, 0, 0]);
}

#[test]
fn count_framing_and_truncation() {
    for n in [1, 252, 253] {
        let mut block = vec![0; 80];
        block.extend(count(n));
        block.extend(vec![0; 10 * n]); // Minimum-size wire transactions.
        wire(&block, &block);
        block.pop();
        common::compare(BINARY, b'B', &block, None);
    }
    let txs = [tx(0, &[&[]], &[]), tx(1, &[&[]], &[&[0; 32]])];
    let block = generated(&txs);
    wire(&block, &[&block[..81], &txs[0].base, &txs[1].base].concat());
    let header = &block[..80];
    common::compare(BINARY, b'H', &block[..79], None);
    common::compare(BINARY, b'H', &block[..81], None);
    common::compare(BINARY, b'P', &[&[0][..], header].concat(), Some(&[0]));
    for end in 0..block.len() {
        common::compare(BINARY, b'B', &block[..end], None);
    }
    common::compare(BINARY, b'B', &[&block[..], &[0]].concat(), None);
    for prefix in [
        &[1][..],
        &[3],
        &[253, 2, 0],
        &[254, 2, 0, 0, 0],
        &[255, 2, 0, 0, 0, 0, 0, 0, 0],
        &[255; 9],
    ] {
        let bad = [header, prefix, &block[81..]].concat();
        common::compare(BINARY, b'B', &bad, None);
    }
    for end in [1, 2, 4, 8] {
        common::compare(BINARY, b'B', &[header, &[255; 8][..end]].concat(), None);
    }
    common::compare(BINARY, b'C', &[&[2][..], &block].concat(), None);
}

#[test]
fn complete_blocks_at_the_wire_limit() {
    // Keep multi-megabyte requests and replies out of failure diagnostics.
    for size in [4_000_000, 4_000_001] {
        let mut block = vec![0; 81 + 55];
        block[80] = 1;
        block[81 + 4] = 1;
        block[81 + 46] = 1;
        block.extend(count(size - 81 - 64));
        block.resize(size, 0);
        let mut child = Command::new(BINARY)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"B").unwrap();
        stdin.write_all(&block).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        if size == 4_000_000 {
            assert_eq!(output.status.code(), Some(0));
            assert_eq!(&output.stdout[..4], &16_000_000u32.to_le_bytes());
            assert_eq!(&output.stdout[4..36], &hash(&block[..80]));
            assert!(output.stdout[36..] == block);
        } else {
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
        }
    }
}
