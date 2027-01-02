# BDK chain oracle review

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

## Transaction graph

M5.T02 uses the same pins and features. [`TxGraph::insert_tx`][tx]
combines witnesses independently per input. Prefer a nonempty stack,
then fewer serialized bytes including the CompactSize item count.
At equal size, compare the sequence of CompactSize-prefixed items
without that count. The pinned [Rust witness][wit] stores the item
bytes before its offset table. Equal item bytes give equal offsets.
A strict prefix of a complete set of items cannot tie in wire size.

Use [`initial_changeset`][state] for sighting times before a body arrives.
A confirmation identifies a block and a time. Several confirmations may
coexist. Compare [direct conflicts][conflict] by input position and txid,
sorting BDK's unordered spender sets by internal hash bytes. Keep each
shared input. A null prevout creates no edge.

The [differential suite](../differential/tests/tx_graph.rs) uses complete
transactions within the M1 serialization bounds. It compares queries
after every update in both directions. It does not infer spend validity
or select an active branch.

## Watched outputs

M5.T03 reuses the same pins. Use complete transaction bodies and
BDK's default [canonical selection][select]. Process transactions
with active anchors first, then mempool sightings, then ordinary
transactions with only stale anchors. Within a group, prefer the
highest recorded anchor height or latest sighting. Break ties by
descending internal txid bytes. A stale anchor can affect that
order without establishing confirmation.

Stage the candidate and its known ancestors together. Discard the
group if it conflicts with an earlier winner or with itself. A
confirmed descendant supplies a height bound when its ancestor lacks
a [direct confirmation][position]. The bound can delay maturity.
Coinbases require confirmation. The caller supplies validated
transactions and consistent observations. The graph has no eviction
events, assumed transactions or partial output records.

Compare [all outputs][tracked], unspents and the [four balances][balances]
at each snapshot. BDK checks [maturity][maturity] for the next block.
The [Rust tests](../differential/tests/utxo.rs) supply one trust bit per
outpoint. Duplicate keys and aggregate amounts above MAX_MONEY are
Rattle input errors. The [Core test](../tests/regtest/utxo.py) checks
spendability at 99 and 100 confirmations and queries the UTXO set
with mempool spends included. The wallet decides which change to trust.

### Pending spend before a coinbase anchor

A wallet sees a pending transaction that spends 40 sat from a
two-output coinbase. The other output pays 60 sat. The wallet trusts
the pending transaction's 39 sat output. It knows the genesis block
and the tip at height 100, but has no confirmation for the coinbase.

Both graphs select the parent through its child. BDK 0.23.4 gives the
parent the child's [unconfirmed position][position]. It includes both
coinbase rows and counts the unspent 60 sat as untrusted pending.
Rattle's `contains_tx` also returns true for the parent, but
[`track` requires coinbase confirmation](../crates/rattle-chain/src/balance.rt).
Only the child's output appears. This describes incomplete wallet
evidence. The coinbase itself never enters the mempool.

| Evidence at tip 100 | Implementation | Immature | Trusted pending | Untrusted pending | Confirmed |
| --- | --- | ---: | ---: | ---: | ---: |
| Missing anchor | BDK | 0 | 39 | 60 | 0 |
| Missing anchor | Rattle | 0 | 39 | 0 | 0 |
| Active height-1 anchor | Both | 0 | 39 | 0 | 60 |

All amounts are satoshis. At 100 confirmations the coinbase is mature
for the next block. The pending spend still consumes the 40 sat output.
The [differential test](../differential/tests/utxo.rs) compares the full
watch list after confirmation. The [Rattle test](../crates/rattle-chain/src/utxo_tests.rt)
checks selection, spender and balance in both states.

## Reorganizations

M5.T04 uses the existing BDK pin. A local block journal has a specific
rollback boundary. It keeps the observations present at that boundary
and removes evidence introduced only in the disconnected suffix.
Changing only the active checkpoint in a graph with stale anchors has
different semantics.

The [differential test](../differential/tests/reorg.rs) extends a BDK
`LocalChain` and calls [`disconnect_from`][disconnect] for a matching
journaled tip. It rebuilds the graph from base observations and surviving
blocks at every snapshot. Compare the full checkpoint sequence, ordered
txids, watched rows, selected spenders, UTXOs and balances. Reject wrong
parents and mismatched rollback requests at the journal boundary.

BDK's [ordered iterator][levels] emits one dependency level at a time.
Within each level, [chain position][ordering] puts confirmed transactions
first. Compare active anchors by height and time. At equal anchors a
transitive confirmation sorts by the confirming descendant's internal
txid before direct confirmations. Pending transactions use their own
first sighting and the selecting transaction's last sighting. An absent
time sorts after every present time. Break remaining ties by ascending
[internal txid][tie].

The [Core regtest](../tests/regtest/reorg.py) compares the journal with
`gettxout` using `include_mempool=false`. After invalidation the chain
has the funding output again. Core also returns the first spend to the
mempool. Check that distinction separately, mine a higher-fee replacement
and reconsider the longer original branch.

[disconnect]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/local_chain.rs#L309-L340
[levels]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/canonical_iter.rs#L361-L523
[ordering]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/chain_data.rs#L95-L155
[tie]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L258-L265
[select]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/canonical_iter.rs#L90-L264
[position]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L1018-L1088
[tracked]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L1153-L1210
[balances]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L1325-L1382
[maturity]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/chain_data.rs#L195-L219
[tx]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L667-L765
[wit]: https://github.com/rust-bitcoin/rust-bitcoin/blob/ae0d8bba6687e12e4f31930ed11fcac643ccbb7c/bitcoin/src/blockdata/witness.rs#L62-L79
[state]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L962-L978
[conflict]: https://github.com/bitcoindevkit/bdk/blob/5dc6e959379982a1661e8f57c3ee7af334627ca5/crates/chain/src/tx_graph.rs#L565-L585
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
