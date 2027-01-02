#[path = "common/chain.rs"]
mod chain;
mod common;

use bdk_chain::bitcoin::{
    block::Header, consensus::serialize, constants::genesis_block, hashes::Hash, Network,
    Transaction,
};
use bdk_chain::{local_chain::LocalChain, BlockId, ConfirmationBlockTime, TxGraph};
use chain::{block, count, external, genesis, point, put_block, tx, Observation, Watch, BINARY};
use Observation::{Anchor, Seen, Tx};

// Only ancestry and block identity matter here. Core supplies validated blocks separately.
fn child(parent: BlockId, nonce: u32) -> Header {
    Header {
        prev_blockhash: parent.hash,
        nonce,
        ..genesis_block(Network::Regtest).header
    }
}

fn put_apply(out: &mut Vec<u8>, height: u32, header: Header, txs: &[&Transaction]) {
    out.push(4);
    out.extend(height.to_le_bytes());
    out.extend(serialize(&header));
    count(out, txs.len());
    for tx in txs {
        let raw = serialize(*tx);
        count(out, raw.len());
        out.extend(raw);
    }
}

struct Replay<'a> {
    chain: LocalChain,
    base: TxGraph,
    blocks: Vec<(ConfirmationBlockTime, Vec<Transaction>)>,
    watched: &'a [Watch],
    request: Vec<u8>,
    replies: Vec<Vec<u8>>,
}

impl<'a> Replay<'a> {
    fn new(initial: &[Observation], watched: &'a [Watch]) -> Self {
        let hash = genesis().hash;
        let mut request = hash.to_byte_array().to_vec();
        let mut base = TxGraph::default();
        for &event in initial {
            chain::observe(&mut request, &mut base, event);
        }
        request.push(3);
        let mut s = Self {
            chain: LocalChain::from_genesis_hash(hash).0,
            base,
            blocks: vec![],
            watched,
            request,
            replies: vec![],
        };
        s.snapshot();
        s
    }

    fn tip(&self) -> BlockId {
        self.chain.tip().block_id()
    }

    fn apply(&mut self, height: u32, header: Header, txs: &[&Transaction]) -> bool {
        put_apply(&mut self.request, height, header, txs);
        // BDK permits chain replacements. This interface requires explicit disconnects.
        let tip = self.tip();
        let accepted =
            tip.height.checked_add(1) == Some(height) && tip.hash == header.prev_blockhash;
        if accepted {
            self.chain.apply_header(&header, height).unwrap();
            let anchor = ConfirmationBlockTime {
                block_id: self.tip(),
                confirmation_time: u64::from(header.time),
            };
            self.blocks
                .push((anchor, txs.iter().copied().cloned().collect()));
        }
        self.replies.push(vec![u8::from(accepted)]);
        self.snapshot();
        accepted
    }

    fn rollback(&mut self, expected: BlockId) -> bool {
        self.request.push(5);
        put_block(&mut self.request, expected);
        let accepted = expected == self.tip() && expected.height > 0;
        if accepted {
            self.chain.disconnect_from(expected).unwrap();
            self.blocks.pop().unwrap();
        }
        self.replies.push(vec![u8::from(accepted)]);
        self.snapshot();
        accepted
    }

    // Rebuild from surviving evidence. This oracle never saves a graph to undo a block.
    fn snapshot(&mut self) {
        chain::query(&mut self.request, 6, self.watched);
        let mut graph = self.base.clone();
        for (anchor, txs) in &self.blocks {
            for tx in txs {
                let _ = graph.insert_tx(tx.clone());
                let _ = graph.insert_anchor(tx.compute_txid(), *anchor);
            }
        }
        let mut out = vec![];
        let points: Vec<_> = self.chain.iter_checkpoints().collect();
        count(&mut out, points.len());
        for point in points.into_iter().rev() {
            put_block(&mut out, point.block_id());
        }
        let ids: Vec<_> = graph
            .list_ordered_canonical_txs(&self.chain, self.tip(), Default::default())
            .map(|tx| tx.tx_node.txid)
            .collect();
        count(&mut out, ids.len());
        for id in ids {
            out.extend(id.to_byte_array());
        }
        out.extend(chain::snapshot(&self.chain, &graph, self.watched));
        self.replies.push(out);
    }

    #[track_caller]
    fn compare(&self) {
        let reply = common::accepted(BINARY, b'R', &self.request);
        let mut rest = reply.as_slice();
        for (i, expected) in self.replies.iter().enumerate() {
            assert_eq!(
                rest.get(..expected.len()),
                Some(expected.as_slice()),
                "frame {i}"
            );
            rest = &rest[expected.len()..];
        }
        assert!(rest.is_empty());
    }
}

#[test]
fn generated_forks_restore_pending_conflicts_and_unspent_outputs() {
    for depth in 1..=4 {
        let funding = tx(depth, &[external(0)], &[100, 200]);
        let first = point(&funding, 0);
        let shared = point(&funding, 1);
        let left = tx(10, &[first, shared], &[280]);
        let spend = tx(11, &[point(&left, 0)], &[270]);
        let right = tx(12, &[shared], &[190]);
        let change = tx(13, &[point(&right, 0)], &[180]);
        let watched = [
            (false, shared),
            (true, first),
            (false, point(&left, 0)),
            (true, point(&spend, 0)),
            (false, point(&right, 0)),
            (true, point(&change, 0)),
        ];
        // After disconnect, a leaked left body would win on time. The right body
        // and its pending descendant were already present and must survive.
        let mut events = [
            Seen(left.compute_txid(), u64::MAX),
            Tx(&right),
            Seen(right.compute_txid(), 0),
            Seen(right.compute_txid(), 256),
            Anchor(right.compute_txid(), block(8, 3)),
            Seen(change.compute_txid(), 255),
            Tx(&change),
        ];
        let run = |events: &[Observation]| {
            let mut s = Replay::new(events, &watched);
            assert!(s.apply(1, child(genesis(), 1), &[&funding]));
            let fork = s.tip();
            let a = child(fork, 2);
            let b = child(fork, 3);
            assert!(s.apply(2, a, &[&left]));
            for n in 1..=depth {
                let txs: &[&Transaction] = if n == 1 { &[&spend] } else { &[] };
                assert!(s.apply(2 + n, child(s.tip(), 10 + n), txs));
            }
            for _ in 0..=depth {
                assert!(s.rollback(s.tip()));
            }
            assert_eq!(s.tip(), fork);
            assert!(s.apply(2, b, &[&right]));
            assert!(s.apply(3, child(s.tip(), 4), &[&change]));
            assert!(s.rollback(s.tip()));
            assert!(s.rollback(s.tip()));
            assert!(s.apply(2, a, &[&left]));
            assert!(s.apply(3, child(s.tip(), 11), &[&spend]));
            for _ in 0..3 {
                assert!(s.rollback(s.tip()));
            }
            assert_eq!(s.replies.first(), s.replies.last());
            s.compare();
            s.replies
        };
        let forward = run(&events);
        events.reverse();
        assert_eq!(forward, run(&events));
    }
}

#[test]
fn canonical_levels_indirect_confirmations_and_timestamp_ties() {
    let head = child(genesis(), 1);
    let known = BlockId {
        height: 1,
        hash: head.block_hash(),
    };
    for tag in 1..=5 {
        let roots: Vec<_> = (0..10)
            .map(|n| tx(tag, &[external(n)], &[50, 60]))
            .collect();
        let id = |i: usize| roots[i].compute_txid();
        let a = tx(11, &[point(&roots[0], 0), point(&roots[0], 1)], &[100]);
        let b = tx(12, &[point(&roots[1], 0)], &[49]);
        let join = tx(
            13,
            &[point(&a, 0), point(&b, 0), point(&roots[2], 0)],
            &[180],
        );
        let pending = tx(14, &[point(&roots[3], 0)], &[49]);
        let watched: Vec<_> = roots
            .iter()
            .chain([&a, &b, &join, &pending])
            .enumerate()
            .map(|(n, tx)| (n % 2 == 0, point(tx, 0)))
            .collect();
        let mut events: Vec<_> = roots.iter().map(Tx).collect();
        events.extend([
            Tx(&pending),
            Seen(pending.compute_txid(), 256),
            Seen(id(3), 0),
            Seen(id(3), 1),
            Seen(id(4), 0),
            Seen(id(4), 255),
            Seen(id(5), 0),
            Seen(id(5), 255),
            Seen(id(6), 1),
            Seen(id(6), u64::MAX),
            Anchor(id(7), block(8, 1)),
            Anchor(id(8), known),
        ]);
        let run = |events: &[Observation], mut batch: [&Transaction; 3]| {
            let mut s = Replay::new(events, &watched);
            // Roots 0 and 1 inherit different descendants at the same anchor.
            // Root 8 already has this block with a different confirmation time.
            assert!(s.apply(1, head, &batch));
            let next = child(s.tip(), 2);
            assert!(s.apply(2, next, &[&join]));
            let original = s.replies.last().unwrap().clone();
            assert!(s.rollback(s.tip()));
            assert!(s.rollback(s.tip()));
            batch.reverse();
            assert!(s.apply(1, head, &batch));
            assert!(s.apply(2, next, &[&join]));
            assert_eq!(s.replies.last(), Some(&original));
            s.compare();
            s.replies
        };
        let forward = run(&events, [&a, &b, &roots[9]]);
        events.reverse();
        assert_eq!(forward, run(&events, [&roots[9], &b, &a]));
    }
}

#[test]
fn bad_heights_parents_and_rollback_ids_leave_snapshots_unchanged() {
    let tx = tx(1, &[external(0)], &[100]);
    let watched = [(true, point(&tx, 0))];
    let mut s = Replay::new(&[], &watched);
    assert!(!s.rollback(genesis()));
    let first = child(genesis(), 1);
    assert!(s.apply(1, first, &[]));
    let tip = s.tip();
    let next = child(tip, 2);
    for height in [0, 1, 3, u32::MAX] {
        assert!(!s.apply(height, next, &[&tx]));
    }
    assert!(!s.apply(2, child(genesis(), 2), &[&tx]));
    assert!(!s.apply(1, first, &[&tx]));
    assert!(!s.rollback(block(1, 2)));
    assert!(!s.rollback(BlockId { height: 2, ..tip }));
    assert!(s.apply(2, next, &[&tx]));
    assert!(!s.rollback(tip));
    assert!(s.rollback(s.tip()));
    assert!(s.rollback(tip));
    assert!(!s.rollback(tip));
    s.compare();
}

#[test]
fn malformed_frames_discard_prior_replies() {
    let s = Replay::new(&[], &[]);
    common::compare(BINARY, b'R', &s.request[..31], None);
    common::compare(BINARY, b'R', &s.request[..32], None);
    common::compare(BINARY, b'R', &[&s.request[..32], &[4]].concat(), None);
    common::compare(BINARY, b'R', &s.request[..33], Some(&[]));
    let reject = |tail: &[u8]| common::compare(BINARY, b'R', &[&s.request, tail].concat(), None);
    for op in [0, 1, 2, 3, 7, 255] {
        reject(&[op]);
    }
    let mut apply = vec![];
    put_apply(&mut apply, 1, child(genesis(), 1), &[]);
    let mut undo = vec![5];
    put_block(&mut undo, genesis());
    let mut watch = vec![];
    chain::query(&mut watch, 6, &[(true, external(1))]);
    for frame in [&apply, &undo, &watch] {
        for end in [1, 4, frame.len() - 1] {
            reject(&frame[..end]);
        }
    }
    *watch.last_mut().unwrap() = 2;
    reject(&watch);
    reject(&[6, 255, 255, 255, 255]);
    apply.truncate(apply.len() - 4);
    reject(&[&apply, &u32::MAX.to_le_bytes()[..]].concat());
    count(&mut apply, 1);
    reject(&[&apply, &u32::MAX.to_le_bytes()[..]].concat());
    let bad = include_bytes!("../../vectors/transaction/negative.bin");
    count(&mut apply, bad.len());
    apply.extend(bad);
    reject(&apply);
}

#[test]
fn status_and_snapshots_share_the_reply_limit() {
    const LIMIT: usize = 16 << 20;
    // 16 successful applies and 25,420 snapshots of 17 checkpoints fill 16 MiB.
    let mut request = genesis().hash.to_byte_array().to_vec();
    request.push(3);
    let mut s = Replay::new(&[], &[]);
    for height in 1..=16 {
        let header = child(s.tip(), height);
        put_apply(&mut request, height, header, &[]);
        assert!(s.apply(height, header, &[]));
    }
    let expected = s.replies.last().unwrap();
    let mut query = vec![];
    chain::query(&mut query, 6, &[]);
    request.extend(query.repeat((LIMIT - 16) / expected.len()));
    let reply = common::accepted(BINARY, b'R', &request);
    assert_eq!(reply.len(), LIMIT);
    assert_eq!(reply[..16], [1; 16]);
    assert!(reply[16..]
        .chunks(expected.len())
        .all(|part| part == expected));
    request.push(5);
    put_block(&mut request, s.tip());
    common::compare(BINARY, b'R', &request, None);
}

#[test]
fn core_regtest_reorg() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/reorg.py", BINARY])
        .status()
        .unwrap();
    assert!(status.success());
}
