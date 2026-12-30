#[path = "common/bech32.rs"]
mod bech32;
mod common;
use bech32::{bech32, program_words, CHARS};

#[path = "common/base58.rs"]
mod base58;
use base58::base58check;

const BINARY: &str = "../bazel-bin/differential/codecs/codecs";

fn compare(op: u8, input: &[u8], expected: Option<&[u8]>) {
    common::compare(BINARY, op, input, expected);
}

fn framed(tag: u8, hrp: &[u8], data: &[u8]) -> Vec<u8> {
    [&[tag, u8::try_from(hrp.len()).unwrap()][..], hrp, data].concat()
}

#[test]
fn core_and_bounded_base58check() {
    let core = b"3vQB7B6MrGQZaxCuFg4oh";
    assert_eq!(base58check(b"hello world"), core);
    compare(b'B', b"hello world", Some(core));
    compare(b'b', core, Some(b"hello world"));
    for bad in [
        b"3vQB7B6MrGQZaxCuFg4oi".as_slice(),
        b"3vQB7B6MrGQZaxCuFg4oh0IOl",
        b"3vQB7B6MrGQZaxCuFg4oh\x000IOl",
        b" 3vQB7B6MrGQZaxCuFg4oh",
        b"3vQB7B6MrGQZaxCuFg4oh ",
        b"111",
        b"",
        &[b'z'; 113],
    ] {
        compare(b'b', bad, None);
    }
    for n in 0..=79 {
        for payload in [
            vec![0; n],
            vec![255; n],
            (0..n).map(|i| (i * 149) as u8).collect(),
        ] {
            let text = base58check(&payload);
            compare(b'B', &payload, (n <= 78).then_some(&text));
            compare(b'b', &text, (n <= 78).then_some(&payload));
        }
    }
    assert_eq!(base58check(&[255; 78]).len(), 112);
}

fn check_generic(text: &str, m: bool) {
    let canonical = text.to_ascii_lowercase();
    let (hrp, symbols) = canonical.rsplit_once('1').unwrap();
    let hrp = hrp.as_bytes();
    let words: Vec<u8> = symbols
        .bytes()
        .take(symbols.len() - 6)
        .map(|c| CHARS.iter().position(|&byte| byte == c).unwrap() as u8)
        .collect();
    assert_eq!(bech32(hrp, &words, m), canonical.as_bytes());
    let frame = framed(u8::from(m), hrp, &words);
    compare(b'g', text.as_bytes(), Some(&frame));
    compare(b'G', &frame, Some(canonical.as_bytes()));
}

fn check_witness(text: &str, script_hex: &str) {
    let script: Vec<_> = (0..script_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&script_hex[i..i + 2], 16).unwrap())
        .collect();
    let version = if script[0] == 0 { 0 } else { script[0] - 0x50 };
    let program = &script[2..];
    assert_eq!(usize::from(script[1]), program.len());
    let canonical = text.to_ascii_lowercase();
    let hrp = canonical.rsplit_once('1').unwrap().0.as_bytes();
    let expected = bech32(hrp, &program_words(version, program), version != 0);
    assert_eq!(expected, canonical.as_bytes());
    let frame = framed(version, hrp, program);
    compare(b'w', text.as_bytes(), Some(&frame));
    compare(b'W', &frame, Some(&expected));
}

#[test]
fn bip173_and_bip350_generic_vectors() {
    for (text, m) in [
        ("A12UEL5L", false),
        ("a12uel5l", false),
        ("an83characterlonghumanreadablepartthatcontainsthenumber1andtheexcludedcharactersbio1tt5tgs", false),
        ("abcdef1qpzry9x8gf2tvdw0s3jn54khce6mua7lmqqqxw", false),
        ("11qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqc8247j", false),
        ("split1checkupstagehandshakeupstreamerranterredcaperred2y9e3w", false),
        ("?1ezyfcl", false),
        ("A1LQFN3A", true),
        ("a1lqfn3a", true),
        ("an83characterlonghumanreadablepartthatcontainsthetheexcludedcharactersbioandnumber11sg7hg6", true),
        ("abcdef1l7aum6echk45nj3s0wdvt2fg8x9yrzpqzd3ryx", true),
        ("11llllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllludsr8", true),
        ("split1checkupstagehandshakeupstreamerranterredcaperredlc445v", true),
        ("?1v759aa", true),
    ] {
        check_generic(text, m);
    }
    let invalid: &[&[u8]] = &[
        b"\x201nwldj5",
        b"\x7F1axkwrx",
        b"\x801eym55h",
        b"an84characterslonghumanreadablepartthatcontainsthenumber1andtheexcludedcharactersbio1569pvx",
        b"pzry9x0s0muk",
        b"1pzry9x0s0muk",
        b"x1b4n0q5v",
        b"li1dgmt3",
        b"de1lg7wt\xff",
        b"A1G7SGD8",
        b"10a06t8",
        b"1qzzfhee",
        b"\x201xj0phk",
        b"\x7F1g6xzxy",
        b"\x801vctc34",
        b"an84characterslonghumanreadablepartthatcontainsthetheexcludedcharactersbioandnumber11d6pts4",
        b"qyrz8wqd2c9m",
        b"1qyrz8wqd2c9m",
        b"y1b0jsk6g",
        b"lt1igcx5c0",
        b"in1muywd",
        b"mm1crxm3i",
        b"au1s5cgom",
        b"M1VUXWEZ",
        b"16plkw9",
        b"1p2gdwpf",
    ];
    for text in invalid {
        compare(b'g', text, None);
    }
}

#[test]
fn bip173_and_bip350_witness_vectors() {
    for (text, script_hex) in [
        (
            "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
            "0014751e76e8199196d454941c45d1b3a323f1433bd6",
        ),
        (
            "tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sl5k7",
            "00201863143c14c5166804bd19203356da136c985678cd4d27a1b8c6329604903262",
        ),
        (
            "tb1qqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesrxh6hy",
            "0020000000c4a5cad46221b2a187905e5266362b99d5e91c6ce24d165dab93e86433",
        ),
        (
            "bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kt5nd6y",
            "5128751e76e8199196d454941c45d1b3a323f1433bd6751e76e8199196d454941c45d1b3a323f1433bd6",
        ),
        ("BC1SW50QGDZ25J", "6002751e"),
        (
            "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs",
            "5210751e76e8199196d454941c45d1b3a323",
        ),
        (
            "tb1pqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesf3hn0c",
            "5120000000c4a5cad46221b2a187905e5266362b99d5e91c6ce24d165dab93e86433",
        ),
        (
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
            "512079be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        ),
    ] {
        check_witness(text, script_hex);
    }
    // BIP173's nonzero versions still have valid Bech32 checksums.
    // BIP350 requires Bech32m for these witness versions.
    for old in [
        "bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7k7grplx",
        "BC1SW50QA3JX3S",
        "bc1zw508d6qejxtdg4y5r3zarvaryvg6kdaj",
    ] {
        check_generic(old, false);
        compare(b'w', old.as_bytes(), None);
    }
    for text in [
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5",
        "BC13W508D6QEJXTDG4Y5R3ZARVARY0C5XW7KN40WF2",
        "bc1rw5uspcuh",
        "bc10w508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kw5rljs90",
        "BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
        "tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sL5k7",
        "bc1zw508d6qejxtdg4y5r3zarvaryvqyzf3du",
        "tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3pjxtptv",
        "bc1gmk9yu",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",
        "tb1z0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqglt7rf",
        "BC1S0XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ54WELL",
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
        "tb1q0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq24jc47",
        "bc1p38j9r5y49hruaue7wxjce0updqjuyyx0kh56v8s25huc6995vvpql3jow4",
        "BC130XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ7ZWS8R",
        "bc1pw5dgrnzv",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v8n0nx0muaewav253zgeav",
        "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq47Zagq",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v07qwwzcrf",
        "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vpggkg4j",
    ] {
        compare(b'w', text.as_bytes(), None);
    }
    // The witness codec reports an unknown HRP unchanged. The address
    // layer checks that HRP against the requested Bitcoin network.
    check_witness(
        "tc1qw508d6qejxtdg4y5r3zarvary0c5xw7kg3g4ty",
        "0014751e76e8199196d454941c45d1b3a323f1433bd6",
    );
    check_witness(
        "tc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq5zuyut",
        "512079be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
    );
}

#[test]
fn generic_encoder_limits() {
    for m in [false, true] {
        for hrp in [
            b"".as_slice(),
            b" ",
            b"\x00",
            b"\x7f",
            b"\x80",
            b"xY",
            &[b'x'; 84],
        ] {
            compare(b'G', &framed(u8::from(m), hrp, &[]), None);
        }
        for words in [&[32][..], &[255], &[0; 83]] {
            compare(b'G', &framed(u8::from(m), b"a", words), None);
        }
        let words: Vec<_> = (0..80).map(|i| ((i * 7) % 32) as u8).collect();
        let text = bech32(b"!1~", &words, m);
        assert_eq!(text.len(), 90);
        let frame = framed(u8::from(m), b"!1~", &words);
        compare(b'G', &frame, Some(&text));
        compare(b'g', &text, Some(&frame));
        compare(
            b'G',
            &framed(u8::from(m), b"BC", &[]),
            Some(&bech32(b"bc", &[], m)),
        );
    }
    compare(b'g', b"A1lqfn3a", None);
}

#[test]
fn witness_program_lengths_and_versions() {
    for version in 0u8..=17 {
        for n in 0..=41 {
            let program: Vec<_> = (0..n).map(|i| (173 * i + n) as u8).collect();
            let frame = framed(version, b"bcrt", &program);
            let words = program_words(version, &program);
            let address = bech32(b"bcrt", &words, version > 0);
            let valid = match version {
                0 => n == 20 || n == 32,
                1..=16 => (2..=40).contains(&n),
                _ => false,
            };
            compare(b'W', &frame, valid.then_some(&address));
            compare(b'w', &address, valid.then_some(&frame));
        }
    }
    compare(b'W', &framed(255, b"bc", &[0; 32]), None);
    // A 40-byte program consumes 64 words. The version, separator and
    // checksum leave 18 bytes for the human-readable part.
    let program = [0x55; 40];
    let words = program_words(1, &program);
    let expected = bech32(&[b'a'; 18], &words, true);
    compare(b'W', &framed(1, &[b'a'; 18], &program), Some(&expected));
    compare(b'W', &framed(1, &[b'a'; 19], &program), None);
}
