mod common;
#[path = "common/psbt.rs"]
mod psbt;

use common::{accepted, compare};
use psbt::{compact, field, fixture_bytes, pair, unhex, wire, BINARY, BIPS, MAGIC};
use std::collections::BTreeMap;

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

fn fixture(bip: u16, line: u16) -> Vec<u8> {
    let prefix = format!("{bip},{line},");
    let row = BIPS.lines().find(|s| s.starts_with(&prefix)).unwrap();
    fixture_bytes(row.rsplit_once(',').unwrap().1)
}

fn maps(bytes: &[u8]) -> Vec<Map> {
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let mut maps = vec![];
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

fn packet(maps: &[Map]) -> Vec<u8> {
    wire(
        &maps
            .iter()
            .map(|m| m.iter().flat_map(|(k, v)| pair(k, v)).collect())
            .collect::<Vec<_>>(),
    )
}

fn merge(a: &[u8], b: &[u8]) -> Vec<u8> {
    [compact(a.len() as u64).as_slice(), a, b].concat()
}

fn compatible(a: &[u8], b: &[u8], expected: &[Map]) {
    let ab = accepted(BINARY, b'M', &merge(a, b));
    assert_eq!(maps(&ab), expected);
    compare(BINARY, b'M', &merge(b, a), Some(&ab));
    for p in [a, b, &ab] {
        compare(BINARY, b'M', &merge(p, p), Some(p));
    }
}

fn conflict(a: &[u8], b: &[u8]) {
    for p in [a, b] {
        compare(BINARY, b'B', p, Some(p));
    }
    compare(BINARY, b'M', &merge(a, b), None);
    compare(BINARY, b'M', &merge(b, a), None);
}

#[test]
fn bip174_two_signers_unknown_fields_and_subset() {
    for (a, b, expected) in [(811, 819, 824), (837, 840, 845), (850, 853, 858)] {
        compatible(
            &fixture(174, a),
            &fixture(174, b),
            &maps(&fixture(174, expected)),
        );
    }
}

#[test]
fn reject_conflicts_in_each_map_and_different_transactions() {
    for raw in [fixture(174, 803), fixture(370, 410)] {
        let mut base = maps(&raw);
        let mut left = base.clone();
        let mut right = base.clone();
        for i in 0..base.len() {
            for (key, side) in [
                (vec![0xff; 9], &mut left),
                (vec![0xfc, 1, 65, 2, 0], &mut right),
            ] {
                let value = vec![i as u8];
                side[i].insert(key.clone(), value.clone());
                base[i].insert(key, value);
            }
        }
        compatible(&packet(&left), &packet(&right), &base);
        for i in 0..base.len() {
            let mut bad = base.clone();
            bad[i].get_mut(&vec![0xff; 9]).unwrap()[0] ^= 1;
            conflict(&packet(&base), &packet(&bad));
        }
    }
    conflict(&fixture(174, 803), &fixture(174, 837));
    conflict(&fixture(174, 803), &fixture(370, 410));
    // Line 406 has no funding transaction, so each altered PSBT is valid
    // on its own. Line 410 binds the outpoint to a full transaction.
    let bare = fixture(370, 406);
    let mut changed = maps(&bare);
    changed[1].get_mut(&vec![0x0e]).unwrap()[0] ^= 1;
    conflict(&bare, &packet(&changed));
    let raw = fixture(370, 410);
    let mut stale = maps(&raw);
    stale[1].get_mut(&vec![0x0e]).unwrap()[0] ^= 1;
    compare(BINARY, b'B', &packet(&stale), None);
    compare(BINARY, b'M', &merge(&raw, &packet(&stale)), None);
    let mut different = maps(&fixture(370, 414));
    different[1].insert(vec![0x10], 1u32.to_le_bytes().to_vec());
    conflict(&fixture(370, 414), &packet(&different));
    compatible(&raw, &fixture(370, 414), &maps(&fixture(370, 414)));
}

#[test]
fn bip370_omitted_permissions_cannot_reopen_unsigned_packets() {
    let closed = fixture(370, 410);
    assert!(!maps(&closed)[0].contains_key(&vec![6]));
    for (line, flags) in [
        (422, 1),
        (426, 2),
        (430, 4),
        (434, 8),
        (438, 3),
        (442, 5),
        (446, 6),
        (450, 7),
        (454, 255),
    ] {
        let other = fixture(370, line);
        let mut expected = maps(&closed);
        expected[0].insert(vec![6], vec![flags]);
        assert_eq!(maps(&other), expected);
        if flags & 3 != 0 {
            conflict(&closed, &other);
        } else {
            // The SINGLE marker and reserved bits grant no edit permissions.
            compatible(&closed, &other, &expected);
        }
    }
    let mut explicit = maps(&closed);
    explicit[0].insert(vec![6], vec![0]);
    compatible(&closed, &packet(&explicit), &explicit);
}

#[test]
fn bip370_locktime_selection() {
    for (line, lock) in [
        (466, 0u32),
        (470, 0),
        (476, 10000),
        (480, 10000),
        (484, 10000),
        (488, 10000),
        (494, 1657048460),
        (498, 1657048460),
        (501, 1657048460),
    ] {
        let raw = fixture(370, line);
        let tx = accepted(BINARY, b'T', &raw);
        assert_eq!(&tx[tx.len() - 4..], &lock.to_le_bytes(), "line {line}");
    }
    compare(BINARY, b'T', &fixture(370, 507), None);
}

// BIP174 public test scalars, decoded from lines 806, 807, 814 and 815.
const KEYS: [&str; 4] = [
    "2c6ba77e9184c5b6c6215f84ef0e00558884dec7d23a027f0573d11bf77aff46",
    "68cfa8072f964148cb0dcedae42bbab417872739afef513314b29619ff3de9c4",
    "a4ed1609f90afbb52e37b44a0c548aed5c878bc0f029fc9a1131c4402e9234e0",
    "11f4a287b28488c18351c5fa1136a5b30c2de63c30827b9460ff62bc246b366d",
];

fn request(index: u32, mode: u8, flag: u8, key: &str, p: &[u8]) -> Vec<u8> {
    [&index.to_le_bytes()[..], &[mode, flag], &unhex(key), p].concat()
}

#[test]
fn bip174_legacy_and_nested_multisig() {
    for (keys, line) in [(0, 811), (2, 819)] {
        let mut signed = fixture(174, 803);
        for i in 0..2 {
            let key = KEYS[keys + i];
            let req = request(i as u32, 0, 1, key, &signed);
            signed = accepted(BINARY, b'S', &req);
        }
        assert_eq!(maps(&signed), maps(&fixture(174, line)));
    }
    for (line, index) in [(744, 0), (748, 0), (752, 1), (756, 1)] {
        compare(
            BINARY,
            b'S',
            &request(index, 0, 1, KEYS[index as usize], &fixture(174, line)),
            None,
        );
    }
    for (idx, mode, flag, key) in [(0, 0, 1, 1), (0, 0, 2, 0), (0, 1, 1, 0), (2, 0, 1, 0)] {
        compare(
            BINARY,
            b'S',
            &request(idx, mode, flag, KEYS[key], &fixture(174, 803)),
            None,
        );
    }
    let mut high = maps(&fixture(174, 803));
    high[1].insert(vec![3], 257u32.to_le_bytes().to_vec());
    compare(
        BINARY,
        b'S',
        &request(0, 0, 1, KEYS[0], &packet(&high)),
        None,
    );
    let mut other = maps(&fixture(174, 811));
    let sig = other[1].iter_mut().find(|(k, _)| k[0] == 2).unwrap().1;
    sig[10] ^= 1;
    let changed = packet(&other);
    conflict(&fixture(174, 811), &changed);
    compare(BINARY, b'S', &request(0, 0, 1, KEYS[0], &changed), None);
    compare(
        BINARY,
        b'S',
        &request(0, 0, 1, KEYS[0], &fixture(174, 829)),
        None,
    );
}

#[test]
fn bip341_all_key_path_signatures_and_v2_permissions() {
    let vectors = include_str!("../../vectors/psbt/bip341.csv");
    let digests = include_str!("../../vectors/sighash/bip341.csv");
    assert_eq!(vectors.lines().count(), 8);
    assert_eq!(digests.lines().count(), 8);
    for (row, hash) in vectors.lines().skip(1).zip(digests.lines().skip(1)) {
        let [idx, flag, secret, internal, root, signature] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        let [tx, prev, index, kind, _] = hash.split(',').collect::<Vec<_>>().try_into().unwrap();
        assert_eq!((idx, flag), (index, kind));
        let i = idx.parse::<usize>().unwrap();
        let flag = flag.parse::<u8>().unwrap();
        let tx = unhex(tx);
        for version in [0u8, 2] {
            let raw = accepted(BINARY, b'C', &[&[version][..], &tx].concat());
            compare(BINARY, b'T', &raw, Some(&tx));
            let mut expected = maps(&raw);
            let outs = unhex(prev);
            assert_eq!(outs[0], 9);
            let mut rest = &outs[1..];
            for input in &mut expected[1..=9] {
                let start = rest;
                rest = &rest[8..];
                field(&mut rest).unwrap();
                input.insert(vec![1], start[..start.len() - rest.len()].to_vec());
            }
            assert!(rest.is_empty());
            if version == 2 {
                expected[0].insert(vec![6], vec![0x83]);
            }
            let input = &mut expected[i + 1];
            input.insert(vec![0x17], unhex(internal));
            if !root.is_empty() {
                input.insert(vec![0x18], unhex(root));
            }
            input.insert(vec![3], u32::from(flag).to_le_bytes().to_vec());
            let raw = packet(&expected);
            let sign = |packet: &[Map]| request(i as u32, 1, flag, secret, &self::packet(packet));
            if flag == 0 {
                let mut bad = expected.clone();
                bad[i + 1].insert(vec![0x18], vec![9; 32]);
                compare(BINARY, b'S', &sign(&bad), None);
                let mut bad = expected.clone();
                bad[1].remove(&vec![1]);
                compare(BINARY, b'S', &sign(&bad), None);
            }
            let signed = accepted(BINARY, b'S', &request(i as u32, 1, flag, secret, &raw));
            if version == 2 {
                let permissions = match flag {
                    0 | 1 => 0x80,
                    2 => 0x82,
                    3 => 0x84,
                    0x81 => 0x81,
                    0x82 => 0x83,
                    0x83 => 0x85,
                    _ => unreachable!(),
                };
                expected[0].insert(vec![6], vec![permissions]);
            }
            expected[i + 1].insert(vec![0x13], unhex(signature));
            assert_eq!(maps(&signed), expected);
        }
    }
}

// Use the published BIP174 inputs and outputs as a second layout of the
// same transaction. The signatures must still be the original RFC6979 bytes.
fn multisig_v2(line: u16) -> Vec<Map> {
    let v0 = maps(&fixture(174, line));
    let tx = &v0[0][&[0][..]];
    let mut v2 = maps(&accepted(BINARY, b'C', &[&[2][..], tx].concat()));
    for (dst, src) in v2.iter_mut().zip(v0).skip(1) {
        for (k, v) in src {
            assert_eq!(dst.insert(k, v), None);
        }
    }
    v2
}

#[test]
fn signed_v2_combination_cannot_reopen_edits_or_change_sequences() {
    let mut signed = vec![];
    for (keys, line) in [(0, 811), (2, 819)] {
        let mut raw = packet(&multisig_v2(803));
        for i in 0..2 {
            raw = accepted(BINARY, b'S', &request(i as u32, 0, 1, KEYS[keys + i], &raw));
        }
        assert_eq!(maps(&raw), multisig_v2(line));
        signed.push(raw);
    }
    compatible(&signed[0], &signed[1], &multisig_v2(824));
    let mut edits = multisig_v2(803);
    edits[0].insert(vec![6], vec![3]);
    conflict(&signed[0], &packet(&edits));
    let mut edits = multisig_v2(803);
    assert_eq!(
        edits[1].insert(vec![0x10], 0xffff_fffeu32.to_le_bytes().to_vec()),
        None
    );
    conflict(&signed[1], &packet(&edits));
}
