# BDK LocalChain oracle review

Use [`bdk_chain` 0.23.4][chain] and its sibling [`bdk_core` 0.6.4][core]
only in Rust differential tests. The `chain-0.23.4` tag and both published
crates identify commit `5dc6e959379982a1661e8f57c3ee7af334627ca5`.
Both the [chain archive][chain-archive] and the [core archive][core-archive]
match their registry checksums. Their source trees and original manifests
match the Git revision.

Disable defaults and enable only `std`. Both crates share the existing
[`bitcoin` 0.32.103 pin][psbt] with `bitcoin/std` enabled. Leave BDK's
Miniscript, Serde, SQLite and hashbrown features off. Upstream test
dependencies stay outside the build.

The Linux build adds only the two BDK crates. The only feature change
to existing packages is `std` on `bitcoin` and its dependencies. Compare
both revisions in `differential/` with this command.

```sh
CARGO_INCREMENTAL=0 cargo tree --offline --locked --target x86_64-unknown-linux-gnu -f "{p} {f}"
```

Cargo locks [Miniscript 12.3.8][ms] for the weak `miniscript?/std`
reference. The tests never compile it. Its [archive][ms-archive] matches
commit `2a4cdc9230a0336961d502283f6c8bca76462f24`, including the
[CC0-1.0 license][cc0]. Its manifest accepts the existing `bitcoin` and `bech32`
pins. It denies unsafe Rust. Keep [Miniscript 13.2.0][ms13] as the only
Miniscript API used by the tests.

## Security and licensing

Both BDK crates offer [MIT or Apache-2.0][license]. Keep the copyright
and permission notices with any copies distributed under [MIT][mit].
The tests distribute no dependency sources or binaries. The reviewed
crates add no build scripts or native bindings. The two BDK libraries
contain no unsafe Rust. The [RustSec snapshot][db] lists no advisory for
either crate or Miniscript. The existing [secp256k1] and [shlex] pins
fall in the patched ranges. Rust runs in a separate process. These
dependencies have no AnTT proofs and never link into Rattle.

## Comparison limits

[`CheckPoint::from_block_ids`][cp] requires a nonempty sequence with
strictly increasing heights. [`LocalChain`][local] stores heights and
hashes. Compare the checkpoints in ascending height order after each
operation, including errors. `insert_block` rejects a conflicting hash.
[`apply_update`][merge] can replace a suffix, rejects ambiguous connections
and [protects genesis][fix]. Use `apply_header_connected_to` with a known
anchor. BDK trusts ancestry across gaps. Check retained header bytes
separately. Proof of work and best-chain selection fall outside LocalChain.
Use bounded public fixtures.

[chain]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/Cargo.toml
[core]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/core/Cargo.toml
[chain-archive]: https://static.crates.io/crates/bdk_chain/bdk_chain-0.23.4.crate
[core-archive]: https://static.crates.io/crates/bdk_core/bdk_core-0.6.4.crate
[psbt]: psbt-oracle.md
[ms]: https://github.com/rust-bitcoin/rust-miniscript/blob/2a4cdc9230a0336961d502283f6c8bca76462f24/Cargo.toml
[ms-archive]: https://static.crates.io/crates/miniscript/miniscript-12.3.8.crate
[cc0]: https://github.com/rust-bitcoin/rust-miniscript/blob/2a4cdc9230a0336961d502283f6c8bca76462f24/LICENSE
[ms13]: miniscript-oracle.md
[license]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/LICENSE
[mit]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/LICENSE-MIT
[db]: https://github.com/RustSec/advisory-db/tree/4aa6f0f063d6bc82de71ffb96c2e6ac5477029e2/crates
[secp256k1]: https://rustsec.org/advisories/RUSTSEC-2022-0070.html
[shlex]: https://rustsec.org/advisories/RUSTSEC-2024-0006.html
[cp]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/core/src/checkpoint.rs#L66-L89
[local]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/local_chain.rs#L156-L361
[merge]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/local_chain.rs#L560-L694
[fix]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/CHANGELOG.md#L10-L18
