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
