"""Check seeded selections and the change boundary on isolated Core regtest."""

from decimal import Decimal
import json
import struct
import subprocess
import sys

import smoke


COIN = 100_000_000
SUBSIDY = 50 * COIN
RATE = 2_500  # sat/kvB
DUST_RELAY = 3_000  # sat/kvB
HEADER = struct.Struct(">7Q")


def check(rpc, binary):
    def call(*args):
        return json.loads(rpc(*args), parse_float=Decimal)

    # Spend the public P2SH coinbases from smoke.py and return change to P2WSH.
    redeem = "5f936087"
    scripts = call("decodescript", redeem)
    blocks = call("generatetoaddress", "103", scripts["p2sh"])
    coins = [call("getblock", block, "2")["tx"][0] for block in blocks[:3]]
    points = [bytes.fromhex(tx["txid"])[::-1] + bytes(4) for tx in coins]
    candidates = b"".join(p + struct.pack(">3Q", SUBSIDY, 6, 0) for p in points)
    pay_script = bytes.fromhex(coins[0]["vout"][0]["scriptPubKey"]["hex"])
    change_script = bytes.fromhex(scripts["segwit"]["hex"])
    spend = bytes.fromhex(f"065104{redeem}ffffffff")

    # Two 47-byte inputs, 32- and 43-byte outputs and 10 bytes overhead cost
    # ceil(179 * 2.5) = 448 sat. Core's P2WSH dust threshold is 330 sat.
    for seed, expected in ((0, (2, 0)), (1, (1, 2))):
        prefix = b"D" + struct.pack(">4Q", seed, RATE, DUST_RELAY, len(change_script)) + change_script
        for remainder, expected_change in ((330, (330, change_script)), (329, (0, b""))):
            payment = 2 * SUBSIDY - 448 - remainder
            request = prefix + struct.pack(">3Q", 1, payment, len(pay_script)) + candidates
            reply = subprocess.check_output([binary], input=request, timeout=30)
            status, total, weight, fee, minimum, amount, size = HEADER.unpack_from(reply)
            script = reply[HEADER.size:HEADER.size + size]
            indices = struct.unpack(">2Q", reply[HEADER.size + size:])
            if status != 0 or indices != expected or (amount, script) != expected_change:
                raise RuntimeError(f"unexpected draw at seed {seed}, remainder {remainder}: {reply.hex()}")

            inputs = b"".join(points[i] + spend for i in indices)
            outputs = struct.pack("<QB", payment, len(pay_script)) + pay_script
            if amount:
                outputs += struct.pack("<QB", amount, size) + script
            raw = (struct.pack("<IB", 2, len(indices)) + inputs
                   + bytes([2 if amount else 1]) + outputs + bytes(4)).hex()
            decoded = call("decoderawtransaction", raw)
            (result,) = call("testmempoolaccept", json.dumps([raw]))
            if (result["allowed"] is not True or result["vsize"] != decoded["vsize"]
                    or weight != decoded["weight"] or minimum != (decoded["vsize"] * RATE + 999) // 1000
                    or fee != result["fees"]["base"] * COIN or total != payment + amount + fee):
                raise RuntimeError(f"Core disagrees with draw {reply.hex()}: {result}")

    if call("getrawmempool"):
        raise RuntimeError("expected the regtest mempool to stay empty")
    print("Core accepted both seeded selections with 330 sat change and without change one sat below")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
