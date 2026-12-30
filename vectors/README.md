# Test vectors

Keep each set with its source URL, full commit, license and any required
notices. Record the original test or line range, exact bytes, expected result
and any transformation. Use public fixtures. Derive expectations from the
cited reference independently of the implementation under test.

## CompactSize

[Bitcoin Core 32.2](https://github.com/bitcoin/bitcoin/tree/361336edc54e2215eb48f2f0bbd8974327817145)
at `361336edc54e2215eb48f2f0bbd8974327817145` supplies the
[serialization tests][tests] and [integer encoding rules][rules]. The
[MIT notice](compact-size/COPYING) is a copy of [Core's COPYING][license]
for this set. The [project license](../LICENSE) applies to new project code.

The files contain raw bytes with no text encoding or newline. The rows
with line numbers reproduce the byte literals in Core's `noncanonical`
test. The 252 fixture follows the single-byte rule in `WriteCompactSize`.

| Input | Hex bytes | Expected result | Source |
|---|---|---|---|
| [252](compact-size/252.bin) | `fc` | Decode as 252 | `WriteCompactSize` below 253 |
| [Zero in 3 bytes](compact-size/noncanonical-zero-3.bin) | `fd 00 00` | Reject | Core lines 215 to 217 |
| [Overlong 252](compact-size/noncanonical-252.bin) | `fd fc 00` | Reject | Core lines 219 to 221 |
| [253](compact-size/253.bin) | `fd fd 00` | Decode as 253 | Core lines 223 to 226 |
| [Zero in 5 bytes](compact-size/noncanonical-zero-5.bin) | `fe 00 00 00 00` | Reject | Core lines 228 to 230 |
| [Overlong 65535](compact-size/noncanonical-65535.bin) | `fe ff ff 00 00` | Reject | Core lines 232 to 234 |
| [Zero in 9 bytes](compact-size/noncanonical-zero-9.bin) | `ff 00 00 00 00 00 00 00 00` | Reject | Core lines 236 to 238 |
| [Overlong 33554431](compact-size/noncanonical-33554431.bin) | `ff ff ff ff 01 00 00 00 00` | Reject | Core lines 240 to 242 |
| Truncated 253 | `fd fd` | Reject | Remove the last byte of the 253 fixture |
| Trailing byte | `fd fd 00 00` | Reject | Append zero to the 253 fixture |

The [differential tests](../differential/tests/compact_size.rs) compare
Rattle with rust-bitcoin on every row. The last two cases are local
mutations. Both exact decoders require one complete value. Core's stream
reader can leave bytes for the next field.

For generated integers, the tests use [rust-bitcoin's full-range codec][rust]
with `CompactSizeEncoder::new_u64` and `CompactSizeU64Decoder`. This matches
Core's `ReadCompactSize` with `range_check` set to `false`. For lengths,
`CompactSizeDecoder` checks the default limit of 33,554,432 bytes. The
tests include its two neighbors. No decoded value determines an
allocation size.

[tests]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/serialize_tests.cpp#L208-L243
[rules]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/serialize.h#L301-L363
[rust]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/consensus_encoding/src/compact_size.rs
[license]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/COPYING

## Hashes and Merkle trees

[digests.csv](hashes/digests.csv) contains input bytes and digest bytes in
hex. Tags use ASCII. An empty input field means zero bytes. The [Rust
tests](../differential/tests/hashes.rs) compare raw bytes with the [Rattle
process](../differential/hashes/src/main.rt).

Bitcoin Core at `361336edc54e2215eb48f2f0bbd8974327817145` supplies the
following cases under its [MIT license](compact-size/COPYING).

- SHA-256 and RIPEMD-160 use the 0, 3, 56, 63 and 64 byte cases from the
  [Core digest tests][crypto]. We encoded the input strings as hex without
  the C++ terminator and kept the expected digests unchanged.
- SHA-256d uses the [mainnet genesis header][genesis]. We serialized
  version 1, 32 zero bytes, the Merkle root, time 1231006505, target bits
  `0x1d00ffff` and nonce 2083236893. Each integer takes four little-endian
  bytes. We reversed Core's displayed Merkle root and block hash to get
  the header bytes and expected digest, respectively.
- The [Merkle example][merkle] labels six leaves 1 through 6. We hashed
  each one-byte label twice with SHA-256. Python's `hashlib` gave the
  root `df316ddf151a6d7f65a868df97de2168ed674371119b038bb97c9926b3f7948d`
  after double hashing each pair in order and repeating the last node at
  odd widths. Appending leaves 5 and 6 sets Core's mutation flag. The
  test expects rejection. Equal leaves across a pair boundary are valid
  if every real sibling pair differs.

[BIP340 vector 0][bip340-vectors] comes from bitcoin/bips at
`3410119719cea7e2f5703393719aa7e907b9da4c`. We use [CC0-1.0][bip340-license]
for the test data. For `BIP0340/aux`, we used the 32 zero bytes in
`aux_rand`. For `BIP0340/challenge`, we concatenated the first 32 signature
bytes, the public key and the message. We used Python's `hashlib` to
compute the [reference tagged digest][bip340-hash] before any scalar
reduction. Each input starts with two copies of the SHA-256 digest of
its tag. The CSV stores the message before this prefix.

The HASH160 of `abc` is a local case. Python's `hashlib` computed RIPEMD-160
over the raw SHA-256 digest. The generated cases use [bitcoin_hashes][hashes]
at `0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb` under
[CC0-1.0][hashes-license]. The Rust tests check padding on both sides
of 56 and 120 bytes, complete blocks and trees of up to 128 leaves.
The 4096-byte payload limit applies to the test process.

[crypto]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/crypto_tests.cpp#L380-L425
[genesis]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp#L158-L161
[merkle]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/merkle.cpp#L14-L68
[bip340-vectors]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/test-vectors.csv#L2
[bip340-license]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340.mediawiki#L286-L291
[bip340-hash]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/reference.py#L24-L26
[hashes]: https://github.com/rust-bitcoin/rust-bitcoin/tree/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/hashes
[hashes-license]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/LICENSE

## Amounts, locktimes and outpoints

The [field tests](../differential/tests/fields.rs) use Bitcoin Core at
`361336edc54e2215eb48f2f0bbd8974327817145` under the [MIT license](compact-size/COPYING).

- [outpoint.bin](fields/outpoint.bin) contains bytes 5 through 40, counted
  from zero, of the [basic transaction][basic-tx]. The four version bytes
  and one input-count byte precede this field. The exact bytes are
  `6bff7fcd4f8565ef406dd5d63d4ff94f318fe82027fd4dc451b04474019f74b400000000`.
  Reversing the first 32 bytes gives the displayed txid
  `b4749f017444b051c44dfd2720e88f314ff94f3dd6d56d40ef65854fcd7fff6b`.
  The last four bytes give output index 0. The [Rattle test](../crates/rattle-bitcoin/src/outpoint.rt)
  also takes index 258 from [Core's input loop][input-loop]. Its wire bytes
  are `0001`, 30 zero bytes and `02010000`.
- [MoneyRangeTest][money-test] accepts 0, 1 and the [maximum][money-limit]
  of 2,100,000,000,000,000 satoshis. It rejects -1 and the maximum plus
  one. These rejected amounts encode as `ffffffffffffffff` and
  `0140075af0750700` in signed little-endian order. The second value also
  fails [GetValueOut][field-tests].
  The Rust tests use 128-bit arithmetic and reject results outside that
  range. Division rounds down and rejects a zero divisor.
- [Core's finality tests][field-tests] use locktime and height 100 with
  block time 0. Two final sequences pass. Replacing either `ffffffff`
  with `feffffff` on the wire fails. For a one-block delay at height
  100, versions 0 and 1 impose no lock. Versions 2 and 4,294,967,295
  give a last invalid height of 100, so 101 is the first eligible height.

The generated lock cases follow [BIP65][cltv-rules] and [BIP68][relative-rules]
at `3410119719cea7e2f5703393719aa7e907b9da4c`. BIP65 is public domain.
The tests use the rules without copying BIP68 text or code. They compare
decoded signed operands on both sides of [Core's 500,000,000 threshold][threshold].
For each relative lock, Rust calculates the [last invalid height or time][sequence-locks]
in signed 64-bit arithmetic. Cases include equality, one block or second
on either side, disabled locks, coinbase inputs and reserved bits.

[Rust-bitcoin's decoders][array-decoder] at
`0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb` check fixed field widths.
The crate uses [CC0-1.0][hashes-license]. The tests remove every nonempty
suffix and append a single `a5` byte in a separate case. Both changes
must fail. The [test process](../differential/fields/src/main.rt) uses
big-endian numbers and display-order txids to check each wire direction
independently.

[basic-tx]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/transaction_tests.cpp#L378-L387
[input-loop]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/transaction_tests.cpp#L511-L517
[money-test]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/amount_tests.cpp#L14-L21
[money-limit]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/amount.h#L12-L27
[field-tests]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/transaction_tests.cpp#L1187-L1241
[cltv-rules]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0065.mediawiki#L19-L30
[relative-rules]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0068.mediawiki#L24-L53
[threshold]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/script.h#L48-L53
[sequence-locks]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/tx_verify.cpp#L23-L115
[array-decoder]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/consensus_encoding/src/decode/decoders.rs#L425-L527

## Script

[classes.txt](script/classes.txt) pairs a Bitcoin Core output type with
the exact script bytes in hex. The [Rust tests](../differential/tests/script.rs)
compare each row with Rattle. [Regtest](../tests/regtest/smoke.py) checks
the same rows with Core's `decodescript`.

Bitcoin Core at `361336edc54e2215eb48f2f0bbd8974327817145` supplies the
cases under its [MIT license](compact-size/COPYING).

- Rows 1 through 25 serialize the [Solver success and failure cases][solver-tests]
  in order. We replaced the random keys with the three compressed [public
  keys][script-keys] in order. Python's `hashlib` computed HASH160 of the
  first key for P2PKH and P2WPKH, then HASH160 and SHA-256 of the P2PKH
  script for P2SH and P2WSH. Core's `uint256::ONE` starts with `01` in
  serialized order.
- Rows 26 through 28 encode [Core's passing case][script-pass] and
  [failing case][script-fail]. The script `5f936087` adds 15 and checks
  for 16. The input `51` passes. The input `52` fails. Each script in
  isolation has output type `nonstandard`.
- Rows 29 through 34 are local variations of [Core's templates][solver].
  After OP_RETURN, OP_RESERVED and a redundant push both count as
  [pushes][push-only]. A truncated push fails. Multisig accepts a
  PUSHDATA1 public key but requires minimal signature and key counts.

The Rust tests use [rust-bitcoin's array decoder][array-decoder] for
one-, two- and four-byte lengths. An independent Rust model checks
[push encoding and instruction boundaries][script-ops]. It checks
[ScriptNum][script-num] minimality by re-encoding the signed magnitude.
The cases include [Core's number boundaries][num-tests], signed zero
and redundant sign bytes. For [Core's numeric comparisons][num-vectors],
we removed each input's push length and used the number on the other
side of NUMEQUAL as the expected value. Only `8000` is minimal in that set.
The library limits numbers to five bytes. A push larger than 520 bytes
can parse even though it exceeds the execution limit.

[solver-tests]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/script_standard_tests.cpp#L30-L224
[script-keys]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/script_tests.json#L1387
[script-pass]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/script_tests.json#L37
[script-fail]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/script_tests.json#L752
[solver]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/solver.cpp#L35-L220
[push-only]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/script.cpp#L276-L296
[script-ops]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/script.cpp#L361-L445
[script-num]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/script.h#L251-L397
[num-tests]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/scriptnum_tests.cpp#L14-L18
[num-vectors]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/script_tests.json#L584-L592

## Base58Check, Bech32 and witness programs

The [codec tests](../differential/tests/codecs.rs) compare the exact bytes
and exit status of the [Rattle process](../differential/codecs/src/main.rt)
with the following public examples.

- [Bitcoin Core's Base58Check cases](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/base58_tests.cpp#L79-L82)
  use the [MIT license](compact-size/COPYING). The valid text decodes to
  ASCII `hello world`. The invalid cases change the checksum, append
  excluded characters or insert a zero byte. The local API also rejects
  surrounding whitespace and limits payloads to 78 bytes, including any
  version bytes.
- [BIP173](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0173.mediawiki#L274-L324)
  and [BIP350](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0350.mediawiki#L153-L211)
  use BSD-2-Clause. The tests keep the original case and insert each
  separately listed nonprintable byte at the specified end. They compare
  encodings in lowercase and decode each scriptPubKey as a version opcode,
  a one-byte length and the witness program. Duplicate examples run once.
  The three BIP173 examples with nonzero versions pass generic Bech32
  decoding but fail witness decoding under BIP350. The two `tc` examples
  have valid checksums. The codec returns `tc` and the Bitcoin address
  layer rejects that prefix.

The [Rust Base58Check reference](../differential/tests/common/base58.rs)
computes the checksum with [bitcoin_hashes](https://github.com/rust-bitcoin/rust-bitcoin/tree/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/hashes)
under CC0-1.0. It divides the byte string by 58 until the quotient is zero.
The Rust witness reference groups individual bits into five-bit words.
It computes the BIP173 or BIP350 checksum independently for each generated
program length and version.

## Extended keys and seeds

The [HD tests](../differential/tests/hd.rs) check BIP32 and BIP39 at
bitcoin/bips commit `3410119719cea7e2f5703393719aa7e907b9da4c`. Each
digest below is SHA-256 over the stated bytes, stored as lowercase hex.
The tests omit requests and replies from diagnostics.

- [bip32.csv](hd/bip32.csv) covers all 17 paths in [BIP32 vectors 1
  through 4][hd-valid], licensed under BSD-2-Clause. Each row keeps
  the seed hex and public Base58Check text. The suffix `h` sets bit 31
  of the child index. The last field hashes the ASCII private encoding.
  The Rattle unit test also uses the public key at `m/0h/1` in vector 1.
- [invalid.txt](hd/invalid.txt) hashes each ASCII encoding in [BIP32
  vector 5][hd-invalid] in source order. Rust reconstructs the 16 cases
  using the vector's test scalar, point and malformed fields. The last
  case changes the final character of the first master private encoding.
  Rust verifies each digest before testing rejection. The network cases
  use vector 1's master point and the [version bytes][hd-version] for
  mainnet and the shared test networks.
- [bip39.csv](hd/bip39.csv) uses all 24 English rows from [python-mnemonic
  vectors.json][hd-english] at `b57a5ad77a981e743f4167ab2f7927a55c1e82a8`
  under the [MIT license][hd-license]. Each row keeps entropy hex, then
  hashes the UTF-8 phrase, the raw 64-byte seed and the ASCII master
  private encoding. [BIP39][hd-passphrase] specifies the passphrase
  `TREZOR`. The test also recovers the original entropy from each phrase.
- For each allowed entropy length, [BIP39's checksum rule][hd-checksum]
  applied to zero bytes gives a phrase beginning with word 0 and ending
  in word 3, 27, 39, 29 or 102 of the [English list][hd-list], counting
  from zero. The tests check an empty passphrase and NFKD `e` followed
  by U+0301. Local mutations cover bad lengths, words, checksum and
  separators. The [Rust hash oracle][hashes] supplies SHA-512 and
  HMAC-SHA512 for generated padding cases and [PBKDF2][hd-pbkdf].

[hd-valid]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0032.mediawiki#L218-L287
[hd-invalid]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0032.mediawiki#L289-L308
[hd-version]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0032.mediawiki#L129-L144
[hd-english]: https://github.com/trezor/python-mnemonic/blob/b57a5ad77a981e743f4167ab2f7927a55c1e82a8/vectors.json#L2-L147
[hd-license]: https://github.com/trezor/python-mnemonic/blob/b57a5ad77a981e743f4167ab2f7927a55c1e82a8/LICENSE
[hd-passphrase]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039.mediawiki#L128-L133
[hd-checksum]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039.mediawiki#L40-L61
[hd-list]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039/english.txt
[hd-pbkdf]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0039.mediawiki#L90-L98

## Public keys

The [Rust comparisons](../differential/tests/curve.rs) and
[Rattle tests](../crates/rattle-bitcoin/src/curve.rt) use [BIP340][curve-params]
and its [vectors][curve-csv] at bitcoin/bips commit
`3410119719cea7e2f5703393719aa7e907b9da4c` under [CC0-1.0][bip340-license].

- The generator coordinates, field prime `p` and group order `n` follow BIP340.
  The Rust test stores each coordinate as 32 big-endian bytes in hex.
  For the public keys in vectors 0 to 4 and 15, and the local cases
  `x = 1` and `x = p - 3`, Python computed `c = (x**3 + 7) % p` and
  `y = pow(c, (p + 1) // 4, p)`. We checked `y*y % p == c` and ordered
  `y` and `p - y` by parity. The x-only lift chooses the even point.
  Both signs round-trip through SEC1 compressed and uncompressed encodings.
- Vector 5 has no lift. Vector 14 has `x = p + 1`. We also pair that x with
  the even y for `x = 1` to catch an incorrect reduction. Other local
  mutations replace either coordinate with `p`, flip the low y bit,
  change a header, truncate the key or append a byte. All must fail.
- Vector 0 maps scalar 3 to the published x coordinate. We check `G + 2G`
  against it and require `-G + G` to fail. A zero tweak preserves the
  point. The scalar tests also cover `n - 1`, `n` and a carry beyond
  bit 255 in the sum modulo `n`. The adapter exchanges only public points
  and public test tweaks.

[curve-params]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340.mediawiki#L98-L122
[curve-csv]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/test-vectors.csv#L2-L17

## Bitcoin addresses

The [address tests](../differential/tests/address.rs) use all seven
`scriptPubKey` and `bip350Address` pairs in the [BIP341 wallet vectors][wallet]
under BSD-3-Clause. They start with the final output key. The test matrix
also builds five standard script templates and derives their text using
the Rust codecs and the [Bitcoin Core network parameters][params]. It
checks each source network against all four requested networks, including
shared prefixes, uppercase witness text and rejected checksums.

The [BIP notices](BIP-NOTICES) cover the vectors and the [English word
list][hd-list] in [english.rt](../crates/rattle-bitcoin/src/english.rt).
The [Trezor notice](hd/TREZOR-LICENSE) covers the English test cases.
The [hash tests](../crates/rattle-bitcoin/src/sha512.rt) use the one-
and two-block SHA-512 examples in [RFC 6234](https://www.rfc-editor.org/rfc/rfc6234)
and HMAC cases 1 and 6 in [RFC 4231](https://www.rfc-editor.org/rfc/rfc4231).

[wallet]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341/wallet-test-vectors.json
[params]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp

## Transactions

The [Rust tests](../differential/tests/transaction.rs) use six Bitcoin Core
fixtures under the [MIT license](compact-size/COPYING). Each file contains
the decoded transaction hex from the cited line. The files omit the
previous outputs, Script flags and JSON delimiters.

| File | Core source | Expected result |
|---|---|---|
| [legacy.bin](transaction/legacy.bin) | [tx_valid.json line 13][tx-valid-legacy] | 158 bytes with no witness |
| [p2wpkh.bin](transaction/p2wpkh.bin) | [tx_valid.json line 332][tx-valid-p2wpkh] | 85 stripped bytes, 195 total bytes, 450 weight units, 113 virtual bytes |
| [mixed.bin](transaction/mixed.bin) | [tx_valid.json line 351][tx-valid-mixed] | 224 stripped bytes, 337 total bytes, 1,009 weight units, 253 virtual bytes |
| [no-outputs.bin](transaction/no-outputs.bin) | [tx_invalid.json line 36][tx-no-outputs] | Decode 160 bytes. Core rejects the transaction during validation. |
| [negative.bin](transaction/negative.bin) | [tx_invalid.json line 40][tx-negative] | Reject an output of -1 satoshi |
| [above-maximum.bin](transaction/above-maximum.bin) | [tx_invalid.json line 44][tx-maximum] | Reject an output of 2,100,000,000,000,001 satoshis |

For [BIP141 transaction IDs][tx-ids], the tests remove bytes 4 and 5
and all witness stacks. The stacks start at byte 83 for P2WPKH and byte
222 for the mixed case. Each ends before the last four lock time bytes.
Offsets start at zero. The tests compare SHA-256d in internal byte order
and apply [BIP141 rounding][tx-weight]. BIP141 and [BIP144][tx-wire]
are in the public domain.

Generated cases use the pinned rust-bitcoin [CompactSize codec][rust]
and `bitcoin_hashes`. They vary input, output and witness counts, script
and item lengths, flags, truncation and trailing bytes. Two complete
transactions test the local wire limit of 4,000,000 bytes and one byte over.
The parser checks individual amounts. It leaves block weight and the sum
of all outputs to validation.

[tx-valid-legacy]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_valid.json#L13
[tx-valid-p2wpkh]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_valid.json#L332
[tx-valid-mixed]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_valid.json#L351
[tx-no-outputs]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_invalid.json#L36
[tx-negative]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_invalid.json#L40
[tx-maximum]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/tx_invalid.json#L44
[tx-ids]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0141.mediawiki#L39-L59
[tx-weight]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0141.mediawiki#L138-L146
[tx-wire]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0144.mediawiki#L21-L88

## Transaction signature hashes

[The Rust tests](../differential/tests/sighash.rs) pass decoded hex bytes to
[the Rattle binary](../differential/sighash/src/main.rt). Indices, hash types
and satoshis in the CSV files use decimal. The binary returns 32 digest bytes
in signing order.

- [legacy.csv](sighash/legacy.csv) keeps the five fields of all 500
  [Bitcoin Core rows](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/data/sighash.json#L3-L502)
  in order under Core's [MIT license](compact-size/COPYING). The test
  preserves the signed hash type's 32 bits and reverses the display hash
  to undo [GetHex](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/sighash_tests.cpp#L164-L209).
- [bip143.csv](sighash/bip143.csv) covers the 14 signature hashes in the
  [public domain BIP143 examples](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L139-L612).
  Each row uses the example's unsigned transaction, except the last row
  uses the witness transaction on line 601. Match the preimage's outpoint
  to the input index, strip the scriptCode length, and decode the amount
  and hash type as little-endian integers. Expected hashes come from lines
  187, 247, 306, 314, 364, 374, 451, 467, 483, 499, 515, 531, 583 and 605.
- [bip341.csv](sighash/bip341.csv) uses all seven `keyPathSpending` cases
  from the [BIP341 wallet vectors](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341/wallet-test-vectors.json#L224-L438)
  under the [BSD 3-Clause license](BIP-NOTICES). Each row has `rawUnsignedTx`,
  the CompactSize count and serialized `utxosSpent` in input order,
  `txinIndex`, `hashType` and `intermediary.sigHash`.

The generated cases hash explicit preimages with `bitcoin_hashes`. They
cover [Core's incomplete pushes](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/script.cpp#L361-L407),
[legacy separators](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/interpreter.cpp#L1281-L1303),
[missing SINGLE outputs](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/interpreter.cpp#L1614-L1689),
[annexes](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341.mediawiki#L91-L129)
and [tapscript extensions](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0342.mediawiki#L106-L117).

The Rattle unit test hashes input zero of a 60-byte transaction with bytes
4 and 46 set to one and all others zero. It spends a zero-satoshi output
with an empty script. Python `hashlib` gives the expected hashes below,
where `Z(n)` means n zero bytes, `H` is SHA-256, `D` is double SHA-256,
`F` is `01000000` in hex and `T` is `H("TapSighash")` over ASCII.

- Legacy uses `D(tx || F)`.
- BIP143 uses `D(Z(4) || D(Z(36)) || D(Z(4)) || Z(49) || D(Z(9)) || Z(4) || F)`.
- BIP341 uses `H(T || T || Z(10) || H(Z(36)) || H(Z(8)) || H(Z(1)) || H(Z(4)) || H(Z(9)) || Z(5))`.

## Signatures

The [Rust comparisons](../differential/tests/signatures.rs) and
[Rattle tests](../crates/rattle-bitcoin/src/curve.rt) use public test
inputs from bitcoin/bips commit `3410119719cea7e2f5703393719aa7e907b9da4c`.
The process reads keys from stdin and omits requests and replies from
failure messages.

- [bip340.csv](signatures/bip340.csv) retains columns 1 through 7 of
  [all 19 BIP340 cases][sig340] under [CC0-1.0][sig340-license].
  We removed the comments and normalized line endings to LF. All 19
  verdicts and eight signing results must match. Cases 15 through 18
  cover messages of 0, 1, 17 and 100 bytes. The Rattle test uses case 0.
- [bip143.csv](signatures/bip143.csv) uses the [public domain][sig143-pd]
  BIP143 [native P2WPKH][sig143-a], [nested P2WPKH][sig143-b],
  [native P2WSH][sig143-c], [SINGLE with ANYONECANPAY][sig143-d],
  [nested P2WSH][sig143-e] and [preselected signature][sig143-f] examples.
  The first column identifies the source line of the digest. We removed
  the sighash byte and DER headers and wrote each unsigned integer in
  32 big-endian bytes. The first 12 rows test exact [RFC6979][sig6979]
  signatures with low S. The last row tests verification of a valid
  high-S signature with no published signing key. [Core][sigcore]
  accepts both forms before policy checks. The Rattle test uses row 1.
- Local mutations append a byte to a Schnorr message or flip a bit in
  a digest or signature. Boundary cases replace ECDSA scalars and signing
  inputs with zero, the curve order or 32 bytes of `ff`. Other cases
  truncate inputs or append an extra byte to a fixed-size request.

[sig340]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340/test-vectors.csv#L1-L20
[sig340-license]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340.mediawiki#L286-L291
[sig143-pd]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L633-L635
[sig143-a]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L157-L188
[sig143-b]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L217-L248
[sig143-c]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L306-L317
[sig143-d]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L364-L377
[sig143-e]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L451-L534
[sig143-f]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L583-L585
[sig6979]: https://www.rfc-editor.org/rfc/rfc6979.html#section-3.2
[sigcore]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/pubkey.cpp#L283-L297

## Taproot commitments

[Key tweaks](taproot/keys.csv) and [script paths](taproot/paths.csv)
come from the [BIP341 wallet vectors][taproot-wallet] at bitcoin/bips
commit `3410119719cea7e2f5703393719aa7e907b9da4c` under
[BSD-3-Clause](BIP-NOTICES). The seven key rows retain the internal key,
Merkle root, tweak and output key in wire order. A blank root means no
script tree. For each of the twelve leaves, its ID indexes the leaf hash
and control block arrays. The path rows keep the output key, decimal leaf
version, script, hash and control block. All byte fields use hex.

The [Rust tests](../differential/tests/taproot.rs) use rust-bitcoin for
CompactSize and SHA-256. They check lexicographic ordering, equal siblings,
script length boundaries and [BIP341 control blocks][taproot-validation].
Changes to parity, version, internal key, path, script, output key or
control block alignment must fail.

For the depth tests, Python computed the tagged hashes with `hashlib` and
used affine point addition with [BIP340 parameters][curve-params] and the
[BIP341 tweak rules][taproot-tweaks]. Both paths start with internal point
`G`, version `0xc0` and script `51`. Sibling `i` repeats byte `i` 32 times,
starting at zero. The output keys commit to 128 and 129 siblings respectively.
Only the first depth is valid. The same calculation supplied the compressed
public outputs for the [Rattle tests](../crates/rattle-bitcoin/src/taproot.rt)
with internal points `G` and `6G`. These cover even and odd y, an absent
root and a root of 32 zero bytes.

[taproot-wallet]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341/wallet-test-vectors.json#L3-L223
[taproot-validation]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341.mediawiki#L61-L80
[taproot-tweaks]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341.mediawiki#L175-L200

## Strict DER

[core.txt](der/core.txt) records the result of the pinned
[Bitcoin Core signature encoding check][der-core] and the input hex.
A dash denotes empty input. We extracted the unmodified function into a
C++ program and called it on 286 distinct byte strings. It accepted 158
and rejected 128. These synthetic inputs include the trailing hash type.

- Start with two zero integers and with two sign-padded 32-byte integers.
  Truncate at every byte, flip bit 0 or 7 of each byte, or append a zero.
- Pair the integer 1 with an empty, negative, padded or oversized integer
  in each position. Vary the final hash type independently.
- [The Rust tests](../differential/tests/der.rs) separately check the
  [empty Script exception][der-empty], conversion to two 32-byte words,
  and every possible number of leading zeros. For each [BIP143 public
  signature](signatures/bip143.csv), wrap the compact integers in DER and
  use an explicit matching hash type byte with the published digest.
  Changing the digest or the expected byte must fail.

[BIP66][der-bip] specifies structural validity. The curve layer checks
scalar values. The project implements the codec directly from the rules.
The [Core license](compact-size/COPYING) covers the reference source.

[der-core]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/interpreter.cpp#L118-L177
[der-empty]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/interpreter.cpp#L211-L223
[der-bip]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0066.mediawiki

## Signed regtest spends

[The spend test](../tests/regtest/spends.py) gives Bitcoin Core 32.2 the
compressed [BIP340 generator][spend-g]. Prefix the x coordinate with
`02` because the y coordinate is even. BIP340 uses BSD-2-Clause.
Core mines a separate coinbase for each of `pkh(G)`, `wpkh(G)` and
`tr(G)` on a fresh offline chain. It mines 100 more blocks for
[coinbase maturity][spend-maturity].

[The Rattle binary](../differential/spend/src/main.rt) receives only the
case and the display-order transaction ID. It spends output zero using
public test scalar 1. Each payment returns the 50 BTC subsidy to the same
script less 1,000 sat. The ECDSA spends use `SIGHASH_ALL` and the
[public domain BIP143 scriptCode][spend-wpkh] for P2WPKH. The
[BIP341 key path][spend-tr] uses no script tree, zero auxiliary bytes
and `SIGHASH_DEFAULT`. BIP341 uses [BSD-3-Clause](BIP-NOTICES).

Core must decode the payment, accept the original and reject the spend
after the test flips the low bit of `s`. The test uses
`testmempoolaccept` and checks that the mempool stays empty.
[Core's signature checks][spend-checks] use the [MIT license](compact-size/COPYING).

[spend-g]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0340.mediawiki#L103
[spend-maturity]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/tx_verify.cpp#L181-L191
[spend-wpkh]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L50
[spend-tr]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341.mediawiki#L250-L262
[spend-checks]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/script/interpreter.cpp#L1710-L1760

## Blocks

[blocks.csv](blocks/blocks.csv) contains 13 public blocks in wire order,
encoded as hex. The hash column uses display order. Each block must pass
proof of work for its network and commitment checks at the listed SegWit
state. Both mainnet blocks predate activation. Testnet3 activates at
[height 834,624][blocks-activation].

- For mainnet genesis, serialize [Core's coinbase][blocks-coinbase] with
  a 5,000,000,000 satoshi output. Use its transaction ID as the Merkle
  root and [Core's mainnet header fields and expected hashes][blocks-genesis].
  The block is 285 bytes. The [MIT notice](compact-size/COPYING) applies.
- The next ten rows retain the block hashes and bytes of all
  [BIP158 testnet3 cases][blocks-bip158] in source order under
  [CC0-1.0][blocks-bip158-license]. The filter fields are unused.
- The final two rows use rust-bitcoin's [CC0-1.0 fixtures][blocks-rust-license].
  Keep the hex of the [nine-transaction mainnet block][blocks-nine] and
  [its published hash][blocks-nine-hash]. Hex-encode the [15-transaction
  testnet3 block][blocks-fifteen] and take the hash from its filename.
  [The upstream test][blocks-fifteen-weight] gives 4,283 stripped bytes
  and 17,168 weight units.

The transaction offsets count bytes from zero at the start of the block.
Each number is an exclusive transaction end. For witness transactions,
`start:end` also records the first witness stack byte. A separate Python
parser read the counts and lengths to locate these boundaries.

[The Rust tests](../differential/tests/blocks.rs) omit the marker, flag
and stacks up to the four lock time bytes for stripped serialization.
They use `bitcoin_hashes` for SHA-256d, [Core's Merkle rules][blocks-roots]
and a zero coinbase witness leaf. Generated cases exercise
[duplicate subtrees][blocks-roots], [coinbase placement][blocks-position],
[public domain BIP141 commitments][blocks-witness] and the
[highest matching output index][blocks-index]. The local wire limit is
4,000,000 bytes. A legacy block at that limit decodes and
[weighs 16,000,000 units][blocks-weight].

[blocks-activation]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp#L238-L254
[blocks-coinbase]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp#L37-L74
[blocks-genesis]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp#L158-L161
[blocks-bip158]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0158/testnet-19.json#L3-L12
[blocks-bip158-license]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0158.mediawiki#L429-L439
[blocks-rust-license]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/LICENSE
[blocks-nine]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/p2p/tests/data/block_13b8a.hex
[blocks-nine-hash]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/p2p/tests/merkle_tree.rs#L8-L15
[blocks-fifteen]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/bitcoin/tests/data/testnet_block_000000000000045e0b1660b6445b5e5c5ab63c9a4f956be7e1e69be04fa4497b.raw
[blocks-fifteen-weight]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/bitcoin/tests/block.rs#L20-L67
[blocks-roots]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/merkle.cpp#L16-L99
[blocks-position]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/validation.cpp#L3954-L3968
[blocks-witness]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0141.mediawiki#L39-L80
[blocks-index]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/validation.h#L154-L172
[blocks-weight]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/validation.h#L143-L146

### Headers

The header tests reuse the SHA-256d row in [digests.csv](hashes/digests.csv).
Bitcoin Core's [mainnet genesis constants](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp#L158-L161)
and [header field order](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/primitives/block.h#L20-L40)
are under the [MIT license](compact-size/COPYING). The test reads the
Merkle root and digest in internal order and each integer in little-endian
order. Replacing the last four bytes with zeros gives the internal SHA-256d
digest `bf483998a9b44cbf5a113973e34da96b5cf3c7757d75ac3bd7c6b30af5a7c12b`
with Python's `hashlib`. Its little-endian value exceeds the genesis target.
The length checks use zero bytes. A local 80-byte case sets every byte to
`ff` except byte 4, the first byte of the previous block hash, set to `01`.
It checks the hash order, all 32 version bits and an invalid target.

### Compact proof-of-work targets

The [Core compact vectors](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/arith_uint256_tests.cpp#L415-L541)
supply the input words and magnitudes in `core_setcompact` and
`core_setcompact_examples`. The tests reverse Core's hexadecimal byte order
for `Target::to_le_bytes` and reject zero, negative and overflowing magnitudes
under [DeriveTarget](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/pow.cpp#L146-L171).
The [chain parameters](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/kernel/chainparams.cpp)
supply each network's full limit and genesis compact word. These sources use
the [MIT license](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/COPYING).

`differential/tests/pow.rs` independently places the three coefficient digits
in big-endian order. It generates exponent, sign, overflow, network and
comparison cases and sends the target word and hash in little-endian order.

### Witness commitments

The commitment unit tests use synthetic transactions following the
[Bitcoin Core Merkle rules](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/consensus/merkle.cpp#L49-L97)
and [witness checks](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/validation.cpp#L3872-L3922)
under the [MIT license](compact-size/COPYING).
[Public domain BIP141](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0141.mediawiki#commitment-structure)
defines the commitment format. Python's `hashlib` computed each SHA-256d
from the wire bytes. Transactions use version 1, a zero previous hash,
scriptSig `0101`, final sequence, zero-value outputs and lock time zero.
The coinbase input uses index `ffffffff`. The witness tree replaces its
leaf with 32 zero bytes. Reserved values repeat `00` or `42` 32 times.
The tests vary the input index, output scripts and witness stack explicitly.

## PSBT maps and versions

[bips.csv](psbt/bips.csv) preserves all 95 Base64 strings in the
[BIP174][psbt174] and [BIP370][psbt370] test sections at bitcoin/bips
commit `3410119719cea7e2f5703393719aa7e907b9da4c`. Both BIPs use
[BSD-2-Clause](BIP-NOTICES). The first two columns identify the BIP
and the source line of each string. Python checked each string against
the preceding hex bytes.

The 44 `invalid` rows must fail. For accepted rows, a separate Python
reader took the input and output counts from the v0 unsigned transaction
or the v2 global fields. It checked that all maps consumed the file.
The 24 `valid` rows and 27 examples for other roles must round-trip
byte for byte. The four `signer` rows fail later spend checks.
The 13 `workflow` rows cover intermediate and final PSBTs. The ten
`locktime` rows include one that has no common lock time. These tests
only check parsing and serialization.

[The Rust tests](../differential/tests/psbt.rs) use rust-bitcoin's
[CompactSize codecs][psbt-compact] as a numeric oracle only. The Rust
test reads the map framing independently.
[BIP174][psbt-keys] defines key types and proprietary subtypes as
minimally encoded integers. Both versions test `33554432`, `33554433`
and `u64::MAX` in every map scope. The 33,554,432-byte length limit
applies to byte lengths of keys, values and proprietary identifier strings. Other cases change map counts,
duplicate full keys, truncate fields or alter [Base64 padding][psbt-base64].
The [input preimage tests][psbt-preimage] reuse the first row for each
of the four hash functions in [digests.csv](hashes/digests.csv).

[psbt174]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0174.mediawiki#L614-L858
[psbt370]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0370.mediawiki#L302-L507
[psbt-compact]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/consensus_encoding/src/compact_size.rs
[psbt-keys]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0174.mediawiki#L361-L379
[psbt-base64]: https://www.rfc-editor.org/rfc/rfc4648.html#section-3
[psbt-preimage]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0174.mediawiki#L241-L279

## Base64

[BIP174](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0174.mediawiki#encoding)
uses [RFC 4648 §4](https://www.rfc-editor.org/rfc/rfc4648.html#section-4) for PSBT text.
The codec requires standard padding, zero unused bits and no whitespace.
The [Bitcoin Core file size limit](https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/psbt.h#L94)
of 100,000,000 bytes needs at most 133,333,336 Base64 characters.

The tests in `crates/rattle-psbt/src/base64.rt` use the seven Base64 pairs in
[RFC 4648 §10](https://www.rfc-editor.org/rfc/rfc4648.html#section-10), October 2006.
[Section 15](https://www.rfc-editor.org/rfc/rfc4648.html#section-15) gives the copying terms.
The binary examples cover the two punctuation symbols and the BIP174 magic bytes.
Python's standard `base64.b64encode` supplied the expected strings for those examples.

The AnTT contracts specify the exact encoding, the input limits and the relationship
between the two lengths. Decoder rejection and round trips are tested.

## PSBT Creator and Updater

[bip371.csv](psbt/bip371.csv) contains all 17 Base64 strings from
[BIP371][psbt371] at bitcoin/bips commit
`3410119719cea7e2f5703393719aa7e907b9da4c` under
[BSD-2-Clause](BIP-NOTICES). Each row gives the source line and verdict.
Python checked the decoded bytes against the adjacent hex. The comparison
ignored a stray `<` before the hex on lines 173, 177 and 181.
Six PSBTs must round-trip as binary and Base64. Eleven must fail.

[The Rust tests](../differential/tests/psbt_update.rs) rebuild the four
unsigned BIP371 examples and [BIP174][psbt174] lines 775, 798 and 803.
They start with the unsigned transaction and add each field in the
published order. The two signed BIP371 examples only test the codec.
For [BIP370][psbt370] line 406, the tests reconstruct the transaction
with a final sequence and zero lock time. They add an explicit zero
fallback lock time after the transaction version in the expected PSBT.
Setting the sequence on line 410 to `0xfffffffe` must yield line 414.

The generated cases use rust-bitcoin's [CompactSize codecs][psbt-compact]
and [SHA-256d][psbt-sha256d]. They independently hash a previous
transaction with and without witness data. Only the stripped digest in
wire order can identify its outputs. Both versions reject out-of-range
indices and conflicting UTXO amounts or scripts at import and update.
The derivation tests use the first internal key in the
[BIP341 wallet vectors](taproot/keys.csv) and the internal key from
BIP371 line 216. They check exact path bytes and leaf hash order.

[psbt371]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0371.mediawiki#L163-L236
[psbt-sha256d]: https://github.com/rust-bitcoin/rust-bitcoin/blob/0cfc7908ff7c7c58e9c61c008c09cb2aeedb82cb/hashes/src/sha256d/mod.rs

## PSBT signatures and combination

[The signing tests](../differential/tests/psbt_sign.rs) use the existing
[BIP174 examples][psbt174]. The four public test scalars are the
Base58Check payloads on lines 806, 807, 814 and 815 after removing the
testnet prefix and compressed-key suffix. Python verified both markers
and the double SHA-256 checksums. The tests compare each signer's
signatures and all map entries against lines 811 and 819 in both layouts.
Lines 824, 845 and 858 give three combined results. Compare each map by
full key, then require both argument orders to produce identical bytes.
[BIP370][psbt370] lines 466 through 507 supply all ten lock time cases.

[bip341.csv](psbt/bip341.csv) takes the input index, hash type, public
test scalar, internal key, optional root and complete expected key-path
signature from all seven [BIP341 wallet spends][psbt341]. The transaction
and previous outputs come from [the matching digest rows](sighash/bip341.csv).
Both versions use zero auxiliary bytes. The expected signatures include
the sighash byte except for DEFAULT. [BIP341 uses BSD-3-Clause](BIP-NOTICES).

[psbt341]: https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0341/wallet-test-vectors.json#L224

## PSBT finalization and extraction

[BIP174][psbt174] lines 824 and 829 give the combined and final packets.
[bip174.tx.hex](psbt/bip174.tx.hex) is the 628-byte network transaction
on line 833. [The native Rust tests](../differential/tests/psbt_extract.rs)
exchange both v0 and v2 encodings and compare the extracted bytes.
For [BIP370][psbt370] lines 488 and 498, the tests add two synthetic
1,000,000,000 sat P2WPKH prevouts for the public BIP174 line 806 test key.
Rust signs with SIGHASH_ALL and sequences 0xfffffffe and 0xfffffffd.
The resolved lock times are height 10,000 and timestamp 1,657,048,460.
Each map also carries an unknown key and a proprietary key.

[The nested P2WPKH test](../crates/rattle-psbt/src/resolve.rt) wraps the
[BIP143 example](https://github.com/bitcoin/bips/blob/3410119719cea7e2f5703393719aa7e907b9da4c/bip-0143.mediawiki#L206-L250)
as a v0 packet. It checks the published signed transaction and changes
the 10 BTC prevout by one satoshi.

[bip371-final.csv](psbt/bip371-final.csv) records the line number and
transaction hex returned by Bitcoin Core 32.2 `finalizepsbt` for each
signed [BIP371][psbt371] example. Run the RPC with the Base64 on lines
220 and 236. The first spends by key. The second uses a single CHECKSIG
leaf. [The tests](../differential/tests/psbt_final.rs) take the witness
directly from each transaction and compare the full final packet.
See [BIP notices](BIP-NOTICES) for the source licenses.
