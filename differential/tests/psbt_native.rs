mod common;
#[path = "common/psbt.rs"]
mod psbt;

use std::collections::BTreeMap;

use common::{accepted, compare};
use psbt::{compact, field, fixture_bytes, pair, unhex, wire, BINARY, BIPS, MAGIC};
use psbt_v2::bitcoin::{consensus, Sequence, Transaction};
use psbt_v2::{
    Creator, Input, InvalidUnknownKeyError, Key, Output, Proprietary, ProprietaryKey, Psbt, PsbtV0,
    Unknown,
};

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

fn maps(bytes: &[u8]) -> Vec<Map> {
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut maps = Vec::new();
    while !rest.is_empty() {
        let mut map = Map::new();
        loop {
            let key = field(&mut rest).unwrap();
            if key.is_empty() {
                break;
            }
            let value = field(&mut rest).unwrap();
            assert!(map.insert(key.to_vec(), value.to_vec()).is_none());
        }
        maps.push(map);
    }
    maps
}

fn fixture(csv: &str, prefix: &str) -> Vec<u8> {
    let row = csv.lines().find(|s| s.starts_with(prefix)).unwrap();
    fixture_bytes(row.rsplit_once(',').unwrap().1)
}

fn create(tx: &Transaction) -> Psbt {
    let mut builder = Creator::new()
        .transaction_version(tx.version)
        .fallback_lock_time(tx.lock_time)
        .constructor_modifiable();
    for txin in &tx.input {
        let mut input = Input::new(&txin.previous_output);
        input.sequence = (txin.sequence != Sequence::MAX).then_some(txin.sequence);
        builder = builder.input(input).unwrap();
    }
    for txout in &tx.output {
        builder = builder.output(Output::new(txout.clone())).unwrap();
    }
    builder.no_more_inputs().no_more_outputs().psbt()
}

fn encode(version: u8, psbt: Psbt) -> Vec<u8> {
    match version {
        0 => PsbtV0::from_psbt(psbt).unwrap().serialize(),
        2 => psbt.serialize(),
        _ => unreachable!(),
    }
}

fn decode(version: u8, bytes: &[u8]) -> (Psbt, Vec<u8>) {
    match version {
        0 => {
            let v0 = PsbtV0::deserialize(bytes).unwrap();
            let serialized = v0.serialize();
            (v0.into_psbt(), serialized)
        }
        2 => {
            let v2 = Psbt::deserialize_unresolved(bytes).unwrap();
            let serialized = v2.serialize();
            (v2, serialized)
        }
        _ => unreachable!(),
    }
}

// Each sibling pair differs only in key data. Give every map distinct values.
fn extensions<K: Ord + TryFrom<Key, Error = InvalidUnknownKeyError>>(
    scope: u8,
    unknowns: &mut BTreeMap<K, Unknown>,
    proprietaries: &mut BTreeMap<ProprietaryKey, Proprietary>,
) {
    for suffix in [0, 1] {
        let key = Key {
            type_value: u64::MAX,
            key: vec![suffix],
        };
        unknowns.insert(K::try_from(key).unwrap(), Unknown(vec![scope, suffix]));
        let key = ProprietaryKey {
            prefix: b"btc".to_vec(),
            subtype: u64::MAX,
            key: vec![suffix],
        };
        proprietaries.insert(key, Proprietary(vec![scope, suffix, 0xff]));
    }
}

fn extend_native(psbt: &mut Psbt) {
    extensions(0, &mut psbt.global.unknowns, &mut psbt.global.proprietaries);
    for (i, input) in psbt.inputs.iter_mut().enumerate() {
        extensions(1 + i as u8, &mut input.unknowns, &mut input.proprietaries);
    }
    for (i, output) in psbt.outputs.iter_mut().enumerate() {
        extensions(
            1 + psbt.inputs.len() as u8 + i as u8,
            &mut output.unknowns,
            &mut output.proprietaries,
        );
    }
}

// External fields on a Rattle-created packet. Encode independently of rust-psbt.
fn extend_wire(bytes: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for (i, map) in maps(bytes).iter().enumerate() {
        let mut data = Vec::new();
        for (key, value) in map {
            data.extend(pair(key, value));
        }
        for suffix in [1, 0] {
            let kind = compact(u64::MAX);
            let unknown = [kind.as_slice(), &[suffix]].concat();
            let proprietary = [&unhex("fc03627463")[..], &unknown].concat();
            data.extend(pair(&unknown, &[i as u8, suffix]));
            data.extend(pair(&proprietary, &[i as u8, suffix, 0xff]));
        }
        encoded.push(data);
    }
    wire(&encoded)
}

// The selected v0 vectors contain only fields supported by the typed Updater.
fn update(mut bytes: Vec<u8>, template: &[Map], inputs: usize) -> Vec<u8> {
    let mut expected = maps(&bytes);
    assert_eq!(expected.len(), template.len());
    for (i, map) in template.iter().enumerate().skip(1) {
        let (kind, index) = if i <= inputs {
            (0, i - 1)
        } else {
            (1, i - 1 - inputs)
        };
        for (key, value) in map {
            let request = [
                &[kind][..],
                &(index as u32).to_le_bytes(),
                &pair(key, value),
                &bytes,
            ]
            .concat();
            bytes = accepted(BINARY, b'U', &request);
            assert!(expected[i].insert(key.clone(), value.clone()).is_none());
            assert_eq!(maps(&bytes), expected);
        }
    }
    bytes
}

#[test]
fn rust_and_rattle_exchange_creator_and_updater_maps() {
    let tap = include_str!("../../vectors/psbt/bip371.csv");
    for (csv, prefix) in [(BIPS, "174,803,"), (tap, "228,"), (tap, "232,")] {
        let template = fixture(csv, prefix);
        let fields = maps(&template);
        let raw = &fields[0][&[0][..]];
        let tx: Transaction = consensus::deserialize(raw).unwrap();
        for version in [0, 2] {
            let mut native = create(&tx);
            let created = accepted(BINARY, b'C', &[&[version][..], raw].concat());
            let (_, serialized) = decode(version, &created);
            assert_eq!(serialized, encode(version, native.clone()));
            let mut expected = maps(&created);
            if version == 2 {
                // Rust always emits PSBT_GLOBAL_TX_MODIFIABLE, even when zero.
                assert_eq!(expected[0].insert(vec![6], vec![0]), None);
            }
            assert_eq!(maps(&serialized), expected);
            compare(BINARY, b'B', &serialized, Some(&serialized));

            let mut typed = PsbtV0::deserialize(&template).unwrap().into_psbt();
            if version == 2 {
                typed.global = native.global.clone();
                for (input, original) in typed.inputs.iter_mut().zip(&native.inputs) {
                    input.sequence = original.sequence;
                }
            }
            extend_native(&mut typed);
            extend_native(&mut native);

            for start in [encode(version, native), extend_wire(&created)] {
                let returned = accepted(BINARY, b'B', &start);
                assert_eq!(returned, start);
                let updated = update(returned, &fields, tx.input.len());
                let (decoded, encoded) = decode(version, &updated);
                assert_eq!(decoded, typed);
                assert_eq!(decoded.try_resolve().unwrap().unsigned_tx(), tx);
                compare(BINARY, b'T', &updated, Some(raw));
                let mut expected = maps(&updated);
                if version == 2 {
                    expected[0].entry(vec![6]).or_insert(vec![0]);
                }
                if prefix == "232," {
                    // Rust orders sibling branches by hash. BIP371 line 232 lists
                    // its depth-2 leaves as 29a5… then 18ac… before the depth-1 leaf.
                    let tree = expected[2].get_mut(&[6][..]).unwrap();
                    let leaf = 3 + 34; // Depth, version, length and a 34-byte script.
                    assert_eq!(tree.len(), 3 * leaf);
                    assert_eq!([tree[0], tree[leaf], tree[2 * leaf]], [2, 2, 1]);
                    tree[..2 * leaf].rotate_left(leaf);
                }
                assert_eq!(maps(&encoded), expected);
                compare(BINARY, b'B', &encoded, Some(&encoded));
            }
        }
    }
}

#[test]
fn rattle_preserves_explicit_v0_while_rust_writes_implicit_v0() {
    let implicit = fixture(BIPS, "174,775,");
    let version = pair(&[0xfb], &[0; 4]);
    let explicit = [MAGIC, &version, &implicit[MAGIC.len()..]].concat();
    compare(BINARY, b'B', &explicit, Some(&explicit));
    let request = [&[0; 5][..], &pair(&[3], &1u32.to_le_bytes()), &explicit].concat();
    let updated = accepted(BINARY, b'U', &request);
    let mut expected = maps(&explicit);
    expected[1].insert(vec![3], 1u32.to_le_bytes().to_vec());
    assert_eq!(maps(&updated), expected);
    let (_, encoded) = decode(0, &updated);
    assert_eq!(
        encoded,
        [MAGIC, &updated[MAGIC.len() + version.len()..]].concat()
    );
    compare(BINARY, b'B', &encoded, Some(&encoded));
}

#[test]
fn bip370_required_lock_times_survive_even_when_they_conflict() {
    for prefix in ["370,458,", "370,488,", "370,498,", "370,507,"] {
        let source = fixture(BIPS, prefix);
        let from_rattle = accepted(BINARY, b'B', &source);
        assert_eq!(from_rattle, source);
        let (_, serialized) = decode(2, &from_rattle);
        let mut expected = maps(&source);
        expected[0].entry(vec![6]).or_insert(vec![0]);
        assert_eq!(maps(&serialized), expected);
        compare(BINARY, b'B', &serialized, Some(&serialized));

        let resolved = Psbt::deserialize(&serialized);
        if prefix == "370,507," {
            assert!(matches!(
                resolved,
                Err(psbt_v2::DeserializeError::LockTime(_))
            ));
            compare(BINARY, b'T', &serialized, None);
        } else {
            let tx = resolved.unwrap().unsigned_tx();
            compare(BINARY, b'T', &serialized, Some(&consensus::serialize(&tx)));
        }
    }
}
