#[path = "common/base58.rs"]
mod base58;

use base58::base58check;
use bitcoin_hashes::{sha256, sha512, Hash, HashEngine, HmacEngine};
use std::io::Write;
use std::process::{Command, Stdio};

const BINARY: &str = "../bazel-bin/differential/hd/hd";
const MAIN: u8 = 0;
const PRIVATE: u32 = 0x0488_ade4;
const PUBLIC: u32 = 0x0488_b21e;

// This process handles test seeds and keys. Never include its request or reply in diagnostics.
#[track_caller]
fn compare(case: usize, op: u8, input: &[u8], expected: Option<&[u8]>) {
    let mut child = Command::new(BINARY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start HD test process");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&[op]).unwrap();
    stdin.write_all(input).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let code = if expected.is_some() { 0 } else { 2 };
    assert_eq!(
        output.status.code(),
        Some(code),
        "HD operation {} case {case}",
        char::from(op)
    );
    assert!(
        output.stdout == expected.unwrap_or_default(),
        "HD operation {} case {case} differs",
        char::from(op)
    );
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    sha256::Hash::hash(bytes).to_byte_array()
}

fn hmac(key: &[u8], message: &[u8]) -> [u8; 64] {
    let mut engine = HmacEngine::<sha512::HashEngine>::new(key);
    engine.input(message);
    engine.finalize().to_byte_array()
}

fn framed(prefix: &[u8], suffix: &[u8]) -> Vec<u8> {
    let size = u8::try_from(prefix.len()).unwrap();
    [&[size][..], prefix, suffix].concat()
}

#[test]
fn sha512_and_hmac_padding() {
    let data: Vec<_> = (0..513u32).map(|i| (i * 151 + i / 13) as u8).collect();
    for n in [
        0, 1, 37, 64, 111, 112, 113, 127, 128, 129, 239, 240, 255, 256, 513,
    ] {
        let bytes = &data[..n];
        compare(
            n,
            b's',
            bytes,
            Some(&sha512::Hash::hash(bytes).to_byte_array()),
        );
        for k in [0, 32, 127, 128, 129, 255] {
            let key = &data[..k];
            compare(
                n * 256 + k,
                b'h',
                &framed(key, bytes),
                Some(&hmac(key, bytes)),
            );
        }
    }
}

#[test]
fn bip32_paths_and_watch_only_children() {
    let rows = include_str!("../../vectors/hd/bip32.csv");
    assert_eq!(rows.lines().count(), 18);
    let mut parent = "";
    for (case, row) in rows.lines().enumerate().skip(1) {
        let fields: Vec<_> = row.split(',').collect();
        let [seed, path, public, private_hash] = fields.as_slice() else {
            panic!("BIP32 row {case}");
        };
        let mut request = vec![MAIN];
        request.extend(framed(&unhex(seed), &[]));
        let mut last = None;
        for part in path.split('/').skip(1) {
            let index = match part.strip_suffix('h') {
                Some(n) => n.parse::<u32>().unwrap() | (1 << 31),
                None => part.parse::<u32>().unwrap(),
            };
            request.extend(index.to_be_bytes());
            last = Some(index);
        }
        let expected = [unhex(private_hash), public.as_bytes().to_vec()].concat();
        compare(case, b'K', &request, Some(&expected));
        if let Some(index) = last {
            let input = [&[MAIN][..], parent.as_bytes(), &index.to_be_bytes()].concat();
            compare(
                case,
                b'P',
                &input,
                (index < 1 << 31).then_some(public.as_bytes()),
            );
        }
        parent = public;
    }
}

fn payload(version: u32, key: &[u8]) -> [u8; 78] {
    let mut bytes = [0; 78];
    bytes[..4].copy_from_slice(&version.to_be_bytes());
    bytes[45..].copy_from_slice(key);
    bytes
}

// Vector 1 master. The public point is the last 33 payload bytes of its published public encoding.
fn roots(main: bool) -> ([u8; 78], [u8; 78]) {
    let seed: Vec<u8> = (0..16).collect();
    let halves = hmac(b"Bitcoin seed", &seed);
    let mut private = payload(if main { PRIVATE } else { 0x0435_8394 }, &[0; 33]);
    let point = unhex("0339a36013301597daef41fbe593a02cc513d0b55527ec2df1050e2e8ff49c85c2");
    let mut public = payload(if main { PUBLIC } else { 0x0435_87cf }, &point);
    private[46..].copy_from_slice(&halves[..32]);
    private[13..45].copy_from_slice(&halves[32..]);
    public[13..45].copy_from_slice(&halves[32..]);
    (private, public)
}

#[test]
fn bip32_network_and_kind() {
    let seed: Vec<u8> = (0..16).collect();
    for source in 0..4 {
        let (private, public) = roots(source == MAIN);
        let private = base58check(&private);
        let public = base58check(&public);
        let expected = [digest(&private).as_slice(), public.as_slice()].concat();
        let input = [&[source][..], &framed(&seed, &[])].concat();
        compare(source.into(), b'K', &input, Some(&expected));
        for text in [&private, &public] {
            let input = [&[source][..], text].concat();
            compare(source.into(), b'V', &input, Some(&[]));
        }
        for target in 0..4 {
            let accept = (source == MAIN) == (target == MAIN);
            let case = usize::from(source * 4 + target);
            let prv = [&[target][..], &private].concat();
            let pubkey = [&[target][..], &public].concat();
            compare(case, b'k', &prv, accept.then_some(&public));
            compare(case, b'P', &pubkey, accept.then_some(&public));
            compare(case, b'k', &pubkey, None);
            compare(case, b'P', &prv, None);
        }
    }
    for n in [0, 15, 65] {
        compare(
            n,
            b'K',
            &[&[MAIN][..], &framed(&vec![0; n], &[])].concat(),
            None,
        );
    }
}

fn invalid_keys() -> Vec<Vec<u8>> {
    // Vector 5 uses the small test scalar 12 and its compressed public key.
    let mut scalar = [0; 33];
    scalar[32] = 12;
    let point = unhex("03d01115d548e7561b15c38f004d734633687cf4419620095bc5b0f47070afe85a");
    let mut cases = vec![
        base58check(&payload(PUBLIC, &scalar)),
        base58check(&payload(PRIVATE, &point)),
    ];
    for tag in [4, 1] {
        let mut malformed = scalar;
        malformed[0] = tag;
        for version in [PUBLIC, PRIVATE] {
            cases.push(base58check(&payload(version, &malformed)));
        }
    }
    // The four roots have a nonzero parent fingerprint or a nonzero child index.
    for offset in [5, 9, 0] {
        for mut key in [payload(PRIVATE, &scalar), payload(PUBLIC, &point)] {
            key[offset..offset + 4].fill(1);
            cases.push(base58check(&key));
        }
    }
    cases.push(base58check(&payload(PRIVATE, &[0; 33])));
    let order = unhex("00fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141");
    cases.push(base58check(&payload(PRIVATE, &order)));
    let mut invalid_point = [0; 33];
    invalid_point[0] = 2;
    invalid_point[32] = 7;
    cases.push(base58check(&payload(PUBLIC, &invalid_point)));
    let mut checksum = base58check(&roots(true).0);
    *checksum.last_mut().unwrap() = b'L';
    cases.push(checksum);
    cases
}

#[test]
fn bip32_vector_five() {
    let hashes = include_str!("../../vectors/hd/invalid.txt");
    let invalid = invalid_keys();
    assert_eq!(invalid.len(), 16);
    assert_eq!(hashes.lines().count(), invalid.len());
    for (case, (text, hash)) in invalid.iter().zip(hashes.lines()).enumerate() {
        assert!(
            digest(text).as_slice() == unhex(hash),
            "BIP32 fixture {case}"
        );
        let input = [&[MAIN][..], text].concat();
        compare(case, b'V', &input, None);
    }
}

#[test]
fn bip39_english_vectors() {
    let rows = include_str!("../../vectors/hd/bip39.csv");
    assert_eq!(rows.lines().count(), 25);
    for (case, row) in rows.lines().enumerate().skip(1) {
        let fields: Vec<_> = row.split(',').collect();
        let [entropy, phrase, seed, private] = fields.as_slice() else {
            panic!("BIP39 row {case}");
        };
        let request = framed(&unhex(entropy), b"TREZOR");
        let expected = [unhex(phrase), unhex(seed), unhex(private)].concat();
        compare(case, b'E', &request, Some(&expected));
    }
}

#[test]
fn bip39_lengths_and_normalized_passphrases() {
    for (n, last) in [
        (16, "about"),
        (20, "address"),
        (24, "agent"),
        (28, "admit"),
        (32, "art"),
    ] {
        let phrase = "abandon ".repeat(n * 3 / 4 - 1) + last;
        let entropy = vec![0; n];
        compare(n, b'm', phrase.as_bytes(), Some(&entropy));
        compare(n, b'e', &entropy, Some(&[]));
        for passphrase in ["", "e\u{301}"] {
            let input = framed(phrase.as_bytes(), passphrase.as_bytes());
            let salt = [b"mnemonic".as_slice(), passphrase.as_bytes(), &[0, 0, 0, 1]].concat();
            let mut block = hmac(phrase.as_bytes(), &salt);
            let mut seed = block;
            for _ in 1..2048 {
                block = hmac(phrase.as_bytes(), &block);
                for (left, right) in seed.iter_mut().zip(block) {
                    *left ^= right;
                }
            }
            compare(n, b'S', &input, Some(&digest(&seed)));
        }
    }
}

#[test]
fn bip39_rejects_invalid_entropy_words_and_checksum() {
    for n in (0..=36).filter(|n| !matches!(n, 16 | 20 | 24 | 28 | 32)) {
        compare(n, b'e', &vec![0; n], None);
    }
    let prefix = "abandon ".repeat(11);
    for (case, suffix) in [
        "",
        "abandon",
        "abou",
        "About",
        "about ",
        " about",
        "\tabout",
        "about\n",
        "about about",
        "unknownword",
    ]
    .iter()
    .enumerate()
    {
        let phrase = format!("{prefix}{suffix}");
        compare(case, b'm', phrase.as_bytes(), None);
        compare(case, b'S', &framed(phrase.as_bytes(), b""), None);
    }
    compare(11, b'm', &[0xff; 12], None);
    compare(12, b'm', "abandon ".repeat(25).as_bytes(), None);
}
