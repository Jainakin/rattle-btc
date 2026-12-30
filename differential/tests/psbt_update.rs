mod common;
#[path = "common/psbt.rs"]
mod psbt;

use bitcoin_hashes::sha256d;
use common::compare;
use psbt::{compact, field, fixture_bytes, pair, unhex, wire, BINARY, BIPS, MAGIC};

#[derive(Clone, Copy)]
enum Scope {
    Input(u32),
    Output(u32),
}
use Scope::{Input, Output};

fn create(version: u8, tx: &[u8], expected: Option<&[u8]>) {
    compare(BINARY, b'C', &[&[version][..], tx].concat(), expected);
}

fn update(bytes: &[u8], scope: Scope, key: &[u8], value: &[u8], expected: Option<&[u8]>) {
    let (kind, index) = match scope {
        Input(i) => (0, i),
        Output(i) => (1, i),
    };
    let request = [&[kind][..], &index.to_le_bytes(), &pair(key, value), bytes].concat();
    compare(BINARY, b'U', &request, expected);
}

#[derive(Clone)]
struct Packet {
    maps: Vec<Vec<u8>>,
    inputs: usize,
}

impl Packet {
    fn append(&mut self, scope: Scope, key: &[u8], value: &[u8]) {
        let map = match scope {
            Input(i) => 1 + i as usize,
            Output(i) => 1 + self.inputs + i as usize,
        };
        self.maps[map].extend(pair(key, value));
    }

    fn put(&mut self, scope: Scope, key: &[u8], value: &[u8]) {
        let before = wire(&self.maps);
        self.append(scope, key, value);
        let after = wire(&self.maps);
        update(&before, scope, key, value, Some(&after));
        update(&after, scope, key, value, Some(&after));
    }

    fn reject_pair(&self, scope: Scope, key: &[u8], value: &[u8]) {
        update(&wire(&self.maps), scope, key, value, None);
        let mut invalid = self.clone();
        invalid.append(scope, key, value);
        compare(BINARY, b'B', &wire(&invalid.maps), None);
    }
}

fn fixture(bip: u16, line: u16) -> Vec<u8> {
    let prefix = format!("{bip},{line},");
    let row = BIPS.lines().find(|s| s.starts_with(&prefix)).unwrap();
    fixture_bytes(row.rsplit_once(',').unwrap().1)
}

// Rebuild the unsigned examples one pair at a time in the BIP's order.
fn replay_v0(bytes: &[u8], inputs: usize, outputs: usize) {
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    assert_eq!(field(&mut rest).unwrap(), &[0]);
    let tx = field(&mut rest).unwrap();
    assert!(field(&mut rest).unwrap().is_empty());
    let mut packet = Packet {
        maps: vec![vec![]; 1 + inputs + outputs],
        inputs,
    };
    packet.maps[0] = pair(&[0], tx);
    create(0, tx, Some(&wire(&packet.maps)));
    for scope in (0..inputs as u32)
        .map(Input)
        .chain((0..outputs as u32).map(Output))
    {
        loop {
            let key = field(&mut rest).unwrap();
            if key.is_empty() {
                break;
            }
            packet.put(scope, key, field(&mut rest).unwrap());
        }
    }
    assert!(rest.is_empty());
    assert_eq!(wire(&packet.maps), bytes);
}

#[test]
fn bip174_creator_and_updater() {
    for line in [775, 798, 803] {
        replay_v0(&fixture(174, line), 2, 2);
    }
}

#[test]
fn bip370_creator_and_sequence() {
    // Line 406 has only mandatory fields. The Creator also emits the fallback lock time.
    let tx = unhex(concat!(
        "0200000001",
        "0b0ad921419c1c8719735d72dc739f9ea9e0638d1fe4c1eef0f9944084815fc8",
        "0000000000ffffffff02",
        "0008af2f00000000160014c430f64c4756da310dbd1a085572ef299926272c",
        "8bbdeb0b000000001600144dd193ac964a56ac1b9e1cca8454fe2f474f8513",
        "00000000"
    ));
    let required = fixture(370, 406);
    let prefix = [MAGIC, &pair(&[2], &2i32.to_le_bytes())].concat();
    let rest = required.strip_prefix(prefix.as_slice()).unwrap();
    let expected = [prefix.as_slice(), &pair(&[3], &[0; 4]), rest].concat();
    create(2, &tx, Some(&expected));
    update(
        &fixture(370, 410),
        Input(0),
        &[0x10],
        &0xffff_fffeu32.to_le_bytes(),
        Some(&fixture(370, 414)),
    );
}

#[test]
fn bip371_taproot_fields() {
    let mut totals = [0; 2];
    for row in include_str!("../../vectors/psbt/bip371.csv")
        .lines()
        .skip(1)
    {
        let [line, case, text]: [&str; 3] = row.split(',').collect::<Vec<_>>().try_into().unwrap();
        println!("BIP371 line {line} ({case})");
        let bytes = fixture_bytes(text);
        let valid = case == "valid";
        totals[usize::from(valid)] += 1;
        compare(BINARY, b'B', &bytes, valid.then_some(&bytes));
        compare(BINARY, b'D', text.as_bytes(), valid.then_some(&bytes));
        compare(BINARY, b'E', &bytes, valid.then_some(text.as_bytes()));
        if valid && !matches!(line, "220" | "236") {
            replay_v0(&bytes, 1, 1);
        }
    }
    assert_eq!(totals, [11, 6]);
}

fn txout(sats: u64, script: &[u8]) -> Vec<u8> {
    [
        &sats.to_le_bytes()[..],
        &compact(script.len() as u64),
        script,
    ]
    .concat()
}

// Both the stripped transaction and its PSBT come from the same explicit fields.
fn spend(version: u8, txid: [u8; 32], vout: u32) -> (Vec<u8>, Packet) {
    let tx_version = 0x1020_3040i32.to_le_bytes();
    let lock = 500_000_321u32.to_le_bytes();
    let mut tx = [tx_version.as_slice(), &[2]].concat();
    let mut maps = vec![vec![]; 5];
    let inputs = [([0x87; 32], 0u32, 0x8040_0056u32), (txid, vout, u32::MAX)];
    for (i, (id, index, seq)) in inputs.into_iter().enumerate() {
        tx.extend(id);
        tx.extend(index.to_le_bytes());
        tx.push(0);
        tx.extend(seq.to_le_bytes());
        if version == 2 {
            let map = &mut maps[1 + i];
            map.extend(pair(&[0x0e], &id));
            map.extend(pair(&[0x0f], &index.to_le_bytes()));
            if seq != u32::MAX {
                map.extend(pair(&[0x10], &seq.to_le_bytes()));
            }
        }
    }
    tx.push(2);
    let outputs = [(0u64, &[][..]), (0x0102_0304_0506, &[0x51, 0x75])];
    for (i, (sats, script)) in outputs.into_iter().enumerate() {
        tx.extend(txout(sats, script));
        if version == 2 {
            maps[3 + i].extend(pair(&[3], &sats.to_le_bytes()));
            maps[3 + i].extend(pair(&[4], script));
        }
    }
    tx.extend(lock);
    maps[0] = if version == 0 {
        pair(&[0], &tx)
    } else {
        [
            pair(&[2], &tx_version),
            pair(&[3], &lock),
            pair(&[4], &[2]),
            pair(&[5], &[2]),
            pair(&[0xfb], &2u32.to_le_bytes()),
        ]
        .concat()
    };
    (tx, Packet { maps, inputs: 2 })
}

#[test]
fn fixed_creator_preserves_field_order_and_rejects_script_sig_or_witness() {
    for version in [0, 2] {
        let (tx, packet) = spend(version, std::array::from_fn(|i| i as u8), 0x1234_5678);
        create(version, &tx, Some(&wire(&packet.maps)));
        // Script length follows the version, input count and first outpoint.
        let signed = [&tx[..41], &[1, 0x51], &tx[42..]].concat();
        create(version, &signed, None);
        let lock = tx.len() - 4;
        let witness = [
            &tx[..4],
            &[0, 1],
            &tx[4..lock],
            &[0, 1, 1, 0x51],
            &tx[lock..],
        ]
        .concat();
        create(version, &witness, None);
    }
}

#[test]
fn non_witness_utxo_uses_stripped_txid_and_selected_output() {
    let first = txout(9_999, &[0x52, 0x51]);
    let selected = txout(10_000, &[0x51, 0x52]);
    let mut body = vec![1];
    body.extend([0x31; 32]);
    body.extend([3, 0, 0, 0, 1, 0x51, 0xfe, 0xff, 0xff, 0xff]);
    body.push(2);
    body.extend(&first);
    body.extend(&selected);
    let version = 2u32.to_le_bytes();
    let lock = 0x1122_3344u32.to_le_bytes();
    let stripped = [version.as_slice(), &body, &lock].concat();
    let full = [version.as_slice(), &[0, 1], &body, &[2, 0, 1, 0x42], &lock].concat();
    let txid = sha256d::Hash::hash(&stripped).to_byte_array();
    let wtxid = sha256d::Hash::hash(&full).to_byte_array();
    let mut reversed = txid;
    reversed.reverse();
    let mut changed = txid;
    changed[31] ^= 1;
    for v in [0, 2] {
        for prev in [&stripped, &full] {
            for (id, n) in [
                (reversed, 1),
                (changed, 1),
                (txid, 2),
                (txid, 3),
                (txid, u32::MAX),
            ] {
                spend(v, id, n).1.reject_pair(Input(1), &[0], prev);
            }
            let (_, base) = spend(v, txid, 1);
            base.reject_pair(Input(0), &[0], prev);
            base.reject_pair(Input(1), &[0], &prev[..prev.len() - 1]);
            let mut funded = base.clone();
            funded.put(Input(1), &[0], prev);
            for wrong in [
                &first,
                &txout(9_999, &[0x51, 0x52]),
                &txout(10_000, &[0x52, 0x51]),
            ] {
                funded.reject_pair(Input(1), &[1], wrong);
                let mut opposite = base.clone();
                opposite.put(Input(1), &[1], wrong);
                opposite.reject_pair(Input(1), &[0], prev);
            }
            funded.put(Input(1), &[1], &selected);
            let bytes = wire(&funded.maps);
            compare(BINARY, b'B', &bytes, Some(&bytes));
            let mut opposite = base;
            opposite.put(Input(1), &[1], &selected);
            opposite.put(Input(1), &[0], prev);
        }
        spend(v, wtxid, 1).1.reject_pair(Input(1), &[0], &full);
    }
}

#[test]
fn updates_preserve_other_pairs_and_reject_conflicts() {
    // The first internal key in the BIP341 wallet vectors.
    let x = unhex("d6889cb081036e0faefa3a35157ad71086b123b2b144b649798b494c300a961d");
    let origin = [
        &[0xde, 0xad, 0xbe, 0xef][..],
        &0x8001_02feu32.to_le_bytes(),
        &19u32.to_le_bytes(),
    ]
    .concat();
    for version in [0, 2] {
        let (_, mut packet) = spend(version, [0x42; 32], 1);
        for (i, map) in packet.maps.iter_mut().enumerate() {
            map.extend(pair(&[0xfc, 1, b'x', 7, 0], &[i as u8]));
            map.extend(pair(&[0xff; 9], &[0x05, 0xff]));
            map.extend(pair(&[0xf1], &[]));
        }
        for (scope, tag) in [(Input(1), 4), (Output(1), 0)] {
            packet.put(scope, &[tag], &[0x51; 253]);
            packet.put(scope, &[tag + 1], &[]);
            packet.reject_pair(scope, &[tag], &[0x52]);
            let pubkey = [&[tag + 2, 2][..], &x].concat();
            packet.reject_pair(scope, &pubkey, &origin[..3]);
            packet.reject_pair(scope, &pubkey, &origin[..7]);
            packet.put(scope, &pubkey, &origin);
            packet.reject_pair(scope, &pubkey, &origin[..4]);
            let other = [&[tag + 2, 3][..], &x].concat();
            packet.put(scope, &other, &origin[..4]);
        }
        let sighash = 0x83u32.to_le_bytes();
        packet.put(Input(1), &[3], &sighash);
        packet.reject_pair(Input(1), &[3], &1u32.to_le_bytes());
        packet.reject_pair(Input(0), &[3], &sighash[..1]);
        packet.put(Input(0), &[3], &0x0102_0383u32.to_le_bytes());
        let seq = 0x0040_fe12u32.to_le_bytes();
        if version == 2 {
            packet.put(Input(1), &[0x10], &seq);
            packet.reject_pair(Input(1), &[0x10], &[0; 4]);
            packet.reject_pair(Input(0), &[0x10], &seq);
        } else {
            packet.reject_pair(Input(1), &[0x10], &seq);
        }
        let bytes = wire(&packet.maps);
        update(&bytes, Output(0), &[0x10], &seq, None);
        update(&bytes, Output(0), &[0x18], &[1; 32], None);
        for i in [2, u32::MAX] {
            update(&bytes, Input(i), &[4], &[0x51], None);
            update(&bytes, Output(i), &[0], &[0x51], None);
        }
    }
}

#[test]
fn a_finalized_input_prevents_sequence_changes_on_other_inputs() {
    let (_, mut packet) = spend(2, [0x42; 32], 1);
    packet.append(Input(0), &[8], &[1, 1, 0x51]);
    let bytes = wire(&packet.maps);
    compare(BINARY, b'B', &bytes, Some(&bytes));
    let existing = 0x8040_0056u32.to_le_bytes();
    update(&bytes, Input(0), &[0x10], &existing, Some(&bytes));
    update(&bytes, Input(1), &[0x10], &existing, None);
}

#[test]
fn taproot_origins_control_blocks_and_depth_first_trees() {
    let x = unhex("fe349064c98d6e2a853fa3c9b12bd8b304a19c195c60efa7ee2393046d3fa232");
    let mut leaves = compact(253);
    for i in (0..253).rev() {
        leaves.extend([i as u8; 32]);
    }
    leaves.extend([0xab, 0xcd, 0x00, 0xff]);
    leaves.extend(0x8012_3456u32.to_le_bytes());
    for version in [0, 2] {
        let (_, mut packet) = spend(version, [0x11; 32], 0);
        for (scope, internal, derivation) in [(Input(1), 0x17, 0x16), (Output(1), 5, 7)] {
            let key = [&[derivation][..], &x].concat();
            update(&wire(&packet.maps), scope, &[internal], &[0xff; 32], None);
            packet.reject_pair(scope, &[internal], &x[..31]);
            packet.put(scope, &[internal], &x);
            for malformed in [
                &[1, 0, 1, 2, 3][..],
                &[0xfd, 0, 0, 1, 2, 3, 4],
                &[0xff; 9],
                &leaves[..leaves.len() - 1],
            ] {
                packet.reject_pair(scope, &key, malformed);
            }
            packet.put(scope, &key, &leaves);
        }
        packet.put(Input(1), &[0x18], &[0x89; 32]);
        let key = [&[0x15, 0xc1][..], &x, &[0x81; 32]].concat();
        packet.reject_pair(Input(1), &key, &[0x51, 0xc2]);
        packet.put(Input(1), &key, &[0x51, 0xc0]);
        for bad in [
            &[1, 0xc0, 0][..],
            &[0, 0xc0, 0, 0, 0xc0, 0],
            &[0, 0xc0, 0xfd, 0, 0],
            &[2, 0xc0, 0, 1, 0xc0, 0, 2, 0xc0, 0],
        ] {
            packet.reject_pair(Output(1), &[6], bad);
        }
        packet.put(
            Output(1),
            &[6],
            &[1, 0xc0, 0, 2, 0xc0, 1, 0x51, 2, 0xc0, 1, 0x53],
        );
    }
}
