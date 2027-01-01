mod common;

use std::collections::BTreeMap;

use miniscript::bitcoin::bip32::Xpub;
use miniscript::bitcoin::consensus::{deserialize, serialize};
use miniscript::bitcoin::hashes::Hash;
use miniscript::bitcoin::secp256k1::{Message, Secp256k1, SecretKey};
use miniscript::bitcoin::sighash::{Prevouts, SighashCache};
use miniscript::bitcoin::taproot::{self, LeafVersion, TapLeafHash};
use miniscript::bitcoin::{
    absolute, ecdsa, transaction, Amount, EcdsaSighashType, Network, NetworkKind, OutPoint, Script,
    ScriptBuf, Sequence, TapSighashType, Transaction, TxIn, TxOut, Txid, Witness,
};
use miniscript::descriptor::{checksum, ShInner, SortedMultiVec};
use miniscript::{
    BareCtx, DefiniteDescriptorKey as Key, Descriptor, DescriptorPublicKey, Threshold, ToPublicKey,
};

const BINARY: &str = "../bazel-bin/differential/miniscript/miniscript";
const CHECKSUM: u8 = 11;
const OUTPUT: u8 = 12;
const KEYS: u8 = 13;
const NETWORKS: [Network; 4] = [
    Network::Bitcoin,
    Network::Testnet,
    Network::Signet,
    Network::Regtest,
];
type Fields = Vec<Vec<u8>>;

// Public test vectors from BIPs 380, 381, 382, 383 and 386 (BSD-2-Clause,
// see vectors/BIP-NOTICES). K1 is BIP 379 test key A (CC0-1.0).
// https://github.com/bitcoin/bips/tree/a7f91321f25b5be8d93e901775621c21519e80b7
const C: &str = "03a34b99f22c790c4e36b2b3c2c35a36db06226e41c692fc82b8b56ac1c540c5bd";
const U: &str = "04a34b99f22c790c4e36b2b3c2c35a36db06226e41c692fc82b8b56ac1c540c5bd5b8dec5235a0fa8722476c7709c02559e3aa73aa03918ba2d492eea75abea235";
const X: &str = "a34b99f22c790c4e36b2b3c2c35a36db06226e41c692fc82b8b56ac1c540c5bd";
const Y: &str = "669b8afcec803a0d323e9a17f3ea8e68e8abe5a278020a929adbec52421adbd0";
const K1: &str = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const XPUB: &str = "xpub69H7F5d8KSRgmmdJg2KhpAK8SR3DjMwAdkxj3ZuxV27CprR9LgpeyGmXUbC6wb7ERfvrnKZjXoUmmDznezpbZb7ap6r1D3tgFxHmwMkQTPH";
const FIRST: &str = "xpub6ERApfZwUNrhLCkDtcHTcxd75RbzS1ed54G1LkBUHQVHQKqhMkhgbmJbZRkrgZw4koxb5JaHWkY4ALHY2grBGRjaDMzQLcgJvLJuZZvRcEL";
const SECOND: &str = "xpub68NZiKmJWnxxS6aaHmn81bvJeTESw724CRDs6HbuccFQN9Ku14VQrADWgqbhhTHBaohPX4CjNLf9fq9MYo6oDaPPLPxSb7gwQN3ih19Zm4Y";

fn checksum(body: &str) -> String {
    let mut engine = checksum::Engine::new();
    engine.input(body).unwrap();
    engine.checksum()
}

fn request(network: u8, index: u32, text: &str) -> Vec<u8> {
    [&[network][..], &index.to_le_bytes(), text.as_bytes()].concat()
}

#[track_caller]
fn reject(network: u8, index: u32, text: &str) {
    eprintln!("reject network {network} index {index} {text:.220}");
    let req = request(network, index, text);
    for op in [OUTPUT, KEYS] {
        common::compare(BINARY, op, &req, None);
    }
}

fn key_fields(desc: &Descriptor<Key>, ranged: bool) -> Fields {
    let mut fields = vec![vec![u8::from(ranged)]];
    // iter_pk visits the Taproot internal key first and retains unsorted keys.
    for key in desc.iter_pk() {
        fields.push(if matches!(desc, Descriptor::Tr(_)) {
            key.to_x_only_pubkey().serialize().to_vec()
        } else {
            key.to_public_key().to_bytes()
        });
        let origin = match key.as_descriptor_public_key() {
            DescriptorPublicKey::Single(k) => &k.origin,
            DescriptorPublicKey::XPub(k) => &k.origin,
            DescriptorPublicKey::MultiXPub(_) => unreachable!(),
        };
        let mut path = vec![];
        if let Some((fingerprint, _)) = origin {
            path.extend(fingerprint.to_bytes());
            for child in key.full_derivation_path().unwrap().as_ref() {
                path.extend(u32::from(*child).to_le_bytes());
            }
        }
        fields.push(path);
    }
    fields
}

fn output_fields(desc: &Descriptor<Key>, network: Network, body: &str) -> Fields {
    let address = match desc {
        Descriptor::Bare(_) => vec![],
        _ => desc.address(network).unwrap().to_string().into_bytes(),
    };
    let mut fields = vec![
        checksum(body).into_bytes(),
        desc.script_pubkey().into_bytes(),
        address,
        vec![],
        vec![],
        vec![],
    ];
    match desc {
        Descriptor::Sh(sh) => match sh.as_inner() {
            ShInner::Wsh(wsh) => {
                fields[3] = wsh.script_pubkey().into_bytes();
                fields[4] = wsh.inner_script().into_bytes();
            }
            _ => fields[3] = sh.inner_script().into_bytes(),
        },
        Descriptor::Wsh(wsh) => fields[4] = wsh.inner_script().into_bytes(),
        Descriptor::Tr(tr) => {
            let info = tr.spend_info();
            if let Some(root) = info.merkle_root() {
                fields[5] = root.to_byte_array().to_vec();
            }
            for leaf in info.leaves() {
                fields.push(leaf.script().to_bytes());
                fields.push(leaf.control_block().serialize());
            }
        }
        _ => {}
    }
    fields
}

#[track_caller]
fn compare(network: u8, index: u32, text: &str, output: Fields, keys: Fields) -> Fields {
    eprintln!("derive network {network} index {index} {text:.220}");
    let req = request(network, index, text);
    let bytes = common::accepted(BINARY, OUTPUT, &req);
    assert_eq!(bytes, serialize(&output));
    common::compare(BINARY, KEYS, &req, Some(&serialize(&keys)));
    deserialize(&bytes).unwrap()
}

#[track_caller]
fn derive(network: u8, index: u32, text: &str) -> Fields {
    let template = text.parse::<Descriptor<DescriptorPublicKey>>().unwrap();
    let desc = template.at_derivation_index(index).unwrap();
    let body = checksum::verify_checksum(text).unwrap();
    let output = output_fields(&desc, NETWORKS[network as usize], body);
    let keys = key_fields(&desc, template.has_wildcard());
    compare(network, index, text, output, keys)
}

#[test]
fn bip380_checksum_groups_and_exact_payload() {
    assert_eq!(checksum("raw(deadbeef)"), "89f8spxm");
    let alphabet: String = (' '..='~').filter(|&ch| ch != '#').collect();
    for body in ["", "a", "aB", "aB!", "raw(deadbeef)", &alphabet] {
        common::compare(
            BINARY,
            CHECKSUM,
            body.as_bytes(),
            Some(checksum(body).as_bytes()),
        );
    }
    for body in ["#", "raw(deadbeef)#89f8spxm", "raw(Ü)", "\0", "\n", "\x7f"] {
        common::compare(BINARY, CHECKSUM, body.as_bytes(), None);
    }
    let body = format!("pkh([deadbeef/1/2'/3/4h]{C})");
    let sum = checksum(&body);
    let checked = format!("{body}#{sum}");
    assert_eq!(derive(0, 0, &body), derive(0, 0, &checked));
    for suffix in ["", &sum[..7], &format!("{sum}x"), &format!("#{sum}")] {
        reject(0, 0, &format!("{body}#{suffix}"));
    }
    for i in 0..8 {
        let replacement = if sum.as_bytes()[i] == b'q' { "p" } else { "q" };
        let mut mutated = sum.clone();
        mutated.replace_range(i..=i, replacement);
        reject(0, 0, &format!("{body}#{mutated}"));
    }
    // An equivalent origin spelling leaves the script unchanged but changes the checksum.
    reject(0, 0, &checked.replace("2'", "2h"));
}

#[test]
fn bip381_382_386_public_vectors() {
    for (body, expected) in [
        (format!("pk({C})"), format!("21{C}ac")),
        (format!("pk({U})"), format!("41{U}ac")),
        (
            format!("pkh([deadbeef/1/2h/3/4h]{C})"),
            "76a9149a1c78a507689f6f54b847ad1cef1e614ee23f1e88ac".into(),
        ),
        (
            format!("pkh({U})"),
            "76a914b5bd079c4d57cc7fc28ecf8213a6b791625b818388ac".into(),
        ),
        (
            format!("sh(pk({C}))"),
            "a9141857af51a5e516552b3086430fd8ce55f7c1a52487".into(),
        ),
        (
            format!("sh(pkh({C}))"),
            "a9141a31ad23bf49c247dd531a623c2ef57da3c400c587".into(),
        ),
        (
            format!("wpkh({C})"),
            "00149a1c78a507689f6f54b847ad1cef1e614ee23f1e".into(),
        ),
        (
            format!("wsh(pk({C}))"),
            "00202e271faa2325c199d25d22e1ead982e45b64eeb4f31e73dbdf41bd4b5fec23fa".into(),
        ),
        (
            format!("wsh(pkh({C}))"),
            "0020338e023079b91c58571b20e602d7805fb808c22473cbc391a41b1bd3a192e75b".into(),
        ),
        (
            format!("sh(wsh(pkh({C})))"),
            "a914b61b92e2ca21bac1e72a3ab859a742982bea960a87".into(),
        ),
        (
            format!("tr({X})"),
            "512077aab6e066f8a7419c5ab714c12c67d25007ed55a43cadcacb4d7a970a093f11".into(),
        ),
        (
            format!("tr({X},pk({Y}))"),
            "512017cf18db381d836d8923b1bdb246cfcd818da1a9f0e6e7907f187f0b2f937754".into(),
        ),
    ] {
        let output = derive(0, 0, &body);
        assert_eq!(Script::from_bytes(&output[1]).to_hex_string(), expected);
    }
}

#[test]
fn networks_origins_and_public_children() {
    let ranged = format!("wpkh([ffffffff/13']{XPUB}/1/2/*)");
    for (i, expected) in [
        "0014326b2249e3a25d5dc60935f044ee835d090ba859",
        "0014af0bd98abc2f2cae66e36896a39ffe2d32984fb7",
        "00141fa798efd1cbf95cebf912c031b8a4a6e9fb9f27",
    ]
    .into_iter()
    .enumerate()
    {
        let fields = derive(0, i as u32, &ranged);
        assert_eq!(Script::from_bytes(&fields[1]).to_hex_string(), expected);
    }
    derive(0, 0x7fff_ffff, &ranged);
    derive(
        0,
        9,
        &format!("pkh([00000000/2147483647h]{FIRST}/2147483647)"),
    );
    derive(
        0,
        2,
        &format!("tr([abcd1234/86h]{FIRST}/0/*,pk([00000001]{SECOND}/1/*))"),
    );
    derive(
        0,
        5,
        &format!("wsh(and_v(v:pk([deadbeef]{XPUB}/1/*),pk({K1})))"),
    );
    let mut tpub = XPUB.parse::<Xpub>().unwrap();
    tpub.network = NetworkKind::Test;
    for network in 0..4 {
        for body in [
            format!("pkh({C})"),
            format!("sh(wpkh({C}))"),
            format!("wpkh({C})"),
            format!("wsh(pk({C}))"),
            format!("tr({C})"),
        ] {
            derive(network, 0, &body);
        }
        if network != 0 {
            derive(network, 7, &format!("wpkh([01020304/1h]{tpub}/0/*)"));
            reject(network, 0, &ranged);
        }
    }
    reject(0, 0, &format!("wpkh({tpub})"));
    reject(0, 0, &format!("wsh(multi(1,{XPUB},{tpub}))"));
    reject(4, 0, &ranged);
    reject(0, 1 << 31, &ranged);
    reject(0, u32::MAX, &format!("pk({C})"));
    let mut deep = XPUB.parse::<Xpub>().unwrap();
    deep.depth = 254;
    derive(0, 1, &format!("wpkh({deep}/*)"));
    reject(0, 1, &format!("wpkh({deep}/0/*)"));
}

#[test]
fn bip380_malformed_origins_and_suffixes() {
    for origin in [
        "",
        "deadbef",
        "deadbeeef",
        "gaaaaaaa",
        "deadbeef/",
        "deadbeef/1/*",
        "deadbeef/2H",
        "deadbeef/0f",
        "deadbeef/-0",
        "deadbeef/2147483648",
        "deadbeef/4294967296h",
        "deadbeef][aaaaaaaa",
    ] {
        reject(0, 0, &format!("pk([{origin}]{C})"));
    }
    for suffix in [
        "/",
        "//1",
        "/1/",
        "/-1",
        "/1aa",
        "/1h",
        "/2'",
        "/*h",
        "/*'",
        "/*/1",
        "/*/*",
        "/2147483648",
        "/4294967296",
        "/999999999999999999999",
    ] {
        reject(0, 0, &format!("wpkh({XPUB}{suffix})"));
    }
    for key in [
        format!("{C}/1"),
        format!("{C}/*"),
        format!("[deadbeef{C}"),
        format!("deadbeef]{C}"),
        "[deadbeef]".into(),
        format!("{}1", &XPUB[..XPUB.len() - 1]),
    ] {
        reject(0, 0, &format!("pk({key})"));
    }
}

#[test]
fn bip383_preserve_the_actual_encoding_when_sorting() {
    // BIP 383 lines 76-77. Rust 13.2.0 compares the compressed forms
    // of both keys. Pin that result separately for the two affected forms.
    let bare = format!("sortedmulti(1,{U},{C})");
    let wrapped = format!("sh({bare})");
    let rust = wrapped.parse::<Descriptor<Key>>().unwrap();
    let keys = key_fields(&rust, false);
    let multi =
        SortedMultiVec::<_, BareCtx>::new(Threshold::new(1, rust.iter_pk().collect()).unwrap())
            .unwrap();
    let wrong = format!("5141{U}21{C}52ae");
    assert_eq!(multi.encode().to_hex_string(), wrong);
    assert_eq!(rust.explicit_script().unwrap().to_hex_string(), wrong);

    // The BIP sorts the exact bytes on the wire. Only the script order changes.
    let sorted = format!("multi(1,{C},{U})");
    let expected = sorted.parse::<Descriptor<Key>>().unwrap();
    assert_eq!(
        expected.script_pubkey().to_hex_string(),
        format!("5121{C}41{U}52ae")
    );
    let output = output_fields(&expected, Network::Bitcoin, &bare);
    compare(0, 0, &bare, output, keys.clone());
    let sh = format!("sh({sorted})").parse::<Descriptor<Key>>().unwrap();
    compare(
        0,
        0,
        &wrapped,
        output_fields(&sh, Network::Bitcoin, &wrapped),
        keys,
    );
    derive(0, 0, &format!("multi(1,{U},{C})"));
    derive(0, 0, &format!("sh(multi(1,{U},{C}))"));
}

#[test]
fn bip383_derive_in_lockstep_before_sorting() {
    let bare = format!("sortedmulti(2,{FIRST}/*,{SECOND}/0/0/*)");
    let wrapped = format!("sh({bare})");
    for (i, expected) in [
        "5221025d5fc65ebb8d44a5274b53bac21ff8307fec2334a32df05553459f8b1f7fe1b62102fbd47cc8034098f0e6a94c6aeee8528abf0a2153a5d8e46d325b7284c046784652ae",
        "52210264fd4d1f5dea8ded94c61e9641309349b62f27fbffe807291f664e286bfbe6472103f4ece6dfccfa37b211eb3d0af4d0c61dba9ef698622dc17eecdf764beeb005a652ae",
        "5221022ccabda84c30bad578b13c89eb3b9544ce149787e5b538175b1d1ba259cbb83321024d902e1a2fc7a8755ab5b694c575fce742c48d9ff192e63df5193e4c7afe1f9c52ae",
    ].into_iter().enumerate() {
        // Rust exposes sortedmulti as a wrapped descriptor. Its redeem script
        // must also be the entire bare output in the BIP 383 vector.
        let index = i as u32;
        let desc = wrapped.parse::<Descriptor<DescriptorPublicKey>>().unwrap()
            .at_derivation_index(index).unwrap();
        let script = desc.explicit_script().unwrap();
        assert_eq!(script.to_hex_string(), expected);
        let output = vec![checksum(&bare).into_bytes(), script.into_bytes(), vec![], vec![], vec![], vec![]];
        compare(0, index, &bare, output, key_fields(&desc, true));
        derive(0, index, &wrapped);
    }
    for i in [0, 1, 2] {
        derive(
            0,
            i,
            &format!("sh(wsh(sortedmulti(2,[deadbeef/5h]{FIRST}/*,[12345678]{SECOND}/0/0/*)))"),
        );
    }
}

#[test]
fn bip383_threshold_script_and_push_boundaries() {
    // Derive distinct public fixtures. The Bare, P2SH, P2WSH limits differ.
    let root = XPUB.parse::<Xpub>().unwrap();
    let secp = Secp256k1::verification_only();
    let keys: Vec<_> = (0..21)
        .map(|i| {
            root.derive_pub(
                &secp,
                &[miniscript::bitcoin::bip32::ChildNumber::Normal { index: i }],
            )
            .unwrap()
            .public_key
            .to_string()
        })
        .collect();
    let list = |n| keys[..n].join(",");
    derive(0, 0, &format!("multi(3,{})", list(3)));
    reject(0, 0, &format!("multi(1,{})", list(4)));
    derive(0, 0, &format!("sh(multi(15,{}))", list(15)));
    reject(0, 0, &format!("sh(multi(16,{}))", list(16)));
    for n in [16, 17, 20] {
        derive(0, 0, &format!("wsh(multi({n},{}))", list(n)));
    }
    derive(0, 0, &format!("sh(wsh(sortedmulti(20,{})))", list(20)));
    reject(0, 0, &format!("wsh(multi(1,{}))", list(21)));
    reject(0, 0, &format!("wsh(sortedmulti(1,{}))", list(21)));
    // One uncompressed key increases a 15-key redeem script past 520 bytes.
    reject(0, 0, &format!("sh(multi(1,{U},{}))", list(14)));
}

#[test]
fn sortedmulti_a_orders_the_leaf_but_preserves_key_metadata() {
    // Y starts with 66, K1 with 79. Use a second leaf so the control
    // block includes a sibling hash as well as the internal key.
    let high = format!("[00000001/7]{}", &K1[2..]);
    let low = format!("[00000002/8]{Y}");
    let sibling = "c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
    let tree = |leaf: &str| format!("tr({X},{{{leaf},pk({sibling})}})");
    let body = tree(&format!("sortedmulti_a(1,{high},{low})"));
    let ordered = tree(&format!("multi_a(1,{low},{high})"))
        .parse::<Descriptor<Key>>()
        .unwrap();
    let source = tree(&format!("multi_a(1,{high},{low})"))
        .parse::<Descriptor<Key>>()
        .unwrap();

    // Compare every leaf and control block against the ordered script.
    // The checksum, key order and origins belong to the original spelling.
    let expected = output_fields(&ordered, Network::Regtest, &body);
    compare(3, 0, &body, expected, key_fields(&source, false));
}

#[test]
fn bip386_source_order_duplicate_leaves_and_commitment() {
    let a = format!("pk({Y})");
    let b = format!("and_v(v:pk({K1}),older(144))");
    let c = format!("multi_a(1,{Y},{K1})");
    let left = derive(3, 0, &format!("tr({X},{{{a},{{{b},{c}}}}})"));
    let right = derive(3, 0, &format!("tr({C},{{{{{c},{b}}},{a}}})"));
    assert_eq!(&left[1..6], &right[1..6]);
    assert_eq!(&left[6..8], &right[10..12]);
    assert_eq!(&left[8..10], &right[8..10]);
    assert_eq!(&left[10..12], &right[6..8]);
    let repeated = derive(3, 0, &format!("tr({X},{{{a},{{{a},{b}}}}})"));
    assert_eq!(repeated[6], repeated[8]);
    assert_ne!(repeated[7], repeated[9]);
    let changed = derive(3, 0, &format!("tr({X},{{{{{a},{b}}},{c}}})"));
    assert_ne!(left[1], changed[1]);
    assert_ne!(left[5], changed[5]);

    let verify = |script: &[u8], block: &[u8], valid: bool| {
        let width = u16::try_from(block.len()).unwrap().to_le_bytes();
        let req = [&left[1][2..], &width, block, script].concat();
        common::compare(
            "../bazel-bin/differential/taproot/taproot",
            b'v',
            &req,
            valid.then_some(&[]),
        );
    };
    verify(&left[8], &left[9], true);
    verify(&left[10], &left[9], false);
    // Flip parity, the internal key and each sibling separately.
    for index in [0, 1, 33, 65] {
        let mut block = left[9].clone();
        block[index] ^= 1;
        verify(&left[8], &block, false);
    }
}

#[test]
fn bip341_taproot_tree_depth() {
    let leaf = format!("pk({Y})");
    let mut tree = leaf.clone();
    for _ in 0..128 {
        tree = format!("{{{tree},{leaf}}}");
    }
    let output = derive(0, 0, &format!("tr({X},{tree})"));
    assert_eq!(output.len(), 6 + 129 * 2);
    assert_eq!(output[7].len(), 33 + 128 * 32);
    reject(0, 0, &format!("tr({X},{{{tree},{leaf}}})"));
}

#[test]
fn reject_wrong_context_arity_and_trailing_bytes() {
    for text in [
        String::new(),
        "pk()".into(),
        format!("pk({X})"),
        format!("pk(02{})", "ff".repeat(32)),
        format!("pk({C},{K1})"),
        format!("pk({C}))"),
        format!("pk({C})\0"),
        format!("pk({C}) "),
        format!("pk({C})pk({C})"),
        format!("sh(sh(pk({C})))"),
        format!("sh(tr({X}))"),
        format!("wpkh({U})"),
        format!("sh(wpkh({U}))"),
        format!("wsh(pk({U}))"),
        format!("wsh(pkh({U}))"),
        format!("wsh(sortedmulti(1,{C},{U}))"),
        format!("wsh({C})"),
        format!("wsh(wpkh({C}))"),
        format!("wsh(wsh(pk({C})))"),
        format!("wsh(tr({X}))"),
        format!("wsh(v:pk({C}))"),
        format!("wsh(pk_k({C}))"),
        format!("wsh(multi_a(1,{C}))"),
        format!("multi(0,{C})"),
        format!("multi(2,{C})"),
        format!("sortedmulti(a,{C})"),
        format!("sortedmulti(1,{C},)"),
        format!("tr({U})"),
        format!("tr({})", "ff".repeat(32)),
        format!("tr({X},pk({U}))"),
        format!("tr({X},multi(1,{C}))"),
        format!("tr({X},wsh(pk({C})))"),
        format!("tr({X},pk({X}),pk({Y}))"),
        format!("tr({X},{{}})"),
        format!("tr({X},{{pk({Y})}})"),
        format!("tr({X},{{pk({Y}),}})"),
        format!("tr({X},{{pk({X}),pk({Y}),pk({C})}})"),
        format!("tr({X},{{pk({X}),pk({Y}))"),
    ] {
        reject(0, 0, &text);
    }
    for op in [OUTPUT, KEYS] {
        for n in 0..=5 {
            common::compare(BINARY, op, &vec![0; n], None);
        }
    }
}

// Synthetic regtest prevout of 50,000 sat, 1,000 sat fixed fee. BIP 379
// test key A signs the left branch. The other branch has no signature.
fn sign_fixture(tx: &mut Transaction, desc: &Descriptor<Key>) -> ([u8; 32], Vec<u8>) {
    let secp = Secp256k1::new();
    let mut fixture = [0; 32];
    fixture[31] = 1;
    let signer = SecretKey::from_slice(&fixture).unwrap();
    let amount = Amount::from_sat(50_000);
    let mut cache = SighashCache::new(&*tx);
    if let Descriptor::Tr(tr) = desc {
        let leaf = tr.spend_info().leaves().next().unwrap().leaf_hash();
        let prevout = TxOut {
            value: amount,
            script_pubkey: desc.script_pubkey(),
        };
        let digest = cache
            .taproot_script_spend_signature_hash(
                0,
                &Prevouts::All(&[prevout]),
                leaf,
                TapSighashType::Default,
            )
            .unwrap()
            .to_byte_array();
        let sig = taproot::Signature {
            signature: secp
                .sign_schnorr_no_aux_rand(&Message::from_digest(digest), &signer.keypair(&secp)),
            sighash_type: TapSighashType::Default,
        };
        let key = K1[2..].parse::<Key>().unwrap();
        desc.satisfy(&mut tx.input[0], BTreeMap::from([((key, leaf), sig)]))
            .unwrap();
        (digest, sig.to_vec())
    } else {
        let digest = cache
            .p2wsh_signature_hash(
                0,
                &desc.script_code().unwrap(),
                amount,
                EcdsaSighashType::All,
            )
            .unwrap()
            .to_byte_array();
        let sig =
            ecdsa::Signature::sighash_all(secp.sign_ecdsa(&Message::from_digest(digest), &signer));
        let assets = BTreeMap::from([(K1.parse::<Key>().unwrap(), sig)]);
        let seq = tx.input[0].sequence;
        desc.satisfy(&mut tx.input[0], (assets, seq)).unwrap();
        (digest, sig.to_vec())
    }
}

fn compare_signed(actual: &Transaction, expected: &Transaction) {
    let mut report = expected.compute_txid().to_byte_array().to_vec();
    report.extend(expected.compute_wtxid().to_byte_array());
    report.extend(expected.weight().to_wu().to_be_bytes());
    report.extend((expected.vsize() as u64).to_be_bytes());
    let mut stripped = expected.clone();
    stripped.input[0].witness.clear();
    report.extend(serialize(&stripped));
    report.extend(serialize(expected));
    common::compare(
        "../bazel-bin/differential/transaction/transaction",
        b'T',
        &serialize(actual),
        Some(&report),
    );
}

#[test]
fn signed_nested_wsh_and_taproot_script_path_spends() {
    let destination = format!("wpkh({C})").parse::<Descriptor<Key>>().unwrap();
    let unsigned = Transaction {
        version: transaction::Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input: vec![TxIn {
            previous_output: OutPoint::new(Txid::from_byte_array([42; 32]), 1),
            sequence: Sequence(144),
            ..TxIn::default()
        }],
        output: vec![TxOut {
            value: Amount::from_sat(49_000),
            script_pubkey: destination.script_pubkey(),
        }],
    };
    let v0 = format!("or_i(and_v(v:pk({K1}),older(144)),pk({C}))");
    let tap = format!("or_i(pk({}),pk({Y}))", &K1[2..]);
    for (expr, text, context, flag) in [
        (&v0, format!("sh(wsh({v0}))"), 1u8, 1u8),
        (&tap, format!("tr({X},{{{tap},pk({Y})}})"), 2, 0),
    ] {
        let desc = text.parse::<Descriptor<Key>>().unwrap();
        let mut expected = unsigned.clone();
        let (digest, sig) = sign_fixture(&mut expected, &desc);
        let fields = derive(3, 0, &text);
        let mut req = 0u32.to_le_bytes().to_vec();
        req.extend(u32::from(flag).to_le_bytes());
        req.extend(serialize(&serialize(&unsigned)));
        let op = if context == 1 {
            req.extend(50_000u64.to_le_bytes());
            req.extend(&fields[4]);
            b'w'
        } else {
            req.push(1);
            req.extend(50_000u64.to_le_bytes());
            req.extend(serialize(&fields[1]));
            req.push(0); // No annex or OP_CODESEPARATOR.
            req.extend(
                TapLeafHash::from_script(Script::from_bytes(&fields[6]), LeafVersion::TapScript)
                    .to_byte_array(),
            );
            req.extend(u32::MAX.to_le_bytes());
            b't'
        };
        let hash = common::accepted("../bazel-bin/differential/sighash/sighash", op, &req);
        assert_eq!(hash, digest);
        let mut sat = vec![context];
        sat.extend(serialize(&unsigned.version));
        sat.extend(serialize(&unsigned.lock_time));
        sat.extend(serialize(&unsigned.input[0].sequence));
        sat.push(flag);
        sat.extend(hash);
        sat.extend(serialize(&expr.as_bytes().to_vec()));
        let pool = serialize(&vec![sig]);
        let result = common::accepted(BINARY, 7, &[sat.as_slice(), &pool].concat());
        common::compare(
            BINARY,
            9,
            &[sat.as_slice(), &result].concat(),
            Some(&result),
        );
        let mut stack: Fields = deserialize(&result).unwrap();
        let mut actual = unsigned.clone();
        if context == 1 {
            let redeem: [u8; 34] = fields[3].as_slice().try_into().unwrap();
            actual.input[0].script_sig = ScriptBuf::builder().push_slice(redeem).into_script();
            stack.push(fields[4].clone());
        } else {
            stack.extend_from_slice(&fields[6..8]);
        }
        actual.input[0].witness = Witness::from_slice(&stack);
        compare_signed(&actual, &expected);
    }
}
