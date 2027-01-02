"""Compare LocalChain snapshots with headers from an isolated Core regtest node."""

from dataclasses import dataclass
import subprocess
import sys

import smoke


def u32(value):
    return value.to_bytes(4, "little")


@dataclass(frozen=True)
class Block:
    height: int
    hash: str
    header: bytes

    def block_id(self):
        return u32(self.height) + bytes.fromhex(self.hash)[::-1]

    def apply_header(self, connected_to=None):
        payload = u32(self.height) + self.header
        if connected_to is None:
            return b"\x01" + payload
        return b"\x02" + payload + connected_to.block_id()


def check(rpc, binary):
    def block(height):
        block_hash = rpc("getblockhash", str(height)).decode().strip()
        header = rpc("getblockheader", block_hash, "false").decode()
        return Block(height, block_hash, bytes.fromhex(header))

    # smoke.main has already mined the first two blocks.
    rpc("generatetodescriptor", "2", "raw(51)")
    genesis, one, two, three, four = map(block, range(5))
    request = bytearray(b"C" + bytes.fromhex(genesis.hash)[::-1])
    snapshots = []

    def expect(command, *blocks, accepted=True, ids_only=()):
        request.extend(command)
        state = bytes([accepted]) + u32(len(blocks))
        for item in blocks:
            state += item.block_id() + (b"\x00" if item in ids_only else b"\x01" + item.header)
        snapshots.append(state)

    expect(genesis.apply_header(), genesis)
    expect(one.apply_header(), genesis, one)
    expect(four.apply_header(), genesis, one, accepted=False)
    expect(four.apply_header(one), genesis, one, three, four, ids_only=(three,))
    expect(three.apply_header(), genesis, one, two, three, four, ids_only=(two,))
    expect(two.apply_header(), genesis, one, two, three, four)
    expect(two.apply_header(), genesis, one, two, three, four)

    # Change the mining script so the new block differs even within the same second.
    rpc("invalidateblock", three.hash)
    rpc("generatetodescriptor", "1", "raw(52)")
    replacement = block(3)
    if replacement == three:
        raise RuntimeError("expected a competing regtest block at height 3")
    expect(four.apply_header(replacement), genesis, one, two, three, four, accepted=False)
    expect(replacement.apply_header(), genesis, one, two, replacement)
    expect(four.apply_header(), genesis, one, two, replacement, accepted=False)

    rpc("reconsiderblock", three.hash)
    if block(4) != four:
        raise RuntimeError("Core failed to restore the longer branch")
    update = b"\x00" + u32(3) + two.block_id() + three.block_id() + four.block_id()
    expect(update, genesis, one, two, three, four, ids_only=(three, four))
    expect(four.apply_header(), genesis, one, two, three, four, ids_only=(three,))
    expect(three.apply_header(), genesis, one, two, three, four)
    expect(update, genesis, one, two, three, four)

    reply = subprocess.check_output([binary], input=request, timeout=30)
    for step, expected in enumerate(snapshots, 1):
        if not reply.startswith(expected):
            raise RuntimeError(f"LocalChain disagreed with Core headers at step {step}")
        reply = reply[len(expected):]
    if reply:
        raise RuntimeError("unexpected bytes after the final LocalChain snapshot")
    print(f"LocalChain matched {len(snapshots)} snapshots across two regtest branches")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
