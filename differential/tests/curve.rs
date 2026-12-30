mod common;

const BINARY: &str = "../bazel-bin/differential/curve/curve";

// BIP340 x, even y and odd y. See vectors/README.md for derivation.
const POINTS: &[(&str, &str, &str)] = &[
    // Generator
    (
        "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        "483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8",
        "b7c52588d95c3b9aa25b0403f1eef75702e84bb7597aabe663b82f6f04ef2777",
    ),
    // Vector 0
    (
        "f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9",
        "388f7b0f632de8140fe337e62a37f3566500a99934c2231b6cb9fd7584b8e672",
        "c77084f09cd217ebf01cc819d5c80ca99aff5666cb3ddce4934602897b4715bd",
    ),
    // Vector 1
    (
        "dff1d77f2a671c5f36183726db2341be58feae1da2deced843240f7b502ba659",
        "2ce19b946c4ee58546f5251d441a065ea50735606985e5b228788bec4e582898",
        "d31e646b93b11a7ab90adae2bbe5f9a15af8ca9f967a1a4dd7877412b1a7d397",
    ),
    // Vector 2
    (
        "dd308afec5777e13121fa72b9cc1b7cc0139715309b086c960e18fd969774eb8",
        "f594bb5f72b37faae396a4259ea64ed5e6fdeb2a51c6467582b275925fab1394",
        "0a6b44a08d4c80551c695bda6159b12a190214d5ae39b98a7d4d8a6ca054e89b",
    ),
    // Vector 3
    (
        "25d1dff95105f5253c4022f628a996ad3a0d95fbf21d468a1b33f8c160d8f517",
        "f3014853bcbe349bbe38fda97573f042378c4f30a37e7e02501c51180b632786",
        "0cfeb7ac4341cb6441c702568a8c0fbdc873b0cf5c8181fdafe3aee6f49cd4a9",
    ),
    // Vector 4
    (
        "d69c3509bb99e412e68b0fe8544e72837dfa30746d8be2aa65975f29d22dc7b9",
        "7b5dc8ff3a3d451427a36c4a602a5f8af7087bcc07eaf717db2d2cbca1a1b926",
        "84a23700c5c2baebd85c93b59fd5a07508f78433f81508e824d2d3425e5e4309",
    ),
    // Vector 15
    (
        "778caa53b4393ac467774d09497a87224bf9fab6f6e68b23086497324d6fd117",
        "c0abc6f36c165bc8aa22cb487917864c7fee767dde43c7618b9b12a516a674d2",
        "3f54390c93e9a43755dd34b786e879b38011898221bc389e7464ed59e959875d",
    ),
    // x = 1
    (
        "0000000000000000000000000000000000000000000000000000000000000001",
        "4218f20ae6c646b363db68605822fb14264ca8d2587fdd6fbc750d587e76a7ee",
        "bde70df51939b94c9c24979fa7dd04ebd9b3572da7802290438af2a681895441",
    ),
    // x = p - 3
    (
        "fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2c",
        "f166b4eb158d073c146a38e1096da8a188afa7ccd281ad2f66a307fb778e45b2",
        "0e994b14ea72f8c3eb95c71ef692575e775058332d7e52d0995cf8038871b67d",
    ),
];

const P: &str = "fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2f";
const N: &str = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";
const INVALID_X: &[&str] = &[
    "eefdea4cdb677750a420fee807eacf21eb9898ae79b9768766e4faa04a2d4a34", // Vector 5
    "fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc30", // Vector 14
    P,
];

fn word(hex: &str) -> [u8; 32] {
    assert_eq!(hex.len(), 64);
    std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
}

fn compare(op: u8, input: &[u8], expected: Option<&[u8]>) {
    common::compare(BINARY, op, input, expected);
}

#[test]
fn bip340_even_lifts_and_both_sec1_signs() {
    for &(x, even, odd) in POINTS {
        let x = word(x);
        for (prefix, y) in [(2, even), (3, odd)] {
            let compressed = [&[prefix][..], &x].concat();
            let uncompressed = [&[4][..], &x, &word(y)].concat();
            let output = [&compressed[..], &uncompressed, &x].concat();
            if prefix == 2 {
                compare(b'x', &x, Some(&output));
            }
            compare(b'p', &compressed, Some(&output));
            compare(b'p', &uncompressed, Some(&output));
            let mut wrong_y = uncompressed.clone();
            wrong_y[64] ^= 1;
            compare(b'p', &wrong_y, None);
        }
    }
}

#[test]
fn invalid_coordinates() {
    for x in INVALID_X {
        let x = word(x);
        compare(b'x', &x, None);
        for prefix in [2, 3] {
            compare(b'p', &[&[prefix][..], &x].concat(), None);
        }
    }
    let (x, y, _) = POINTS[0];
    for (x, y) in [(P, y), (x, P), (INVALID_X[1], POINTS[7].1)] {
        compare(b'p', &[&[4][..], &word(x), &word(y)].concat(), None);
    }
}

#[test]
fn strict_lengths_and_headers() {
    let (x, y, _) = POINTS[0];
    let x = word(x);
    let full = [&[4][..], &x, &word(y)].concat();
    let short = [&[2][..], &x].concat();
    for (op, input) in [(b'x', &x[..]), (b'p', &full), (b'p', &short)] {
        for len in [0, 1, input.len() - 1] {
            compare(op, &input[..len], None);
        }
        compare(op, &[input, &[0]].concat(), None);
    }
    for prefix in [0, 1, 2, 3, 4, 5, 6, 7, 255] {
        for input in [&full, &short] {
            if (input.len() == 33 && matches!(prefix, 2 | 3)) || (input.len() == 65 && prefix == 4)
            {
                continue;
            }
            compare(b'p', &[&[prefix][..], &input[1..]].concat(), None);
        }
    }
}

#[test]
fn add_generator_multiples() {
    // G + 2G = 3G (vector 0), -G + G = infinity. All inputs are public.
    let g = word(POINTS[0].0);
    let three_g = word(POINTS[1].0);
    let mut one = [0; 32];
    one[31] = 1;
    let mut two = [0; 32];
    two[31] = 2;
    for (prefix, tweak, expected) in [
        (2, [0; 32], Some(g)),
        (2, two, Some(three_g)),
        (3, one, None),
        (2, word(N), None),
        (2, [0xff; 32], None),
    ] {
        let input = [&[prefix][..], &g, &tweak].concat();
        compare(b't', &input, expected.as_ref().map(|key| key.as_slice()));
    }
}
