mod common;

use bdk_chain::bitcoin::consensus::{deserialize, serialize};
use bdk_chain::bitcoin::{
    block::Header, constants::genesis_block, hashes::Hash, hex::FromHex, BlockHash, Network,
};
use bdk_chain::{local_chain::LocalChain, BlockId, CheckPoint};
use std::collections::BTreeMap;

const BINARY: &str = "../bazel-bin/differential/chain/chain";

fn id(height: u32, header: Header) -> BlockId {
    BlockId {
        height,
        hash: header.block_hash(),
    }
}

// Synthetic descendants exercise linkage only. There is no proof-of-work check.
fn child(parent: Header, nonce: u32) -> Header {
    Header {
        prev_blockhash: parent.block_hash(),
        nonce,
        ..parent
    }
}

fn put_id(out: &mut Vec<u8>, block: BlockId) {
    out.extend(block.height.to_le_bytes());
    out.extend(block.hash.to_byte_array());
}

struct Sequence {
    chain: LocalChain,
    // BDK stores only IDs. Keep the original header bytes for surviving IDs.
    headers: BTreeMap<BlockId, Header>,
    request: Vec<u8>,
    snapshots: Vec<Vec<u8>>,
}

impl Sequence {
    fn new(genesis: Header) -> Self {
        let hash = genesis.block_hash();
        Self {
            chain: LocalChain::from_genesis_hash(hash).0,
            headers: BTreeMap::new(),
            request: hash.to_byte_array().to_vec(),
            snapshots: vec![],
        }
    }

    fn record(&mut self, accepted: bool) -> bool {
        let blocks: Vec<_> = self
            .chain
            .iter_checkpoints()
            .map(|cp| cp.block_id())
            .collect();
        self.headers.retain(|id, _| blocks.contains(id));
        let mut expected = vec![u8::from(accepted)];
        expected.extend(u32::try_from(blocks.len()).unwrap().to_le_bytes());
        for block in blocks.into_iter().rev() {
            put_id(&mut expected, block);
            expected.push(u8::from(self.headers.contains_key(&block)));
            if let Some(header) = self.headers.get(&block) {
                expected.extend(serialize(header));
            }
        }
        self.snapshots.push(expected);
        accepted
    }

    fn encode_update(&mut self, blocks: &[BlockId]) {
        self.request.push(0);
        self.request
            .extend(u32::try_from(blocks.len()).unwrap().to_le_bytes());
        for &block in blocks {
            put_id(&mut self.request, block);
        }
    }

    fn update(&mut self, blocks: &[BlockId]) -> bool {
        self.encode_update(blocks);
        let accepted = CheckPoint::from_block_ids(blocks.iter().copied())
            .is_ok_and(|update| self.chain.apply_update(update).is_ok());
        self.record(accepted)
    }

    fn header(&mut self, height: u32, header: Header, anchor: Option<BlockId>) -> bool {
        self.request.push(if anchor.is_some() { 2 } else { 1 });
        self.request.extend(height.to_le_bytes());
        self.request.extend(serialize(&header));
        let accepted = match anchor {
            Some(block) => {
                put_id(&mut self.request, block);
                self.chain
                    .apply_header_connected_to(&header, height, block)
                    .is_ok()
            }
            None => self.chain.apply_header(&header, height).is_ok(),
        };
        if accepted {
            self.headers.insert(id(height, header), header);
        }
        self.record(accepted)
    }

    #[track_caller]
    fn compare(&self) {
        let reply = common::accepted(BINARY, b'C', &self.request);
        let mut rest = reply.as_slice();
        for (step, snapshot) in self.snapshots.iter().enumerate() {
            assert_eq!(
                rest.get(..snapshot.len()),
                Some(snapshot.as_slice()),
                "step {step}"
            );
            rest = &rest[snapshot.len()..];
        }
        assert!(rest.is_empty());
    }
}

#[test]
fn bip158_testnet_headers() {
    // Heights in bip-0158/testnet-19.json order. See vectors/README.md.
    let heights = [
        0, 2, 3, 15007, 49291, 180480, 926485, 987876, 1263442, 1414221,
    ];
    let mut rows = include_str!("../../vectors/blocks/blocks.csv")
        .lines()
        .skip(2);
    let genesis = genesis_block(Network::Testnet).header;
    let mut sequence = Sequence::new(genesis);
    let mut anchor = id(0, genesis);
    for height in heights {
        let fields: Vec<_> = rows.next().unwrap().split(',').collect();
        let bytes = Vec::from_hex(&fields[4][..160]).unwrap();
        let header: Header = deserialize(&bytes).unwrap();
        assert_eq!(header.block_hash().to_string(), fields[2]);
        if height == 2 {
            assert!(!sequence.header(height, header, None));
        }
        assert!(sequence.header(height, header, Some(anchor)));
        assert!(sequence.header(height, header, None));
        anchor = id(height, header);
    }
    sequence.compare();
}

#[test]
fn sparse_backfills_commute_and_replay() {
    let genesis = genesis_block(Network::Regtest).header;
    let mut blocks = vec![id(0, genesis)];
    let mut tip = genesis;
    for height in 1..=8 {
        tip = child(tip, height);
        blocks.push(id(height, tip));
    }
    let fill = |order: [usize; 4]| {
        let mut s = Sequence::new(genesis);
        assert!(s.update(&[blocks[0], blocks[8]]));
        assert!(s.header(8, tip, None)); // Attach to an existing hash-only checkpoint.
        for i in order {
            let update = [blocks[i], blocks[i + 1], blocks[8]];
            assert!(s.update(&update));
            assert!(s.update(&update));
        }
        s.compare();
        s.snapshots.pop().unwrap()
    };
    assert_eq!(fill([0, 2, 4, 6]), fill([6, 4, 2, 0]));
}

#[test]
fn forks_at_each_depth_drop_displaced_headers() {
    let genesis = genesis_block(Network::Regtest).header;
    for split in 1..=6 {
        let mut s = Sequence::new(genesis);
        let mut original = vec![genesis];
        for height in 1..=8 {
            let next = child(*original.last().unwrap(), height);
            assert!(s.header(height, next, None));
            original.push(next);
        }
        let parent = original[split - 1];
        let fork = child(parent, 100);
        let tip = child(fork, 101);
        let h = u32::try_from(split).unwrap();
        let anchor = id(h - 1, parent);
        assert!(!s.header(h + 1, tip, None)); // No common checkpoint.
        assert!(s.header(h + 1, tip, Some(anchor)));
        assert!(s.header(h, fork, None));
        assert!(s.header(h + 1, tip, Some(id(h + 1, tip))));
        // Restoring a displaced ID alone must not resurrect its header.
        assert!(s.update(&[anchor, id(h, original[split]), id(8, original[8])]));
        assert!(s.header(h, original[split], Some(anchor)));
        s.compare();
    }
}

#[test]
fn reject_ambiguous_updates_and_inconsistent_anchors_atomically() {
    let g = genesis_block(Network::Regtest).header;
    let a = child(g, 1);
    let b = child(a, 2);
    let c = child(b, 3);
    let d = child(c, 4);
    let mut s = Sequence::new(g);
    let [zero, one, two, three, four] = [id(0, g), id(1, a), id(2, b), id(3, c), id(4, d)];
    assert!(s.header(0, g, None));
    assert!(!s.header(1, child(genesis_block(Network::Bitcoin).header, 1), None));
    assert!(s.update(&[zero, two, four]));
    assert!(!s.update(&[]));
    assert!(!s.update(&[zero, two, one]));
    assert!(!s.update(&[zero, two, two]));
    assert!(!s.update(&[zero, two, id(2, child(a, 42))]));
    assert!(!s.update(&[id(0, genesis_block(Network::Bitcoin).header)]));
    assert!(!s.update(&[three]));
    assert!(!s.update(&[zero, one]));
    assert!(!s.update(&[zero, three]));
    assert!(!s.update(&[zero, id(4, child(c, 42))])); // Old height 2 unresolved.
    assert!(!s.header(3, c, Some(four)));
    assert!(!s.header(3, c, Some(id(3, child(b, 42)))));
    assert!(!s.header(3, c, Some(id(2, child(a, 42)))));
    assert!(s.header(2, b, Some(zero)));
    assert!(!s.header(3, c, Some(two)));
    assert!(s.header(4, d, None));
    assert!(s.header(3, c, Some(two)));
    s.compare();
}

#[test]
fn max_height_and_shorter_replacement() {
    let g = genesis_block(Network::Regtest).header;
    let mut s = Sequence::new(g);
    let high = Header {
        prev_blockhash: BlockHash::from_byte_array([0xa5; 32]),
        ..g
    };
    let tip = child(high, 2);
    let max = u32::MAX;
    let zero = id(0, g);
    assert!(!s.header(max, tip, None));
    assert!(s.header(max, tip, Some(zero)));
    assert!(s.update(&[id(max, tip)]));
    assert!(s.update(&[zero, id(max - 1, Header { nonce: 3, ..high })]));
    s.compare();
}

#[test]
fn generated_sparse_connections() {
    // For each local subset of heights 2..4, enumerate all updates on
    // 1..4 (absent, matching or conflicting) with and without genesis.
    let g = genesis_block(Network::Regtest).header;
    let zero = id(0, g);
    let checkpoint = |height: u8, tag| BlockId {
        height: height.into(),
        hash: BlockHash::from_byte_array([tag; 32]),
    };
    for mask in 0..8 {
        let mut local = vec![zero, checkpoint(1, 1)];
        for h in 2..=4 {
            if mask & (1 << (h - 2)) != 0 {
                local.push(checkpoint(h, h));
            }
        }
        let mut s = Sequence::new(g);
        for code in 0..162 {
            // A fresh height 1 invalidates the entire previous suffix.
            assert!(s.update(&[zero, checkpoint(1, 99)]));
            assert!(s.update(&local));
            let mut update = Vec::new();
            if code % 2 != 0 {
                update.push(zero);
            }
            let mut digits = code / 2;
            for h in 1..=4 {
                match digits % 3 {
                    1 => update.push(checkpoint(h, h)),
                    2 => update.push(checkpoint(h, h + 10)),
                    _ => {}
                }
                digits /= 3;
            }
            s.update(&update);
        }
        s.compare();
    }
}

#[test]
fn correction_below_a_hash_only_agreement() {
    // BDK's test_local_chain.rs permits correcting an earlier, unverified ID.
    let g = genesis_block(Network::Regtest).header;
    let mut s = Sequence::new(g);
    let checkpoint = |height, tag| BlockId {
        height,
        hash: BlockHash::from_byte_array([tag; 32]),
    };
    let common = checkpoint(5, 5);
    assert!(s.update(&[id(0, g), checkpoint(2, 2), common, checkpoint(8, 8)]));
    assert!(s.update(&[checkpoint(2, 42), common]));
    s.compare();
}

#[test]
fn correction_cannot_remove_the_parent_of_a_stored_header() {
    let g = genesis_block(Network::Regtest).header;
    let replacement = child(g, 42);
    let parent = child(child(replacement, 2), 3);
    let tip = child(parent, 4);
    let zero = id(0, g);
    let one_a = id(1, child(g, 1));
    let one_b = id(1, replacement);
    let three = id(3, parent);
    let four = id(4, tip);
    let initial = [zero, one_a, three, four];
    let correction = [one_b, four];

    // With only IDs, BDK drops height 3 and keeps the agreement at 4.
    let mut ids = Sequence::new(g);
    assert!(ids.update(&initial));
    assert!(ids.update(&correction));
    let blocks: Vec<_> = ids
        .chain
        .iter_checkpoints()
        .map(|cp| cp.block_id())
        .collect();
    assert_eq!(blocks, [four, one_b, zero]);
    ids.compare();

    // Header 4 requires its parent. Reject atomically, then retry with 3.
    let mut s = Sequence::new(g);
    assert!(s.update(&initial));
    assert!(s.header(4, tip, None));
    s.encode_update(&correction);
    s.record(false);
    assert!(s.update(&[one_b, three, four]));
    s.compare();
}

#[test]
fn stored_header_contradictions() {
    let g = genesis_block(Network::Regtest).header;
    let a = child(g, 1);
    let b = child(a, 2);
    let mut s = Sequence::new(g);
    assert!(s.header(1, a, None));
    assert!(s.header(2, b, None));
    // BDK has no header bytes to check these claims against. A retained
    // header cannot acquire a different parent, even below an agreement.
    s.encode_update(&[id(1, child(g, 42)), id(2, b)]);
    s.record(false);
    assert!(s.header(3, child(b, 3), None));
    s.compare();

    let mut invalid = Sequence::new(a);
    invalid.request.push(1);
    invalid.request.extend(0u32.to_le_bytes());
    invalid.request.extend(serialize(&a)); // Genesis with nonzero prev_blockhash.
    invalid.record(false);
    invalid.compare();
}

#[test]
fn malformed_framing_never_yields_partial_snapshots() {
    let g = genesis_block(Network::Regtest).header;
    let mut s = Sequence::new(g);
    s.compare();
    for end in [0, 1, 31] {
        common::compare(BINARY, b'C', &s.request[..end], None);
    }
    assert!(s.header(0, g, None));
    for bad in [&[3][..], &[0, 255, 255, 255, 255]] {
        common::compare(BINARY, b'C', &[&s.request[..], bad].concat(), None);
    }
    for op in 0..3 {
        let start = s.request.len();
        match op {
            0 => assert!(s.update(&[id(0, g)])),
            1 => assert!(s.header(0, g, None)),
            _ => assert!(s.header(0, g, Some(id(0, g)))),
        }
        for end in start + 1..s.request.len() {
            common::compare(BINARY, b'C', &s.request[..end], None);
        }
    }
    s.compare();
}

#[test]
fn core_regtest_local_chain() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/chain.py", BINARY])
        .status()
        .unwrap();
    assert!(status.success());
}
