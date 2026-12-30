"""Sign mature regtest coinbases in Rattle. Let Core check them without broadcasting."""

from decimal import Decimal
import json
import subprocess
import sys

import smoke


# Public BIP340 generator. Core derives all three funding scripts independently.
G = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"
CASES = (
    (b"p", f"pkh({G})", "pubkeyhash"),
    (b"w", f"wpkh({G})", "witness_v0_keyhash"),
    (b"t", f"tr({G})", "witness_v1_taproot"),
)
COIN = 100_000_000
SUBSIDY = 50 * COIN
FEE = 1_000


def corrupt_signature(raw, txin, case):
    script = bytes.fromhex(txin["scriptSig"]["hex"])
    witness = txin.get("txinwitness", [])
    if case == b"p":
        signature = script[1:1 + script[0]]
        if witness or script[len(signature) + 1:] != bytes.fromhex("21" + G):
            raise RuntimeError("expected a P2PKH signature and compressed public key")
    else:
        signature = bytes.fromhex(witness[0])
        expected_tail = [G] if case == b"w" else []
        if script or witness[1:] != expected_tail:
            raise RuntimeError("unexpected native witness spend")
    if case == b"t":
        if len(signature) != 64:
            raise RuntimeError("expected SIGHASH_DEFAULT")
    elif signature[-1] != 1:
        raise RuntimeError("expected SIGHASH_ALL")

    # Change the low bit of s, preserving the DER lengths and the sighash flag.
    if raw.count(signature) != 1:
        raise RuntimeError("could not locate a unique signature")
    changed = bytearray(signature)
    changed[-1 if case == b"t" else -2] ^= 1
    return raw.replace(signature, changed)


def check_spends(rpc, binary):
    def call(*args):
        return json.loads(rpc(*args), parse_float=Decimal)

    funding = []
    for case, descriptor, kind in CASES:
        (block,) = call("generatetodescriptor", "1", descriptor)
        coinbase = call("getblock", block, "2")["tx"][0]
        output = coinbase["vout"][0]
        script = output["scriptPubKey"]
        if script["type"] != kind or output["value"] * COIN != SUBSIDY:
            raise RuntimeError(f"unexpected {kind} coinbase")
        funding.append((case, kind, coinbase["txid"], script["hex"]))
    call("generatetodescriptor", "100", "raw(51)")

    for case, kind, txid, script in funding:
        raw = subprocess.check_output([binary], input=case + bytes.fromhex(txid), timeout=60)
        decoded = call("decoderawtransaction", raw.hex())
        (txin,) = decoded["vin"]
        (txout,) = decoded["vout"]
        if (txin["txid"] != txid or txin["vout"] != 0
                or txout["scriptPubKey"]["hex"] != script
                or txout["value"] * COIN != SUBSIDY - FEE):
            raise RuntimeError(f"unexpected {kind} outpoint or payment")
        (valid,) = call("testmempoolaccept", json.dumps([raw.hex()]))
        if (valid["allowed"] is not True or valid["txid"] != decoded["txid"]
                or valid["wtxid"] != decoded["hash"] or valid["vsize"] != decoded["vsize"]
                or valid["fees"]["base"] * COIN != FEE):
            raise RuntimeError(f"expected a valid {kind} spend, got {valid}")

        changed = corrupt_signature(raw, txin, case)
        (invalid,) = call("testmempoolaccept", json.dumps([changed.hex()]))
        if invalid["allowed"] is not False or "script" not in invalid["reject-reason"].lower():
            raise RuntimeError(f"expected {kind} script verification failure, got {invalid}")
        print(f"Bitcoin Core accepted {kind} and rejected its mutated signature")
    if call("getrawmempool"):
        raise RuntimeError("expected the regtest mempool to stay empty")


if __name__ == "__main__":
    smoke.main(lambda rpc: check_spends(rpc, sys.argv[1]))
