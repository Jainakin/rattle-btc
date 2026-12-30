use std::process::Command;

#[test]
fn core_psbt_interoperability_and_identifier_limit() {
    let status = Command::new("python3")
        .args([
            "-B",
            "../tests/regtest/psbt.py",
            "../bazel-bin/differential/psbt/psbt",
        ])
        .status()
        .expect("start isolated Core PSBT checks");
    assert!(status.success(), "Core PSBT checks failed with {status}");
}
