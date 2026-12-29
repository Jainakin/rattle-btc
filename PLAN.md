# PLAN.md: rattle-btc

Build Rattle equivalents of rust-bitcoin, rust-miniscript and BDK, using
[Rattle](https://github.com/anthropics/rattle) and AnTT formal verification.
Proposed GitHub organization: rattle-bitcoin.

## Toolchain and layout

Rattle is a research preview. It supports only x86-64 Linux with AVX2 and has no package
registry. It uses Bazel modules. Hardik's Mac is arm64, so Codex can edit on the Mac, but
builds, proofs and Rattle tests run on x86-64 Linux in GitHub Actions (.github/workflows/ci.yml).
CI downloads a SHA-256-pinned prebuilt compiler, so no job repeats the bootstrap.

- Manifest: MODULE.bazel declares bazel_dep(name = "rattle") and a local_path_override
  pointing to the upstream checkout's rattle/ directory.
- Each crate has BUILD.bazel, loading rattle_library, rattle_binary and rattle_test from
  @rattle//bazel:rules.bzl. Source is in src/*.rt, specifications in specs/*.antt,
  proofs in proofs/*.antt. Contracts use requires and ensures.
- bazel build //... builds and proves targets. bazel test //... runs tests.
  bazel run //<crate>:<crate>.dev lists open goals without giving a final verdict.
- AnTT is built from upstream antt/ with cargo build --release -p antt -p antt-core.
  antt check checks AnTT proofs. Rattle's Bazel build is the normal proof gate.
- Upstream bootstrap, from rattle/:
  (cd ../antt && rustup target add x86_64-unknown-linux-musl), then ./bootstrap.sh.
  Upstream reports 4 to 6 hours on 12 cores with 32 GiB of memory.
- Reference revision inspected during setup: 3237c1496bb7566637d2bacf51c67d8c984d4e56.

Proposed layout, finalized in M0:

```text
MODULE.bazel
crates/rattle-bitcoin/
crates/rattle-psbt/
crates/rattle-coinselect/
crates/rattle-miniscript/
crates/rattle-chain/
crates/rattle-bdk/
differential/          Rust oracle using pinned rust-bitcoin, rust-miniscript and BDK
vectors/               Official vectors with source URL, revision and license
tests/regtest/         Bitcoin Core interoperability tests
```

Dependencies flow from rattle-bitcoin to the other libraries; rattle-bdk sits on top.
Exchange differential cases as serialized files or stdin/stdout between separate processes,
so the Rust oracle does not become an FFI assumption inside Rattle proofs.

Every milestone ends with its checkpoint. factory stops there; the next milestone starts
only after Hardik approves and the approval is appended to telemetry/decisions.jsonl.
Each implementation task includes valid and invalid inputs, boundary cases, and proofs
for its public contracts. Record any property that is tested but not proved.

## M0: Bootstrap, toolchain and existing library audit

- **M0.T01 Toolchain and workspace.** Git and the CI execution environment already exist.
  Record the pinned Rattle and AnTT toolchain. Create MODULE.bazel and a minimal proved library,
  a rattle_test, and a proof that fails when its contract is deliberately broken.
  Install Bazel in .github/workflows/ci.yml and point the workspace at $RATTLE_UPSTREAM/rattle,
  where CI has already placed the verified compiler.
- **M0.T02 Bitcoin Core and differential harness.** Pin a Bitcoin Core version, start an
  isolated regtest node with a temporary datadir, generate blocks, query it, and stop it.
  Create differential/ with pinned Rust dependencies and exchange one serialization case
  between Rattle and rust-bitcoin. Add both checks to scripts/gates.py.
- **M0.T03 Existing library audit.** Audit all nine libraries below at pinned commits.
- **M0.T04 Workspace and CI.** Finalize crate boundaries, vector provenance, dependency
  pins and extend the existing free CI workflow that runs python3 -B scripts/gates.py on x86-64 Linux.
  Use only trusted build caches. Do not publish packages.

| Library | Functionality | Initial observation |
|---|---|---|
| [bip32-rattle](https://github.com/jiayaoqijia/bip32-rattle) | HD key derivation | GitHub reports GPL-3.0 |
| [bip39-rattle](https://github.com/jiayaoqijia/bip39-rattle) | Mnemonics and seeds | GitHub reports GPL-3.0 |
| [bech32-rattle](https://github.com/jiayaoqijia/bech32-rattle) | SegWit and Taproot addresses | GitHub reports GPL-3.0 |
| [bs58-rattle](https://github.com/jiayaoqijia/bs58-rattle) | Base58Check | GitHub reports GPL-3.0 |
| [k256-rattle](https://github.com/jiayaoqijia/k256-rattle) | ECDSA and ECDH | GitHub reports GPL-3.0 |
| [rattle-secp256k1](https://github.com/PraxisGrove/rattle-secp256k1) | ECDSA and Schnorr | README says Apache-2.0; GitHub does not identify the license. BUILD.bazel sets proved = False |
| [rattle-strict-der](https://github.com/borovikovd/rattle-strict-der) | BIP66 encoding | GitHub reports MIT |
| [sha2-rattle](https://github.com/jiayaoqijia/sha2-rattle) | SHA-256 and SHA-512 | GitHub reports GPL-3.0 |
| [ripemd-rattle](https://github.com/jiayaoqijia/ripemd-rattle) | RIPEMD-160 | GitHub reports GPL-3.0 |

For each library, inspect the actual license files and transitive dependencies, rebuild its
proofs with the pinned toolchain, run official and malformed vectors, and record security
issues, axioms, FFI, unproved targets, API fit and maintenance status. Compare k256-rattle
with rattle-secp256k1 and choose one curve implementation or a single adapter boundary.
Write docs/library-audit.md and append one adopt, wrap or rewrite decision per library to
telemetry/decisions.jsonl. Wrapping does not remove license obligations. Propose the
project license for Hardik to approve.

**Checkpoint 1:** Hardik reviews the working toolchain, regtest and differential smoke tests,
the nine dependency decisions, project license, execution environment and CI.

## M1: rattle-bitcoin (rust-bitcoin equivalent)

- **M1.T01 Consensus serialization.** CompactSize, byte arrays, little-endian integers,
  bounded readers and writers. Reject non-canonical CompactSize, truncated input and
  trailing bytes. Prove decode(encode(x)) = x and canonical encoding uniqueness.
- **M1.T02 Hashes and Merkle trees.** SHA-256, SHA-256d, RIPEMD-160, HASH160 and BIP340
  tagged hashes. Distinguish Txid, Wtxid and BlockHash types and internal versus display
  byte order. Implement Merkle roots and reject duplicate-subtree mutations (CVE-2012-2459).
- **M1.T03 Amounts, locktimes and outpoints.** Checked Amount bounded by 21,000,000 BTC,
  transaction versions, sequences, absolute and relative locktimes (BIP65, BIP68),
  and OutPoint serialization.
- **M1.T04 Script.** Opcodes, minimal pushes, ScriptNum, script parsing and standard script
  classification. Separate parsing from execution; use Bitcoin Core as the execution oracle.
- **M1.T05 Keys and addresses.** Public keys, Base58Check, Bech32 (BIP173), Bech32m (BIP350),
  P2PKH, P2SH, P2WPKH, P2WSH and P2TR for mainnet, testnet, signet and regtest.
  Integrate audited BIP32 and BIP39 implementations.
- **M1.T06 Transactions and signatures.** Legacy and SegWit transaction serialization,
  weight, vsize, txid and wtxid; legacy and BIP143 sighashes; BIP341 Taproot sighashes,
  tweak and control-block verification; BIP340 Schnorr and BIP66 DER ECDSA.
- **M1.T07 Blocks.** Block headers, blocks, proof-of-work target decoding, Merkle and
  witness commitments. Parse the genesis block and real block fixtures.

Tests: official BIP32, BIP39, BIP173, BIP340, BIP341 and BIP350 vectors, Bitcoin Core
script and transaction fixtures, and rust-bitcoin differential tests over generated valid
and malformed byte strings. Prove parser bounds, serialization round trips, amount bounds
and address network separation.

**Checkpoint 2:** Full M1 gates pass, and Bitcoin Core decodes and accepts the generated
regtest transactions.

## M2: rattle-psbt (bitcoin::psbt)

- **M2.T01 PSBT maps and versions.** BIP174 v0 and BIP370 v2 parsing and serialization:
  magic, global, input and output maps, CompactSize lengths, duplicate-key rejection,
  unknown and proprietary fields.
- **M2.T02 Creator and Updater.** Construct v0 and v2 PSBTs; add witness and non-witness
  UTXOs, redeem and witness scripts, derivation paths, Taproot fields and sighash types.
  Verify that non-witness UTXOs match the referenced txid.
- **M2.T03 Signer and Combiner.** Sign supported ECDSA and Schnorr inputs through an explicit
  signer interface. Merge compatible PSBTs and reject conflicting values.
- **M2.T04 Finalizer and Extractor.** Finalize standard scripts and extract a broadcastable
  transaction only when every input is finalized.

Tests: official BIP174 and BIP370 vectors, base64 and binary encodings, rust-bitcoin
differential tests, and Bitcoin Core decodepsbt, combinepsbt, walletprocesspsbt,
finalizepsbt and analyzepsbt. Prove map uniqueness, preservation of unknown fields,
combiner idempotence and commutativity for compatible inputs, and that extraction requires
finalized inputs.

**Checkpoint 3:** PSBTs pass in both directions between Rattle, rust-bitcoin and Bitcoin Core.

## M3: rattle-coinselect (bdk_coin_select)

- **M3.T01 Fees and weights.** Integer fee rates, weight and vsize calculation with ceiling
  division, input and output weight estimates, dust thresholds and change output costs.
- **M3.T02 Branch and Bound.** Deterministic changeless selection with bounded search,
  cost of change and long-term fee rate.
- **M3.T03 Single Random Draw.** Reproducible selection from an explicit seed, with change
  creation and insufficient-funds errors.
- **M3.T04 Selection policies.** Required inputs, excluded or unconfirmed UTXOs, RBF fee
  accounting, and draining to a specified output.

Tests: bdk_coin_select differential cases. Compare exact results where algorithms and
randomness are equivalent; otherwise compare validity, fees and selection quality against
the same inputs. Prove in AnTT that selected inputs are unique and belong to the candidate
set, required inputs are included, excluded inputs are absent, values balance
(inputs = payments + change + fee), fees meet the requested rate, and change is either
absent or non-dust.

**Checkpoint 4:** Coin-selection proofs and differential suite pass; selected transactions
are accepted by Bitcoin Core regtest.

## M4: rattle-miniscript (rust-miniscript)

- **M4.T01 Miniscript syntax and types.** Parse and print Miniscript; implement B, V, K, W
  types and z, o, n, d, u properties for legacy, SegWit v0 and Tapscript contexts.
- **M4.T02 Policy compiler.** Parse spending policies and compile them into Miniscript,
  choosing among valid compilations by size and malleability.
- **M4.T03 Satisfaction.** Generate and verify satisfying and dissatisfying witnesses;
  handle timelocks, hashlocks, thresholds and multisig.
- **M4.T04 Descriptors.** Output descriptors with checksums, pk, pkh, wpkh, sh, wsh, multi,
  sortedmulti, wsh(miniscript), tr, BIP32 key origins and ranged derivation. Include
  Taproot tree construction and control blocks.

Tests: Bitcoin Core descriptor and Miniscript tests, rust-miniscript differential parsing,
type checking, compilation and satisfaction, and regtest spends. Prove type preservation,
semantic equivalence between a policy and its compiled Miniscript, correctness of generated
witnesses, and non-malleability under the stated fragment rules. Document any limits of
Rattle's language or proof system before reducing a proof obligation.

**Checkpoint 5:** Descriptor-derived addresses and spending transactions agree with
Bitcoin Core and rust-miniscript.

## M5: rattle-chain (bdk_chain)

- **M5.T01 LocalChain.** Store checkpoints and block headers; apply connected updates and
  reject inconsistent chains.
- **M5.T02 TxGraph.** Store transactions, confirmation anchors and first/last-seen data;
  index inputs and outputs; detect conflicts.
- **M5.T03 UTXO tracking.** Derive confirmed, trusted and untrusted pending balances,
  spent outputs, and coinbase maturity.
- **M5.T04 Reorganizations.** Roll back disconnected blocks, restore spent outputs, reapply
  replacement blocks, and resolve canonical transactions deterministically.

Tests: bdk_chain differential sequences with generated block connections, conflicting
transactions and reorganizations, plus Bitcoin Core regtest reorgs using invalidateblock
and reconsiderblock. Prove that the UTXO set contains no spent output, applying and rolling
back a block restores the prior state, canonical ordering places parents before children,
and the resulting state is independent of the order in which equivalent updates arrive,
where the specification permits it.

**Checkpoint 6:** Chain-state proofs and reorg tests pass against bdk_chain and Bitcoin Core.

## M6: rattle-bdk (bdk_wallet)

- **M6.T01 Descriptor wallet.** Create watch-only and signing wallets from receive and change
  descriptors; derive addresses with a gap limit; reject network mismatches.
- **M6.T02 Transaction builder.** Build payments, combine coin selection with PSBT creation,
  sign, finalize and extract.
- **M6.T03 Sync and persistence.** Define a chain-source interface, implement a Bitcoin Core
  regtest adapter, and persist and restore wallet state with versioned data and atomic writes.
- **M6.T04 End-to-end interoperability.** Run regtest scenarios for receiving, sending,
  change, multisig, Miniscript and Taproot spends, fee replacement, restart recovery and
  reorganizations. Replay saved signet fixtures offline; optional live signet checks are
  read-only unless Hardik approves otherwise.
- **M6.T05 Release candidate.** Review public APIs, dependency licenses, proof assumptions
  and trusted computing base. Write usage documentation and reproducible build instructions.

Tests: differential wallet scenarios against bdk_wallet and Bitcoin Core. Prove wallet
invariants across transaction creation and persistence: network consistency, balance
conservation, and restored state equivalent to the saved state.

**Checkpoint 7 (final):** Hardik reviews all six libraries, the full verification results,
remaining assumptions and the release-candidate documentation. Publishing requires a
separate decision.
