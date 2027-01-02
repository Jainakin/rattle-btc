"""Compare a block-only journal with Core across a spend, rollback and fork switch."""

from decimal import Decimal
import json
from struct import pack
import subprocess
import sys

import smoke
from chain import Block, u32
from utxo import COIN, CONFIRMED, internal


def outpoint(txid):
    return internal(txid) + u32(0)


def check(rpc, binary):
    def call(*args):
        return json.loads(rpc(*args).strip() or b"null", parse_float=Decimal)

    def block_hash(height):
        return rpc("getblockhash", str(height)).decode().strip()

    genesis = block_hash(0)
    request = bytearray(b"R" + internal(genesis) + b"\x03")
    expected = []
    chain = [Block(0, genesis, b"")]

    def connect(block, *transactions):
        header = bytes.fromhex(rpc("getblockheader", block, "false").decode())
        request.extend(b"\x04" + u32(len(chain)) + header + u32(len(transactions)))
        for raw in transactions:
            request.extend(u32(len(raw)) + raw)
        expected.append((f"apply {block}", b"\x01"))
        chain.append(Block(len(chain), block, header))

    def rollback():
        tip = chain.pop()
        request.extend(b"\x05" + tip.block_id())
        expected.append((f"rollback {tip.hash}", b"\x01"))

    # smoke.main already mined heights 1 and 2. Track only one P2SH coinbase.
    connect(block_hash(1))
    connect(block_hash(2))
    redeem = "5f936087"
    address = call("decodescript", redeem)["p2sh"]
    blocks = call("generatetoaddress", "100", address)
    funding = call("getblock", blocks[0], "2")["tx"][0]
    connect(blocks[0], bytes.fromhex(funding["hex"]))
    for block in blocks[1:]:
        connect(block)

    source = funding["txid"]
    value = int(funding["vout"][0]["value"] * COIN)
    script = bytes.fromhex(funding["vout"][0]["scriptPubKey"]["hex"])

    def spend(rate):
        # OP_1 satisfies the redeem script. Signal RBF on this 89 vB spend.
        fee = 89 * rate
        raw = (pack("<IB", 2, 1) + outpoint(source)
               + bytes.fromhex(f"065104{redeem}fdffffff01")
               + pack("<QB", value - fee, len(script)) + script + bytes(4))
        return call("decoderawtransaction", raw.hex())["txid"], raw

    original, first_raw = spend(1)
    replacement, other_raw = spend(2)
    watched = (source, original, replacement)

    def mine(txid, raw):
        if rpc("sendrawtransaction", raw.hex()).decode().strip() != txid:
            raise RuntimeError("Core returned an unexpected spend txid")
        (block,) = call("generatetodescriptor", "1", "raw(51)")
        if txid not in call("getblock", block)["tx"]:
            raise RuntimeError(f"Core did not mine {txid}")
        connect(block, raw)
        return block

    def snapshot(label, live, depth):
        coins = {txid: call("gettxout", txid, "0", "false") for txid in watched}
        if [txid for txid, coin in coins.items() if coin] != [live]:
            raise RuntimeError(f"unexpected Core unspents at {label}: {coins}")
        coin = coins[live]
        if coin["bestblock"] != chain[-1].hash or coin["confirmations"] != depth:
            raise RuntimeError(f"unexpected Core tip or depth at {label}: {coin}")

        request.extend(b"\x06" + u32(len(watched)))
        for txid in watched:
            request.extend(outpoint(txid) + b"\x00")
        checkpoints = u32(len(chain)) + b"".join(b.block_id() for b in chain)
        expected.append((f"{label} checkpoints", checkpoints))
        ids = [internal(source)] if live == source else [internal(source), internal(live)]
        expected.append((f"{label} canonical order", u32(len(ids)) + b"".join(ids)))

        amount = int(coin["value"] * COIN)
        point = outpoint(live)
        outputs = u32(len(ids))
        if live != source:
            outputs += outpoint(source) + pack("<QBB", value, CONFIRMED, 1) + internal(live)
        outputs += point + pack("<QBB", amount, CONFIRMED, 0)
        expected.append((f"{label} outputs", outputs))
        expected.append((f"{label} unspent", u32(1) + point))
        expected.append((f"{label} balance", pack("<4Q", 0, 0, 0, amount)))

    snapshot("mature", source, 100)
    first = mine(original, first_raw)
    (second,) = call("generatetodescriptor", "1", "raw(51)")
    connect(second)
    snapshot("spent", original, 2)

    rpc("invalidateblock", first)
    rollback()
    rollback()
    if call("getrawmempool") != [original] or call("gettxout", source, "0", "true") is not None:
        raise RuntimeError("expected the disconnected spend to consume the coinbase in the mempool")
    snapshot("restored", source, 100)

    mine(replacement, other_raw)
    snapshot("replacement", replacement, 1)
    rpc("reconsiderblock", first)
    rollback()
    connect(first, first_raw)
    connect(second)
    snapshot("reconsidered", original, 2)

    reply = subprocess.check_output([binary], input=request, timeout=30)
    for label, data in expected:
        if not reply.startswith(data):
            raise RuntimeError(f"reorg disagreed with Core at {label}")
        reply = reply[len(data):]
    if reply:
        raise RuntimeError("unexpected bytes after reorg snapshots")
    print("Reorg matched Core across spend, rollback, conflicting spend and reconsideration")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
