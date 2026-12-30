use std::io::Write;
use std::process::{Command, Stdio};

use bitcoin_consensus_encoding::{
    check_encoder, decode_from_slice_with_decoder, CompactSizeDecoder, CompactSizeEncoder,
    CompactSizeU64Decoder, EncoderByteIter,
};

const CORE_253: &[u8; 3] = include_bytes!("../../vectors/compact-size/253.bin");
const BINARY: &str = "../bazel-bin/differential/compact_size";

// Uppercase encodes a big-endian integer, lowercase decodes consensus bytes.
// Exit 2 rejects an input. A crash or an I/O error must fail the test.
fn compare(op: u8, input: &[u8], expected: Option<&[u8]>) {
    let mut child = Command::new(BINARY)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("build //differential:compact_size first");
    let request = [&[op][..], input].concat();
    child.stdin.take().unwrap().write_all(&request).unwrap();
    let output = child.wait_with_output().unwrap();
    let code = if expected.is_some() { 0 } else { 2 };
    assert_eq!(output.status.code(), Some(code), "request {request:02x?}");
    assert_eq!(
        output.stdout,
        expected.unwrap_or_default(),
        "request {request:02x?}"
    );
}

#[test]
fn first_three_byte_value_matches_core_and_rust_bitcoin() {
    let output = Command::new(BINARY)
        .output()
        .expect("build //differential:compact_size first");
    assert!(
        output.status.success(),
        "Rattle exited with {}",
        output.status
    );
    assert_eq!(output.stdout.as_slice(), CORE_253);
    check_encoder(&mut CompactSizeEncoder::new(253), &output.stdout);
    assert_eq!(
        decode_from_slice_with_decoder::<CompactSizeDecoder>(&output.stdout).unwrap(),
        253
    );
}

fn compare_size(bytes: &[u8]) {
    let expected = decode_from_slice_with_decoder::<CompactSizeDecoder>(bytes)
        .ok()
        .map(|len| (len as u64).to_be_bytes());
    compare(b's', bytes, expected.as_ref().map(|n| n.as_slice()));
}

fn reject_compact(bytes: &[u8]) {
    assert!(
        decode_from_slice_with_decoder::<CompactSizeU64Decoder>(bytes).is_err(),
        "unexpectedly accepted {bytes:02x?}"
    );
    compare(b'c', bytes, None);
    compare_size(bytes);
}

#[test]
fn core_fixtures() {
    let canonical = include_bytes!("../../vectors/compact-size/252.bin");
    let decode = decode_from_slice_with_decoder::<CompactSizeDecoder>;
    for (value, bytes) in [(252usize, canonical.as_slice()), (253, CORE_253.as_slice())] {
        check_encoder(&mut CompactSizeEncoder::new(value), bytes);
        assert_eq!(decode(bytes).unwrap(), value);
        let integer = (value as u64).to_be_bytes();
        compare(b'C', &integer, Some(bytes));
        compare(b'c', bytes, Some(&integer));
    }
    let invalid: &[&[u8]] = &[
        include_bytes!("../../vectors/compact-size/noncanonical-zero-3.bin"),
        include_bytes!("../../vectors/compact-size/noncanonical-252.bin"),
        include_bytes!("../../vectors/compact-size/noncanonical-zero-5.bin"),
        include_bytes!("../../vectors/compact-size/noncanonical-65535.bin"),
        include_bytes!("../../vectors/compact-size/noncanonical-zero-9.bin"),
        include_bytes!("../../vectors/compact-size/noncanonical-33554431.bin"),
        &CORE_253[..2],
        &[0xfd, 0xfd, 0, 0],
    ];
    for bytes in invalid {
        assert!(decode(bytes).is_err());
        reject_compact(bytes);
    }
}

fn check_compact(value: u64) -> Vec<u8> {
    let bytes: Vec<u8> = EncoderByteIter::new(CompactSizeEncoder::new_u64(value)).collect();
    let decoded = decode_from_slice_with_decoder::<CompactSizeU64Decoder>(&bytes).unwrap();
    assert_eq!(decoded, value);
    compare(b'C', &value.to_be_bytes(), Some(&bytes));
    compare(b'c', &bytes, Some(&decoded.to_be_bytes()));
    compare_size(&bytes);
    bytes
}

#[test]
fn compact_size_boundaries_and_malformed_lengths() {
    for value in [
        0,
        1,
        252,
        253,
        254,
        255,
        65_535,
        65_536,
        65_537,
        (1 << 25) - 1,
        1 << 25,
        (1 << 25) + 1,
        u32::MAX as u64,
        1 << 32,
        (1 << 32) + 1,
        u64::MAX,
    ] {
        let mut bytes = check_compact(value);
        for end in 0..bytes.len() {
            reject_compact(&bytes[..end]);
        }
        for (tag, width) in [(0xfd, 2), (0xfe, 4), (0xff, 8)] {
            if bytes.len() <= width {
                let mut overlong = vec![tag];
                overlong.extend_from_slice(&value.to_le_bytes()[..width]);
                reject_compact(&overlong);
            }
        }
        bytes.push(0);
        reject_compact(&bytes);
    }
}

#[test]
fn generated_integers() {
    for bit in 0..64 {
        check_compact(1u64 << bit);
        let value = 0x0123_4567_89ab_cdef_u64.rotate_left(bit);
        check_compact(value);
        for (op, width) in [(b'H', 2), (b'I', 4), (b'Q', 8)] {
            let little = &value.to_le_bytes()[..width];
            let big = &value.to_be_bytes()[8 - width..];
            compare(op, big, Some(little));
            compare(op.to_ascii_lowercase(), little, Some(big));
        }
    }
}

#[test]
fn fixed_integer_boundaries_and_malformed_lengths() {
    for (op, width) in [(b'H', 2), (b'I', 4), (b'Q', 8)] {
        let decode = op.to_ascii_lowercase();
        for byte in [0, 0xff] {
            let bytes = vec![byte; width];
            compare(op, &bytes, Some(&bytes));
            compare(decode, &bytes, Some(&bytes));
        }
        let bytes = [0xa5; 9];
        for len in 0..=bytes.len() {
            if len != width {
                compare(decode, &bytes[..len], None);
            }
        }
    }
}
