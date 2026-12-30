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
