use std::io::Write;
use std::process::{Command, Stdio};

// Exit 2 rejects an input. A crash or an I/O error must fail the test.
pub fn compare(binary: &str, op: u8, input: &[u8], expected: Option<&[u8]>) {
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("run {binary}: {error}"));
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
