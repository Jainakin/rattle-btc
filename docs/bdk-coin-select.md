# BDK coin selection oracle review

Use [`bdk_coin_select` 0.4.1][bdk] only in the Rust differential tests.
The Git tag `v0.4.1` and the [published crate][crate] both identify
`a66cf8244fe4d221d818b2b3929c9107ed0e28d9`. The [manifest] adds
no runtime or build dependencies. Only the upstream tests use
`bitcoin`, `proptest`, and `rand`. Keep the default `std` feature.
Without it, Rust 1.100.1 reports E0599 on both [FeeRate] calls to
`f32::ceil` because the module omits the `FloatExt` import.

The [license] offers [MIT] or [Apache-2.0]. Keep the copyright and
permission notices with any copies distributed under MIT. The test
suite distributes no BDK source or binaries.

The [library] denies unsafe Rust. It has no build script, native bindings,
or AnTT proofs. Rattle exchanges data with a separate Rust process.
The [RustSec snapshot][db] lists no advisory for this crate. Upstream
warns of possible bugs. Use bounded public fixtures because BDK adds
weights without overflow checks and can panic on invalid fee rates.

## Comparison limits

[FeeRate] uses `f32`. For exact comparisons, keep integer weights, rates
in sat/vB, and integer products at or below 2^24. Check larger values
and overflow with integer arithmetic. At 2 sat/vB, `implied_fee(230)`
rounds up to 58 vB before charging 116 sat. `implied_fee_wu(230)`
charges 115 sat directly on weight.

Use one candidate per input. [CoinSelector] counts the SegWit marker
and flag once and adds an empty witness byte per legacy candidate in
mixed transactions. [TargetOutputs] includes the output count. Adding
change to 252 outputs costs 8 extra weight units for that count.

[Taproot constants][library] assume a 64-byte key-path signature.
[DrainWeights] assigns 172 weight units to the change output and 230 to
its future input. `spend_fee` rounds the fee on raw weight. `waste` adds
the unrounded costs and includes output count growth. The Taproot dust
constant of 330 sat applies only to the default dust relay fee.

[bdk]: https://github.com/bitcoindevkit/coin-select/tree/a66cf8244fe4d221d818b2b3929c9107ed0e28d9
[crate]: https://static.crates.io/crates/bdk_coin_select/bdk_coin_select-0.4.1.crate
[manifest]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/Cargo.toml
[license]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/LICENSE
[MIT]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/LICENSE-MIT
[Apache-2.0]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/LICENSE-APACHE
[db]: https://github.com/RustSec/advisory-db/tree/3231c6234257742c4c9db43aa07cf9eaad7f9279/crates
[library]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/src/lib.rs#L1-L57
[FeeRate]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/src/feerate.rs#L42-L91
[CoinSelector]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/src/coin_selector.rs#L132-L173
[TargetOutputs]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/src/target.rs#L23-L65
[DrainWeights]: https://github.com/bitcoindevkit/coin-select/blob/a66cf8244fe4d221d818b2b3929c9107ed0e28d9/src/drain.rs#L8-L58
