use std::io::Write;
use std::process::{Command, Stdio};

// Exit 2 rejects an input. A crash or an I/O error must fail the test.
// Avoid printing signing requests, even though fixtures use only public test keys.
#[track_caller]
fn exchange(binary: &str, op: u8, input: &[u8], code: i32) -> Vec<u8> {
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("run {binary}: {error}"));
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&[op]).unwrap();
    stdin.write_all(input).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{binary} operation {op}");
    output.stdout
}

#[track_caller]
pub fn accepted(binary: &str, op: u8, input: &[u8]) -> Vec<u8> {
    exchange(binary, op, input, 0)
}

#[track_caller]
pub fn compare(binary: &str, op: u8, input: &[u8], expected: Option<&[u8]>) {
    if let Some(bytes) = expected {
        assert_eq!(
            accepted(binary, op, input),
            bytes,
            "{binary} operation {op}"
        );
    } else {
        assert!(exchange(binary, op, input, 2).is_empty());
    }
}
