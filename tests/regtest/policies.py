"""Check replacement fees and drain selections on disconnected Core regtest."""

from decimal import Decimal
import json
import struct
import subprocess
import sys

import smoke
from srd import COIN, DUST_RELAY, HEADER, RATE, SUBSIDY


def check(rpc, binary):
    def call(*args):
        return json.loads(rpc(*args), parse_float=Decimal)

    # Spend mature P2SH coinbases with OP_1, using the script from smoke.py.
    redeem = "5f936087"
    scripts = call("decodescript", redeem)
    blocks = call("generatetoaddress", "104", scripts["p2sh"])
    coins = [call("getblock", block, "2")["tx"][0] for block in blocks[:4]]
    confirmed = [(bytes.fromhex(tx["txid"])[::-1] + bytes(4), SUBSIDY) for tx in coins]
    pay_script = bytes.fromhex(coins[0]["vout"][0]["scriptPubKey"]["hex"])
    change_script = bytes.fromhex(scripts["segwit"]["hex"])
    spend = bytes.fromhex(f"065104{redeem}fdffffff")  # signal replacement

    def raw(selected, payment, change):
        inputs = b"".join(point + spend for point, _ in selected)
        outputs = struct.pack("<QB", payment, len(pay_script)) + pay_script if payment else b""
        outputs += struct.pack("<QB", change, len(change_script)) + change_script
        return (struct.pack("<IB", 2, len(selected)) + inputs
                + bytes([2 if payment else 1]) + outputs + bytes(4)).hex()

    # Only the original enters the offline node's mempool. Its first output
    # also supplies an actual unconfirmed input for the independent drains.
    payment = 1_000_000
    original_fee = 500
    original = raw(confirmed[3:], payment, SUBSIDY - payment - original_fee)
    txid = rpc("sendrawtransaction", original).decode().strip()
    entry = call("getmempoolentry", txid)
    relay = call("getmempoolinfo")["incrementalrelayfee"] * COIN
    if relay != 100 or entry["fees"]["base"] * COIN != original_fee:
        raise RuntimeError(f"unexpected Core relay rate {relay} sat/kvB or original fees {entry['fees']}")
    incremental = int(relay)

    def verify(candidates, flags, expected, *, allow=False, replace=False):
        evicted, rate = (original_fee, incremental) if replace else (0, 0)
        request = b"P" + struct.pack(">8Q", RATE, DUST_RELAY, allow, not replace,
                                     replace, evicted, rate, len(change_script)) + change_script
        request += struct.pack(">Q", len(flags)) + bytes(flags)
        request += struct.pack(">3Q", 1, payment, len(pay_script)) if replace else bytes(8)
        request += b"".join(p + struct.pack(">3Q", value, 6, 0) for p, value in candidates)
        reply = subprocess.check_output([binary], input=request, timeout=30)
        status, total, weight, fee, minimum, change, size = HEADER.unpack_from(reply)
        script = reply[HEADER.size:HEADER.size + size]
        indices = struct.unpack(f">{len(expected)}Q", reply[HEADER.size + size:])
        if status != 0 or indices != expected or script != change_script or not change:
            raise RuntimeError(f"unexpected selection for {flags} with allow={allow}: {reply.hex()}")

        selected = [candidates[i] for i in indices]
        fixed = payment if replace else 0
        tx = raw(selected, fixed, change)
        decoded = call("decoderawtransaction", tx)
        vsize = decoded["vsize"]
        floor = max((vsize * RATE + 999) // 1000, evicted + (vsize * rate + 999) // 1000)
        (result,) = call("testmempoolaccept", json.dumps([tx]))
        if (result["allowed"] is not True or result["vsize"] != vsize
                or weight != decoded["weight"] or total != sum(value for _, value in selected)
                or total != fixed + change + fee or not fee == minimum == floor
                or fee != result["fees"]["base"] * COIN):
            raise RuntimeError(f"Core disagrees with selection {reply.hex()}: {result}")
        if replace:
            short = raw(selected, fixed, change + 1)
            (rejected,) = call("testmempoolaccept", json.dumps([short]))
            if rejected["allowed"] is not False or rejected["reject-reason"] != "insufficient fee":
                raise RuntimeError(f"expected rejection one sat below {floor} sat, got {rejected}")

    # Require the conflicting outpoint even though the first input could pay.
    verify(confirmed, [0, 2, 0, 1], (3,), replace=True)
    pending = (bytes.fromhex(txid)[::-1] + bytes(4), payment)
    pool = [confirmed[0], pending, confirmed[1], confirmed[2]]
    verify(pool, [0, 4, 2, 1], (0, 3))
    verify(pool, [0, 4, 2, 1], (0, 1, 3), allow=True)
    if call("getrawmempool") != [txid]:
        raise RuntimeError("expected only the original in the regtest mempool")
    print("Core accepted the exact replacement fee, rejected one sat less and accepted both drains")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
