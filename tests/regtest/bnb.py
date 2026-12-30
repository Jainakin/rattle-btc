"""Check a changeless selection against Bitcoin Core without broadcasting."""

from decimal import Decimal
import json
import struct
import subprocess
import sys

import smoke


COIN = 100_000_000
SUBSIDY = 50 * COIN
RATE = 2_500  # sat/kvB
BUDGET = 32


def check(rpc, binary):
    def call(*args):
        return json.loads(rpc(*args), parse_float=Decimal)

    # OP_1 satisfies the same public 15 ADD 16 EQUAL script as smoke.py.
    redeem = "5f936087"
    address = call("decodescript", redeem)["p2sh"]
    blocks = call("generatetoaddress", "103", address)
    coins = [call("getblock", block, "2")["tx"][0] for block in blocks[:3]]
    points = [bytes.fromhex(tx["txid"])[::-1] + bytes(4) for tx in coins]
    script = coins[0]["vout"][0]["scriptPubKey"]["hex"]

    # Two 47-byte inputs and one P2SH output cost 340 sat. Leave 10 sat excess.
    payment = 2 * SUBSIDY - 350
    header = b"B" + struct.pack(">9Q", RATE, 1_000, 23, 6, 0, BUDGET, 1, payment, 23)
    for candidates in (points, points[::-1]):
        request = header + b"".join(p + struct.pack(">3Q", SUBSIDY, 6, 0) for p in candidates)
        reply = subprocess.check_output([binary], input=request, timeout=30)
        visited, complete, total, weight, fee, minimum, cost, i, j = struct.unpack(">9Q", reply)
        selected = [candidates[i], candidates[j]]
        if not 0 < visited <= BUDGET or complete != 1 or selected != sorted(points)[:2]:
            raise RuntimeError(f"expected a complete search selecting the lowest wire outpoints, got {i}, {j}")
        # A 32-byte output at 2.5 sat/vB plus a 47-byte future input at 1 sat/vB.
        if cost != 127:
            raise RuntimeError(f"expected a 127 sat change cost, got {cost}")

        inputs = "".join(f"{p.hex()}065104{redeem}ffffffff" for p in selected)
        value = payment.to_bytes(8, "little").hex()
        raw = f"0200000002{inputs}01{value}17{script}00000000"
        decoded = call("decoderawtransaction", raw)
        (result,) = call("testmempoolaccept", json.dumps([raw]))
        if (result["allowed"] is not True or result["vsize"] != decoded["vsize"]
                or weight != decoded["weight"] or minimum != (decoded["vsize"] * RATE + 999) // 1000
                or fee != result["fees"]["base"] * COIN or total != payment + fee):
            raise RuntimeError(f"Core disagrees with selection {reply.hex()}: {result}")

    if call("getrawmempool"):
        raise RuntimeError("expected the regtest mempool to stay empty")
    print("Core accepted the same changeless two-input spend for both candidate orders")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
