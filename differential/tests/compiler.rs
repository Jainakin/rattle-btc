mod common;

use miniscript::policy::{Concrete, Liftable};
use miniscript::{DefiniteDescriptorKey as Key, Error, Miniscript, ScriptContext};

const BINARY: &str = "../bazel-bin/differential/miniscript/miniscript";

// BIP 379 public keys A, B and C, and hashes from edge_cases.txt (CC0-1.0).
// https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379.md#test-vectors
const A: &str = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const B: &str = "02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const C: &str = "02f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9";
const UNCOMPRESSED: &str = concat!(
    "0479be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
    "483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8"
);
const H32: &str = "926a54995ca48600920a19bf7bc502ca5f2f7d07e6f804c4f00ebf0325084dbc";
const H20: &str = "4355a46b19d348dc2f57c046f8ef63d4538ebb93";

fn rust<T: ScriptContext>(text: &str) -> Result<(Concrete<Key>, Miniscript<Key, T>), Error> {
    let policy = text.parse::<Concrete<Key>>()?;
    for key in policy.keys() {
        T::check_pk(key)?;
    }
    let compiled = policy.compile::<T>()?;
    Ok((policy, compiled))
}

#[derive(Clone, Copy, Debug)]
enum Context {
    Legacy = 3,
    Segwitv0 = 4,
    Tap = 5,
}
use Context::*;
const ALL: [Context; 3] = [Legacy, Segwitv0, Tap];

impl Context {
    fn keys(self) -> [&'static str; 3] {
        match self {
            Legacy | Segwitv0 => [A, B, C],
            Tap => [&A[2..], &B[2..], &C[2..]],
        }
    }

    fn expand(self, text: &str) -> String {
        let [a, b, c] = self.keys();
        text.replace("pk(A)", &format!("pk({a})"))
            .replace("pk(B)", &format!("pk({b})"))
            .replace("pk(C)", &format!("pk({c})"))
    }

    fn valid(self, text: &str) -> u64 {
        self.compile(text).0
    }

    fn compile(self, text: &str) -> (u64, String) {
        let text = self.expand(text);
        match self {
            Legacy => check::<miniscript::Legacy>(self as u8, &text),
            Segwitv0 => check::<miniscript::Segwitv0>(self as u8, &text),
            Tap => check::<miniscript::Tap>(self as u8, &text),
        }
    }

    fn invalid(self, text: &str) {
        let text = self.expand(text);
        let rejected = match self {
            Legacy => rust::<miniscript::Legacy>(&text).is_err(),
            Segwitv0 => rust::<miniscript::Segwitv0>(&text).is_err(),
            Tap => rust::<miniscript::Tap>(&text).is_err(),
        };
        assert!(rejected, "Rust accepted {self:?} {text:?}");
        eprintln!("reject {self:?} {text:?}");
        common::compare(BINARY, self as u8, text.as_bytes(), None);
    }
}

fn check<T: ScriptContext>(op: u8, text: &str) -> (u64, String) {
    eprintln!("compile {} {text}", T::name_str());
    let (policy, reference) = rust::<T>(text).unwrap();
    let expected = policy.lift().unwrap().normalized().sorted();
    let output = common::accepted(BINARY, op, text.as_bytes());
    let (size, printed) = output.split_at(8);
    let reported = u64::from_be_bytes(size.try_into().unwrap());
    let printed = std::str::from_utf8(printed).unwrap();
    let target = printed.parse::<Miniscript<Key, T>>().unwrap();
    // Rust optimizes expected witness cost too. Compare the spending conditions
    // of both scripts even when their encodings and sizes differ.
    for script in [&reference, &target] {
        T::top_level_type_check(script).unwrap();
        for key in script.iter_pk() {
            T::check_pk(&key).unwrap();
        }
        script.sanity_check().unwrap();
        assert_eq!(
            script.lift().unwrap().normalized().sorted(),
            expected,
            "{script}"
        );
    }
    for node in target.iter() {
        T::check_terminal_non_malleable(&node.node).unwrap();
    }
    assert_eq!(reported, target.encode().len() as u64, "{printed}");
    (reported, printed.to_owned())
}

#[test]
fn relative_weights_break_equal_size_ties_in_printed_order() {
    for ctx in ALL {
        let (left_size, left) = ctx.compile("or(127@pk(A),1@pk(B))");
        let (right_size, right) = ctx.compile("or(1@pk(A),127@pk(B))");
        assert_eq!(left_size, right_size);
        assert_eq!(left, ctx.expand("or_b(pk(A),s:pk(B))"));
        assert_eq!(right, ctx.expand("or_b(pk(B),s:pk(A))"));
    }
}

// Based on compile_basic, compile_q, compile_timelocks and compile_misc (CC0-1.0).
// https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/policy/compiler.rs#L1277-L1375
#[test]
fn signed_paths_and_relative_weights() {
    for ctx in ALL {
        for policy in [
            "or(pk(A),pk(B))",
            "or(1@and(pk(A),pk(B)),127@pk(C))",
            "or(127@pk(A),and(pk(B),older(144)))",
            "or(4294967295@pk(A),1@pk(B))",
            "and(pk(A),or(after(9),pk(B)))",
            "and(pk(A),TRIVIAL)",
            "or(thresh(1,pk(A),pk(B)),pk(C))",
            "and(older(10000),thresh(2,pk(A),pk(B),pk(C)))",
        ] {
            ctx.valid(policy);
        }
        for policy in [
            "TRIVIAL",
            "after(9)",
            "older(1)",
            "or(pk(A),after(9))",
            "or(pk(A),TRIVIAL)",
            "thresh(2,after(9),after(9),pk(A))",
            "and(pk(A),or(after(9),after(9)))",
            "and(pk(A),or(older(144),older(42)))",
            "and(pk(A),or(after(9),older(1)))",
        ] {
            ctx.invalid(policy);
        }
    }
    Tap.valid("or(pk(A),UNSATISFIABLE)");
}

#[test]
fn thresholds_and_encoded_size() {
    for ctx in ALL {
        // BIP 379 multi uses three 34-byte pushes and three single opcodes.
        // multi_a uses three 33-byte pushes, three signature opcodes, k and NUMEQUAL.
        let multi_size = if matches!(ctx, Tap) { 104 } else { 105 };
        assert_eq!(ctx.valid("thresh(2,pk(A),pk(B),pk(C))"), multi_size);
        ctx.valid("thresh(1,pk(A))");
        ctx.valid("thresh(1,pk(A),pk(B),pk(C))");
        ctx.valid("thresh(3,pk(A),pk(B),pk(C))");
        ctx.invalid("thresh(0,pk(A),pk(B))");
        ctx.invalid("thresh(3,pk(A),pk(B))");
        ctx.invalid("thresh(1,pk(A),older(144))");
    }
    // Legacy selectors do not have the SegWit minimal-IF guarantee.
    for ctx in [Segwitv0, Tap] {
        ctx.valid("thresh(2,pk(A),pk(B),and(pk(C),older(144)))");
        ctx.valid("thresh(2,pk(A),pk(B),older(144))");
        ctx.valid("thresh(2,after(9),pk(A),pk(B))");
        ctx.valid(&format!("thresh(2,pk(A),sha256({H32}),pk(B))"));
    }
}

#[test]
fn minimal_pushes_and_free_verify() {
    for ctx in ALL {
        // Push length, public key and CHECKSIG. VERIFY replaces CHECKSIG
        // with CHECKSIGVERIFY. The lock costs its minimal push plus CLTV.
        let pk = if matches!(ctx, Tap) { 34 } else { 35 };
        assert_eq!(ctx.valid("pk(A)"), pk);
        assert_eq!(ctx.valid("and(pk(A),pk(B))"), 2 * pk);
        for (lock, push) in [
            (1, 1),
            (16, 1),
            (17, 2),
            (127, 2),
            (128, 3),
            (32767, 3),
            (32768, 4),
            (8388607, 4),
            (8388608, 5),
        ] {
            let size = ctx.valid(&format!("and(pk(A),after({lock}))"));
            assert_eq!(size, pk + push + 1, "{ctx:?} after({lock})");
        }
    }
}

#[test]
fn lock_boundaries_and_incompatible_paths() {
    for ctx in ALL {
        for policy in [
            "and(pk(A),and(after(499999999),older(4194305)))",
            "and(pk(A),and(after(500000000),older(144)))",
            "and(pk(A),or(and(after(9),pk(B)),and(after(1000000000),pk(C))))",
            "or(and(pk(A),older(144)),and(pk(B),older(4194305)))",
            "and(pk(A),after(2147483647))",
            "and(pk(A),older(2147483647))",
        ] {
            ctx.valid(policy);
        }
        for policy in [
            "and(pk(A),and(after(499999999),after(500000000)))",
            "and(pk(A),and(older(1),older(4194305)))",
            "and(pk(A),thresh(2,after(9),pk(B),after(500000000)))",
            "and(pk(A),after(0))",
            "and(pk(A),older(0))",
            "and(pk(A),after(2147483648))",
            "and(pk(A),older(2147483648))",
        ] {
            ctx.invalid(policy);
        }
    }
}

#[test]
fn hashlocks_require_signed_paths() {
    for ctx in ALL {
        for (name, digest) in [
            ("sha256", H32),
            ("hash256", H32),
            ("ripemd160", H20),
            ("hash160", H20),
        ] {
            ctx.valid(&format!("and(pk(A),{name}({digest}))"));
            ctx.invalid(&format!("{name}({digest})"));
            ctx.invalid(&format!("and(pk(A),{name}({}))", &digest[2..]));
            ctx.invalid(&format!("and(pk(A),{name}(gg{}))", &digest[2..]));
        }
        ctx.valid(&format!("and(pk(A),or(sha256({H32}),pk(B)))"));
        ctx.invalid(&format!("and(pk(A),or(sha256({H32}),older(144)))"));
    }
}

#[test]
fn resolved_keys_and_duplicates() {
    let uncompressed = format!("pk({UNCOMPRESSED})");
    let xonly = format!("pk({})", &A[2..]);
    Legacy.valid(&uncompressed);
    Segwitv0.invalid(&uncompressed);
    Tap.invalid(&uncompressed);
    Legacy.invalid(&xonly);
    Segwitv0.invalid(&xonly);
    Tap.valid(&format!("pk({A})"));
    for ctx in ALL {
        let upper = ctx.keys()[0].to_uppercase();
        ctx.valid(&format!("pk({upper})"));
        ctx.invalid("and(pk(A),pk(A))");
        ctx.invalid(&format!("or(pk(A),and(pk(B),pk({upper})))"));
        ctx.invalid("thresh(2,pk(A),pk(B),pk(A))");
        ctx.invalid(&format!("pk(02{})", "00".repeat(32)));
        ctx.invalid(&format!("pk(05{})", &A[2..]));
    }
}

#[test]
fn malformed_policy_and_weight_syntax() {
    for ctx in ALL {
        ctx.invalid(&format!("pkh({})", ctx.keys()[0]));
        for policy in [
            "",
            "pk()",
            "pk(A)\n",
            "pk(A)\0",
            "pk(A),pk(B)",
            "and(pk(A))",
            "or(pk(A))",
            "and(pk(A),pk(B),pk(C))",
            "or(pk(A),pk(B),pk(C))",
            "or(pk(A),pk(B)",
            "or(pk(A),pk(B)))",
            "or(pk(A),)",
            "or(,pk(B))",
            "thresh(1)",
            "thresh(x,pk(A))",
            "thresh(2,pk(A),)",
            "2@pk(A)",
            "and(1@pk(A),pk(B))",
            "thresh(1,1@pk(A),pk(B))",
            "or(0@pk(A),pk(B))",
            "or(4294967296@pk(A),pk(B))",
            "or(1@2@pk(A),pk(B))",
            "or(@pk(A),pk(B))",
            "or(-1@pk(A),pk(B))",
        ] {
            ctx.invalid(policy);
        }
    }
}

#[test]
fn core_regtest_compiled_policies() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/compiler.py", BINARY])
        .status()
        .unwrap();
    assert!(status.success());
}

// BIP 379 limits.txt lines 7–8, plus the adjacent Rust boundary.
// https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379/limits.txt#L7-L8
#[test]
fn p2wsh_witness_script_counts_only_on_the_wire() {
    use miniscript::bitcoin::opcodes::all::{OP_CHECKSIG, OP_CHECKSIGVERIFY};
    use miniscript::bitcoin::{consensus::serialize, script::Builder, PublicKey, Weight, Witness};
    use miniscript::policy::{LiftError, Semantic};
    use miniscript::{Segwitv0 as Wsh, Terminal, Threshold};

    // Use distinct public x coordinates with valid compressed SEC encodings.
    let keys: Vec<_> = (1..=1024)
        .filter_map(|x| format!("02{x:064x}").parse::<PublicKey>().ok())
        .take(101)
        .collect();
    assert_eq!(keys.len(), 101);
    for n in [99, 100, 101] {
        eprintln!("P2WSH with {n} signatures");
        let mut policy = format!("pk({})", keys[n - 1]);
        let mut expected = policy.clone();
        for key in keys[..n - 1].iter().rev() {
            policy = format!("and(pk({key}),{policy})");
            expected = format!("and_v(v:pk({key}),{expected})");
        }
        let source = policy.parse::<Concrete<PublicKey>>().unwrap();
        source.is_valid().unwrap();
        let ms = Miniscript::<PublicKey, Wsh>::from_str_insane(&expected).unwrap();
        Wsh::top_level_type_check(&ms).unwrap();
        Wsh::check_global_validity(&ms).unwrap();
        Wsh::check_local_consensus_validity(&ms).unwrap();
        assert!(ms.requires_sig() && ms.is_non_malleable());
        assert!(!ms.has_repeated_keys() && !ms.has_mixed_timelocks());

        let mut builder = Builder::new();
        for key in &keys[..n - 1] {
            builder = builder.push_key(key).push_opcode(OP_CHECKSIGVERIFY);
        }
        let script = builder
            .push_key(&keys[n - 1])
            .push_opcode(OP_CHECKSIG)
            .into_script();
        assert_eq!(ms.encode(), script);
        assert_eq!(script.len(), 35 * n);
        assert!(script.len() <= 3600);
        let sat = ms.ext.sat_data.unwrap();
        assert_eq!(ms.ext.static_ops + sat.max_exec_op_count, n);
        assert!(n <= 201 && n + sat.max_exec_stack_count <= 1000);
        assert_eq!(sat.max_witness_stack_count, n);

        // Wire sizing only. Each 73-byte placeholder has a one-byte length.
        // CompactSize takes one byte for the count and three for this script.
        let mut witness = Witness::new();
        for _ in 0..n {
            witness.push([0u8; 73]);
        }
        witness.push(script.as_bytes());
        assert_eq!(ms.max_satisfaction_witness_elements().unwrap(), n + 1);
        assert_eq!(witness.len(), n + 1);
        let wire = serialize(&witness);
        assert_eq!(wire[0] as usize, n + 1);
        assert_eq!(wire.len(), 1 + 74 * n + 3 + script.len());
        assert_eq!(
            Weight::from_witness_data_size(wire.len() as u64).to_wu(),
            witness.size() as u64
        );

        let lifted = source.lift().unwrap().normalized().sorted();
        let local = Wsh::check_local_policy_validity(&ms);
        if n == 99 {
            local.unwrap();
            ms.sanity_check().unwrap();
            assert_eq!(ms.lift().unwrap().normalized().sorted(), lifted);
        } else {
            // The pinned library keeps ScriptContextError in a private module.
            assert_eq!(
                format!("{:?}", local.unwrap_err()),
                format!(
                    "MaxWitnessItemsExceeded {{ actual: {}, limit: 100 }}",
                    n + 1
                )
            );
            assert!(matches!(
                ms.lift(),
                Err(Error::LiftError(LiftError::BranchExceedResourceLimits))
            ));
            // Lift each conjunct separately because Rust refuses the root.
            let mut terms = Vec::new();
            let mut rest = &ms;
            while let Terminal::AndV(left, right) = rest.as_inner() {
                terms.push(left.lift().unwrap().into());
                rest = right;
            }
            terms.push(rest.lift().unwrap().into());
            assert_eq!(terms.len(), n);
            let all = Semantic::Thresh(Threshold::new(n, terms).unwrap());
            assert_eq!(all.normalized().sorted(), lifted);
        }

        // Core counts the initial stack after removing the witness script.
        if n <= 100 {
            let mut wire_bounds = (witness.len() as u64).to_be_bytes().to_vec();
            wire_bounds.extend_from_slice(&(wire.len() as u64).to_be_bytes());
            common::compare(BINARY, 6, policy.as_bytes(), Some(&wire_bounds));
            let output = common::accepted(BINARY, Segwitv0 as u8, policy.as_bytes());
            let (size, printed) = output.split_at(8);
            assert_eq!(size, (35 * n as u64).to_be_bytes());
            assert!(
                printed == expected.as_bytes(),
                "wrong and_v chain for {n} keys"
            );
        } else {
            common::compare(BINARY, Segwitv0 as u8, policy.as_bytes(), None);
        }
    }
}
