# Rust Miniscript oracle review

[BIP 379][bip] and [Bitcoin Core 32.2][core]
assign the `u` property to `d:` in Tapscript. [rust-miniscript 13.2.0][dup]
sets `unit` to false in every context. The difference affects type checks
that require a child with `u`.

Use the reviewed Rust revision only as a differential oracle. The M4.T01
decision follows BIP 379 and Core for this rule. [BIP 342][minimal] makes
MINIMALIF a consensus rule in Tapscript. The argument to a successful
`d:` must therefore be exactly one. In SegWit v0 MINIMALIF is policy.
Legacy is an extension outside the two BIP 379 contexts.

Check all five properties and the base type exactly on common inputs.
For `dv:older(144)` in Tap, assert both the specified type and the
different Rust type. For `thresh(1,dv:older(144),a:0)`, check acceptance
only in Tap and assert the specific Rust rejection for missing `u`.
Neither case permits ignoring other type differences.

## Reproduction

For `dv:older(144)`, `v:older(144)` has type `Vz`. Applying `d:` gives
`Bondu` in Tapscript and `Bond` in SegWit v0 and legacy. Core checks
`IsTapscript(ms_ctx)` for the extra property. Rust [dispatches][dispatch]
to [`cast_dupif`][dup] without the context.

Before pinning, an isolated run used the reviewed source with defaults off.
The transitive packages match the differential lockfile. The only additions in
the isolated build were the local Miniscript source and the reproducer.
This check used a separate manifest and lockfile.

```rust
use miniscript::{Miniscript, Segwitv0, Tap};
fn main() {
    let input = "dv:older(144)";
    let tap = Miniscript::<String, Tap>::from_str_insane(input).unwrap();
    let v0 = Miniscript::<String, Segwitv0>::from_str_insane(input).unwrap();
    println!("Tap {input} {:?} unit={}", tap.ty.corr, tap.ty.corr.unit);
    println!("Segwitv0 {input} {:?} unit={}", v0.ty.corr, v0.ty.corr.unit);
    let nested = "thresh(1,dv:older(144),a:0)";
    match Miniscript::<String, Tap>::from_str_insane(nested) {
        Ok(m) => println!("Tap {nested} {:?}", m.ty.corr),
        Err(e) => println!("Tap {nested} rejected: {e}"),
    }
}
```

Running `CARGO_INCREMENTAL=0 cargo run --offline --locked` produced

```text
Tap dv:older(144) Correctness { base: B, input: OneNonZero, dissatisfiable: true, unit: false } unit=false
Segwitv0 dv:older(144) Correctness { base: B, input: OneNonZero, dissatisfiable: true, unit: false } unit=false
Tap thresh(1,dv:older(144),a:0) rejected: typecheck: fragment «thresh(1,dv:older(144),a:0)» sub-fragment 0 is not a unit (does not put exactly 1 on the stack given a satisfying input)
```

[Core's threshold rule](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/miniscript.cpp#L229-L252)
requires Bdu then Wdu. In Tapscript the first child has Bondu and
`a:0` has Wdu. This is a type comparison only. Core's rule was checked
in source. No descriptor sanity or spendability claim follows.

## Dependency graph

The Git tag `miniscript-13.2.0` resolves to
`783da445c66e72ffd956be8d3c9de5f776e2cde4`. The [published crate][crate]
matches that commit's `src/`, `Cargo.toml` as `Cargo.toml.orig`, and
[CC0-1.0 license][license]. The differential tests distribute no dependency
sources or binaries.

With default features off, the [manifest] requests `bech32` and
`hex-conservative` with `alloc` and `bitcoin` without defaults. The
[PSBT review][psbt] covers the existing pins for `bech32` 0.11.1,
`hex-conservative` 1.3.0, and `bitcoin` 0.32.103. Each satisfies the
requested range. Cargo already locks the optional Serde packages.
The isolated M4.T01 parser build added no transitive packages and kept
`std`, `compiler`, `trace`, `rand`, `base64` and `serde` off. The
[M4.T02 policy tests](#m4t02-compiler-feature-review) enabled `compiler`.
Upstream test dependencies do not propagate.

The [library] denies unsafe Rust and adds no build script or native
bindings. The [RustSec snapshot][db] lists no advisory for `miniscript`.
The only matches for the current lockfile are the [secp256k1] and [shlex]
advisories. Both pins include the fixes. Upstream also documents an
[earlier MinimalIF issue][minimalif]. This version postdates that fix.

## Comparison limits

Use bounded public fixtures in a separate Rust process. The Rust code
has no AnTT proofs and never links into Rattle. The [parser] checks
context rules for `Legacy`, `Segwitv0`, and `Tap`.
`from_str_insane` requires a `B` root but relaxes spending policy checks,
including signature requirements and repeated keys. Use `FromTree`
for individual fragments. Check every key separately with
`ScriptContext::check_pk`. The fragment parser accepts an uncompressed
SegWit v0 `pk_h` on its own. The context check rejects the key, as
required by BIP 382. Compare [Display][display] and [`ty.corr`][corr].
`Zero` gives `z`, `One` gives `o`, `OneNonZero` gives both `o` and `n`,
and `AnyNonZero` gives `n`. `Any` gives none of those properties.
`dissatisfiable` and `unit` give `d` and `u`.

[minimal]: https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0342.mediawiki#script-execution
[bip]: https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379.md#L153
[core]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/miniscript.cpp#L119-L127
[dup]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/miniscript/types/correctness.rs#L213-L226
[dispatch]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/miniscript/types/mod.rs#L472
[crate]: https://static.crates.io/crates/miniscript/miniscript-13.2.0.crate
[license]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/LICENSE
[manifest]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/Cargo.toml
[psbt]: psbt-oracle.md
[library]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/lib.rs#L76-L81
[db]: https://github.com/RustSec/advisory-db/tree/3231c6234257742c4c9db43aa07cf9eaad7f9279/crates
[secp256k1]: https://rustsec.org/advisories/RUSTSEC-2022-0070.html
[shlex]: https://rustsec.org/advisories/RUSTSEC-2024-0006.html
[minimalif]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/doc/security_report_2022_04_20.md
[parser]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/miniscript/mod.rs#L763-L1003
[display]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/miniscript/display.rs#L293
[corr]: https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/miniscript/types/correctness.rs#L9-L95

## M4.T02 compiler feature review

For the policy differential suite enable only the additional `compiler`
feature on the same [13.2.0 manifest][manifest]. It has an empty dependency
list. The existing license, RustSec review and transitive pins above apply.
The [compiler](https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/policy/compiler.rs)
uses in-process search and floating-point estimates for expected witness cost.
Limit its inputs to small public fixtures. It adds no build script, service,
FFI boundary or AnTT assumption. Rattle uses integer costs independently.

Compare [concrete policies](https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/policy/concrete.rs#L380-L388)
with [semantic lifts](https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/src/policy/mod.rs#L111-L169)
of both outputs. The [upstream cost model](https://github.com/rust-bitcoin/rust-miniscript/blob/783da445c66e72ffd956be8d3c9de5f776e2cde4/doc/compiler.md)
can prefer different scripts. Check the actual target size, type and
malleability independently of that choice.
