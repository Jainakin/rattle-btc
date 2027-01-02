"""Compare watched outputs with Core before and after a regtest coinbase spend."""

from decimal import Decimal
import json
from struct import pack
import subprocess
import sys

import smoke


COIN = 100_000_000
IMMATURE, TRUSTED, UNTRUSTED, CONFIRMED = range(4)


def internal(display):
    return bytes.fromhex(display)[::-1]


def block_id(block):
    return pack("<I", block["height"]) + internal(block["hash"])


def anchor(txid, block):
    return b"\x01" + txid + block_id(block) + pack("<Q", block["time"])


def check(rpc, binary):
    def call(*args):
        # bitcoin-cli prints nothing for a null gettxout result.
        return json.loads(rpc(*args).strip() or b"null", parse_float=Decimal)

    def amount(txid, index, depth):
        coin = call("gettxout", txid, str(index))
        if not coin or coin["confirmations"] != depth:
            raise RuntimeError(f"expected {txid}:{index} at depth {depth}, got {coin}")
        return int(coin["value"] * COIN)

    genesis = call("getblockheader", rpc("getblockhash", "0").decode().strip())
    request = bytearray(b"U" + internal(genesis["hash"]))
    snapshots = []

    def connect(*blocks):
        request.extend(pack("<BI", 3, len(blocks)) + b"".join(block_id(b) for b in blocks))

    def insert(raw):
        request.extend(pack("<BI", 0, len(raw)) + raw)

    def expect(label, *rows):
        request.extend(pack("<BI", 4, len(rows)))
        reply = bytearray(pack("<I", len(rows)))
        unspent = []
        balance = [0] * 4
        for point, trusted, value, category, spender in rows:
            request.extend(point + bytes([trusted]))
            reply.extend(point + pack("<QBB", value, category, bool(spender)) + spender)
            if not spender:
                unspent.append(point)
                balance[category] += value
        reply.extend(pack("<I", len(unspent)) + b"".join(unspent) + pack("<4Q", *balance))
        snapshots.append((label, reply))

    # OP_1 satisfies the public P2SH redeem script from smoke.py without a key.
    redeem = "5f936087"
    address = call("decodescript", redeem)["p2sh"]
    blocks = call("generatetoaddress", "99", address)
    funding = call("getblock", blocks[0], "2")
    tip = call("getblockheader", blocks[-1])
    coinbase = funding["tx"][0]
    coin_id = internal(coinbase["txid"])
    source = coin_id + bytes(4)
    insert(bytes.fromhex(coinbase["hex"]))
    request.extend(anchor(coin_id, funding))
    connect(genesis, funding, tip)

    # One 47-byte input and two 32-byte outputs. Pay 1 sat/vB.
    value = amount(coinbase["txid"], 0, 99)
    script = bytes.fromhex(coinbase["vout"][0]["scriptPubKey"]["hex"])
    fee = 121
    payment = 1_000_000
    raw = (pack("<IB", 2, 1) + source + bytes.fromhex(f"065104{redeem}ffffffff02")
           + pack("<QB", payment, len(script)) + script
           + pack("<QB", value - payment - fee, len(script)) + script + bytes(4))
    trial = json.dumps([raw.hex()])
    (early,) = call("testmempoolaccept", trial)
    if early["allowed"] or early["reject-reason"] != "bad-txns-premature-spend-of-coinbase":
        raise RuntimeError(f"unexpected spend result at 99 confirmations: {early}")
    expect("immature", (source, False, value, IMMATURE, b""))

    (parent_hash,) = call("generatetodescriptor", "1", "raw(51)")
    parent = call("getblockheader", parent_hash)
    connect(tip, parent)
    (valid,) = call("testmempoolaccept", trial)
    if (not valid["allowed"] or valid["vsize"] != len(raw) or valid["fees"]["base"] * COIN != fee
            or amount(coinbase["txid"], 0, 100) != value):
        raise RuntimeError(f"unexpected spend result at 100 confirmations: {valid}")
    expect("mature", (source, False, value, CONFIRMED, b""))

    txid = rpc("sendrawtransaction", raw.hex()).decode().strip()
    if txid != valid["txid"]:
        raise RuntimeError("Core returned different txids for the tested and submitted spend")
    spend_id = internal(txid)
    insert(raw)
    request.extend(b"\x02" + spend_id + pack("<Q", call("getmempoolentry", txid)["time"]))

    def spent(label, depth):
        if call("gettxout", coinbase["txid"], "0") is not None:
            raise RuntimeError(f"{label} left the coinbase unspent in Core")
        if depth == 0 and bytes.fromhex(rpc("getrawtransaction", txid).decode()) != raw:
            raise RuntimeError(f"unexpected mempool transaction at {label}")
        # The caller trusts only change. Check non-index order in both lists.
        change = amount(txid, 1, depth)
        paid = amount(txid, 0, depth)
        expect(label,
               (source, False, value, CONFIRMED, spend_id),
               (spend_id + pack("<I", 1), True, change, CONFIRMED if depth else TRUSTED, b""),
               (spend_id + bytes(4), False, paid, CONFIRMED if depth else UNTRUSTED, b""))

    spent("pending", 0)
    first, second = call("generatetodescriptor", "2", "raw(51)")
    confirmed = call("getblockheader", first)
    end = call("getblockheader", second)
    request.extend(anchor(spend_id, confirmed))
    connect(parent, confirmed, end)
    spent("confirmed", 2)

    # Exclude the returning mempool spend from the competing block.
    rpc("invalidateblock", first)
    replacement = call("generateblock", "raw(52)", "[]")
    connect(parent, call("getblockheader", replacement["hash"]))
    spent("disconnected", 0)
    rpc("reconsiderblock", first)
    if rpc("getbestblockhash").decode().strip() != second:
        raise RuntimeError("Core failed to restore the original spend branch")
    connect(parent, confirmed, end)
    spent("reconsidered", 2)

    reply = subprocess.check_output([binary], input=request, timeout=30)
    for label, expected in snapshots:
        if not reply.startswith(expected):
            raise RuntimeError(f"UTXO view disagreed with Core at {label}")
        reply = reply[len(expected):]
    if reply:
        raise RuntimeError("unexpected bytes after the final UTXO snapshot")
    print(f"UTXO tracking matched {len(snapshots)} regtest snapshots across maturity, spend and reorg")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
