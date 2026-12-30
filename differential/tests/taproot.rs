mod common;

use bitcoin_consensus_encoding::{CompactSizeEncoder, EncoderByteIter};
use bitcoin_hashes::sha256;

const BINARY: &str = "../bazel-bin/differential/taproot/taproot";
const G: &str = "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn tagged(tag: &[u8], message: &[u8]) -> [u8; 32] {
    let prefix = sha256::Hash::hash(tag).to_byte_array();
    sha256::Hash::hash_byte_chunks([prefix.as_slice(), &prefix, message]).to_byte_array()
}

fn leaf(version: u8, script: &[u8]) -> [u8; 32] {
    let mut message = vec![version];
    message.extend(EncoderByteIter::new(CompactSizeEncoder::new(script.len())));
    message.extend_from_slice(script);
    let hash = tagged(b"TapLeaf", &message);
    let request = [&[version][..], script].concat();
    common::compare(BINARY, b'l', &request, Some(&hash));
    hash
}

fn branch(a: &[u8], b: &[u8]) -> [u8; 32] {
    let hash = tagged(b"TapBranch", &[a.min(b), a.max(b)].concat());
    common::compare(BINARY, b'b', &[a, b].concat(), Some(&hash));
    hash
}

fn verify(output: &[u8], script: &[u8], control: &[u8], valid: bool) {
    let size = u16::try_from(control.len()).unwrap().to_le_bytes();
    let request = [output, &size, control, script].concat();
    common::compare(BINARY, b'v', &request, valid.then_some(&[]));
}

#[test]
fn bip341_wallet_outputs() {
    for row in include_str!("../../vectors/taproot/keys.csv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = row.split(',').map(unhex).collect();
        let [internal, root, tweak, output] = fields.as_slice() else {
            panic!("malformed wallet fixture")
        };
        let input = [internal.as_slice(), root].concat();
        assert_eq!(tagged(b"TapTweak", &input).as_slice(), tweak);
        common::compare(
            BINARY,
            b'p',
            &input,
            Some(&[tweak.as_slice(), output].concat()),
        );
    }
    for invalid in [[0; 32], [0xff; 32]] {
        common::compare(BINARY, b'p', &invalid, None);
    }
}

#[test]
fn bip341_wallet_control_blocks() {
    for row in include_str!("../../vectors/taproot/paths.csv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = row.split(',').collect();
        let [output, version, script, hash, block] = fields.as_slice() else {
            panic!("malformed path fixture")
        };
        let output = unhex(output);
        let script = unhex(script);
        let block = unhex(block);
        assert_eq!(
            leaf(version.parse().unwrap(), &script).as_slice(),
            unhex(hash)
        );
        verify(&output, &script, &block, true);

        for (index, mask) in [(0, 1), (0, 2), (1, 1), (block.len() - 1, 1)] {
            let mut changed = block.clone();
            changed[index] ^= mask;
            verify(&output, &script, &changed, false);
        }
        verify(&output, &script[1..], &block, false);
        let mut partial = block.clone();
        partial.push(0);
        verify(&output, &script, &partial, false);
        let mut changed = output.clone();
        changed[31] ^= 1;
        verify(&changed, &script, &block, false);
    }
}

#[test]
fn script_sizes_and_lexicographic_branches() {
    for size in [0, 1, 252, 253, 254, 65535, 65536] {
        leaf(0xc0, &vec![0x51; size]);
    }
    let a = [0x7f; 32];
    for index in [0, 15, 16, 31] {
        let mut b = a;
        b[index] = 0x80;
        b[index + 1..].fill(0);
        assert_eq!(branch(&a, &b), branch(&b, &a));
    }
    branch(&a, &a);
}

#[test]
fn exact_path_width_and_depth() {
    // Both output keys commit to their entire paths. Only the second exceeds BIP341's limit.
    let max = unhex("3277f4173500e95f7cede2f860548e7dc031fac8a10c9183fe5c828b40657953");
    let over = unhex("4f5a69e6f68b691c888d80a0785bfcff0e812c16a5357f6320d58815f076ab3c");
    let mut block = vec![0xc1];
    block.extend(unhex(G));
    for i in 0..128 {
        block.extend([i; 32]);
    }
    verify(&max, &[0x51], &block, true);
    for len in [0, 1, 32, 34, 64, 66, 4128] {
        verify(&max, &[0x51], &block[..len], false);
    }
    block.push(128);
    verify(&max, &[0x51], &block, false);
    block.extend([128; 31]);
    block[0] = 0xc0;
    verify(&over, &[0x51], &block, false);
}
