# rattle-btc

This project aims to build equivalents of rust-bitcoin, rust-miniscript and BDK
in Rattle with AnTT proofs. The workspace currently checks the toolchain and
interoperability. Rattle is an unaudited research preview.

See [PLAN.md](PLAN.md) for milestones and [AGENTS.md](AGENTS.md) for the workflow.

## Crate boundaries

All six library roots declare `#![total]`. Bazel enforces the dependency
graph. The [MIT license](LICENSE) covers new project code. Third-party
materials retain their [own terms](docs/library-audit.md), including the
[Bitcoin Core notice](vectors/compact-size/COPYING), [BIP notices](vectors/BIP-NOTICES)
and [Trezor notice](vectors/hd/TREZOR-LICENSE).

| Package and target | Owns | Direct workspace dependencies |
|---|---|---|
| [rattle-bitcoin](crates/rattle-bitcoin/BUILD.bazel) · `rattle_bitcoin` | Consensus types, keys, transactions and blocks | None |
| [rattle-psbt](crates/rattle-psbt/BUILD.bazel) · `rattle_psbt` | PSBT maps and signing roles | Bitcoin |
| [rattle-coinselect](crates/rattle-coinselect/BUILD.bazel) · `rattle_coinselect` | Input selection, fee and change policy | Bitcoin |
| [rattle-miniscript](crates/rattle-miniscript/BUILD.bazel) · `rattle_miniscript` | Policies, satisfaction and descriptors | Bitcoin |
| [rattle-chain](crates/rattle-chain/BUILD.bazel) · `rattle_chain` | Chain state, transaction graph and UTXOs | Bitcoin |
| [rattle-bdk](crates/rattle-bdk/BUILD.bazel) · `rattle_bdk` | Wallet, sync and persistence | All five above |

Each library target sets its own visibility because
[Rattle's macros default to public](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/bazel/rules.bzl#L390-L406).
BDK and [`//differential/chain`](differential/chain/BUILD.bazel) import
`rattle_chain`. BDK and
[`//differential/miniscript`](differential/miniscript/BUILD.bazel) import
`rattle_miniscript`. BDK and
[`//differential/psbt`](differential/psbt/BUILD.bazel) import `rattle_psbt`
directly. BDK, [`//differential/fees`](differential/fees/BUILD.bazel)
and [`//differential/coinselect`](differential/coinselect/BUILD.bazel)
can import `rattle_coinselect`. The selection, Miniscript and Chain
binaries also use `rattle_bitcoin`.
BDK itself is private. The generated public source file groups do not
provide library targets.

All six crates use the same pinned Rattle standard library because the
Bitcoin API exposes its types. The differential binaries exchange bytes
with Rust over pipes. Rust and Core run as separate processes outside
the proofs.

## Pinned toolchain

- [Rattle and AnTT](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56)
  share commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`. The Rattle compiler
  links AnTT. The checkout supplies the matching logic libraries and x86 model.
- [Bazel 9.3.1](https://github.com/bazelbuild/bazel/commit/fee2bf2d1c14bc2096068a4d46f1842472092044)
  matches the upstream [Bazel version](.bazelversion).
  [MODULE.bazel.lock](MODULE.bazel.lock) records the registry file hashes
  and extension results used by the Linux build. [Bazel](.bazelrc) rejects
  resolution that requires a lockfile update. The local Rattle checkout
  is pinned separately by CI.
- [CI](.github/workflows/ci.yml) checks the SHA-256 digest of the Bazel binary,
  the Rattle archive and the extracted compiler. It installs the compiler at
  `$RATTLE_UPSTREAM/rattle/build/rattle`. A sibling link named `rattle-upstream`
  lets [MODULE.bazel](MODULE.bazel) resolve that checkout outside the workspace.
- [Rust 1.100.1](rust-toolchain.toml) selects the host tools for the oracle.
  CI checks the Rust and Cargo source commits. The [CI pin review](tasks/M0.T04.md#evidence-and-pin-review)
  covers these tools and the two actions. The hosted runner image, rustup
  and system tools remain trusted inputs.
- Only the compiler download is cached across jobs. CI checks the same
  archive and binary digests on hits and misses. Every job rebuilds proofs.

## Verification

Run `just ci` on a task branch to push the commit and wait for GitHub Actions.
Rattle runs on a public Ubuntu 24.04 x86-64 runner with AVX2. CI has
read-only repository access and publishes no packages.

1. [The compiler check](scripts/rattle_smoke.py) proves and runs a program that
   exits with zero. It changes the promised exit status to one in a temporary copy
   and requires the prover to reject it.
2. [The regtest check](tests/regtest/smoke.py) starts Bitcoin Core 32.2 with a
   temporary datadir, no wallet and no peer connections. It checks the tip at
   height two and compares output classes with `decodescript`. It mines 101
   more blocks and asks `testmempoolaccept` to evaluate two spends of the same
   mature P2SH coinbase. Core accepts one and rejects the other. Neither
   transaction enters the mempool. The check then stops the node.
3. [The full gates](scripts/gates.py) run `bazel build //...` and `bazel test //...`.
   [The byte library](smoke/byte) proves that `echo` returns its input for every
   byte. `//smoke/byte:byte_test` checks 0, 42 and 255.
4. Rust tests run the [serialization](differential/tests/compact_size.rs),
   [hash](differential/tests/hashes.rs), [field](differential/tests/fields.rs)
   and [script](differential/tests/script.rs) binaries on [independent fixtures](vectors/README.md),
   generated inputs and malformed requests. They check the full output
   and distinguish a rejected input from an I/O error or a crash. Cargo uses
   the [locked revisions](differential/Cargo.lock) with incremental compilation
   off. See the [dependency review](tasks/M0.T02.md#dependency-review) for
   the Core archive digest, Rust source commit and trust assumptions.

## Consensus serialization

[The Bitcoin library](crates/rattle-bitcoin/src/lib.rt) decodes exactly one
field. A missing byte, extra byte or wider-than-necessary CompactSize returns
`None`. Use `decode_compact_size` for a full `u64` and `decode_size` for
a length subject to Core's 32 MiB limit. Check the space remaining in the
actual buffer with [`read_bytes` or `write_bytes`](crates/rattle-bitcoin/src/bounded.rt).
These operations borrow or copy a raw field without a length prefix.
A failed write leaves the buffer unchanged.

The [AnTT model](crates/rattle-bitcoin/specs/Lib.antt) defines the wire
format for CompactSize and little-endian `u16`, `u32` and `u64`. The encoder
contracts require decoding their output to return the input. The decoder
contracts require every accepted slice to equal the encoding of its value.
That gives one canonical encoding per value. The process protocol and the
external oracles have test coverage only.

## Hashes and Merkle trees

[The digest functions](crates/rattle-bitcoin/src/digest.rt) accept complete
byte slices. SHA-256d hashes twice with SHA-256. HASH160 applies RIPEMD-160
to the SHA-256 digest. For [BIP340](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340.mediawiki#L120),
pass the UTF-8 tag bytes and message separately to `tagged_hash`. The input
to each hash must be shorter than 2⁶¹ bytes, including the 64-byte prefix
of the final tagged hash. The implementation allocates a padded message.

[Txid, Wtxid and BlockHash](crates/rattle-bitcoin/src/identifiers.rt)
store 32 internal bytes. Use `to_display` before hex formatting and
`from_display` after hex parsing. Each reverses byte order once.

[`merkle_root`](crates/rattle-bitcoin/src/merkle.rt) takes internal bytes.
An empty tree has an all-zero root. An unpaired final node pairs with
itself. Two equal siblings already present at any level yield `None`.
See [the task](tasks/M1.T02.md) for the proof scope and test oracle.

## Keys and addresses

Pass a [network](crates/rattle-bitcoin/src/address.rt) to both
`encode_address` and `decode_address`. The same string can be valid on
several chains. Keep the intended network with the address.

| Network | P2PKH version | P2SH version | Witness prefix | Extended keys |
|---|---|---|---|---|
| Mainnet | 0 | 5 | bc1 | xpub, xprv |
| Testnet | 111 | 196 | tb1 | tpub, tprv |
| Signet | 111 | 196 | tb1 | tpub, tprv |
| Regtest | 111 | 196 | bcrt1 | tpub, tprv |

`Address` converts P2PKH, P2SH, P2WPKH, P2WSH and P2TR to and from
scriptPubKeys. For P2TR supply the final output key. Decoding an address
checks the program format without checking whether the key is spendable.
`decode_witness` also handles future witness programs. Base58Check accepts
up to 78 payload bytes, including version bytes, and rejects whitespace.

[PublicKey](crates/rattle-bitcoin/src/curve.rt) handles SEC1 and x-only
keys. [Xpriv and Xpub](crates/rattle-bitcoin/src/bip32.rt) derive one child
at the requested index. An invalid child returns `None`. Callers choose
whether to try the next index. Public derivation rejects hardened indices.

[English BIP39](crates/rattle-bitcoin/src/mnemonic.rt) requires caller
entropy and a UTF-8 passphrase already normalized to NFKD. Use an empty
string for no passphrase. Use only public test data. The curve code is
variable-time and the library makes no guarantee of secret erasure.
See [M1.T05](tasks/M1.T05.md) for proof coverage and [vectors](vectors/README.md)
for independent comparisons.

## Transactions and signatures

[`Transaction::decode`](crates/rattle-bitcoin/src/transaction.rt) reads one
complete transaction of up to 4,000,000 bytes. It checks each output amount
and rejects noncanonical lengths, unknown witness flags and superfluous
witness records. Use `encode(true)` to include witness data when present and
`encode(false)` for the txid preimage. `weight()` returns weight units and
virtual bytes. Block weight, total value and spendability need separate checks.

Supply the spent outputs and Script execution context to the
[signature hash functions](crates/rattle-bitcoin/src/sighash.rt).

- Legacy callers select the script suffix and apply FindAndDelete.
  The library removes remaining separator opcodes. A missing SINGLE
  output returns the historical 32-byte value one.
- SegWit v0 needs the spent amount and raw scriptCode. Keep later separators.
- Taproot needs the spent outputs in input order. ANYONECANPAY also accepts
  just the current output. Include the 0x50 byte in a present annex.
  For tapscript supply the leaf hash and last executed separator position.
  Use `u32::MAX` for no separator. [Control block verification](crates/rattle-bitcoin/src/taproot.rt)
  checks the commitment after annex removal. Script execution stays separate.

[Signing and verification](crates/rattle-bitcoin/src/curve.rt) share the
public key module. BIP340 signing requires explicit auxiliary bytes.
ECDSA uses RFC6979 with HMAC-SHA256 and emits low S. Verification accepts
both S forms. [Strict DER](crates/rattle-bitcoin/src/der.rt) includes the
hash type byte. The caller must use the same type for the digest.
An empty Script signature can pass the encoding check and still fail
verification. This code is variable-time. Use only public test data.
See [M1.T06](tasks/M1.T06.md) for the proof limits.

## Blocks

[`BlockHeader::decode`](crates/rattle-bitcoin/src/header.rt) takes exactly
80 bytes. Both hashes use internal byte order. `check_pow(network)` checks
the claimed [target](crates/rattle-bitcoin/src/pow.rt) against the network
limit and compares the header hash to it. The caller must check the expected
difficulty at this height.

[`Block::decode`](crates/rattle-bitcoin/src/block.rt) reads one block of up
to 4,000,000 bytes. It reuses the transaction parser and rejects trailing
bytes. Use `encode(false)` for stripped bytes and `encode(true)` for the
full block. Compare `weight()` separately with the 4,000,000 weight unit
limit. A block can fit the byte limit and still be overweight.

Pass the chain's SegWit activation state to
[`check_commitments(segwit_active)`](crates/rattle-bitcoin/src/commitment.rt).
It checks coinbase placement, the transaction Merkle root and witness
commitment. It rejects equal siblings in the transaction tree before
padding an odd row. The witness tree uses a zero coinbase leaf.
Callers still need to validate the chain context, transactions and scripts.
See [M1.T07](tasks/M1.T07.md) for the proof limits.

## Partially signed transactions

[`Psbt::decode`](crates/rattle-psbt/src/wire.rt) reads one binary BIP174
v0 or BIP370 v2 PSBT. `encode()` checks the edited maps before writing
every pair in the original order. Keys include the type and key data,
and must be unique within each map. Keep unknown and proprietary fields
when editing the global, input and output maps. Use [`decode_base64` and
`encode_base64`](crates/rattle-psbt/src/base64.rt) for padded text.

The codec accepts canonical 64-bit key types and proprietary subtypes.
[Bitcoin Core 32.2 rejects identifiers above 33,554,432](tasks/M2.T01.md#identifier-limits-and-rpc-reproduction).
For interoperability, stay within that range. Decoding checks map structure
and field formats. It does not establish that an input is spendable or
that a signature authorizes the transaction.

Use [`Psbt::create_v0` or `create_v2`](crates/rattle-psbt/src/creator.rt)
with an unsigned transaction. Both reject nonempty scriptSigs or witness
stacks. For a separate v2 Constructor, `empty_v2` starts with zero inputs
and outputs and lets you grant permission to add either.

[Updater methods](crates/rattle-psbt/src/update.rt) add scripts, key
origins, sighash types and missing v2 sequences. Use `Scope::Input(i)`
or `Scope::Output(i)` for fields shared by both maps. A repeated field
with identical bytes succeeds. A conflict or invalid update returns
`false` and leaves the PSBT unchanged. Each update validates a full copy.

[Funding checks](crates/rattle-psbt/src/funding.rt) run on decode, encode
and update. A non-witness UTXO must match the stripped txid and contain
the referenced output. A witness UTXO supplied alongside it must match
that output exactly. A witness UTXO alone cannot establish its origin.

[Taproot setters](crates/rattle-psbt/src/tap.rt) check x-only keys,
control block structure and depth-first script trees. Imports preserve
even leaf versions. Setters also reject BIP341's reserved `0x50`. These
checks do not verify a spending commitment or execute scripts.

### Signing and combining

[`Psbt::unsigned_transaction`](crates/rattle-psbt/src/unsigned.rt)
returns the unsigned transaction with its signing sequences and the
BIP370 lock time. Incompatible lock requirements fail.

[`Psbt::sign(index, &signer, flag)`](crates/rattle-psbt/src/signer.rt)
takes an explicit key and sighash byte. Use `Signer::Ecdsa` for compressed
P2PKH, native or nested P2WPKH, and standard compressed-key multisig in
bare, P2SH or native or nested P2WSH form. `Signer::Schnorr` takes the
internal key and auxiliary randomness for a Taproot key-path spend.
Provide the Merkle root for a script tree. The signer checks the output
key after applying the tweak. It never selects a key from a derivation
path. A failed signing attempt leaves all maps unchanged.

Use only public fixtures and disposable regtest keys. This variable-time
signer checks the requested input and its funding data. It cannot verify
that amounts supplied by a peer are genuine or approve a fee or destination
on your behalf.

[`a.combine(&b)`](crates/rattle-psbt/src/combine.rt) returns a new PSBT.
It preserves an identical packet byte for byte. For compatible packets,
it starts with the lexicographically smaller encoding and appends missing
pairs in the other packet's order. A key with two different values fails.
See [M2.T03](tasks/M2.T03.md) for the merge laws and compatibility checks.

[`psbt.finalize()`](crates/rattle-psbt/src/finalize.rt) returns a new
packet only if it can complete every input. It checks the signatures
against the unsigned transaction and funding data. It retains UTXOs,
v2 transaction fields and extensions, and removes signing metadata.
It supports P2PK, P2PKH and multisig, including P2SH and P2WSH wrappers,
native and nested P2WPKH, Taproot key spends and a Taproot leaf with
one x-only key and CHECKSIG.

[`psbt.extract()`](crates/rattle-psbt/src/extract.rt) requires final
records for every input. It verifies the supplied scripts and returns
a `Transaction` without using partial signatures to fill gaps. Both
methods require funding data for each input and the full previous
transaction for legacy spends. Check chain state, fees, destinations
and local relay policy separately. See [M2.T04](tasks/M2.T04.md) for
the proof boundaries and interoperability tests.

## Fees and weights

[`FeeRate`](crates/rattle-coinselect/src/fees.rt) stores whole satoshis per
1,000 virtual bytes. Use `from_sat_per_vb` for a whole sat/vB rate or
`from_sat_per_kvb` for finer increments. For example, at 2 sat/vB a
230 WU weight rounds to 58 vB. `fee` charges 116 sat. `fee_wu` prices the
same weight as a marginal cost of 115 sat. Both return `None` for a fee
outside Bitcoin's money range.

Start with [`TxWeight::empty()`](crates/rattle-coinselect/src/estimate.rt).
Add each input with `with_input` and each output script length with
`with_output`. Call `weight()` on the resulting estimate before computing
the transaction fee. Supply actual scriptSig and serialized witness sizes
or use the documented signing assumptions on `InputWeight`. The estimator
accounts for both count prefixes and mixed legacy and witness inputs.

[`dust_threshold`](crates/rattle-coinselect/src/policy.rt) takes a separate
relay rate. An output exactly at the threshold clears the dust check.
`change_cost` adds the cost of creating one output at the current rate
and spending it later at a supplied long-term rate. See [M3.T01](tasks/M3.T01.md)
for the rounding rules, proof scope and independent comparisons.

## Changeless coin selection

Pass [`branch_and_bound`](crates/rattle-coinselect/src/selection.rt)
your candidate outpoints, values and input weights, then the payment
amounts and script lengths. [`BnbParams`](crates/rattle-coinselect/src/lib.rt)
sets the current and long-term fee rates, change script length, future
input weight and maximum number of search nodes.

The selected inputs pay the recipients and the fee. Any excess above
the minimum fee goes to miners, up to the cost of creating and spending
change. The [search](tasks/M3.T02.md) favors lower waste. For example,
a higher long-term rate can favor spending a heavier input now.

- `None` rejects a request, including duplicate or null outpoints,
  missing payments and out-of-range totals.
- `Some(result)` reports how many nodes the search visited. If
  `complete` is false, the search hit the limit. A larger budget may
  find a match or improve the current one.
- `result.selection` contains original candidate indices and the fee
  breakdown when a match exists. Check that your input estimates cover
  the signed sizes. The selector does not check spendability or relay policy.

## Single Random Draw

Use [`single_random_draw`](crates/rattle-coinselect/src/draw.rt) with
the same candidates and payments, a change script, and `DrawParams`.
Supply a 64-bit seed, transaction fee rate and dust relay rate. Replaying
the same ordered request gives the same input indices in draw order.
Reordering the candidates can change the result. The seed offers no
privacy guarantee.

The draw stops once the inputs cover the payments and fee. It then
prices the transaction with one more output. If the remaining value is
positive and at least the dust threshold, `Draw.change` contains a
`TxOut` with that value and your script. Otherwise the fee absorbs the
remainder. At the default relay rate, 330 sat left after pricing P2WSH
change creates an output. With 329 sat left, the output is omitted.

`InsufficientFunds(missing)` reports the shortfall for this draw.
`WeightLimit` means the weight cap blocked funding or spendable change.
`InvalidRequest` covers malformed inputs and out-of-range calculations.
Supply a change script you control. The selector checks the [funding
rules](tasks/M3.T03.md) and relies on you for script validity and signed
input sizes.

## Selection policies

Use [`select_with_policy`](crates/rattle-coinselect/src/funding.rt)
to require or exclude particular inputs. Supply one `InputPolicy` per
candidate in the same order. Mark each coin's confirmation status.
A required input must be eligible, even when another input already
covers the payments. A conflict returns `InvalidRequest`.

- For ordinary funding, the selector takes required inputs first and
  adds eligible inputs in caller order until funded. When payments and
  the minimum fee both total zero, a zero-value optional input can
  satisfy the requirement for at least one input. Otherwise, an optional
  input must contribute more than the increase in fees.
- Set `drain_all` to spend every eligible input. The payment list can
  then be empty. The remaining value must fund a positive non-dust
  output to your script. Retrieve that output from `Draw.change`.
- For a replacement, supply the sum of the fees being evicted and
  the node's incremental relay rate in `Replacement`. The selector
  computes the higher of the requested fee and the replacement minimum
  for the final transaction size.

See [M3.T04](tasks/M3.T04.md) for examples and the limits of the
replacement fee check.

## Miniscript fragments

Pass ASCII bytes and an explicit `Context` to
[`parse`](crates/rattle-miniscript/src/lib.rt). The returned fragment
exposes its base type and the five correctness properties. `print`
preserves the input spelling, including aliases, wrapper groups and hex
case. Callers can inspect subexpressions of all four base types. Only
a B fragment can be a complete script.

Write timelocks (`after`, `older`) and thresholds (`thresh`, `multi`,
`multi_a`) as positive decimal integers without leading zeros. For
example, Rattle and rust-miniscript 13.2.0 accept `after(1)` and reject
`after(01)`. Core 32.2 accepts both spellings in the
[P2WSH comparison](tasks/M4.T05.md#checkpoint-5-notes).

| Context | Public keys | Multisig | Type of `dv:older(144)` |
|---|---|---|---|
| `Legacy` | Compressed or uncompressed SEC | `multi` | Bond |
| `SegwitV0` | Compressed SEC | `multi` | Bond |
| `Tap` | X-only or compressed SEC | `multi_a` | Bondu |

Legacy extends the two BIP 379 contexts. Tapscript enforces MINIMALIF,
so `thresh(1,dv:older(144),a:0)` type checks only there. The
[oracle review](docs/miniscript-oracle.md) explains how the tests
distinguish this rule from rust-miniscript 13.2.0.

Use resolved public keys. The parser checks fragment structure, operands
and types. It does not establish descriptor sanity, compatible timelocks,
script budgets, non-malleability or spendability. See
[M4.T01](tasks/M4.T01.md) for proof and test coverage.

## Policy compilation

Call [`Policy::parse`](crates/rattle-miniscript/src/policy.rt) with a
context and concrete policy bytes. Use `compile()` on the result to get
a typed B fragment. `script_size()` counts serialized Script bytes and
`print(compiled.script())` gives the Miniscript text.

Use `pk` with a resolved public key, `after`, `older`, the four hashlocks,
`TRIVIAL`, `UNSATISFIABLE`, binary `and` and `or`, and `thresh(k,...)`.
Positive relative weights such as `9@` on an OR child break size ties.
For example, `and(pk(A),after(144))` compiles to
`and_v(v:pk(A),after(144))`, where A stands for a concrete key.
The CHECKSIGVERIFY form saves a separate VERIFY opcode.

The compiler rejects repeated keys, unsigned spending paths, conflicting
lock units on a shared path and candidates outside its resource bounds.
It searches a local set of non-malleable forms. A failed compilation does
not imply that every possible encoding would fail. The
[proof and test scope](tasks/M4.T02.md) describes the choices and limits.

For P2WSH, `p2wsh_witness_bound()` includes the script in the wire item
count and weight. It allows up to 73 bytes per argument. The
[100-item policy limit](tasks/M4.T02.md#p2wsh-standardness-boundary)
counts only satisfaction arguments. Rust 13.2.0 counts the script there too.

## Miniscript witnesses

Pass a B fragment, a `Spend` and a slice of available signatures and
preimages to [`satisfy` or `dissatisfy`](crates/rattle-miniscript/src/witness.rt).
The caller computes one message digest for this input, script and sighash
flag. Supply the transaction version, lock time and input sequence as raw
consensus values. Use low-S DER signatures with a flag byte or Taproot
signatures with the default flag omitted. Preimages must be 32 bytes.

`Witness::items()` returns the arguments from bottom to top. For example,
`and_v(v:sha256(H),pk(A))` places A's signature below the preimage of H.
The caller adds the witness script and any control block. To check the
arguments alone, call `verify(spend, items, true)` for a satisfaction or
pass `false` for a dissatisfaction. Verification rebuilds a canonical
stack using only those arguments and requires an exact match.

A false hash witness is replaceable. The solver can produce one on request
but excludes it from a non-malleable spend. It rejects repeated keys and
requires a signature when the script contains a timelock. Legacy lacks
MINIMALIF, so the spending path also rejects `or_i`, `d:` and their aliases.
A threshold must use every possible unsigned child before comparing
serialized witness sizes. Callers must
check descriptor sanity, resource limits, chain maturity and transaction
binding separately. See [M4.T03](tasks/M4.T03.md) for the proof assumptions
and the Rust and Core comparisons.

## Output descriptors

Call [`Descriptor::derive(network, text, index)`](crates/rattle-miniscript/src/descriptor.rt)
with a public descriptor and a normal BIP 32 index. Supply an optional
`#` checksum or call `descriptor_checksum(body)` on the original bytes.
Every final `/*` uses the same index. A key can carry an origin such as
`[deadbeef/84h/0h/0h]`. Paths after an xpub or tpub must be unhardened.
Use xpub on mainnet and tpub on testnet, signet and regtest.

Use `pk`, `pkh`, `wpkh`, `multi`, `sortedmulti`, `sh`, `wsh` or `tr`.
For example, `sh(wsh(sortedmulti(2,A,B)))` sorts the resolved public key
bytes before building the witness script. The `keys()` accessor keeps
A and B in source order with their origins. Ordinary `multi` keeps that
order in the script too. SegWit v0 requires compressed keys. See the
[mixed-key BIP 383 vector](tasks/M4.T04.md#checkpoint-5-note-on-mixed-public-keys)
for the pinned Rust comparison.

Read `script_pubkey()`, `address()`, `redeem_script()` and `witness_script()`
on the result. Bare pk and multisig have no address. The resolved
`program()` for wsh can generate witness arguments. In
`tr(I,{pk(A),{pk(B),pk(C)}})`, `leaves()` returns A, B and C in that
order, each with its typed program, script and control block. Supply
concrete public keys for the letters in these examples.

Derivation checks script structure, context and B roots. As with the
fragment parser, callers must assess spending policy, resource limits
and key availability separately. See [M4.T04](tasks/M4.T04.md).

## LocalChain

Start [`LocalChain`](crates/rattle-chain/src/lib.rt) with
`from_genesis_hash`. Each checkpoint has a height, a block hash in
internal byte order and an optional header. `checkpoints()` returns
them in ascending order. `get(height)` returns `None` at unknown
heights, including gaps below `tip()`.

Pass a nonempty, strictly increasing slice of block IDs to `apply_update`.
The update must share a checkpoint with the chain. If both tips extend
above their highest agreement, the update must replace the first local
checkpoint above it. For example, given heights 0, 2 and 5, an update
that agrees at 0 and offers only a new 3 leaves height 2 unresolved.
Including a replacement for 2 resolves the fork and drops the old 5.

`apply_header(height, header)` supplies the immediate parent ID too.
`apply_header_connected_to` can add an earlier checkpoint across a gap.
The caller chooses the chain and vouches for sparse history, network
rules and work. Stored headers must match their ID and immediate parent.
A successful update returns a new chain. Rejection leaves the original
available. See [M5.T01](tasks/M5.T01.md) and the
[BDK comparison](docs/bdk-chain.md).

## TxGraph

Use [`TxGraph::new()`](crates/rattle-chain/src/graph.rt) to collect
transactions and observations. `insert_tx` returns the non-witness txid.
`get_tx` retrieves the full transaction and `get_txout` resolves an
outpoint against its outputs. Input edges are available even if the
parent transaction arrives later. Coinbase null outpoints add no edges.

`outspends` lists all known spenders in internal txid byte order.
`direct_conflicts` pairs each input index with its competing spenders,
excluding the queried transaction itself. For example, two transactions
that spend the same two outputs conflict at both input indices. A child
of a competitor appears only if it also directly spends a queried output.

Call `insert_seen_at` and `insert_anchor` in either order, even before
the body arrives. `seen` returns the earliest and latest sightings.
`anchors` retains competing confirmations. Check their block IDs against
the chosen chain before treating any as active.

The graph indexes evidence. Callers must validate transactions and
select the chain. For same-txid witness updates and the limits of the
order proofs, see [M5.T02](tasks/M5.T02.md) and the
[BDK comparison](docs/bdk-chain.md#transaction-graph).

## Watched outputs

Call [`graph.track(&chain, &watched)`](crates/rattle-chain/src/utxo.rt)
after the graph or chain changes. Each `Watch` names an outpoint and
says whether the wallet trusts it while pending. Repeat an outpoint,
even with a different trust flag, and the call returns `None`. The
unspent total must also fit Bitcoin's money range.

`outputs()` preserves watch order and reports the selected spender.
It omits missing outputs and losing branches. `unspent()` excludes
every selected spend, including spends outside the watch list. After
a block disconnects, a spend that returns to the mempool still consumes
its input. Call `contains_tx` to check which transactions won. A pending
spend can select a [coinbase parent without an anchor](docs/bdk-chain.md#pending-spend-before-a-coinbase-anchor).
Its outputs stay out of the balance until confirmation.

`balance()` separates mature confirmed outputs, immature coinbases,
trusted pending outputs and untrusted pending outputs. A coinbase
enters the confirmed balance at 100 confirmations, when the next
block can spend it. `trusted_spendable()` adds confirmed and trusted
pending amounts. Check scripts and timelocks before spending.
See the [selection rules and limits](docs/bdk-chain.md#watched-outputs).

## Reorganizations

Start [`Reorg::new(chain, graph)`](crates/rattle-chain/src/reorg.rt)
at a tip you plan to keep. Pass the next height, validated header and
relevant transactions to `apply_block`. Supply an empty slice for a block
with no relevant transactions. The caller chooses the branch and checks
block validity, including transaction commitments.

To switch branches, call `rollback(expected_tip)` once per disconnected
block, then apply the replacements in height order. A wrong parent,
height, failed insert or stale rollback request leaves the journal
unchanged. You cannot roll back past the starting point. Each step saves
the previous chain and graph in memory. Limit the number and size of
snapshots you retain.

Read the current indexes with `chain()` and `graph()`. A rollback removes
spends first learned in the undone block and restores earlier sightings,
conflicts and witnesses. Call `track` again to see which outputs are free.
A spender already present in the base graph may still win as pending.

[`graph.canonical(&chain)`](crates/rattle-chain/src/canonical.rt) returns
selected txids in parent-first levels. Parents with missing bodies are
external. A local dependency that cannot be resolved returns `None`.
See [BDK ordering and branch comparisons](docs/bdk-chain.md#reorganizations)
and the [proof scope](tasks/M5.T04.md).

## Proof limits

The test runner uses Rattle's standard library. Upstream excludes parts of
`core`, `alloc` and `std` from their crate proofs. The compiler
[requires a proof](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/REFERENCE.md#L72)
for code the program needs at runtime before it issues a verdict.
