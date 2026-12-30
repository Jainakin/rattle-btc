# Rust PSBT oracle review

Use [rust-psbt] only in the differential test process. The Rust tests
exchange public PSBT bytes with the Rattle binary. These Rust and C dependencies have no AnTT proofs. None link into Rattle.

## Codec boundary

Use [`PsbtV0::deserialize` and `serialize`][v0] for BIP174 and
[`Psbt::deserialize_unresolved` and `serialize`][v2] for BIP370. Both
decoders require full consumption. Read v0 fields through `into_psbt`.
Converting v2 to v0 loses per-input lock requirements and modifiable flags.
The [map codecs][keys] use CompactSize `u64` for both unknown types and
proprietary subtypes. Compare full keys and values when Rust sorts entries.
Keep conflict rejection separate. Rust's `combine_with` retains the left
value for some conflicts that Rattle must reject.

Disable all `psbt-v2` default features. This selects `bitcoin/encoding`
and `bitcoin-consensus-encoding` with `alloc` and `hex`. It excludes RNGs,
Base64, Serde, Miniscript, MuSig, silent payments and fuzz generators.
The codec allocates owned maps and byte buffers. Use bounded test fixtures
and fail the test on a panic or parse error.

## Selected packages

The candidate graph has 19 active external packages in
`cargo tree --locked --target x86_64-unknown-linux-gnu`. The table groups
packages by source commit. Dual means MIT or Apache-2.0.

| Packages | Source commit | License | Role |
| --- | --- | --- | --- |
| psbt-v2 0.5.1 | `a82f51fdfa2d3daf922cd94e761c709936c661da` | CC0-1.0 | v0 and v2 maps, BIP371 metadata and signature fields |
| bitcoin 0.32.103, bitcoin-io 0.1.101, bitcoin-units 0.1.102, bitcoin_hashes 0.14.101, base58ck 0.1.101 | `ae0d8bba6687e12e4f31930ed11fcac643ccbb7c` | CC0-1.0 | Transactions, byte streams, amounts, hashes and Base58Check |
| bitcoin-consensus-encoding 1.3.0, bitcoin-internals 0.7.0, bitcoin_hashes 1.2.0 | `0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb` | CC0-1.0 | Existing CompactSize, buffer and hash tests. The PSBT codec shares the encoding crate. |
| bech32 0.11.1 | `9f9e4b198bdca79ff42c91952e94627c6c35e88f` | MIT | Bitcoin address encoding |
| hex-conservative 0.2.3 | `e17b9b2abf55df1d4a1c4d3ca2f9d619660ecb75` | CC0-1.0 | Hex for bitcoin 0.32 and its hashes |
| hex-conservative 1.3.0 | `c200bf3a158417ea7e9020828f2cce1cca0a6e94` | CC0-1.0 | Hex for consensus encoding |
| arrayvec 0.7.9 | `f1a57539648565150cace9873f86240a7186aa0e` | Dual | Fixed-capacity buffers for both hex crates |
| hex_lit 0.1.1 | `a1b61585654a3280103a9622c272b2f8ba278a47` | MITNFA | Compile-time hex literals |
| secp256k1 0.29.100, secp256k1-sys 0.10.1 | `5b153905414c1da6e1b5780860fecf18ceac30de` | CC0-1.0 | Key and signature types, unsafe C bindings |
| cc 1.16.0, find-msvc-tools 0.1.18 | `1adf7d5ac5626081cfe141473eb9b4646e90dad7` | Dual | C compiler and archiver selection. MSVC discovery is for Windows. |
| shlex 2.0.1 | `e82b1411beb7c92871c2c078c9ab415bbcf207ef` | Dual | Build flag parsing for cc |

Cargo also locks seven packages for the optional Serde path. They are
absent from the selected build. Their build scripts probe compiler
support, set configuration flags or generate private modules. Enabling
Serde derives would run a procedural macro in the compiler.

| Packages | Source commit | License | Role |
| --- | --- | --- | --- |
| serde, serde_core and serde_derive 1.0.230 | `0233d417233589e5429d6235cacdb93d738d543a` | Dual | Serialization traits and derives |
| proc-macro2 1.0.113 | `e22b09795fee2b2310ad2a3e27d2c8e236cd7310` | Dual | Token streams |
| quote 1.0.47 | `723dcb47d3f0ddc896e17287c8a8d3f2ea2317d5` | Dual | Token generation |
| syn 3.0.12 | `bf9c6c3923f583e5d27662eb4878d9047e5ef1b3` | Dual | Rust syntax parsing |
| unicode-ident 1.0.27 | `c1ac3afb721f3cea6527bc2255340a04d0de3ca0` | Dual and Unicode-3.0 | Identifier tables |

## Source and build checks

A fresh Cargo cache reproduced the locked Linux graph. Each Git checkout
matched its full revision. For `hex_lit`,
[upstream Git][hex-git] only exposes 0.1.0. The [0.1.1 archive][hex-crate]
reports the commit above in `.cargo_vcs_info.json` with no dirty flag.
The archive's SHA-256 matches the lockfile entry
`3011d1213f159867b13cfd6ac92d2cd5f1345762c63be3554e84092d85a50bbd`.
Cargo verifies the archive, including that metadata. The commit relies on
the publisher's report. Compared with 0.1.0, the build script matches
and the only library change enables a documentation attribute on docs.rs.

The bitcoin, bitcoin-io, bitcoin-internals and hex_lit build scripts
query `rustc --version`. Internals also generates a version macro in
Cargo's output directory. Buffer implementations use unsafe Rust.
[secp256k1-sys][sys] uses `cc` to compile its bundled, patched
[libsecp256k1][c] at `1ad5185cd42c0636104129fcc9f6a4bf9c67cc40`.
This trusts the runner's native compiler, flags and archiver.

Checked the package names and versions against the [RustSec snapshot][db].
Only two names matched. The selected releases include the fixes for
[secp256k1][secp-advisory] and [shlex][shlex-advisory]. This check
does not cover unpublished issues or audit the bundled C code.

Checked the upstream license files, including the C library's MIT
`COPYING`. For `hex_lit`, the manifest and README specify [MITNFA][mitnfa]
without a separate license file. The test suite redistributes no dependency
sources or binaries. Keep the applicable copyright and permission notices
on redistribution, including the Unicode notice for the identifier tables.
MITNFA also prohibits false attribution.

[rust-psbt]: https://github.com/rust-bitcoin/rust-psbt/tree/a82f51fdfa2d3daf922cd94e761c709936c661da
[v0]: https://github.com/rust-bitcoin/rust-psbt/blob/a82f51fdfa2d3daf922cd94e761c709936c661da/src/v0.rs
[v2]: https://github.com/rust-bitcoin/rust-psbt/blob/a82f51fdfa2d3daf922cd94e761c709936c661da/src/psbt.rs
[keys]: https://github.com/rust-bitcoin/rust-psbt/blob/a82f51fdfa2d3daf922cd94e761c709936c661da/src/map/mod.rs
[hex-git]: https://github.com/Kixunil/hex_lit/tree/fad6e885b8bb4e80fd7c29fb24f1c6d8f173bb82
[hex-crate]: https://static.crates.io/crates/hex_lit/hex_lit-0.1.1.crate
[sys]: https://git.rust-bitcoin.org/rust-bitcoin/rust-secp256k1/src/commit/5b153905414c1da6e1b5780860fecf18ceac30de/secp256k1-sys/build.rs
[c]: https://github.com/bitcoin-core/secp256k1/tree/1ad5185cd42c0636104129fcc9f6a4bf9c67cc40
[db]: https://github.com/RustSec/advisory-db/tree/55fbfd28e673c42dbf029e5ad0271f8b8c68d22f/crates
[secp-advisory]: https://rustsec.org/advisories/RUSTSEC-2022-0070.html
[shlex-advisory]: https://rustsec.org/advisories/RUSTSEC-2024-0006.html
[mitnfa]: https://spdx.org/licenses/MITNFA.html
