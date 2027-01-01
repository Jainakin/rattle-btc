mod common;

use miniscript::bitcoin::consensus::serialize;
use miniscript::bitcoin::hashes::{hash160, ripemd160, sha256, Hash};
use miniscript::bitcoin::secp256k1::{Message, Secp256k1, SecretKey};
use miniscript::bitcoin::taproot::{self, TapLeafHash};
use miniscript::bitcoin::{absolute, ecdsa, relative, EcdsaSighashType, Sequence, TapSighashType};
use miniscript::{
    hash256, DefiniteDescriptorKey as Key, Miniscript, Satisfier, ScriptContext, ToPublicKey,
};

const BINARY: &str = "../bazel-bin/differential/miniscript/miniscript";
const SAT: u8 = 7;
const DSAT: u8 = 8;
const VERIFY: u8 = 9;
const VERIFY_FALSE: u8 = 10;
type Stack = Vec<Vec<u8>>;

// BIP 379 test keys A, B, C and the satisfaction table (CC0-1.0).
// https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379.md#test-vectors
const A: &str = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const B: &str = "02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const C: &str = "02f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9";

#[derive(Clone, Copy, Debug)]
struct Spend {
    context: u8,
    version: i32,
    lock: u32,
    sequence: u32,
    flag: u8,
    digest: [u8; 32],
}

const WSH: Spend = Spend {
    context: 1,
    version: 2,
    lock: 500,
    sequence: 144,
    flag: 1,
    digest: *b"0123456789abcdef0123456789abcdef",
};
const LEGACY: Spend = Spend { context: 0, ..WSH };
const TAP: Spend = Spend {
    context: 2,
    flag: 0,
    ..WSH
};

// The caller supplies the digest for the script or Tapleaf under test.
struct Assets<'a> {
    spend: Spend,
    items: &'a [Vec<u8>],
}

impl Assets<'_> {
    fn preimage<H: Hash>(&self, hash: &H) -> Option<[u8; 32]> {
        self.items
            .iter()
            .find(|v| v.len() == 32 && <H as Hash>::hash(v) == *hash)?
            .as_slice()
            .try_into()
            .ok()
    }
}

impl Satisfier<Key> for Assets<'_> {
    fn lookup_ecdsa_sig(&self, pk: &Key) -> Option<ecdsa::Signature> {
        let secp = Secp256k1::verification_only();
        let msg = Message::from_digest(self.spend.digest);
        self.items
            .iter()
            .filter_map(|v| ecdsa::Signature::from_slice(v).ok())
            .find(|sig| {
                sig.sighash_type as u8 == self.spend.flag
                    && secp
                        .verify_ecdsa(&msg, &sig.signature, &pk.to_public_key().inner)
                        .is_ok()
            })
    }

    fn lookup_tap_leaf_script_sig(&self, pk: &Key, _: &TapLeafHash) -> Option<taproot::Signature> {
        let secp = Secp256k1::verification_only();
        let msg = Message::from_digest(self.spend.digest);
        self.items
            .iter()
            .filter_map(|v| {
                let sig = taproot::Signature::from_slice(v).ok()?;
                (sig.to_vec() == *v).then_some(sig)
            })
            .find(|sig| {
                sig.sighash_type as u8 == self.spend.flag
                    && secp
                        .verify_schnorr(&sig.signature, &msg, &pk.to_x_only_pubkey())
                        .is_ok()
            })
    }

    fn check_after(&self, n: absolute::LockTime) -> bool {
        self.spend.sequence != u32::MAX
            && n.is_implied_by(absolute::LockTime::from_consensus(self.spend.lock))
    }

    fn check_older(&self, n: relative::LockTime) -> bool {
        self.spend.version as u32 >= 2
            && Satisfier::<Key>::check_older(&Sequence(self.spend.sequence), n)
    }

    fn lookup_sha256(&self, h: &sha256::Hash) -> Option<[u8; 32]> {
        self.preimage(h)
    }
    fn lookup_hash256(&self, h: &hash256::Hash) -> Option<[u8; 32]> {
        self.preimage(h)
    }
    fn lookup_ripemd160(&self, h: &ripemd160::Hash) -> Option<[u8; 32]> {
        self.preimage(h)
    }
    fn lookup_hash160(&self, h: &hash160::Hash) -> Option<[u8; 32]> {
        self.preimage(h)
    }
}

// BIP 379 limit vectors use K<n> for the nth generator multiple.
fn vector_key(number: u16) -> SecretKey {
    let mut bytes = [0; 32];
    bytes[30..].copy_from_slice(&number.to_be_bytes());
    SecretKey::from_slice(&bytes).unwrap()
}

impl Spend {
    fn sign(self, number: u16) -> Vec<u8> {
        let secp = Secp256k1::new();
        let key = vector_key(number);
        let msg = Message::from_digest(self.digest);
        if self.context == TAP.context {
            taproot::Signature {
                signature: secp.sign_schnorr_no_aux_rand(&msg, &key.keypair(&secp)),
                sighash_type: TapSighashType::from_consensus_u8(self.flag).unwrap(),
            }
            .to_vec()
        } else {
            ecdsa::Signature {
                signature: secp.sign_ecdsa(&msg, &key),
                sighash_type: EcdsaSighashType::from_standard(self.flag.into()).unwrap(),
            }
            .to_vec()
        }
    }

    fn expand(self, expr: &str) -> String {
        let start = if self.context == TAP.context { 2 } else { 0 };
        expr.replace('A', &A[start..])
            .replace('B', &B[start..])
            .replace('C', &C[start..])
    }

    fn request(self, expr: &str, items: &[Vec<u8>]) -> Vec<u8> {
        let mut input = vec![self.context];
        input.extend(self.version.to_le_bytes());
        input.extend(self.lock.to_le_bytes());
        input.extend(self.sequence.to_le_bytes());
        input.push(self.flag);
        input.extend(self.digest);
        input.extend(serialize(&self.expand(expr).into_bytes()));
        input.extend(serialize(&items.to_vec()));
        input
    }

    #[track_caller]
    fn reject(self, op: u8, expr: &str, items: &[Vec<u8>]) {
        eprintln!("reject {op} {self:?} {expr}");
        common::compare(BINARY, op, &self.request(expr, items), None);
    }

    #[track_caller]
    fn rust(self, expr: &str, items: &[Vec<u8>]) -> Result<Stack, miniscript::Error> {
        eprintln!("sat {self:?} {expr:.180}");
        let assets = Assets { spend: self, items };
        let script = self.expand(expr);
        // Relax the parser's spending policy for individual fragments. The
        // witness algorithm itself must still reject ambiguous solutions.
        match self.context {
            0 => Miniscript::<Key, miniscript::Legacy>::from_str_insane(&script)
                .unwrap()
                .satisfy(assets),
            1 => Miniscript::<Key, miniscript::Segwitv0>::from_str_insane(&script)
                .unwrap()
                .satisfy(assets),
            2 => Miniscript::<Key, miniscript::Tap>::from_str_insane(&script)
                .unwrap()
                .satisfy(assets),
            _ => unreachable!(),
        }
    }

    #[track_caller]
    fn sat(self, expr: &str, items: &[Vec<u8>]) -> Stack {
        let expected = self.rust(expr, items).unwrap();
        let bytes = serialize(&expected);
        common::compare(BINARY, SAT, &self.request(expr, items), Some(&bytes));
        common::compare(BINARY, VERIFY, &self.request(expr, &expected), Some(&bytes));
        expected
    }

    #[track_caller]
    fn unavailable(self, expr: &str, items: &[Vec<u8>]) {
        assert!(matches!(
            self.rust(expr, items),
            Err(miniscript::Error::CouldNotSatisfy)
        ));
        self.reject(SAT, expr, items);
    }

    #[track_caller]
    fn dsat(self, expr: &str, expected: Stack) {
        eprintln!("dsat {self:?} {expr}");
        let bytes = serialize(&expected);
        common::compare(BINARY, DSAT, &self.request(expr, &[]), Some(&bytes));
        common::compare(
            BINARY,
            VERIFY_FALSE,
            &self.request(expr, &expected),
            Some(&bytes),
        );
        self.reject(VERIFY, expr, &expected);
    }
}

#[test]
fn constants_wrappers_and_composition() {
    WSH.unavailable("0", &[]);
    WSH.dsat("0", vec![]);
    WSH.sat("1", &[]);
    WSH.reject(DSAT, "1", &[]);
    WSH.reject(VERIFY, "1", &[vec![]]);
    for (expr, selector) in [("l:1", vec![]), ("u:1", vec![1]), ("dv:1", vec![1])] {
        let expected = TAP.sat(expr, &[]);
        assert_eq!(expected, [selector]);
        TAP.reject(VERIFY, expr, &[vec![2]]);
        TAP.reject(VERIFY, expr, &[vec![0]]);
    }
    TAP.dsat("dv:1", vec![vec![]]);

    let a = WSH.sign(1);
    let b = WSH.sign(2);
    for expr in [
        "and_v(vc:pk_k(A),pk(B))",
        "and_b(pk(A),s:pk(B))",
        "and_n(pk(A),pk(B))",
        "andor(pk(A),pk(B),pk(C))",
    ] {
        let input = [a.clone(), b.clone()];
        WSH.sat(expr, &input);
        WSH.reject(VERIFY, expr, &input);
    }
    WSH.sat("andor(pk(A),pk(B),pk(C))", &[WSH.sign(3)]);
    for expr in [
        "or_d(pk(A),pk(B))",
        "t:or_c(pk(A),v:pk(B))",
        "or_b(pk(A),a:pk(B))",
        "c:or_i(pk_k(A),pk_h(B))",
    ] {
        WSH.sat(expr, std::slice::from_ref(&b));
    }
    WSH.sat("nj:pk(A)", std::slice::from_ref(&a));
    WSH.dsat("j:pkh(A)", vec![vec![]]);
    WSH.dsat("and_b(pk(A),s:pk(B))", vec![vec![], vec![]]);
    WSH.reject(DSAT, "and_v(v:pk(A),pk(B))", std::slice::from_ref(&a));
    WSH.reject(VERIFY_FALSE, "and_n(pk(A),pk(B))", &[vec![], a.clone()]);
    WSH.reject(VERIFY, "or_b(pk(A),s:pk(B))", &[b, a]);

    // Both branches are signed. The pkh branch needs an additional key.
    let expr = "or_i(pkh(A),pk(B))";
    let mut stack = TAP.sat(expr, &[TAP.sign(1), TAP.sign(2)]);
    assert_eq!(stack, [TAP.sign(2), vec![]]);
    stack[1] = vec![1];
    TAP.reject(VERIFY, expr, &stack);
}

#[test]
fn signatures_bind_key_digest_flag_and_entire_stack() {
    for spend in [LEGACY, WSH, TAP, Spend { flag: 0x83, ..TAP }] {
        let a = spend.sign(1);
        let mut stack = spend.sat("pkh(A)", std::slice::from_ref(&a));
        let public_key = stack[1].clone();
        spend.dsat("pkh(A)", vec![vec![], public_key]);
        stack[1][3] ^= 1;
        spend.reject(VERIFY, "pkh(A)", &stack);
        spend.reject(VERIFY, "pk(A)", &[a.clone(), vec![]]);
        spend.reject(VERIFY_FALSE, "pk(A)", std::slice::from_ref(&a));
        spend.reject(VERIFY, "pk(A)", &[spend.sign(2)]);
        let mut changed = spend;
        changed.digest[27] ^= 1;
        changed.unavailable("pk(A)", std::slice::from_ref(&a));
        changed.reject(VERIFY, "pk(A)", std::slice::from_ref(&a));
        let mut corrupted = a.clone();
        corrupted[20] ^= 1;
        let mut wrong_flag = a.clone();
        if spend.flag == 0 {
            wrong_flag.push(0); // DEFAULT must omit the suffix.
        } else {
            *wrong_flag.last_mut().unwrap() = 2;
        }
        for bad in [corrupted, wrong_flag, a[..a.len() - 1].to_vec()] {
            spend.unavailable("pk(A)", std::slice::from_ref(&bad));
            spend.reject(VERIFY, "pk(A)", &[bad]);
        }
    }
}

#[test]
fn bip379_signed_lock_boundaries() {
    let sig = [WSH.sign(1)];
    for (expr, lock, sequence, version, allowed) in [
        ("after(499999999)", 499_999_999, 0, 1, true),
        ("after(499999999)", 500_000_000, 0, 2, false),
        ("after(500000000)", 500_000_000, 0, 2, true),
        ("after(500000001)", 500_000_000, 0, 2, false),
        ("after(1)", 500, u32::MAX, 2, false),
        ("after(2147483647)", u32::MAX, u32::MAX - 1, 2, true),
        ("older(144)", 0, 144, 1, false),
        ("older(144)", 0, 143, 2, false),
        ("older(144)", 0, 144, 2, true),
        ("older(144)", 0, 0x8000_0090, 2, false),
        ("older(144)", 0, 0x0040_0090, 2, false),
        ("older(144)", 0, 0x0100_0090, 2, true),
        ("older(4194304)", 0, 0x0040_0000, 2, true),
        ("older(4194305)", 0, 0x0040_0000, 2, false),
        ("older(4194305)", 0, 0x0040_0001, 2, true),
        ("older(4194305)", 0, 0xffff, 2, false),
        ("older(2147483647)", 0, 0x0040_ffff, 2, true),
    ] {
        let tx = Spend {
            version,
            lock,
            sequence,
            ..WSH
        };
        let script = format!("and_v(v:pk(A),{expr})");
        if allowed {
            tx.sat(&script, &sig);
        } else {
            tx.unavailable(&script, &sig);
            tx.reject(VERIFY, &script, &sig);
        }
    }
    WSH.sat("and_v(v:pk(A),or_i(older(145),1))", &sig);
    WSH.unavailable("and_v(v:pk(A),or_i(older(144),1))", &sig);
    // BIP 379 requires a signature for the overall timelocked witness.
    for expr in ["after(500)", "older(144)", "or_i(1,after(501))"] {
        WSH.reject(SAT, expr, &[]);
        WSH.reject(DSAT, expr, &[]);
    }
    WSH.reject(VERIFY, "after(500)", &[]);
}

#[test]
fn hashlocks_check_length_and_exclude_preimages_from_dissatisfactions() {
    for p in [[0; 32], [42; 32]] {
        for expr in [
            format!("sha256({})", sha256::Hash::hash(&p)),
            format!("hash256({})", hash256::Hash::hash(&p)),
            format!("ripemd160({})", ripemd160::Hash::hash(&p)),
            format!("hash160({})", hash160::Hash::hash(&p)),
        ] {
            WSH.sat(&expr, &[p.to_vec()]);
            WSH.unavailable(&expr, &[vec![7; 32]]);
            WSH.reject(VERIFY_FALSE, &expr, &[p.to_vec()]);
            WSH.reject(VERIFY, &expr, &[vec![7; 32]]);
            WSH.reject(VERIFY_FALSE, &expr, &[vec![0; 31]]);
            WSH.dsat(&expr, vec![vec![u8::from(p == [0; 32]); 32]]);
        }
    }
    // Even an exact digest match fails SIZE EQUALVERIFY at either boundary.
    for size in [31, 33] {
        let preimage = vec![42; size];
        let expr = format!("sha256({})", sha256::Hash::hash(&preimage));
        WSH.unavailable(&expr, std::slice::from_ref(&preimage));
        WSH.reject(VERIFY, &expr, &[preimage]);
    }
}

#[test]
fn threshold_counts_and_multisig_order() {
    let threshold = "thresh(2,pk(A),s:pk(B),a:pk(C))";
    for (tx, expr) in [
        (WSH, threshold),
        (LEGACY, "multi(2,A,B,C)"),
        (WSH, "multi(2,A,B,C)"),
        (TAP, "multi_a(2,A,B,C)"),
    ] {
        let [a, b, c] = [tx.sign(1), tx.sign(2), tx.sign(3)];
        let mut witness = tx.sat(expr, &[c.clone(), a.clone()]);
        tx.unavailable(expr, std::slice::from_ref(&a));
        tx.dsat(expr, vec![vec![]; 3]);
        tx.reject(VERIFY, expr, &witness[..2]);
        tx.reject(VERIFY_FALSE, expr, &[vec![], vec![], a.clone()]);
        tx.reject(VERIFY, expr, &[c, b, a]);
        if expr.starts_with("multi(") {
            witness[0] = vec![0];
            tx.reject(VERIFY, expr, &witness);
            witness[0].clear();
            witness.swap(1, 2);
        } else {
            witness.swap(0, 2);
        }
        tx.reject(VERIFY, expr, &witness);
    }
    // For 1-of-3, CHECKMULTISIG consumes k+1 items and CHECKSIGADD consumes n.
    WSH.sat("multi(1,A,B,C)", &[WSH.sign(2)]);
    WSH.dsat("multi(1,A,B,C)", vec![vec![]; 2]);
    TAP.sat("multi_a(1,A,B,C)", &[TAP.sign(1)]);
    TAP.dsat("multi_a(1,A,B,C)", vec![vec![]; 3]);
    WSH.sat("thresh(1,pk(A),a:pk(B))", &[WSH.sign(2)]);
    WSH.sat("thresh(2,pk(A),a:pk(B))", &[WSH.sign(2), WSH.sign(1)]);
    WSH.sat("thresh(1,pk(A),al:1)", &[WSH.sign(1)]);
}

#[test]
fn threshold_requires_unsigned_child_even_when_two_signatures_cost_less() {
    let [a, b] = [TAP.sign(1), TAP.sign(2)];
    let [p, q] = [vec![0; 32], vec![1; 32]];
    let unsigned = format!(
        "l:and_v(v:sha256({}),tv:sha256({}))",
        sha256::Hash::hash(&p),
        sha256::Hash::hash(&q)
    );
    let assets = [b.clone(), a.clone(), p.clone(), q.clone()];
    for (expr, omitted) in [
        (
            format!("thresh(2,pk(A),s:pk(B),a{unsigned})"),
            vec![vec![1], b.clone(), a.clone()],
        ),
        (
            format!("thresh(2,{unsigned},s:pk(A),s:pk(B))"),
            vec![b.clone(), a.clone(), vec![1]],
        ),
    ] {
        // Rust keeps A on a tie, even though the input supplies B first.
        let witness = TAP.sat(&expr, &assets);
        assert!(witness.contains(&a) && witness.contains(&p) && witness.contains(&q));
        assert!(!witness.contains(&b));
        TAP.unavailable(&expr, &assets[..2]);
        TAP.unavailable(&expr, &assets[..3]);
        TAP.unavailable(&expr, &[a.clone(), b.clone(), q.clone()]);
        TAP.reject(VERIFY, &expr, &omitted);
    }
}

#[test]
fn legacy_rejects_malleable_selectors() {
    let items = [LEGACY.sign(1)];
    for expr in [
        "or_i(pk(A),pk(B))",
        "and_v(v:pk(A),dv:1)",
        "l:pk(A)",
        "u:pk(A)",
    ] {
        let script =
            Miniscript::<Key, miniscript::Legacy>::from_str_insane(&LEGACY.expand(expr)).unwrap();
        assert!(script
            .iter()
            .any(|m| miniscript::Legacy::check_terminal_non_malleable(&m.node).is_err()));
        // The same canonical bytes work with SegWit v0 MINIMALIF policy.
        let stack = WSH.sat(expr, &items);
        LEGACY.reject(SAT, expr, &items);
        LEGACY.reject(VERIFY, expr, &stack);
    }
    LEGACY.reject(SAT, "dv:1", &[]);
    LEGACY.reject(VERIFY, "dv:1", &[vec![1]]);
    LEGACY.dsat("dv:1", vec![vec![]]);
}

fn tap_keys(n: u16) -> Vec<String> {
    let secp = Secp256k1::new();
    (1..=n)
        .map(|n| {
            vector_key(n)
                .public_key(&secp)
                .x_only_public_key()
                .0
                .to_string()
        })
        .collect()
}

#[test]
fn compact_size_count_changes_the_cheapest_tap_branch() {
    let keys = tap_keys(314);
    let expr = format!(
        "or_i(multi_a(1,{}),multi_a(4,{}))",
        keys[..252].join(","),
        keys[252..].join(",")
    );
    let assets = [252, 311, 312, 313, 314].map(|n| TAP.sign(n));
    // Left has 318 item bytes plus a three-byte count. Right has 319 plus one.
    let left = TAP.sat(&expr, &assets[..1]);
    let best = TAP.sat(&expr, &assets);
    assert_eq!((left.len(), serialize(&left).len()), (253, 321));
    assert_eq!((best.len(), serialize(&best).len()), (63, 320));
}

#[test]
fn threshold_cost_uses_the_complete_item_count() {
    let keys = tap_keys(253);
    let expr = format!(
        "thresh(1,multi_a(1,{}),altv:multi_a(1,{},{}),autv:pk({}),s:pk({}))",
        keys[..249].join(","),
        keys[249],
        keys[250],
        keys[251],
        keys[252]
    );
    // K252 wins by one byte before the final empty item, then loses
    // two bytes to the CompactSize prefix when the count reaches 253.
    let a = TAP.sign(250);
    let b = TAP.sign(252);
    let second = TAP.sat(&expr, std::slice::from_ref(&b));
    let best = TAP.sat(&expr, &[a.clone(), b]);
    assert_eq!((second.len(), serialize(&second).len()), (253, 322));
    assert_eq!((best.len(), serialize(&best).len()), (254, 321));
    assert!(best.contains(&a));
}

#[test]
fn cheaper_replacement_keeps_its_own_tie_position() {
    let keys = tap_keys(5);
    let expr = format!(
        "thresh(1,multi_a(2,{},{}),altv:pk({}),s:pk({}),s:pk({}))",
        keys[0], keys[1], keys[2], keys[3], keys[4]
    );
    // K4 supersedes the two-signature choice of equal item count.
    // K3 is earlier than K4 and costs exactly as much after K5.
    let a = TAP.sign(3);
    let b = TAP.sign(4);
    let fourth = TAP.sat(&expr, std::slice::from_ref(&b));
    let best = TAP.sat(&expr, &[TAP.sign(1), TAP.sign(2), a.clone(), b]);
    assert_eq!((fourth.len(), serialize(&fourth).len()), (5, 71));
    assert_eq!((best.len(), serialize(&best).len()), (6, 71));
    assert!(best.contains(&a));
}

#[test]
fn threshold_tie_prefers_the_smaller_child_delta() {
    let keys = tap_keys(254);
    let expr = format!(
        "thresh(1,multi_a(1,{}),altv:multi_a(2,{},{},{}),autvu:pk({}),altv:multi_a(1,{},{},{}),s:pk({}))",
        keys[..246].join(","),
        keys[246],
        keys[247],
        keys[248],
        keys[249],
        keys[250],
        keys[251],
        keys[252],
        keys[253]
    );
    // K247+K248, K250 and K251 add 130, 68 and 66 bytes respectively.
    // The mandatory K254 empty makes the last two argument stacks tie.
    let assets = [247, 248, 250, 251].map(|n| TAP.sign(n));
    let earlier = TAP.sat(&expr, &assets[2..3]);
    let best = TAP.sat(&expr, &assets);
    let a = serialize(&earlier);
    let b = serialize(&best);
    assert_eq!((a.len(), b.len()), (321, 321));
    assert_eq!(a[0], 0xfc);
    assert_eq!(&b[..3], &[0xfd, 0xfd, 0x00]);
    let mut expected = vec![vec![]; 253];
    expected[3] = assets[3].clone();
    expected[6] = vec![1];
    assert_eq!(best, expected);

    // Both counts use three bytes once the script and control block
    // are included. Their identical contents cancel in the comparison.
    let with_suffix = |mut stack: Stack| {
        stack.extend([vec![], vec![]]);
        serialize(&stack).len()
    };
    assert_eq!(with_suffix(earlier), with_suffix(best) + 2);
}

#[test]
fn child_delta_counts_each_child_compact_size() {
    let keys = tap_keys(314);
    let expr = format!(
        "thresh(1,ltv:multi_a(4,{}),altv:multi_a(1,{}))",
        keys[..62].join(","),
        keys[62..].join(",")
    );
    // The second child's items save two bytes, but its own count costs
    // two extra bytes. Both deltas are 317, so the first child wins.
    let assets = [1, 2, 3, 4, 314].map(|n| TAP.sign(n));
    let second = TAP.sat(&expr, &assets[4..]);
    let best = TAP.sat(&expr, &assets);
    assert_eq!((second.len(), serialize(&second).len()), (254, 322));
    assert_eq!((best.len(), serialize(&best).len()), (64, 322));
    assert!(assets[..4].iter().all(|sig| best.contains(sig)));
}

#[test]
fn unsigned_ambiguity_and_reused_keys() {
    WSH.unavailable("or_i(1,1)", &[]);
    WSH.unavailable("thresh(1,l:1,au:1)", &[]);
    WSH.unavailable("and_v(v:pk(A),or_i(1,1))", &[WSH.sign(1)]);
    let p = vec![42; 32];
    let hash = format!("sha256({})", sha256::Hash::hash(&p));
    WSH.sat(&format!("and_v(v:pk(A),{hash})"), &[WSH.sign(1), p.clone()]);
    let unsigned = format!("or_i(1,{hash})");
    WSH.unavailable(&unsigned, &[]);
    WSH.unavailable(&unsigned, std::slice::from_ref(&p));
    WSH.reject(VERIFY, &unsigned, &[vec![1]]);
    let signed = format!("or_i(pk(A),{hash})");
    WSH.unavailable(&signed, &[WSH.sign(1)]);
    WSH.sat(&signed, &[WSH.sign(1), p]);
    WSH.reject(VERIFY, &signed, &[WSH.sign(1), vec![1]]);
    // A concrete hash dissatisfaction cannot be used inside a safe spend.
    let fallback = format!("or_d({hash},pk(A))");
    WSH.reject(SAT, &fallback, &[WSH.sign(1)]);
    WSH.reject(VERIFY, &fallback, &[WSH.sign(1), vec![0; 32]]);
    for (tx, expr) in [
        (WSH, "and_v(v:pk(A),pkh(A))"),
        (WSH, "multi(2,A,A)"),
        (TAP, "multi_a(2,A,A)"),
    ] {
        let sig = tx.sign(1);
        tx.reject(SAT, expr, &[sig.clone(), sig]);
    }
}

#[test]
fn reject_invalid_roots_and_noncanonical_framing() {
    for expr in ["v:1", "a:0", "pk_k(A)", "and_v(1,0)", "1\0"] {
        WSH.reject(SAT, expr, &[]);
        WSH.reject(DSAT, expr, &[]);
    }
    Spend { context: 3, ..WSH }.reject(SAT, "1", &[]);
    let mut request = WSH.request("1", &[]);
    request.pop();
    common::compare(BINARY, SAT, &request, None);
    for tail in [&[0xfd, 0, 0][..], &[0, 0], &[1, 1], &[1, 0xfd, 0, 0]] {
        common::compare(BINARY, SAT, &[request.as_slice(), tail].concat(), None);
    }
}
