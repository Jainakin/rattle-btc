mod common;

use std::process::Command;

const BINARY: &str = "../bazel-bin/differential/spend/spend";

#[test]
fn reject_unknown_case_and_wrong_txid_size() {
    common::compare(BINARY, b'?', &[0; 32], None);
    common::compare(BINARY, b'p', &[0; 31], None);
    common::compare(BINARY, b'p', &[0; 33], None);
}

#[test]
fn core_checks_signed_regtest_spends() {
    let status = Command::new("python3")
        .args(["-B", "../tests/regtest/spends.py", BINARY])
        .status()
        .expect("run regtest spend checks");
    assert!(
        status.success(),
        "regtest spend checks failed with {status}"
    );
}
