mod common;

use miniscript::expression::{FromTree, Tree};
use miniscript::miniscript::types::{Correctness, Input};
use miniscript::{DescriptorPublicKey, Error, Miniscript, ScriptContext};

const BINARY: &str = "../bazel-bin/differential/miniscript/miniscript";

// BIP 379 edge_cases.txt, lines 1 to 5, 7, 11 and 15 to 38. CC0-1.0.
// Substitute public keys A and B as compressed SEC in SegWit v0, then exercise
// the same expressions with SEC in Legacy and their x-only encodings in Tap.
// https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379/edge_cases.txt
const A: &str = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const B: &str = "02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const UNCOMPRESSED: &str = concat!(
    "0479be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
    "483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8"
);
const H32: &str = "926a54995ca48600920a19bf7bc502ca5f2f7d07e6f804c4f00ebf0325084dbc";
const H20: &str = "4355a46b19d348dc2f57c046f8ef63d4538ebb93";

#[derive(Clone, Copy, Debug)]
enum Context {
    Legacy = 0,
    Segwitv0 = 1,
    Tap = 2,
}
use Context::*;
const ALL: [Context; 3] = [Legacy, Segwitv0, Tap];

fn properties(c: Correctness) -> String {
    let input = match c.input {
        Input::Zero => "z",
        Input::One => "o",
        Input::OneNonZero => "on",
        Input::AnyNonZero => "n",
        Input::Any => "",
    };
    let d = if c.dissatisfiable { "d" } else { "" };
    let u = if c.unit { "u" } else { "" };
    format!("{:?}{input}{d}{u}", c.base)
}

fn rust<C: ScriptContext>(s: &str) -> Result<(String, String), Error> {
    // FromTree admits K, V and W fragments. Check every key, including pk_h.
    let ms = Miniscript::<DescriptorPublicKey, C>::from_tree(Tree::from_str(s)?.root())?;
    for key in ms.iter_pk() {
        C::check_pk(&key)?;
    }
    let display = ms.to_string();
    if display != s {
        let normalized =
            Miniscript::<DescriptorPublicKey, C>::from_tree(Tree::from_str(&display)?.root())?;
        assert_eq!(ms, normalized, "Rust Display changed {s}");
    }
    Ok((properties(ms.ty.corr), display))
}

impl Context {
    fn parse(self, s: &str) -> Result<(String, String), Error> {
        match self {
            Legacy => rust::<miniscript::Legacy>(s),
            Segwitv0 => rust::<miniscript::Segwitv0>(s),
            Tap => rust::<miniscript::Tap>(s),
        }
    }

    #[track_caller]
    fn round_trip(self, s: &str, ty: &str) {
        eprintln!("accept {self:?} {ty} {s:.160}");
        let output = common::accepted(BINARY, self as u8, s.as_bytes());
        let (actual, printed) = std::str::from_utf8(&output)
            .unwrap()
            .split_once('\n')
            .unwrap();
        assert_eq!(actual, ty, "{self:?} {s}");
        assert_eq!(printed, s, "{self:?}");
        common::compare(BINARY, self as u8, printed.as_bytes(), Some(&output));
    }

    #[track_caller]
    fn valid(self, s: &str, expected: &str) {
        let (ty, display) = self
            .parse(s)
            .unwrap_or_else(|e| panic!("{self:?} {s}: {e}"));
        assert_eq!(ty, expected, "{self:?} {s}");
        self.round_trip(s, &ty);
        if display != s {
            self.round_trip(&display, &ty);
        }
    }

    #[track_caller]
    fn invalid(self, s: &str) {
        assert!(self.parse(s).is_err(), "Rust accepted {self:?} {s}");
        eprintln!("reject {self:?} {s:.160}");
        common::compare(BINARY, self as u8, s.as_bytes(), None);
    }
}

#[test]
fn decimal_operands_are_unpadded() {
    // Same public key and inner expression as the Core regtest comparison.
    // https://github.com/Jainakin/rattle-btc/pull/24#issuecomment-8235500628
    let key = "025cbdf0646e5db4eaa398f365f2ea7a0e3d419b7e0330e39ce92bddedcac4f9bc";
    Segwitv0.valid(&format!("and_v(v:pk({key}),after(1))"), "Bon");
    Segwitv0.invalid(&format!("and_v(v:pk({key}),after(01))"));
    for ctx in ALL {
        ctx.invalid("older(01)");
        ctx.invalid("thresh(01,0)");
    }
}

#[test]
fn bip379_edge_cases_and_constructor_types() {
    for ctx in ALL {
        let (a, b) = match ctx {
            Tap => (&A[2..], &B[2..]),
            Legacy | Segwitv0 => (A, B),
        };
        // Expected properties follow the BIP 379 correctness table.
        for (expr, ty) in [
            ("0", "Bzdu"),
            ("1", "Bzu"),
            ("pk_k(A)", "Kondu"),
            ("pk_h(A)", "Kndu"),
            ("c:pk_k(A)", "Bondu"),
            ("c:pk_h(A)", "Bndu"),
            ("pk(A)", "Bondu"),
            ("pkh(A)", "Bndu"),
            ("after(1)", "Bz"),
            ("after(2147483647)", "Bz"),
            ("after(500000000)", "Bz"),
            ("after(499999999)", "Bz"),
            ("older(1)", "Bz"),
            ("older(4194304)", "Bz"),
            ("older(4194305)", "Bz"),
            ("older(2147483647)", "Bz"),
            ("a:0", "Wdu"),
            ("a:1", "Wu"),
            ("a:older(1)", "W"),
            ("s:pk(A)", "Wdu"),
            ("v:pk(A)", "Von"),
            ("j:pkh(A)", "Bndu"),
            ("n:older(1)", "Bzu"),
            ("ndv:older(1)", "Bondu"),
            ("l:pk(A)", "Bdu"),
            ("u:pk(A)", "Bdu"),
            ("tv:pk(A)", "Bonu"),
            ("and_v(v:pk(A),1)", "Bonu"),
            ("and_v(v:pk(A),after(500000000))", "Bon"),
            ("and_v(vc:pk_k(A),pk(B))", "Bnu"),
            ("and_v(v:0,pk_k(A))", "Konu"),
            ("and_v(v:0,v:1)", "Vz"),
            ("and_v(v:thresh(1,pk(A)),pk(B))", "Bu"),
            ("and_b(pk(A),s:thresh(1,pk(B)))", "Bndu"),
            ("and_b(pk(A),s:thresh(1,c:pk_k(B)))", "Bndu"),
            ("and_b(1,a:0)", "Bu"),
            ("and_n(pk(A),pk(B))", "Bdu"),
            ("andor(pk(A),pk(B),0)", "Bdu"),
            ("andor(pk(A),older(4194305),pk(B))", "Bd"),
            ("andor(0,pk_k(A),pk_k(B))", "Kodu"),
            ("andor(0,pk(A),l:1)", "Bodu"),
            ("andor(pk(A),v:1,v:0)", "Vo"),
            ("or_b(pk(A),s:thresh(1,pk(B)))", "Bdu"),
            ("or_c(pk(A),v:1)", "Vo"),
            ("or_c(0,v:pk(B))", "V"),
            ("or_d(0,pk(B))", "Bdu"),
            ("or_d(pk(A),and_v(v:pk(B),older(52560)))", "B"),
            ("or_d(0,0)", "Bzdu"),
            ("or_i(0,1)", "Bodu"),
            ("or_i(1,0)", "Bodu"),
            ("or_i(v:1,v:0)", "Vo"),
            ("or_i(pk_k(A),pk_h(B))", "Kdu"),
            ("thresh(1,0)", "Bzdu"),
            ("thresh(1,pk(A))", "Bodu"),
            ("thresh(1,pk(A),s:pk(B))", "Bdu"),
            ("thresh(2,thresh(1,0),a:thresh(1,pk(B)))", "Bdu"),
            ("thresh(3,0,a:0,a:0)", "Bdu"),
        ] {
            ctx.valid(&expr.replace('A', a).replace('B', b), ty);
        }
        for (name, hash) in [
            ("sha256", H32),
            ("hash256", H32),
            ("ripemd160", H20),
            ("hash160", H20),
        ] {
            ctx.valid(&format!("{name}({hash})"), "Bondu");
            ctx.valid(&format!("{name}({})", hash.to_uppercase()), "Bondu");
            ctx.invalid(&format!("{name}({})", &hash[2..]));
            ctx.invalid(&format!("{name}({hash}00)"));
            ctx.invalid(&format!("{name}(gg{})", &hash[2..]));
        }
    }
}

#[test]
fn tapscript_dupif_unit_and_threshold() {
    // BIP 379 and Core 32.2 give d: the u property only in Tap.
    let dup = "dv:older(144)";
    let threshold = "thresh(1,dv:older(144),a:0)";
    for ctx in [Legacy, Segwitv0] {
        ctx.valid(dup, "Bond");
        ctx.invalid(threshold);
    }
    assert_eq!(Tap.parse(dup).unwrap(), ("Bond".into(), dup.into()));
    assert!(matches!(Tap.parse(threshold), Err(Error::TypeCheck(msg))
        if msg.contains("sub-fragment 0 is not a unit")));
    Tap.round_trip(dup, "Bondu");
    Tap.round_trip(threshold, "Bdu");
}

#[test]
fn concrete_public_key_contexts() {
    let uncompressed = format!("pk_h({UNCOMPRESSED})");
    let fragment = Miniscript::<DescriptorPublicKey, miniscript::Segwitv0>::from_tree(
        Tree::from_str(&uncompressed).unwrap().root(),
    )
    .unwrap();
    assert_eq!(properties(fragment.ty.corr), "Kndu");
    assert!(matches!(
        Segwitv0.parse(&uncompressed),
        Err(Error::ContextError(_))
    ));
    for (name, ty) in [
        ("pk", "Bondu"),
        ("pkh", "Bndu"),
        ("pk_k", "Kondu"),
        ("pk_h", "Kndu"),
    ] {
        let full = format!("{name}({UNCOMPRESSED})");
        let xonly = format!("{name}({})", &A[2..]);
        Legacy.valid(&full, ty);
        Segwitv0.invalid(&full);
        Tap.invalid(&full);
        Legacy.invalid(&xonly);
        Segwitv0.invalid(&xonly);
        Tap.valid(&format!("{name}({A})"), ty);
    }
    for ctx in ALL {
        ctx.valid(&format!("pk({})", A.to_uppercase()), "Bondu");
        ctx.valid(&format!("pk(03{})", &A[2..]), "Bondu");
        ctx.invalid(&format!("pk(05{})", &A[2..]));
        ctx.invalid(&format!("pk(02{})", "00".repeat(32)));
        ctx.invalid(&format!("pk_h({})", "ff".repeat(32)));
        ctx.invalid(&format!("pk({}00)", &UNCOMPRESSED[..128]));
    }
}

#[test]
fn multisig_contexts_and_arity_limits() {
    for ctx in [Legacy, Segwitv0] {
        ctx.valid(&format!("multi(1,{A})"), "Bndu");
        ctx.valid(&format!("multi(2,{A},{B})"), "Bndu");
        ctx.invalid(&format!("multi_a(1,{A})"));
        ctx.invalid(&format!("multi(0,{A})"));
        ctx.invalid(&format!("multi(2,{A})"));
        ctx.invalid(&format!("multi(1,{A},{})", &B[2..]));
    }
    Legacy.valid(&format!("multi(1,{A},{UNCOMPRESSED})"), "Bndu");
    Segwitv0.invalid(&format!("multi(1,{A},{UNCOMPRESSED})"));
    Tap.invalid(&format!("multi(1,{A})"));
    Tap.valid(&format!("multi_a(1,{})", &A[2..]), "Bdu");
    Tap.valid(&format!("multi_a(2,{A},{})", &B[2..]), "Bdu");
    Tap.invalid(&format!("multi_a(0,{A})"));
    Tap.invalid(&format!("multi_a(2,{A})"));
    Tap.invalid(&format!("multi_a(1,{A},{UNCOMPRESSED})"));

    // Repeated public keys isolate the arity limit from spending policy.
    let twenty = [A; 20].join(",");
    Segwitv0.valid(&format!("multi(20,{twenty})"), "Bndu");
    Segwitv0.invalid(&format!("multi(20,{twenty},{A})"));
    let x = &A[2..];
    let max = [x; 999].join(",");
    Tap.valid(&format!("multi_a(999,{max})"), "Bdu");
    Tap.invalid(&format!("multi_a(999,{max},{x})"));
}

#[test]
fn nested_frames_and_wrapper_groups() {
    let wrapped = format!("{}:0", "n".repeat(128));
    let nested = format!("{}0{}", "and_v(v:1,".repeat(128), ")".repeat(128));
    for ctx in ALL {
        ctx.valid(&wrapped, "Bzdu");
        ctx.valid(&nested, "Bzu");
        ctx.invalid(&nested[..nested.len() - 1]);
    }
}

#[test]
fn malformed_and_ill_typed_fragments() {
    for ctx in ALL {
        for s in [
            "",
            "2",
            "00",
            "0()",
            "1,",
            "1\n",
            " 1",
            "1\0",
            "é",
            "bad(0)",
            "or_i{0,1}",
            "or_i(0)",
            "or_i(0,)",
            "or_i(,1)",
            "or_i(0,1",
            "or_i(0,1))",
            "or_i(0,1,0)",
            "andor(0,1)",
            "andor(0,1,0)1",
            "pk()",
            "pk(A)",
            "sha256(00)",
            "after()",
            "after(0)",
            "after(2147483648)",
            "after(-1)",
            "after(1,1)",
            "older(0)",
            "older(2147483648)",
            "older(4294967296)",
            "older(1x)",
            "older(+1)",
            "older(after(1))",
            ":0",
            "v:",
            "q:1",
            "v:n:1",
            "vv:1",
            "c:0",
            "d:0",
            "s:1",
            "j:1",
            "t:1",
            "aa:0",
            "nv:0",
            "av:0",
            "lv:0",
            "uv:0",
            "and_v(1,1)",
            "and_v(v:1,a:1)",
            "and_b(0,0)",
            "and_n(1,0)",
            "andor(1,0,0)",
            "andor(l:older(1),0,0)",
            "andor(0,0,v:1)",
            "andor(0,a:0,a:1)",
            "or_b(1,a:0)",
            "or_b(0,a:1)",
            "or_c(0,1)",
            "or_c(l:older(1),v:1)",
            "or_d(l:older(1),1)",
            "or_d(0,v:1)",
            "or_d(1,0)",
            "or_i(1,v:1)",
            "or_i(a:0,a:1)",
            "multi(1)",
            "multi_a(1)",
            "thresh(1)",
            "thresh(0,0)",
            "thresh(2,0)",
            "thresh(1,a:0)",
            "thresh(1,1)",
            "thresh(1,0,0)",
            "thresh(1,0,a:1)",
            "thresh(1,0,a:0,0)",
            "thresh(1,l:older(1))",
            "thresh(2,0,a:0,al:older(1))",
        ] {
            ctx.invalid(s);
        }
        ctx.invalid(&format!("dv:pk({A})"));
        ctx.invalid(&format!("s:pkh({A})"));
        ctx.invalid(&format!("cv:pk_k({A})"));
    }
}

#[test]
fn core_regtest_miniscript() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/miniscript.py", BINARY])
        .status()
        .unwrap();
    assert!(status.success());
}
