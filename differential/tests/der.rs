mod common;

const DER: &str = "../bazel-bin/differential/der/der";

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

// Input has passed Core's structural check. A number can still exceed 256 bits.
fn compact(encoded: &[u8]) -> Option<[u8; 65]> {
    let mut out = [0; 65];
    let end = 4 + usize::from(encoded[3]);
    let mut at = 32;
    for number in [&encoded[4..end], &encoded[end + 2..encoded.len() - 1]] {
        let magnitude = number.strip_prefix(&[0]).unwrap_or(number);
        if magnitude.len() > 32 {
            return None;
        }
        out[at - magnitude.len()..at].copy_from_slice(magnitude);
        at += 32;
    }
    out[64] = *encoded.last().unwrap();
    Some(out)
}

#[test]
fn core_strict_der_and_empty_script_exception() {
    let mut counts = [0; 2];
    for line in include_str!("../../vectors/der/core.txt").lines() {
        let (valid, text) = line.split_once(' ').unwrap();
        let valid = valid.parse::<u8>().unwrap();
        counts[usize::from(valid)] += 1;
        let bytes = if text == "-" { vec![] } else { unhex(text) };
        let script = valid | u8::from(bytes.is_empty());
        common::compare(DER, b'V', &bytes, Some(&[valid, script]));
        let decoded = if valid == 1 { compact(&bytes) } else { None };
        common::compare(
            DER,
            b'D',
            &bytes,
            decoded.as_ref().map(|sig| sig.as_slice()),
        );
        if let Some(pair) = decoded {
            common::compare(DER, b'E', &pair, Some(&bytes));
        }
    }
    assert_eq!(counts, [128, 158]);
}

fn encode(compact: &[u8], flag: u8) -> Vec<u8> {
    let mut out = vec![0x30, 0];
    for field in [&compact[..32], &compact[32..]] {
        let first = field.iter().position(|&b| b != 0).unwrap_or(31);
        let pad = field[first] >= 128;
        out.extend([2, (32 - first) as u8 + u8::from(pad)]);
        if pad {
            out.push(0);
        }
        out.extend_from_slice(&field[first..]);
    }
    out[1] = (out.len() - 2) as u8;
    out.push(flag);
    out
}

#[test]
fn every_integer_width_and_sign_padding() {
    for skip in 0..32 {
        for leading in [0u8, 1, 127, 128, 255] {
            let mut input = [0u8; 65];
            input[skip] = leading;
            input[63 - skip] = leading;
            input[64] = 0x83;
            let encoded = encode(&input[..64], input[64]);
            common::compare(DER, b'E', &input, Some(&encoded));
            common::compare(DER, b'D', &encoded, Some(&input));
        }
    }
}

#[test]
fn bip143_digest_key_and_flag() {
    // BIP143 publishes 14 digests but only 13 signatures. Match by digest.
    let mut flags = std::collections::BTreeMap::new();
    let hashes = include_str!("../../vectors/sighash/bip143.csv");
    for line in hashes.lines().skip(1) {
        let fields: Vec<_> = line.split(',').collect();
        let flag = fields[3].parse::<u8>().unwrap();
        assert!(flags.insert(fields[5], flag).is_none());
    }

    let signatures = include_str!("../../vectors/signatures/bip143.csv");
    assert_eq!(signatures.lines().skip(1).count(), 13);
    for line in signatures.lines().skip(1) {
        let fields: Vec<_> = line.split(',').collect();
        let flag = flags.remove(fields[3]).expect("unique BIP143 digest");
        let mut request = unhex(fields[2]);
        request.extend(unhex(fields[3]));
        // The caller already computed the digest. Check the trailing byte separately.
        let signed = encode(&unhex(fields[4]), flag);
        request.push(flag);
        request.extend(&signed);
        common::compare(DER, b'K', &request, Some(&[1]));
        request[65] = flag ^ 0x80; // Toggle ANYONECANPAY only in the expected byte.
        common::compare(DER, b'K', &request, Some(&[0]));
        request[65] = flag;
        request[33] ^= 1;
        common::compare(DER, b'K', &request, Some(&[0]));
        request[33] ^= 1;
        request.truncate(66);
        for invalid in [
            &[][..],
            &[48, 6, 2, 1, 0, 2, 1, 0, flag],
            &signed[..signed.len() - 1],
        ] {
            let bad = [request.as_slice(), invalid].concat();
            common::compare(DER, b'K', &bad, Some(&[0]));
        }
    }
}
