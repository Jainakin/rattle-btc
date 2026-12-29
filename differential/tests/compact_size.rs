use std::process::Command;

use bitcoin_consensus_encoding::{
    check_encoder, decode_from_slice_with_decoder, CompactSizeDecoder, CompactSizeEncoder,
};

const CORE_253: &[u8; 3] = include_bytes!("../../vectors/compact-size/253.bin");

#[test]
fn first_three_byte_value_matches_core_and_rust_bitcoin() {
    let output = Command::new("../bazel-bin/differential/compact_size")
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

#[test]
fn adjacent_value_and_malformed_encodings() {
    let decode = decode_from_slice_with_decoder::<CompactSizeDecoder>;
    let canonical = include_bytes!("../../vectors/compact-size/252.bin");
    let noncanonical = include_bytes!("../../vectors/compact-size/noncanonical-252.bin");
    check_encoder(&mut CompactSizeEncoder::new(252), canonical);
    assert_eq!(decode(canonical).unwrap(), 252);
    assert!(decode(noncanonical).is_err());

    let mut trailing = CORE_253.to_vec();
    trailing.push(0);
    assert!(decode(&CORE_253[..2]).is_err());
    assert!(decode(&trailing).is_err());
}
