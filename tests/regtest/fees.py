"""Compare Rattle dust thresholds with Core relay policy on isolated regtest."""

import json
from pathlib import Path
import subprocess
import sys

import smoke


def check(rpc, binary):
    # The public OP_1 + 15 ADD 16 EQUAL spend from smoke.py needs no signature.
    redeem = "5f936087"
    address = json.loads(rpc("decodescript", redeem))["p2sh"]
    blocks = json.loads(rpc("generatetoaddress", "101", address))
    coinbase = json.loads(rpc("getblock", blocks[0], "2"))["tx"][0]
    txid = bytes.fromhex(coinbase["txid"])[::-1].hex()
    change = coinbase["vout"][0]["scriptPubKey"]["hex"]

    def probe(script, sats, allowed):
        # Leave a positive fee to exclude Core's zero-fee ephemeral dust exception.
        value = sats.to_bytes(8, "little").hex()
        rest = (5_000_000_000 - sats - 1000).to_bytes(8, "little").hex()
        tx = (
            f"0200000001{txid}00000000065104{redeem}ffffffff02"
            f"{value}{len(script):02x}{script.hex()}{rest}17{change}00000000"
        )
        result, = json.loads(rpc("testmempoolaccept", json.dumps([tx])))
        if result["allowed"] is not allowed or (not allowed and result["reject-reason"] != "dust"):
            raise RuntimeError(f"unexpected Core result at {sats} sat for {script.hex()}: {result}")

    rows = Path(__file__).resolve().parents[2] / "vectors/script/classes.txt"
    count = 0
    for row in rows.read_text().splitlines():
        kind, raw = row.split()
        if kind == "nonstandard":
            continue
        script = bytes.fromhex(raw)
        if len(script) >= 253:
            raise ValueError("expected a one-byte CompactSize in the script fixture")
        request = b"D" + (3000).to_bytes(8, "big") + script  # Core default sat/kvB
        reply = subprocess.check_output([binary], input=request, timeout=30)
        if len(reply) != 8:
            raise RuntimeError(f"invalid dust threshold for {raw}")
        threshold = int.from_bytes(reply, "big")
        probe(script, threshold, True)
        if threshold:
            probe(script, threshold - 1, False)
        count += 1
    if not count or json.loads(rpc("getrawmempool")):
        raise RuntimeError("expected standard script cases and an empty mempool")
    print(f"Core matched Rattle dust boundaries for {count} standard outputs at 3000 sat/kvB")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
