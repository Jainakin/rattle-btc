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
