mod common;
#[path = "common/psbt.rs"]
mod psbt;

use common::{accepted, compare};
use psbt::{compact, field, fixture_bytes, pair, unhex, wire, BINARY, BIPS, MAGIC};
use psbt_v2::bitcoin::{
    consensus, ecdsa, secp256k1::Secp256k1, sighash::SighashCache, Amount, EcdsaSighashType,
    PrivateKey, ScriptBuf, Sequence, TxOut, Witness,
};
use psbt_v2::{ExtractError, Extractor, Psbt, PsbtV0, Version};

fn fixture(prefix: &str) -> Vec<u8> {
    let row = BIPS.lines().find(|s| s.starts_with(prefix)).unwrap();
    fixture_bytes(row.rsplit_once(',').unwrap().1)
}

fn decode(version: Version, bytes: &[u8]) -> Psbt {
    match version {
        Version::ZERO => PsbtV0::deserialize(bytes).unwrap().into_psbt(),
        Version::TWO => Psbt::deserialize_unresolved(bytes).unwrap(),
        _ => unreachable!(),
    }
}

fn encode(version: Version, packet: Psbt) -> Vec<u8> {
    match version {
        Version::ZERO => PsbtV0::from_psbt(packet).unwrap().serialize(),
        Version::TWO => packet.serialize(),
        _ => unreachable!(),
    }
}

fn extract(packet: Psbt) -> Vec<u8> {
    let extractor = Extractor::new(packet.try_resolve().unwrap()).unwrap();
    consensus::serialize(&extractor.extract_tx())
}

fn exchange(version: Version, signed: Psbt, expected: Psbt, tx: &[u8]) {
    let partial = encode(version, signed);
    let native = encode(version, expected.clone());
    assert!(matches!(
        Extractor::new(decode(version, &partial).try_resolve().unwrap()),
        Err(ExtractError::PsbtNotFinalized)
    ));
    assert_eq!(extract(decode(version, &native)), tx);

    compare(BINARY, b'X', &partial, None);
    compare(BINARY, b'X', &native, Some(tx));
    let finalized = accepted(BINARY, b'F', &partial);
    let returned = decode(version, &finalized);
    assert_eq!(returned, expected);
    assert_eq!(extract(returned), tx);
    compare(BINARY, b'X', &finalized, Some(tx));
}

#[test]
fn bip174_multisig_final_records_and_network_transaction() {
    let signed = decode(Version::ZERO, &fixture("174,824,"));
    let expected = decode(Version::ZERO, &fixture("174,829,"));
    let tx = unhex(include_str!("../../vectors/psbt/bip174.tx.hex").trim());
    for version in [Version::ZERO, Version::TWO] {
        exchange(version, signed.clone(), expected.clone(), &tx);
    }
}

// Each map carries its index in both an unknown and a proprietary value.
fn extended(bytes: &[u8]) -> Psbt {
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut maps = Vec::new();
    while !rest.is_empty() {
        let start = rest;
        while !field(&mut rest).unwrap().is_empty() {
            field(&mut rest).unwrap();
        }
        let mut map = start[..start.len() - rest.len() - 1].to_vec();
        let scope = maps.len() as u8;
        map.extend(pair(&compact(u64::MAX), &[scope]));
        map.extend(pair(&[0xfc, 3, b'b', b't', b'c', 1], &[scope, 0xff]));
        maps.push(map);
    }
    decode(Version::TWO, &wire(&maps))
}

#[test]
fn bip370_required_locks_and_explicit_sequences_survive_finalization() {
    // Public test key from BIP174 line 806. The two synthetic P2WPKH
    // prevouts leave 177 satoshis after the BIP370 output.
    let secp = Secp256k1::new();
    let key = PrivateKey::from_wif("cP53pDbR5WtAD8dYAW9hhTjuvvTVaEiQBdrz9XPrgLBeRFiyCbQr").unwrap();
    let pk = key.public_key(&secp);
    let prevout = TxOut {
        value: Amount::from_sat(1_000_000_000),
        script_pubkey: ScriptBuf::new_p2wpkh(&pk.wpubkey_hash().unwrap()),
    };

    for (prefix, lock) in [("370,488,", 10_000), ("370,498,", 1_657_048_460)] {
        let mut signed = extended(&fixture(prefix));
        let sequences = [
            Sequence::ENABLE_LOCKTIME_NO_RBF,
            Sequence::ENABLE_RBF_NO_LOCKTIME,
        ];
        for (input, sequence) in signed.inputs.iter_mut().zip(sequences) {
            input.sequence = Some(sequence);
            input.witness_utxo = Some(prevout.clone());
        }
        let mut expected = signed.clone();
        let mut tx = signed.clone().try_resolve().unwrap().unsigned_tx();
        assert_eq!(tx.lock_time.to_consensus_u32(), lock);
        let mut cache = SighashCache::new(&mut tx);
        for (i, input) in signed.inputs.iter_mut().enumerate() {
            let hash = cache
                .p2wpkh_signature_hash(
                    i,
                    &prevout.script_pubkey,
                    prevout.value,
                    EcdsaSighashType::All,
                )
                .unwrap();
            let sig = ecdsa::Signature::sighash_all(secp.sign_ecdsa(&hash.into(), &key.inner));
            input.partial_sigs.insert(pk, sig);
            let witness = Witness::p2wpkh(&sig, &pk.inner);
            expected.inputs[i].final_script_witness = Some(witness.clone());
            *cache.witness_mut(i).unwrap() = witness;
        }
        exchange(Version::TWO, signed, expected, &consensus::serialize(&tx));
    }
}
