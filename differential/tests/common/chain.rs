use bdk_chain::bitcoin::consensus::serialize;
use bdk_chain::bitcoin::{
    absolute::LockTime, constants::genesis_block, hashes::Hash, transaction::Version, Amount,
    BlockHash, Network, OutPoint, ScriptBuf, Transaction, TxIn, TxOut, Txid,
};
use bdk_chain::{local_chain::LocalChain, BlockId, ConfirmationBlockTime, TxGraph};

pub const BINARY: &str = "../bazel-bin/differential/chain/chain";

pub fn genesis() -> BlockId {
    BlockId {
        height: 0,
        hash: genesis_block(Network::Regtest).block_hash(),
    }
}

pub fn block(height: u32, branch: u8) -> BlockId {
    let mut bytes = [branch; 32];
    bytes[..4].copy_from_slice(&height.to_le_bytes());
    BlockId {
        height,
        hash: BlockHash::from_byte_array(bytes),
    }
}

// Generated observations exercise graph selection. Core supplies validated spends separately.
pub fn tx(tag: u32, inputs: &[OutPoint], sats: &[u64]) -> Transaction {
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

pub fn point(tx: &Transaction, vout: u32) -> OutPoint {
    OutPoint::new(tx.compute_txid(), vout)
}

pub fn external(n: u32) -> OutPoint {
    OutPoint::new(Txid::from_byte_array([0x42; 32]), n)
}

pub fn count(out: &mut Vec<u8>, n: usize) {
    out.extend(u32::try_from(n).unwrap().to_le_bytes());
}

pub fn put_block(out: &mut Vec<u8>, block: BlockId) {
    out.extend(block.height.to_le_bytes());
    out.extend(block.hash.to_byte_array());
}

#[derive(Clone, Copy)]
pub enum Observation<'a> {
    Tx(&'a Transaction),
    Anchor(Txid, BlockId),
    Seen(Txid, u64),
}
use Observation::{Anchor, Seen, Tx};

// The BDK outpoint identifier carries the caller's trust decision, even for identical scripts.
pub type Watch = (bool, OutPoint);

pub fn query(out: &mut Vec<u8>, op: u8, watched: &[Watch]) {
    out.push(op);
    count(out, watched.len());
    for &(trusted, point) in watched {
        out.extend(serialize(&point));
        out.push(u8::from(trusted));
    }
}

pub fn observe(out: &mut Vec<u8>, graph: &mut TxGraph, observation: Observation) {
    let _ = match observation {
        Tx(tx) => {
            let raw = serialize(tx);
            out.push(0);
            count(out, raw.len());
            out.extend(raw);
            graph.insert_tx(tx.clone())
        }
        Anchor(id, block_id) => {
            let confirmation_time = u64::from(block_id.height);
            out.push(1);
            out.extend(id.to_byte_array());
            put_block(out, block_id);
            out.extend(confirmation_time.to_le_bytes());
            graph.insert_anchor(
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
            graph.insert_seen_at(id, time)
        }
    };
}

pub fn snapshot(chain: &LocalChain, graph: &TxGraph, watched: &[Watch]) -> Vec<u8> {
    let tip = chain.tip().block_id();
    let keys = || watched.iter().copied();
    let outputs: Vec<_> = graph
        .filter_chain_txouts(chain, tip, Default::default(), keys())
        .collect();
    let unspent: Vec<_> = graph
        .filter_chain_unspents(chain, tip, Default::default(), keys())
        .collect();
    let balance = graph.balance(chain, tip, Default::default(), keys(), |trusted, _| {
        *trusted
    });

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
    out
}
