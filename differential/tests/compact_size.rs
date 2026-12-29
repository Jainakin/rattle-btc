use std::process::Command;

use bitcoin_consensus_encoding::{
    check_encoder, decode_from_slice_with_decoder, CompactSizeDecoder, CompactSizeEncoder,
};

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

    assert_eq!(output.stdout, [0xfd, 0xfd, 0x00]);
    check_encoder(&mut CompactSizeEncoder::new(253), &output.stdout);
    assert_eq!(
        decode_from_slice_with_decoder::<CompactSizeDecoder>(&output.stdout).unwrap(),
        253
    );
}

#[test]
fn adjacent_value_and_malformed_encodings() {
    let decode = decode_from_slice_with_decoder::<CompactSizeDecoder>;
    check_encoder(&mut CompactSizeEncoder::new(252), &[0xfc]);
    assert_eq!(decode(&[0xfc]).unwrap(), 252);
    assert!(decode(&[0xfd, 0xfc, 0]).is_err());
    assert!(decode(&[0xfd, 0xfd]).is_err());
    assert!(decode(&[0xfd, 0xfd, 0, 0]).is_err());
}
