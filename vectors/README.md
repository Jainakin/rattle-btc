# Test vectors

Keep each set with its source URL, full commit, license and any required
notices. Record the original test or line range, exact bytes, expected result
and any transformation. Use public fixtures. Derive expectations from the
cited reference independently of the implementation under test.

## CompactSize smoke cases

[Bitcoin Core 32.2](https://github.com/bitcoin/bitcoin/tree/361336edc54e2215eb48f2f0bbd8974327817145)
at `361336edc54e2215eb48f2f0bbd8974327817145` supplies the
[serialization tests][tests] and [single-byte rule][write]. The
[MIT notice](compact-size/COPYING) is a copy of [Core's COPYING][license]
for this set. The [project license](../LICENSE) applies to new project code.

The [differential test](../differential/tests/compact_size.rs) reads raw
bytes with no text encoding or newline. It compares the entire Rattle
stdout stream for 253 with the fixture and checks both directions against
rust-bitcoin. The remaining cases exercise the Rust oracle.

| Input | Hex bytes | Expected result | Source |
|---|---|---|---|
| [252](compact-size/252.bin) | `fc` | Decode as 252 | Apply `WriteCompactSize` below 253 |
| [253](compact-size/253.bin) | `fd fd 00` | Decode as 253 | Core lines 223–226 |
| [Overlong 252](compact-size/noncanonical-252.bin) | `fd fc 00` | Reject | Core lines 219–221 |
| Truncated 253 | `fd fd` | Reject | Remove the last byte of the 253 fixture |
| Trailing byte | `fd fd 00 00` | Reject | Append zero to the 253 fixture |

The last two cases are local mutations. The Rust whole-slice decoder
requires exactly one value. Core's stream reader can leave bytes for the
next field.

[tests]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/serialize_tests.cpp#L219-L226
[write]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/serialize.h#L301-L312
[license]: https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/COPYING
