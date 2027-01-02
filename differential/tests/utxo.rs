mod common;

use bdk_chain::bitcoin::consensus::serialize;
use bdk_chain::bitcoin::{
    absolute::LockTime, constants::genesis_block, hashes::Hash, transaction::Version, Amount,
    BlockHash, Network, OutPoint, ScriptBuf, Transaction, TxIn, TxOut, Txid,
};
use bdk_chain::{local_chain::LocalChain, BlockId, CheckPoint, ConfirmationBlockTime, TxGraph};

const BINARY: &str = "../bazel-bin/differential/chain/chain";

fn genesis() -> BlockId {
    BlockId {
        height: 0,
        hash: genesis_block(Network::Regtest).block_hash(),
    }
}

fn block(height: u32, branch: u8) -> BlockId {
    let mut bytes = [branch; 32];
    bytes[..4].copy_from_slice(&height.to_le_bytes());
    BlockId {
        height,
        hash: BlockHash::from_byte_array(bytes),
    }
}

// Generated observations exercise graph selection. Core supplies validated spends separately.
fn tx(tag: u32, inputs: &[OutPoint], sats: &[u64]) -> Transaction {
    Transaction {
        version: Version::TWO,
        lock_time: LockTime::from_consensus(tag),
        input: inputs
            .iter()
            .map(|&previous_output| TxIn {
                previous_output,
                ..TxIn::default()
            })
            .collect(),
        output: sats
            .iter()
            .map(|&value| TxOut {
                value: Amount::from_sat(value),
                script_pubkey: ScriptBuf::from_bytes(vec![0x51]),
            })
            .collect(),
    }
}

fn point(tx: &Transaction, vout: u32) -> OutPoint {
    OutPoint::new(tx.compute_txid(), vout)
}

fn external(n: u32) -> OutPoint {
    OutPoint::new(Txid::from_byte_array([0x42; 32]), n)
}

fn count(out: &mut Vec<u8>, n: usize) {
    out.extend(u32::try_from(n).unwrap().to_le_bytes());
}

fn put_block(out: &mut Vec<u8>, block: BlockId) {
    out.extend(block.height.to_le_bytes());
    out.extend(block.hash.to_byte_array());
}

#[derive(Clone, Copy)]
enum Observation<'a> {
    Tx(&'a Transaction),
    Anchor(Txid, BlockId),
    Seen(Txid, u64),
}
use Observation::{Anchor, Seen, Tx};

// The BDK outpoint identifier carries the caller's trust decision, even for identical scripts.
type Watch = (bool, OutPoint);

fn query(out: &mut Vec<u8>, watched: &[Watch]) {
    out.push(4);
    count(out, watched.len());
    for &(trusted, point) in watched {
        out.extend(serialize(&point));
        out.push(u8::from(trusted));
    }
}

struct Sequence {
    chain: LocalChain,
    graph: TxGraph,
    request: Vec<u8>,
    snapshots: Vec<Vec<u8>>,
}

impl Sequence {
    fn new() -> Self {
        let hash = genesis().hash;
        Self {
            chain: LocalChain::from_genesis_hash(hash).0,
            graph: TxGraph::default(),
            request: hash.to_byte_array().to_vec(),
            snapshots: vec![],
        }
    }

    fn update(&mut self, blocks: &[BlockId]) {
        let update = CheckPoint::from_block_ids(blocks.iter().copied()).unwrap();
        self.chain.apply_update(update).unwrap();
        self.request.push(3);
        count(&mut self.request, blocks.len());
        for &block in blocks {
            put_block(&mut self.request, block);
        }
    }

    fn observe(&mut self, observation: Observation) {
        let out = &mut self.request;
        let _ = match observation {
            Tx(tx) => {
                let raw = serialize(tx);
                out.push(0);
                count(out, raw.len());
                out.extend(raw);
                self.graph.insert_tx(tx.clone())
            }
            Anchor(id, block_id) => {
                let confirmation_time = u64::from(block_id.height);
                out.push(1);
                out.extend(id.to_byte_array());
                put_block(out, block_id);
                out.extend(confirmation_time.to_le_bytes());
                self.graph.insert_anchor(
                    id,
                    ConfirmationBlockTime {
                        block_id,
                        confirmation_time,
                    },
                )
            }
            Seen(id, time) => {
                out.push(2);
                out.extend(id.to_byte_array());
                out.extend(time.to_le_bytes());
                self.graph.insert_seen_at(id, time)
            }
        };
    }

    fn snapshot(&mut self, watched: &[Watch]) {
        query(&mut self.request, watched);
        let tip = self.chain.tip().block_id();
        let keys = || watched.iter().copied();
        let outputs: Vec<_> = self
            .graph
            .filter_chain_txouts(&self.chain, tip, Default::default(), keys())
            .collect();
        let unspent: Vec<_> = self
            .graph
            .filter_chain_unspents(&self.chain, tip, Default::default(), keys())
            .collect();
        let balance = self.graph.balance(
            &self.chain,
            tip,
            Default::default(),
            keys(),
            |trusted, _| *trusted,
        );

        let mut out = vec![];
        count(&mut out, outputs.len());
        for (trusted, output) in outputs {
            out.extend(serialize(&output.outpoint));
            out.extend(output.txout.value.to_sat().to_le_bytes());
            out.push(match (output.chain_position.is_confirmed(), trusted) {
                (true, _) if !output.is_mature(tip.height) => 0,
                (false, true) => 1,
                (false, false) => 2,
                (true, _) => 3,
            });
            out.push(u8::from(output.spent_by.is_some()));
            if let Some((_, spender)) = output.spent_by {
                out.extend(spender.to_byte_array());
            }
        }
        count(&mut out, unspent.len());
        for (_, output) in unspent {
            out.extend(serialize(&output.outpoint));
        }
        for amount in [
            balance.immature,
            balance.trusted_pending,
            balance.untrusted_pending,
            balance.confirmed,
        ] {
            out.extend(amount.to_sat().to_le_bytes());
        }
        self.snapshots.push(out);
    }

    #[track_caller]
    fn compare(&self) {
        let reply = common::accepted(BINARY, b'U', &self.request);
        let mut rest = reply.as_slice();
        for (i, snapshot) in self.snapshots.iter().enumerate() {
            assert_eq!(
                rest.get(..snapshot.len()),
                Some(snapshot.as_slice()),
                "snapshot {i}"
            );
            rest = &rest[snapshot.len()..];
        }
        assert!(rest.is_empty());
    }
}

#[track_caller]
fn compare_orders(events: &[Observation], watched: &[Watch], tips: &[&[BlockId]]) {
    let mut order = events.to_vec();
    let mut finals = Vec::new();
    for _ in 0..2 {
        let mut s = Sequence::new();
        s.update(tips[0]);
        s.snapshot(watched);
        for &event in &order {
            s.observe(event);
            s.snapshot(watched);
        }
        for &blocks in &tips[1..] {
            s.update(blocks);
            s.snapshot(watched);
        }
        s.compare();
        finals.push(s.snapshots.split_off(events.len()));
        order.reverse();
    }
    assert_eq!(finals[0], finals[1]);
}

#[test]
fn mixed_balances_missing_bodies_and_per_output_trust() {
    let mined = block(1, 1);
    let coinbase = tx(1, &[OutPoint::null()], &[17]);
    let confirmed = tx(2, &[external(0)], &[41]);
    let pending = tx(3, &[external(1)], &[0, 13, 29]);
    let unseen = tx(4, &[external(2)], &[77]);
    let mut watched = [
        (true, point(&pending, 2)),
        (false, point(&unseen, 0)),
        (false, point(&coinbase, 0)),
        (true, point(&confirmed, 1)),
        (false, point(&pending, 1)),
        (true, external(0)),
        (true, point(&confirmed, 0)),
        (false, point(&pending, 0)),
    ];
    for _ in 0..2 {
        compare_orders(
            &[
                Tx(&unseen),
                Tx(&pending),
                Anchor(external(0).txid, mined),
                Seen(pending.compute_txid(), 0),
                Anchor(coinbase.compute_txid(), mined),
                Tx(&coinbase),
                Tx(&confirmed),
                Seen(confirmed.compute_txid(), u64::MAX),
                Anchor(confirmed.compute_txid(), block(1, 0)),
                Anchor(confirmed.compute_txid(), mined),
                Anchor(confirmed.compute_txid(), block(4, 2)),
                Seen(pending.compute_txid(), 0),
            ],
            &watched,
            &[&[genesis(), mined]],
        );
        watched.reverse();
        for (trusted, _) in &mut watched {
            *trusted = !*trusted;
        }
    }
}

#[test]
fn coinbase_maturity_disconnect_and_spend() {
    let coinbase = tx(1, &[OutPoint::null()], &[40, 60]);
    let spend = tx(2, &[point(&coinbase, 0)], &[39]);
    let watched = [
        (true, point(&spend, 0)),
        (false, point(&coinbase, 1)),
        (false, point(&coinbase, 0)),
    ];
    let [mined, a, b, c] = [1, 99, 100, 101].map(|h| block(h, 1));
    let mut s = Sequence::new();
    s.snapshot(&[]);
    s.observe(Tx(&coinbase));
    s.observe(Anchor(coinbase.compute_txid(), mined));
    for update in [
        &[genesis(), mined, a][..],
        &[a, b],
        &[b, c],
        &[genesis(), block(1, 2)],
        &[genesis(), mined, b],
    ] {
        s.update(update);
        s.snapshot(&watched);
    }
    assert_eq!(s.snapshots[2], s.snapshots[5]);
    s.observe(Tx(&spend));
    s.observe(Seen(spend.compute_txid(), 1));
    s.snapshot(&watched);
    s.update(&[b, c]);
    s.observe(Anchor(spend.compute_txid(), c));
    s.snapshot(&watched);
    s.snapshot(&watched[1..]); // The spender remains relevant outside the watch list.
    s.compare();
}

#[test]
fn generated_conflicts_descendants_and_replacement_tips() {
    let parent = tx(1, &[external(0)], &[100, 200]);
    let first = point(&parent, 0);
    let shared = point(&parent, 1);
    let right = tx(2, &[shared], &[170]);
    let right_child = tx(3, &[point(&right, 0)], &[155]);
    let base = block(1, 1);
    let a = block(3, 1);
    let b = block(3, 2);
    let initial = [genesis(), base];
    for tag in 4..8 {
        let left = tx(tag, &[first, shared], &[180, 90]);
        let left_child = tx(8, &[point(&left, 0)], &[170]);
        let watched = [
            (true, point(&left, 1)),
            (false, point(&right_child, 0)),
            (true, first),
            (false, shared),
            (false, point(&left, 0)),
            (true, point(&right, 0)),
            (true, point(&left_child, 0)),
        ];
        // A tie by time uses internal txid order. A newer descendant can select its parent.
        // Only the child has an active anchor on each branch. Switching to b restores first.
        compare_orders(
            &[
                Tx(&parent),
                Anchor(parent.compute_txid(), base),
                Tx(&left),
                Tx(&right),
                Seen(left.compute_txid(), 255),
                Seen(right.compute_txid(), 255),
                Seen(right.compute_txid(), 256),
                Seen(right.compute_txid(), 0),
                Tx(&left_child),
                Seen(left_child.compute_txid(), u64::MAX),
                Tx(&right_child),
                Anchor(right_child.compute_txid(), b),
                Anchor(left_child.compute_txid(), a),
            ],
            &watched,
            &[&initial, &[base, a], &[base, b], &[base, a]],
        );
    }
}

#[test]
fn a_conflict_within_a_package_leaves_no_provisional_spend() {
    let deposit = tx(1, &[external(0)], &[30, 40]);
    let shared = point(&deposit, 0);
    let first = tx(2, &[shared], &[21]);
    let second = tx(3, &[shared], &[22]);
    let bad = tx(
        4,
        &[point(&deposit, 1), point(&first, 0), point(&second, 0)],
        &[50],
    );
    let watched = [
        (true, shared),
        (true, point(&deposit, 1)),
        (true, point(&first, 0)),
        (false, point(&second, 0)),
        (true, point(&bad, 0)),
    ];
    compare_orders(
        &[
            Tx(&deposit),
            Seen(deposit.compute_txid(), 1),
            Tx(&first),
            Tx(&second),
            Tx(&bad),
            Seen(bad.compute_txid(), 3),
            Seen(first.compute_txid(), 2),
        ],
        &watched,
        &[&[genesis(), block(1, 1)]],
    );
}

#[test]
fn off_chain_anchors_yield_to_sightings() {
    let parent = tx(1, &[external(0)], &[100]);
    let source = point(&parent, 0);
    let left = tx(2, &[source], &[99]);
    let right = tx(3, &[source], &[98]);
    compare_orders(
        &[
            Tx(&parent),
            Tx(&left),
            Anchor(left.compute_txid(), block(2, 2)),
            Tx(&right),
            Anchor(right.compute_txid(), block(3, 2)),
            Seen(left.compute_txid(), 0),
        ],
        &[
            (true, point(&right, 0)),
            (false, source),
            (false, point(&left, 0)),
        ],
        &[&[genesis(), block(2, 1)]],
    );
}

#[test]
fn reject_duplicates_and_balance_over_money_range() {
    // Rattle requires unique keys and MoneyRange across all four buckets.
    let full = tx(1, &[external(0)], &[Amount::MAX_MONEY.to_sat()]);
    let extra = tx(2, &[external(1)], &[1]);
    let a = point(&full, 0);
    let b = point(&extra, 0);
    let mut s = Sequence::new();
    for event in [Tx(&full), Seen(a.txid, 1), Tx(&extra), Seen(b.txid, 2)] {
        s.observe(event);
    }
    s.snapshot(&[(true, a)]);
    s.compare();
    for watched in [
        [(true, a), (true, a)],
        [(false, b), (true, b)],
        [(false, external(9)), (true, external(9))],
        [(true, a), (true, b)],
        [(false, b), (true, a)],
    ] {
        let mut request = s.request.clone();
        query(&mut request, &watched);
        common::compare(BINARY, b'U', &request, None);
    }
    let spend = tx(3, &[a], &[Amount::MAX_MONEY.to_sat() - 1]);
    s.observe(Tx(&spend));
    s.observe(Seen(spend.compute_txid(), 3));
    s.snapshot(&[(true, a), (true, point(&spend, 0)), (false, b)]);
    s.compare();
}

#[test]
fn malformed_streams_discard_snapshots() {
    let mut s = Sequence::new();
    s.compare();
    for end in [0, 1, 31] {
        common::compare(BINARY, b'U', &s.request[..end], None);
    }
    s.snapshot(&[]);
    let reject = |tail: &[u8]| common::compare(BINARY, b'U', &[&s.request, tail].concat(), None);
    reject(&[5]);
    reject(&[0, 0, 0, 0, 0]);
    reject(&[3, 0, 0, 0, 0]);
    let bad_tx = include_bytes!("../../vectors/transaction/negative.bin");
    let mut insert = vec![0];
    count(&mut insert, bad_tx.len());
    insert.extend(bad_tx);
    reject(&insert);
    for op in [0, 3, 4] {
        reject(&[op, 255, 255, 255, 255]);
    }
    let mut disconnected = vec![3, 1, 0, 0, 0];
    put_block(&mut disconnected, block(2, 1));
    reject(&disconnected);
    let mut watch = vec![];
    query(&mut watch, &[(false, external(0))]);
    for end in 1..watch.len() {
        reject(&watch[..end]);
    }
    *watch.last_mut().unwrap() = 2;
    reject(&watch);
    for (op, len) in [(1, 76), (2, 40), (3, 40)] {
        let mut command = vec![op; len];
        if op == 3 {
            command[1..5].copy_from_slice(&1u32.to_le_bytes());
        }
        reject(&command);
    }
}

#[test]
fn snapshot_stream_limits() {
    // Twelve unspent outputs yield 40 + 12 * 82 = 1024 bytes per snapshot.
    let deposit = tx(1, &[external(0)], &[1; 12]);
    let watched: Vec<_> = (0..12).map(|n| (true, point(&deposit, n))).collect();
    let mut s = Sequence::new();
    s.observe(Tx(&deposit));
    s.observe(Seen(deposit.compute_txid(), 1));
    let start = s.request.len();
    s.snapshot(&watched);
    let frame = s.request.split_off(start);
    let expected = &s.snapshots[0];
    assert_eq!(expected.len(), 1024);
    const LIMIT: usize = 16 << 20;
    s.request.extend(frame.repeat(LIMIT / expected.len()));
    let reply = common::accepted(BINARY, b'U', &s.request);
    assert_eq!(reply.len(), LIMIT);
    assert!(reply.chunks(expected.len()).all(|bytes| bytes == expected));
    query(&mut s.request, &[]);
    common::compare(BINARY, b'U', &s.request, None);
}

#[test]
fn core_regtest_utxo() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/utxo.py", BINARY])
        .status()
        .unwrap();
    assert!(status.success());
}
