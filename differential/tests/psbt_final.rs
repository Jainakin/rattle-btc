mod common;
#[path = "common/psbt.rs"]
mod psbt;

use common::{accepted, compare};
use psbt::{compact, field, fixture_bytes, pair, unhex, wire, BINARY, BIPS, MAGIC};

type Map = Vec<(Vec<u8>, Vec<u8>)>;

fn fixture(line: u16) -> Vec<Map> {
    let (csv, prefix) = if line < 300 {
        (
            include_str!("../../vectors/psbt/bip371.csv"),
            format!("{line},"),
        )
    } else {
        (BIPS, format!("174,{line},"))
    };
    let row = csv.lines().find(|s| s.starts_with(&prefix)).unwrap();
    let raw = fixture_bytes(row.rsplit_once(',').unwrap().1);
    let mut rest = raw.strip_prefix(MAGIC).unwrap();
    let mut packet = Vec::new();
    while !rest.is_empty() {
        let mut fields = vec![];
        loop {
            let key = field(&mut rest).unwrap();
            if key.is_empty() {
                break;
            }
            fields.push((key.to_vec(), field(&mut rest).unwrap().to_vec()));
        }
        packet.push(fields);
    }
    packet
}

fn bytes(p: &[Map]) -> Vec<u8> {
    wire(
        &p.iter()
            .map(|map| map.iter().flat_map(|(k, v)| pair(k, v)).collect())
            .collect::<Vec<_>>(),
    )
}

fn value(map: &mut Map, tag: u8) -> &mut Vec<u8> {
    &mut map.iter_mut().find(|(k, _)| k[0] == tag).unwrap().1
}

fn reject(p: &[Map]) {
    let raw = bytes(p);
    compare(BINARY, b'B', &raw, Some(&raw));
    compare(BINARY, b'X', &raw, None);
    compare(BINARY, b'F', &raw, None);
}

#[test]
fn extraction_never_fills_in_a_partial_or_missing_final() {
    for line in [775, 798, 803, 811, 819] {
        reject(&fixture(line));
    }
    let full = fixture(829);
    let signed = fixture(824);
    compare(BINARY, b'X', &bytes(&signed), None);
    for i in [1, 2] {
        let mut mixed = full.clone();
        mixed[i] = signed[i].clone();
        compare(BINARY, b'X', &bytes(&mixed), None);
        compare(BINARY, b'F', &bytes(&mixed), Some(&bytes(&full)));
        mixed[i] = fixture(811)[i].clone();
        reject(&mixed);
    }
    for (index, tag) in [(1, 7), (2, 7), (2, 8)] {
        let mut p = full.clone();
        p[index].retain(|(key, _)| key[0] != tag);
        reject(&p);
        let mut p = full.clone();
        *value(&mut p[index], tag) = if tag == 7 { vec![] } else { vec![0] };
        reject(&p);
    }
}

#[test]
fn multisig_order_threshold_and_sighash_are_checked() {
    let mut p = fixture(824);
    for map in &mut p[1..=2] {
        assert_eq!((map[1].0[0], map[2].0[0]), (2, 2));
        map.swap(1, 2);
    }
    compare(BINARY, b'F', &bytes(&p), Some(&bytes(&fixture(829))));
    for i in [1, 2] {
        let mut changed = p.clone();
        value(&mut changed[i], 2)[12] ^= 1;
        reject(&changed);
        let mut changed = p.clone();
        value(&mut changed[i], 3)[3] = 1;
        reject(&changed);
        let mut changed = p.clone();
        value(&mut changed[i], 4)[10] ^= 1;
        reject(&changed);
    }
    let mut changed = p;
    value(&mut changed[2], 5)[15] ^= 1;
    reject(&changed);
    for (i, tag, pos) in [
        (1, 7, 0),
        (1, 7, 15),
        (1, 7, 214),
        (2, 7, 9),
        (2, 8, 12),
        (2, 8, 211),
    ] {
        let mut malformed = fixture(829);
        value(&mut malformed[i], tag)[pos] ^= 1;
        reject(&malformed);
    }
    let mut changed = fixture(829);
    let stack = value(&mut changed[2], 8);
    // count, empty CHECKMULTISIG dummy, two 71-byte signatures, witness script.
    assert_eq!(&stack[..3], &[4, 0, 71]);
    stack[2..146].rotate_left(72);
    reject(&changed);
}

#[test]
fn preserve_extensions_and_remove_signing_material() {
    let mut p = fixture(824);
    let mut expected = fixture(829);
    for i in 0..p.len() {
        let fields = [
            (compact(u64::MAX), vec![i as u8, 0xff]),
            (vec![0xfc, 1, 0x41, 3, i as u8], vec![1, 2, 3]),
        ];
        p[i].extend(fields.clone());
        if i == 1 || i == 2 {
            expected[i].splice(1..1, fields);
            p[i].push((vec![9], b"proof of reserves".to_vec()));
            let hash = unhex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
            p[i].push(([vec![0x0b], hash].concat(), vec![]));
        } else {
            expected[i].extend(fields);
        }
    }
    let final_bytes = bytes(&expected);
    compare(BINARY, b'F', &bytes(&p), Some(&final_bytes));
    compare(BINARY, b'F', &final_bytes, Some(&final_bytes));
    let tx = accepted(BINARY, b'X', &bytes(&fixture(829)));
    compare(BINARY, b'X', &final_bytes, Some(&tx));
}

#[test]
fn bip371_key_and_single_checksig_leaf_spends() {
    let cases = include_str!("../../vectors/psbt/bip371-final.csv");
    assert_eq!(cases.lines().count(), 3);
    for row in cases.lines().skip(1) {
        let (line, tx) = row.split_once(',').unwrap();
        let p = fixture(line.parse().unwrap());
        let tx = unhex(tx);
        let unsigned = &p[0][0].1;
        assert_eq!(&tx[..4], &unsigned[..4]);
        assert_eq!(&tx[4..6], &[0, 1]);
        assert_eq!(&tx[6..unsigned.len() - 2], &unsigned[4..unsigned.len() - 4]);
        let witness = tx[unsigned.len() - 2..tx.len() - 4].to_vec();
        let mut expected = p.clone();
        expected[1].retain(|(k, _)| k == &[1]);
        expected[1].push((vec![8], witness));
        let done = bytes(&expected);
        compare(BINARY, b'X', &bytes(&p), None);
        compare(BINARY, b'F', &bytes(&p), Some(&done));
        compare(BINARY, b'F', &done, Some(&done));
        compare(BINARY, b'X', &done, Some(&tx));
        let mut wrong = p.clone();
        wrong[1].push((vec![3], 1u32.to_le_bytes().to_vec()));
        reject(&wrong);
        let mut bad = expected.clone();
        value(&mut bad[1], 8)[10] ^= 1;
        reject(&bad);
        if line == "236" {
            *value(&mut expected[1], 8).last_mut().unwrap() ^= 1;
            reject(&expected);
        } else {
            // An explicit DEFAULT suffix is not a valid BIP341 signature.
            let mut suffix = p;
            value(&mut suffix[1], 0x13).push(0);
            reject(&suffix);
        }
    }
}
