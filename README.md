# rattle-btc

This project aims to build equivalents of rust-bitcoin, rust-miniscript and BDK
in Rattle with AnTT proofs. The workspace currently checks the toolchain and
interoperability. Rattle is an unaudited research preview.

See [PLAN.md](PLAN.md) for milestones and [AGENTS.md](AGENTS.md) for the workflow.

## Pinned toolchain

- [Rattle and AnTT](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56)
  share commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`. The Rattle compiler
  links AnTT. The checkout supplies the matching logic libraries and x86 model.
- [Bazel 9.3.1](https://github.com/bazelbuild/bazel/commit/fee2bf2d1c14bc2096068a4d46f1842472092044)
  matches the upstream [Bazel version](.bazelversion).
- [CI](.github/workflows/ci.yml) checks the SHA-256 digest of the Bazel binary,
  the Rattle archive and the extracted compiler. It installs the compiler at
  `$RATTLE_UPSTREAM/rattle/build/rattle`. A sibling link named `rattle-upstream`
  lets [MODULE.bazel](MODULE.bazel) resolve that checkout outside the workspace.

## Verification

Run `just ci` on a task branch to push the commit and wait for GitHub Actions.
Rattle runs on a public Ubuntu 24.04 x86-64 runner with AVX2.

1. [The compiler check](scripts/rattle_smoke.py) proves and runs a program that
   exits with zero. It changes the promised exit status to one in a temporary copy
   and requires the prover to reject it.
2. [The regtest check](tests/regtest/smoke.py) starts Bitcoin Core 32.2 with a
   temporary datadir, no wallet and no peer connections. It mines two blocks,
   checks the height and tip, then stops the node.
3. [The full gates](scripts/gates.py) run `bazel build //...` and `bazel test //...`.
   [The byte library](smoke/byte) proves that `echo` returns its input for every
   byte. `//smoke/byte:byte_test` checks 0, 42 and 255.
4. [The Rust test](differential/tests/compact_size.rs) runs the proved
   [Rattle binary](differential/src/main.rt) and checks its stdout against
   rust-bitcoin and [Core's encoding of 253](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/serialize_tests.cpp#L223-L226),
   `fd fd 00`. Cargo uses the [locked revisions](differential/Cargo.lock)
   with incremental compilation off.

AnTT proves the three-byte CompactSize encoding for 253 through 65535. The
process comparison tests one value. See the [dependency review](tasks/M0.T02.md#dependency-review)
for the Core archive digest, Rust source commit and trust assumptions.

The test runner uses Rattle's standard library. Upstream excludes parts of
`core`, `alloc` and `std` from their crate proofs. The compiler
[requires a proof](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/REFERENCE.md#L72)
for code the program needs at runtime before it issues a verdict.
