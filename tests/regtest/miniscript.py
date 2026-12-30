"""Compare typed Miniscript with Bitcoin Core on offline regtest."""

from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
from struct import pack
import subprocess
import sys

import smoke
import spends
from psbt import THREE_G, TWO_G, reject, run, short_field


# Bitcoin Core 32.2, MIT (vectors/compact-size/COPYING). Use x-only keys in tr.
# https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/miniscript_tests.cpp#L619-L620
# https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/descriptor_tests.cpp#L1155
KEY_A = "025cbdf0646e5db4eaa398f365f2ea7a0e3d419b7e0330e39ce92bddedcac4f9bc"
KEY_B = "03d30199d74fb5a22d47b6e054e2f378cedacffcb89904a61d75d0dbd407143e65"
INTERNAL = "a34b99f22c790c4e36b2b3c2c35a36db06226e41c692fc82b8b56ac1c540c5bd"


def check_context(rpc, binary, context):
    tap = context == 2
    a, b = (KEY_A[2:], KEY_B[2:]) if tap else (KEY_A, KEY_B)

    def case(text, expected):
        request = bytes([context]) + text.encode("ascii")
        result = subprocess.run([binary], input=request, stdout=subprocess.PIPE, timeout=30)
        want = (2, b"") if expected is None else (0, f"{expected}\n{text}".encode("ascii"))
        if (result.returncode, result.stdout) != want:
            raise RuntimeError(f"context {context} expected {want} for {text}, got {result}")

        fragment = text if expected is None else result.stdout.split(b"\n", 1)[1].decode("ascii")
        desc = f"tr({INTERNAL},{fragment})" if tap else f"wsh({fragment})"
        if expected is None:
            # Core reports ill-typed expressions as invalid and unsafe ones as not sane.
            reason = b" is invalid"
            try:
                rpc("getdescriptorinfo", desc, stderr=subprocess.PIPE)
            except subprocess.CalledProcessError as exc:
                if exc.returncode != 5 or b"error code: -5\n" not in exc.stderr or reason not in exc.stderr:
                    raise
                return
            raise RuntimeError(f"Core accepted {desc}")

        info = json.loads(rpc("getdescriptorinfo", desc))
        (address,) = json.loads(rpc("deriveaddresses", f"{desc}#{info['checksum']}"))
        if not address.startswith("bcrt1p" if tap else "bcrt1q"):
            raise RuntimeError(f"wrong regtest address for {desc}: {address}")
        return info["descriptor"], address

    # BIP 379, CC0-1.0. Rattle preserves both spellings. Core normalizes them.
    # https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379.md#L129-L156
    short = case(f"and_v(v:pk({a}),older(42))", "Bon")
    expanded = case(f"and_v(vc:pk_k({a}),older(42))", "Bon")
    if short != expanded:
        raise RuntimeError(f"Core disagreed on equivalent key checks: {short} vs {expanded}")
    case(f"and_v(pk({a}),older(42))", None)

    # Core's threshold requires a signature on every path. Only Tap gives d: the
    # unit property. Adding n: supplies it in both contexts. Later children need W.
    case(f"thresh(2,dv:older(42),s:pk({a}),s:pk({b}))", "Bdu" if tap else None)
    case(f"thresh(2,ndv:older(42),s:pk({a}),s:pk({b}))", "Bdu")
    case(f"thresh(2,ndv:older(42),pk({a}),s:pk({b}))", None)


def stack(*items):
    return bytes([len(items)]) + b"".join(short_field(item) for item in items)


def check_spend(rpc, binary, fragment, desc, coinbase, locktime=100, sequence=100):
    adapters = Path(binary).parent.parent
    output = coinbase["vout"][0]
    if output["value"] * spends.COIN != spends.SUBSIDY:
        raise RuntimeError("expected a 50 BTC regtest coinbase")
    program = bytes.fromhex(output["scriptPubKey"]["hex"])
    # Spend input zero and return the subsidy less 1,000 satoshis to the same script.
    outpoint = bytes.fromhex(coinbase["txid"])[::-1] + bytes(4)
    payment = pack("<Q", spends.SUBSIDY - spends.FEE) + short_field(program)
    body = b"\x01" + outpoint + b"\x00" + pack("<I", sequence) + b"\x01" + payment
    tx = pack("<i", 2) + body + pack("<I", locktime)

    # Core supplies the script and single-leaf control block without a wallet.
    base = rpc("converttopsbt", tx.hex()).strip()
    updated = rpc("utxoupdatepsbt", base, json.dumps([desc])).strip()
    (txin,) = json.loads(rpc("decodepsbt", updated))["inputs"]
    amount = pack("<Q", spends.SUBSIDY)
    tap = desc.startswith("tr(")
    if tap:
        (leaf,) = txin["taproot_scripts"]
        (control,) = leaf["control_blocks"]
        script = bytes.fromhex(leaf["script"])
        suffix = (script, bytes.fromhex(control))
        leaf_hash = run(adapters / "taproot/taproot", b"l", bytes([leaf["leaf_ver"]]) + script)
        # SIGHASH_DEFAULT, one prevout, no annex, no OP_CODESEPARATOR.
        fields = b"\x01" + amount + short_field(program) + b"\x00" + leaf_hash + b"\xff" * 4
        flag = 0
    else:
        script = bytes.fromhex(txin["witness_script"]["hex"])
        suffix = (script,)
        fields = amount + script
        flag = 1  # SIGHASH_ALL
    digest = run(adapters / "sighash/sighash", b"t" if tap else b"w",
                 pack("<II", 0, flag) + short_field(tx) + fields)
    request = pack("<BiIIB", 2 if tap else 1, 2, locktime, sequence, flag)
    request += digest + short_field(fragment.encode("ascii"))

    def sign(number):
        # Public BIP 379 keys A and B, with zero auxiliary bytes for BIP 340.
        key = number.to_bytes(32, "big")
        signer = adapters / "signatures/signatures"
        if tap:
            return run(signer, b"s", key + bytes(32) + digest)
        compact = run(signer, b"S", key + digest)
        return run(adapters / "der/der", b"E", compact + bytes([flag]))

    def submit(witness, valid):
        full = bytes([witness[0] + len(suffix)]) + witness[1:]
        full += b"".join(short_field(item) for item in suffix)
        raw = tx[:4] + b"\x00\x01" + body + full + tx[-4:]
        (result,) = json.loads(rpc("testmempoolaccept", json.dumps([raw.hex()])), parse_float=Decimal)
        if valid:
            if result["allowed"] is not True or result["fees"]["base"] * spends.COIN != spends.FEE:
                raise RuntimeError(f"Core rejected {fragment} or changed its fee: {result}")
        elif result["allowed"] is not False or "script" not in result["reject-reason"].lower():
            raise RuntimeError(f"expected script failure for {fragment}, got {result}")

    first = sign(1)
    if fragment.startswith("and_v("):
        evidence = stack(PREIMAGE, first)
        expected = stack(first, PREIMAGE)
        if locktime < 100 or sequence < 100:
            # Sign each early transaction separately so only its lock fails.
            reject(binary, b"\x07", request + evidence, "unmet lock")
            submit(expected, False)
            return
        changed = stack(first, bytes(32))
    else:
        second = sign(2)
        evidence = stack(second, first)
        if fragment.startswith("multi("):
            expected = stack(b"", first, second)
            changed = stack(b"\x01", first, second)
        else:
            expected = stack(second, b"", first)
            changed = stack(first, b"", second)
        false = run(binary, b"\x08", request + stack())
        if false != stack(b"", b"", b"") or run(binary, b"\x0a", request + false) != false:
            raise RuntimeError(f"wrong dissatisfaction for {fragment}")
        submit(false, False)

    witness = run(binary, b"\x07", request + evidence)
    if witness != expected or run(binary, b"\x09", request + witness) != witness:
        raise RuntimeError(f"wrong satisfaction for {fragment}")
    submit(witness, True)
    reject(binary, b"\x09", request + changed, f"mutated witness for {fragment}")
    submit(changed, False)


PREIMAGE = bytes(range(32))


def check_spends(rpc, binary):
    # BIP 379 public keys A, C, B. Leave the middle key unsigned.
    a, c, b = spends.G, THREE_G, TWO_G
    locked = f"and_v(v:after(100),and_v(v:older(100),and_v(v:sha256({sha256(PREIMAGE).hexdigest()}),pk({a}))))"
    funded = []
    for fragment in (
        locked,
        f"thresh(2,pk({a}),s:pk({c}),s:pk({b}))",
        f"multi(2,{a},{c},{b})",
        f"multi_a(2,{a[2:]},{c[2:]},{b[2:]})",
    ):
        desc = f"tr({INTERNAL},{fragment})" if fragment.startswith("multi_a(") else f"wsh({fragment})"
        desc = json.loads(rpc("getdescriptorinfo", desc))["descriptor"]
        (block,) = json.loads(rpc("generatetodescriptor", "1", desc))
        coinbase = json.loads(rpc("getblock", block, "2"), parse_float=Decimal)["tx"][0]
        funded.append((fragment, desc, coinbase))
    rpc("generatetodescriptor", "100", "raw(51)")

    for case in funded:
        check_spend(rpc, binary, *case)
    check_spend(rpc, binary, *funded[0], locktime=99)
    check_spend(rpc, binary, *funded[0], sequence=99)
    if json.loads(rpc("getrawmempool")):
        raise RuntimeError("expected the regtest mempool to stay empty")
    print("Core accepted Rattle WSH and Tap spends and rejected mutations, dissatisfactions and early spends")


def check(rpc, binary):
    check_context(rpc, binary, 1)
    check_context(rpc, binary, 2)
    print("Core and Rattle matched wsh and tr Miniscript aliases, thresholds and type failures")
    check_spends(rpc, binary)


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
