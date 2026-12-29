# Existing Rattle libraries

**M0.T03 · 29 December 2026 · Proposed decisions for checkpoint 1**

Propose **MIT** for new project code, subject to Hardik's approval. Keep the
project usable under the same permissive terms as [Bitcoin Core][core]. Retain
the copyright and permission notices required by the [MIT license][mit] when
distributing covered code. This review adds no dependency or license grant.

Write independent implementations from the standards for the seven
GPL-3.0-only libraries. Do not copy their implementations or proofs.
[GPLv3 sections 4–6][gpl] govern distribution of covered works, including
source obligations for object code. A wrapper does not remove those terms.
Preserve third-party terms separately, including applicable
[Apache-2.0 notices][apache]. Review the provenance of any data we ship.

Use one secp256k1 interface for HD keys, ECDSA and Schnorr. Neither curve
candidate meets the requirements below. Limit reuse to a prospective wrapper
around the MIT BIP66 codec, pending integration tests. The
[decision log](../telemetry/decisions.jsonl) records each choice.

## Results

Each source link identifies the full revision inspected. Dates are the UTC
commit dates in December 2026. Each result links to its Linux job.

| Source | Dec | License | Decision | Proof and vector results |
|---|---|---|---|---|
| [jiayaoqijia/bip32-rattle](https://github.com/jiayaoqijia/bip32-rattle/tree/6f42ccc687bfd6dc04d0e0083a61c1f37378b8ea) | 22 | GPL-3.0-only | Rewrite | [Proved, 11 passed, 4 invalid roots accepted](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579783) |
| [jiayaoqijia/bip39-rattle](https://github.com/jiayaoqijia/bip39-rattle/tree/c2beb3a0ed99b4ea9005d8f285f810a87c04248d) | 22 | GPL-3.0-only | Rewrite | [Proved, 6/6 passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770580347) |
| [jiayaoqijia/bech32-rattle](https://github.com/jiayaoqijia/bech32-rattle/tree/72a28e3c3d0f22e0ecf99ec692a848d08d8446ff) | 23 | GPL-3.0-only | Rewrite | [Proved, 16/16 passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579839) |
| [jiayaoqijia/bs58-rattle](https://github.com/jiayaoqijia/bs58-rattle/tree/0d062e51cac48c3aa7c715f6b856bf10e7f70557) | 21 | GPL-3.0-only | Rewrite | [Proved, 7/7 passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579325) |
| [jiayaoqijia/k256-rattle](https://github.com/jiayaoqijia/k256-rattle/tree/ee9b8ccbfd0856b18cc72f90080d3d16c2915864) | 21 | GPL-3.0-only | Rewrite | [Proved, 11/11 passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579707) |
| [PraxisGrove/rattle-secp256k1](https://github.com/PraxisGrove/rattle-secp256k1/tree/a978e397b9c3403335efe05054c71afa126121e7) | 21 | Apache-2.0 notice | Rewrite | [Proof build failed, 19 blocked](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579946) |
| [borovikovd/rattle-strict-der](https://github.com/borovikovd/rattle-strict-der/tree/cb76077ffc0a92b5efdfa2eaddbdd229b6e79f1d) | 21 | MIT | Wrap | [Proved, 7 unit and 5 end-to-end passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579832) |
| [jiayaoqijia/sha2-rattle](https://github.com/jiayaoqijia/sha2-rattle/tree/e30a26669caa516c92889c4d80cb4bae61eb1580) | 23 | GPL-3.0-only | Rewrite | [Proved, 28 published and 24 independent passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770579838) |
| [jiayaoqijia/ripemd-rattle](https://github.com/jiayaoqijia/ripemd-rattle/tree/4527abeec05a32c1e36158e20ae25006d27b0815) | 21 | GPL-3.0-only | Rewrite | [Proved, 20 published, 12 independent and 11 unit passed](https://github.com/Jainakin/rattle-btc/actions/runs/52602162219/job/162770580114) |

The [one-time study][study] failed on BIP32 and PraxisGrove. The
[workspace gates][gates] passed on the same commit,
`4e37da91a16cd88cf0121450bc1073c8bb7a1262`. Its [workflow][workflow]
and [test inputs][inputs] preserve the exact experiment outside the ongoing CI
suite. To reproduce a job on public Linux Actions, use its matrix pair as
`CANDIDATE` and `REVISION` and the workflow's verified runner setup to run
`bash tests/audit/observe.sh` from that commit. Each job starts with fresh
proof caches and checks every checkout against its full SHA. The audit uses
public test data only. BIPs 32, 66, 173, 340 and 350 use BSD-2-Clause.
[BIP39][bip39], [Trezor][trezor-license] and Core use MIT. BIP143 is in
the public domain.

### What the results establish

- The runner checks x86-64 Linux with AVX2, Bazel 9.3.1 and both SHA-256
  digests for the [pinned Rattle and AnTT toolchain][rattle]. For the seven
  jiayaoqijia repositories, it builds `//<crate>` and `//tests/vector_test`
  together, then runs the resulting executable. DER and RIPEMD also have
  proved unit tests. A proof failure blocks execution. Counts refer to this run,
  excluding upstream benchmark and Rust oracle suites.
- I checked the candidate module graphs, build rules, source and proof files.
  I found no added axioms or foreign calls in the reviewed targets. The seven GPL trees and strict DER enable proofs throughout the
  reviewed graph. The four PraxisGrove modules disable them upstream.
- Each GPL tree has a version 3 `LICENSE`, GPL-3.0-only SPDX headers in
  `<crate>/src/lib.rt` and separate notices under `licenses/`. The seven
  modules use local copies of the code described below. Only Rattle is
  external to their Bazel graphs. The optional `tests/oracle/Cargo.toml`
  manifests name bip32 0.6.1, bip39 3.0.0, bech32 0.12.0, bs58 0.5.1,
  k256 0.14.0, sha2 0.11.3 and ripemd 0.2.0. The k256 oracle also lists
  sha2 0.11 and Wycheproof 0.6.0. The snapshots have no Cargo lockfiles.
  These Rust packages were outside the builds and are excluded from reuse.
- All nine use Rattle's Apache-2.0 standard library. Its build graph reaches
  `alloc`, `global`, `heap`, `access`, `os` and `core`. The [library rules][std]
  list excluded modules in `std` (5), `alloc` (3) and `core` (4).
  [Sliced proofs][rules] cover the code a program uses. A program requiring
  excluded code cannot get a verdict. A successful verdict covers the
  executable’s contracts under the [trusted base][trust], including the front end, AnTT,
  models, compiler binary and platform assumptions. It gives no general
  assurance of production readiness, constant time, secret erasure or
  resistance to resource exhaustion.
- On the review date all nine repositories were unarchived, with no tags,
  published releases or published GitHub security advisories found. This is
  a maintenance snapshot. The seven GPL projects have no Actions workflows.
  Their `SECURITY.md` files describe unaudited research and fixes on current
  `main` only. Their `SOUNDNESS.md` files distinguish the contracts from
  properties supported only by tests.

## Key derivation and recovery

### bip32-rattle · rewrite

`bip32/specs/Lib.antt` models master and child derivation, depth limits,
fingerprints and Base58Check serialization. It allows only 16, 32 or 64 seed
bytes. [BIP32][bip32] specifies 128 through 512 bits. Path parsing lacks a
functional contract. The proofs leave public and private child agreement
open. The parser checks textual prefixes without matching numeric versions,
and `XPub::from_str` also takes private input. Key operations have
secret-dependent timing and leave copies in memory.

[Vector 1 and vector 5][bip32] supply six full paths, three normal public
child checks and a bad checksum. The runner also rejects a 15-byte seed.

**Four false acceptances.** Run `bip32-scope.cases` from `hd.py bip32`
through the proved runner. [Vector 5, entries 7–10][roots] have depth zero with a
nonzero parent fingerprint or child number. Both private and public parsing
returned keys for both errors. The log shows four `here:  =<public-vector>`
lines and `0 passed, 4 failed`. The runner counts expected refusals, so that
counter alone is misleading. `!Decode` is a test sentinel. BIP32 requires
rejection without specifying an error name. The [documented parsing
contract][root-spec] allows these inputs. Require zero root metadata and
validate the version against the network and key kind.

The [provenance file][hd-notices] and `bip32/BUILD.bazel` show local copies of
the reviewed k256 tree with two extra tweak methods, RIPEMD and bs58 with
extra check helpers. The curve brings word, field and Weierstrass arithmetic.
Both BIP32 and BIP39 bundle SHA-256, SHA-512 and HMAC from
[openssl-rattle][hd-hash]. The `licenses/` directory carries the OpenSSL
Apache-2.0 text and MIT or Apache-2.0 notices for the Rust bip32, bs58, k256
and ripemd interfaces. These copies still contain GPL changes.

### bip39-rattle · rewrite

`bip39/specs/RoundTrip.antt` covers entropy and normalized phrase round trips.
The seed contract includes 2,048 PBKDF2-HMAC-SHA512 rounds. The English-only
API takes caller entropy and exposes a checksum bypass. Require checked parsing
and explicit normalization. Preservation of ASCII phrases under NFKD has test
coverage only. `SOUNDNESS.md` reports secret-dependent timing and no
wiping. Keep phrases and seeds out of logs.

The first English [Trezor vector][trezor] and the [BIP39 word list][words]
supply entropy, phrase, indices and the seed for the published passphrase.
Negative cases cover a bad checksum, 11 words and 17 bytes of entropy.

[Third-party notices][mn-notices] cover CC0 English words and Rust bip39,
the shared OpenSSL port, GPL [normalization code][unicode] with MIT or
Apache-2.0 interface and Unicode-3.0 tables, and PBKDF2 proofs adapted from
[scrypt-rattle][scrypt]. The Unicode data carries its own notice requirement.

## Address codecs

### bech32-rattle · rewrite

`bech32/specs/RoundTrip.antt` covers generic and SegWit round trips.
`bech32/src/segwit.rt` checks version, checksum variant, witness length
and padding within 90 characters. Generic decoding accepts either checksum,
allows 1,023 characters and drops leftover bits. Use a witness decoder,
bind the HRP to the requested network and require 32 bytes for P2TR.
The unchecked UTF-8 conversion at `bech32/src/lib.rt:327` relies on the
encoder's ASCII invariant in `bech32/proofs/Lib.antt`.

The [BIP173][bip173] and [BIP350][bip350] cases cover both checksum families,
v0, v1 and v16, mixed case, incorrect checksums and variants, invalid lengths
and padding. No other local library is required. [Notices][bech-notices]
identify the MIT rust-bech32 interface and GPL proof patterns from the
author's Base32, hex and Base16 ports.

### bs58-rattle · rewrite

`bs58/specs/Lemmas/Laws.antt` proves plain inverses and a checked round trip.
Base58Check uses four bytes of double SHA-256 and returns the version with
the payload. Enforce network, payload size and a length cap before quadratic
conversion. Discard partial output on error.

[Core's byte pairs][pairs] and [Base58 tests][base58] supply plain and
checked conversions in both directions, invalid characters and a damaged
checksum. [Notices][bs-notices] cover the MIT or Apache-2.0 Rust interface
and the bundled [SHA-256 port][bs-hash] with OpenSSL Apache-2.0 origins.

## One curve interface

Require checked compressed SEC1 and x-only keys, typed 32-byte prehashes for
ECDSA, distinct compact ECDSA and BIP340 signature types, and checked tweaks
with explicit parity for Taproot. Keep network, DER, sighash flags and low-S
policy in callers. Invalid encodings and failed operations need explicit
results. Require proofs against the public contracts and independent vectors
before selecting any backend. No foreign or unproved fallback is approved.

### k256-rattle · rewrite

`k256/specs/Lib.antt` specifies SEC1, deterministic prehash signing, low-S
verification, recovery and ECDH. Its verification rejects high-S inputs
unconditionally. The model caps nonce selection at 64 attempts. It leaves
group laws, signing and verification agreement, and ECDH agreement open.
Recovery does not prove who signed. Callers must verify the signature.
`SECURITY.md` documents variable time and retained key material. This revision
lacks Schnorr and the BIP32 fork's tweak API.

The verification cases use the native and wrapped P2WPKH examples in
[BIP143][bip143], converting the two DER integers to fixed-width compact
fields and dropping the sighash byte. Other cases use the BIP32 master
public key, a mismatched digest, malformed or short keys and signatures,
and rejection of empty and all-zero signatures before normalization.

[Notices][k-notices] trace the local arithmetic and curve code to
[evm-rattle][evm], SHA-256 and HMAC to [openssl-rattle][k-hash], and the API
to RustCrypto k256 (MIT or Apache-2.0). The OpenSSL origins and optional
Wycheproof data carry Apache-2.0 terms.

### rattle-secp256k1 · rewrite

This candidate has x-only Schnorr and recoverable ECDSA, alongside Ethereum
functions. It lacks a Bitcoin tweak interface. `specs/Lib.antt` defines an
unused natural-number bound. The arithmetic lemmas in `formal/src/Lib.antt`
do not specify the curve operations. No timing or erasure guarantee was found.
Its one CI workflow uses a floating action on `main`. No support policy was
found.

The root and all three dependencies carry short Apache-2.0 notices in
`LICENSE` and SPDX headers. Verify redistribution notices and include the
full license before any reuse. [bigint][bigint] is also required by
[crypto][crypto]. [sha3][sha3] supplies Keccak and address handling.
All four `BUILD.bazel` files disable proofs for both library and test.
The job enabled proofs on all eight rules and pinned each override to its
`MODULE.bazel` commit. It targeted the four libraries via
`//:rattle_secp256k1`, with a separate `//audit:bip340` test contingent on
success. The four upstream test rules were outside the target set.

The [BIP340 suite][bip340] has nine positive and ten negative verification
cases. The harness uses only public keys, messages, signatures and expected
results. AnTT reported `if` out of scope in
[sha3/specs/Lib.antt at line 6][sha3-error]. The library build stopped
before the test. This run produced no proved executable or BIP340 result.

## Signature encoding

### rattle-strict-der · wrap

Use only the [BIP66][bip66] validator and codec. `specs/Bip66.antt` proves
round trip, canonical bytes and agreement between validity and decoding.
`src/bip66.rt` includes the sighash byte in the 9–73 byte limit. An encoded
zero may be syntactically valid. The empty Script signature exception belongs
to the separate check function. Leave scalar validity, flag rules and
signature verification to the caller. Require a direct comparison against
Core before integration.

Unit tests include [RFC 6979 A.2.5][rfc] P-256 values with a sighash byte,
zero, padding and empty input. End-to-end cases include OpenSSL secp256k1
bytes with missing or extra trailing data. The root MIT license requires
notice retention. Only Rattle enters these targets. `.bazelignore` excludes
the spec checker and editor tooling. The README describes a demonstration.
No Actions workflow or maintenance policy was found.

## Hashes

Both libraries define their own streaming digest interfaces. Neither provides Bitcoin hash types,
display order or a shared HASH160 operation. Both retain message material.
The independent cases use `hashlib` over zero bytes at lengths 0, 1, 55, 56,
63, 64, 65, 111, 112, 127, 128 and 129. Every byte string is a valid input.
For each runner the negative control removes one byte from the first
expected digest. Both runners exited 1 as required, with 23 passes and
one failure for SHA-2 and 11 passes and one failure for RIPEMD-160.

### sha2-rattle · rewrite

`sha2/specs/Lib.antt` exposes six FIPS 180-4 variants. The local SHA-256 and
SHA-512 families have different block sizes and wrap their length counters.
Stay below 2⁶⁴ and 2¹²⁸ bits respectively. Published checks include NIST
examples and CAVP vectors via OpenSSL plus RustCrypto examples. The added
cases exercise SHA-256 and SHA-512.

[Notices][sha-notices] identify the [OpenSSL port][sha-hash] with Apache-2.0
originals, RustCrypto sha2 and digest interfaces (MIT or Apache-2.0), and
unversioned GPL sha1-rattle ancestry for digest code, proof and test files.

### ripemd-rattle · rewrite

`ripemd/specs/Paper.antt` models RIPEMD-160 with the bit count modulo 2⁶⁴.
`ripemd/proofs/Checks.antt` includes published examples. Use this primitive
only where Bitcoin requires it. The 20 published comparisons cover 11
distinct messages. The separate unit suite exercises the local library.

[Notices][ripe-notices] trace the implementation to [evm-rattle][evm].
The buffer follows Apache-2.0 OpenSSL through unversioned GPL openssl-rattle
and md-5-rattle adaptations. Test code also cites sha1-rattle. The RustCrypto
ripemd and digest interfaces have MIT or Apache-2.0 notices.

[roots]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0032.mediawiki#L299-L302
[root-spec]: https://github.com/jiayaoqijia/bip32-rattle/blob/6f42ccc687bfd6dc04d0e0083a61c1f37378b8ea/SOUNDNESS.md#L57-L62
[sha3-error]: https://github.com/PraxisGrove/rattle-sha3/blob/9d30a37547ea4c94e6274f3258f51d75217e324a/specs/Lib.antt#L6
[bip39]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039.mediawiki
[trezor-license]: https://github.com/trezor/python-mnemonic/blob/b57a5ad77a981e743f4167ab2f7927a55c1e82a8/LICENSE
[core]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/COPYING
[mit]: https://opensource.org/license/mit
[gpl]: https://opensource.org/license/gpl-3.0
[apache]: https://www.apache.org/licenses/LICENSE-2.0
[study]: https://github.com/Jainakin/rattle-btc/actions/runs/52602162219
[gates]: https://github.com/Jainakin/rattle-btc/actions/runs/52602161833
[workflow]: https://github.com/Jainakin/rattle-btc/blob/4e37da91a16cd88cf0121450bc1073c8bb7a1262/.github/workflows/library-observations.yml
[inputs]: https://github.com/Jainakin/rattle-btc/tree/4e37da91a16cd88cf0121450bc1073c8bb7a1262/tests/audit
[rattle]: https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56
[std]: https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/library
[rules]: https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/bazel/proofs.bzl#L294-L303
[trust]: https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md
[bip32]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0032.mediawiki
[bip66]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0066.mediawiki
[bip143]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki
[bip173]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0173.mediawiki
[bip350]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0350.mediawiki
[bip340]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/test-vectors.csv
[trezor]: https://github.com/trezor/python-mnemonic/blob/b57a5ad77a981e743f4167ab2f7927a55c1e82a8/vectors.json
[words]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039/english.txt
[pairs]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/base58_encode_decode.json#L3
[base58]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/base58_tests.cpp#L69-L81
[rfc]: https://www.rfc-editor.org/rfc/rfc6979#appendix-A.2.5
[hd-notices]: https://github.com/jiayaoqijia/bip32-rattle/blob/6f42ccc687bfd6dc04d0e0083a61c1f37378b8ea/THIRD_PARTY.md
[mn-notices]: https://github.com/jiayaoqijia/bip39-rattle/blob/c2beb3a0ed99b4ea9005d8f285f810a87c04248d/THIRD_PARTY.md
[bech-notices]: https://github.com/jiayaoqijia/bech32-rattle/blob/72a28e3c3d0f22e0ecf99ec692a848d08d8446ff/THIRD_PARTY.md
[bs-notices]: https://github.com/jiayaoqijia/bs58-rattle/blob/0d062e51cac48c3aa7c715f6b856bf10e7f70557/THIRD_PARTY.md
[k-notices]: https://github.com/jiayaoqijia/k256-rattle/blob/ee9b8ccbfd0856b18cc72f90080d3d16c2915864/THIRD_PARTY.md
[sha-notices]: https://github.com/jiayaoqijia/sha2-rattle/blob/e30a26669caa516c92889c4d80cb4bae61eb1580/THIRD_PARTY.md
[ripe-notices]: https://github.com/jiayaoqijia/ripemd-rattle/blob/4527abeec05a32c1e36158e20ae25006d27b0815/THIRD_PARTY.md
[hd-hash]: https://github.com/jiayaoqijia/openssl-rattle/tree/331dda2e6a51fffd98bdea25e8156dcd8d9fd769
[k-hash]: https://github.com/jiayaoqijia/openssl-rattle/tree/43cc3746b402e8f8d1c53a0adc402b763df2dcdb
[bs-hash]: https://github.com/jiayaoqijia/openssl-rattle/tree/0b4a2e3a36cb7e89bdf59c57d762171b687a1cd4
[sha-hash]: https://github.com/jiayaoqijia/openssl-rattle/tree/00ddabe19060a1f93ac50181524127a73b81368f
[unicode]: https://github.com/jiayaoqijia/unicode-normalization-rattle/tree/c33b87b913a78f1831b39bc84ce0ec82ee801454
[scrypt]: https://github.com/jiayaoqijia/scrypt-rattle/tree/dae58aa49f17921f9f603ea529bc283a8d332582
[evm]: https://github.com/jiayaoqijia/evm-rattle/tree/bce29775f6f12dc9f1b207d9915d56b1e7da2fa7
[bigint]: https://github.com/PraxisGrove/rattle-bigint/tree/40e6459091d9905f436bc724dc219017626c4816
[crypto]: https://github.com/PraxisGrove/rattle-crypto/tree/43f343a7a72212b9f4bb4036203d954d34d0c170
[sha3]: https://github.com/PraxisGrove/rattle-sha3/tree/9d30a37547ea4c94e6274f3258f51d75217e324a
