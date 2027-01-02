mod common;

use bdk_chain::bitcoin::consensus::{deserialize, serialize, Encodable};
use bdk_chain::bitcoin::{
    absolute::LockTime, hashes::Hash, transaction::Version, Amount, BlockHash, OutPoint, ScriptBuf,
    Transaction, TxIn, TxOut, Txid, Witness,
};
use bdk_chain::{BlockId, ConfirmationBlockTime, TxGraph};
use std::collections::BTreeSet;

const BINARY: &str = "../bazel-bin/differential/chain/chain";

fn put_u32(out: &mut Vec<u8>, n: usize) {
    out.extend(u32::try_from(n).unwrap().to_le_bytes());
}

fn wire(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u32(out, bytes.len());
    out.extend(bytes);
}

fn optional(out: &mut Vec<u8>, value: Option<&impl Encodable>) {
    out.push(u8::from(value.is_some()));
    if let Some(value) = value {
        wire(out, &serialize(value));
    }
}

fn put_anchor(out: &mut Vec<u8>, anchor: ConfirmationBlockTime) {
    out.extend(anchor.block_id.height.to_le_bytes());
    out.extend(anchor.block_id.hash.to_byte_array());
    out.extend(anchor.confirmation_time.to_le_bytes());
}

#[derive(Clone, Copy)]
enum Update<'a> {
    Tx(&'a Transaction),
    Anchor(Txid, ConfirmationBlockTime),
    Seen(Txid, u64),
}
use Update::{Anchor, Seen, Tx};

impl Update<'_> {
    fn apply(self, graph: &mut TxGraph, request: &mut Vec<u8>) {
        let _ = match self {
            Tx(tx) => {
                request.push(0);
                wire(request, &serialize(tx));
                graph.insert_tx(tx.clone())
            }
            Anchor(id, anchor) => {
                request.push(1);
                request.extend(id.to_byte_array());
                put_anchor(request, anchor);
                graph.insert_anchor(id, anchor)
            }
            Seen(id, time) => {
                request.push(2);
                request.extend(id.to_byte_array());
                request.extend(time.to_le_bytes());
                graph.insert_seen_at(id, time)
            }
        };
    }
}

// Query the same keys after every prefix, including parents that haven't arrived.
#[derive(Default)]
struct Queries {
    ids: BTreeSet<Txid>,
    outpoints: BTreeSet<OutPoint>,
}

impl Queries {
    fn new(updates: &[Update]) -> Self {
        let mut keys = Self::default();
        for &update in updates {
            let id = match update {
                Tx(tx) => {
                    let id = tx.compute_txid();
                    for input in &tx.input {
                        keys.ids.insert(input.previous_output.txid);
                        keys.outpoints.insert(input.previous_output);
                    }
                    // Include the first out-of-range output.
                    for n in 0..=tx.output.len() {
                        keys.outpoints
                            .insert(OutPoint::new(id, n.try_into().unwrap()));
                    }
                    id
                }
                Seen(id, _) | Anchor(id, _) => id,
            };
            keys.ids.insert(id);
            keys.outpoints.insert(OutPoint::new(id, 0));
        }
        keys
    }

    fn snapshot(&self, graph: &TxGraph, request: &mut Vec<u8>) -> Vec<u8> {
        let mut out = Vec::new();
        // get_tx_node omits sightings until the full transaction arrives.
        let state = graph.initial_changeset();
        for &id in &self.ids {
            for op in [3, 4, 5, 8] {
                request.push(op);
                request.extend(id.to_byte_array());
            }
            let tx = graph.get_tx(id);
            optional(&mut out, tx.as_deref());
            out.push(u8::from(state.first_seen.contains_key(&id)));
            if let Some(first) = state.first_seen.get(&id) {
                out.extend(first.to_le_bytes());
                out.extend(state.last_seen[&id].to_le_bytes());
            }
            let anchors = graph.all_anchors().get(&id);
            put_u32(&mut out, anchors.map_or(0, BTreeSet::len));
            for &anchor in anchors.into_iter().flatten() {
                put_anchor(&mut out, anchor);
            }
            let mut conflicts: Vec<_> = tx
                .iter()
                .flat_map(|tx| graph.direct_conflicts(tx))
                .map(|(vin, other)| (vin, other.to_byte_array()))
                .collect();
            conflicts.sort_unstable();
            put_u32(&mut out, conflicts.len());
            for (vin, other) in conflicts {
                put_u32(&mut out, vin);
                out.extend(other);
            }
        }
        for &point in &self.outpoints {
            for op in [6, 7] {
                request.push(op);
                request.extend(serialize(&point));
            }
            optional(&mut out, graph.get_txout(point));
            let mut spenders: Vec<_> = graph
                .outspends(point)
                .iter()
                .map(|id| id.to_byte_array())
                .collect();
            spenders.sort_unstable();
            put_u32(&mut out, spenders.len());
            for id in spenders {
                out.extend(id);
            }
        }
        out
    }
}

#[track_caller]
fn compare_orders(updates: &[Update]) {
    let keys = Queries::new(updates);
    let mut order = updates.to_vec();
    let mut finals = Vec::new();
    for direction in ["forward", "reverse"] {
        let mut request = Vec::new();
        let mut graph = TxGraph::<ConfirmationBlockTime>::default();
        let mut expected = vec![keys.snapshot(&graph, &mut request)];
        for &update in &order {
            update.apply(&mut graph, &mut request);
            expected.push(keys.snapshot(&graph, &mut request));
        }
        let reply = common::accepted(BINARY, b'G', &request);
        let mut rest = reply.as_slice();
        for (step, snapshot) in expected.iter().enumerate() {
            assert_eq!(
                rest.get(..snapshot.len()),
                Some(snapshot.as_slice()),
                "{direction} step {step}"
            );
            rest = &rest[snapshot.len()..];
        }
        assert!(rest.is_empty());
        finals.push(expected.pop().unwrap());
        order.reverse();
    }
    assert_eq!(finals[0], finals[1]);
}

// Synthetic observations exercise indexing only. Script and fee validity are irrelevant here.
fn transaction(tag: u32, inputs: &[OutPoint]) -> Transaction {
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
        output: (0..3)
            .map(|n| TxOut {
                value: Amount::from_sat(n),
                script_pubkey: ScriptBuf::from_bytes(vec![0x51; n as usize]),
            })
            .collect(),
    }
}

#[test]
fn bitcoin_core_transactions() {
    let legacy = deserialize(include_bytes!("../../vectors/transaction/legacy.bin")).unwrap();
    let segwit = deserialize(include_bytes!("../../vectors/transaction/p2wpkh.bin")).unwrap();
    let mixed = deserialize(include_bytes!("../../vectors/transaction/mixed.bin")).unwrap();
    // Core can decode this fixture even though validation rejects it.
    let no_outputs =
        deserialize(include_bytes!("../../vectors/transaction/no-outputs.bin")).unwrap();
    compare_orders(&[
        Tx(&legacy),
        Tx(&segwit),
        Tx(&mixed),
        Tx(&no_outputs),
        Tx(&segwit),
    ]);
}

#[test]
fn generated_shared_inputs_and_direct_conflicts() {
    let parent = transaction(1, &[OutPoint::null()]);
    let coinbase = transaction(2, &[OutPoint::null()]);
    let output = |vout| OutPoint::new(parent.compute_txid(), vout);
    let spend = transaction(3, &[output(0), output(1), output(2)]);
    let descendant = transaction(4, &[OutPoint::new(spend.compute_txid(), 0)]);
    // Neither a zero hash nor a maximum index alone makes a null prevout.
    let third = transaction(5, &[output(1), output(u32::MAX)]);
    // A repeated prevout has one spender but two conflicting input indices.
    let repeated = transaction(7, &[output(1), output(1)]);
    for mask in 0..8 {
        let mut inputs = vec![OutPoint::new(Txid::all_zeros(), 0)];
        for vout in (0..3).rev() {
            if mask & (1 << vout) != 0 {
                inputs.push(output(vout));
            }
        }
        let rival = transaction(6, &inputs);
        compare_orders(&[
            Tx(&descendant),
            Tx(&spend),
            Tx(&rival),
            Tx(&third),
            Tx(&repeated),
            Tx(&spend),
            Tx(&coinbase),
            Tx(&parent),
        ]);
    }
}

#[test]
fn sightings_and_competing_anchors_without_a_body() {
    let tx = transaction(1, &[OutPoint::null()]);
    let id = tx.compute_txid();
    let missing = Txid::from_byte_array([0x42; 32]);
    let anchor = |height, tag, confirmation_time| {
        let mut bytes = [0; 32];
        bytes[0] = tag;
        bytes[31] = !tag;
        ConfirmationBlockTime {
            block_id: BlockId {
                height,
                hash: BlockHash::from_byte_array(bytes),
            },
            confirmation_time,
        }
    };
    compare_orders(&[
        Seen(id, 42),
        Seen(id, 0),
        Seen(missing, u64::MAX),
        Anchor(id, anchor(7, 2, 0)),
        Anchor(missing, anchor(0, 1, 8)),
        Anchor(id, anchor(7, 1, u64::MAX)),
        Anchor(id, anchor(7, 1, 256)),
        Anchor(id, anchor(7, 1, 255)),
        Anchor(id, anchor(256, 0, 1)),
        Anchor(id, anchor(7, 2, 0)),
        Tx(&tx),
        Seen(id, u64::MAX),
        Seen(id, 42),
        Seen(id, 42),
        Anchor(id, anchor(u32::MAX, 0, 1)),
        Seen(missing, 0),
    ]);
}

#[test]
fn merge_witnesses_per_input() {
    let inputs = [0, 1].map(|n| OutPoint::new(Txid::from_byte_array([7; 32]), n));
    let base = transaction(7, &inputs);
    let rival = transaction(8, &inputs);
    let variant = |left: &[Vec<u8>], right: &[Vec<u8>]| {
        let mut tx = base.clone();
        tx.input[0].witness = Witness::from_slice(left);
        tx.input[1].witness = Witness::from_slice(right);
        tx
    };
    let mut boundary = vec![vec![]; 252];
    boundary[251] = vec![0; 3];
    for (left, right) in [
        (vec![], vec![vec![]]),
        (vec![vec![], vec![], vec![]], vec![vec![0xff]]),
        (vec![vec![0xff]], vec![vec![0x80]]),
        // Equal size. The pinned Witness order compares item bytes before stack count.
        (vec![vec![0]], vec![vec![], vec![]]),
        (boundary, vec![vec![]; 253]),
    ] {
        let a = variant(&left, &right);
        let b = variant(&right, &left);
        compare_orders(&[Tx(&base), Tx(&a), Tx(&rival), Tx(&b), Tx(&b), Tx(&base)]);
    }
}

#[test]
fn malformed_streams_discard_earlier_replies() {
    common::compare(BINARY, b'G', &[], Some(&[]));
    let query = [3; 33];
    let reject = |bad: &[u8]| common::compare(BINARY, b'G', &[&query[..], bad].concat(), None);
    reject(&[9]);
    reject(&[0, 0xff, 0xff, 0xff, 0xff]);
    let legacy = include_bytes!("../../vectors/transaction/legacy.bin");
    let mut insert = vec![0];
    wire(&mut insert, legacy);
    common::compare(BINARY, b'G', &insert, Some(&[]));
    for end in 1..insert.len() {
        reject(&insert[..end]);
    }
    for (op, size) in [
        (1, 76),
        (2, 40),
        (3, 32),
        (4, 32),
        (5, 32),
        (6, 36),
        (7, 36),
        (8, 32),
    ] {
        for end in 1..=size {
            reject(&vec![op; end]);
        }
    }
    for bad in [
        &[][..],
        include_bytes!("../../vectors/transaction/negative.bin"),
        include_bytes!("../../vectors/transaction/above-maximum.bin"),
        &[legacy.as_slice(), &[0]].concat(),
    ] {
        let mut insert = vec![0];
        wire(&mut insert, bad);
        reject(&insert);
    }
}

#[test]
fn graph_stream_limits() {
    // One input, one output, a five-byte script length and five framing bytes.
    const FRAME: usize = 1 << 20;
    let mut tx = transaction(7, &[OutPoint::null()]);
    tx.output.truncate(1);
    tx.output[0].script_pubkey = ScriptBuf::from_bytes(vec![0x51; FRAME - 64 - 5]);
    let mut frame = vec![0];
    wire(&mut frame, &serialize(&tx));
    assert_eq!(frame.len(), FRAME);
    // The request also includes the G tag, putting 16 inserts one byte over.
    common::compare(BINARY, b'G', &frame.repeat(16), None);

    let mut request = frame.clone();
    let id = tx.compute_txid();
    for _ in 0..16 {
        request.push(3);
        request.extend(id.to_byte_array());
    }
    frame[0] = 1;
    let reply = common::accepted(BINARY, b'G', &request);
    assert_eq!(reply.len(), 16 * FRAME);
    assert!(reply.chunks(FRAME).all(|chunk| chunk == frame));
    request.extend([3; 33]); // A miss adds one byte.
    common::compare(BINARY, b'G', &request, None);
}
