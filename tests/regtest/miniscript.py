"""Compare typed Miniscript with Bitcoin Core on offline regtest."""

from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
from struct import pack
import subprocess
import sys
from typing import NamedTuple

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

        return core_output(desc)

    def core_output(desc):
        info = json.loads(rpc("getdescriptorinfo", desc))
        (address,) = json.loads(rpc("deriveaddresses", f"{desc}#{info['checksum']}"))
        if not address.startswith("bcrt1p" if tap else "bcrt1q"):
            raise RuntimeError(f"wrong regtest address for {desc}: {address}")
        return info["descriptor"], address

    if not tap:
        # https://github.com/Jainakin/rattle-btc/pull/24#issuecomment-8235500628
        plain = case(f"and_v(v:pk({a}),after(1))", "Bon")
        padded = f"and_v(v:pk({a}),after(01))"
        reject(binary, bytes([context]), padded.encode("ascii"), "padded timelock")
        if core_output(f"wsh({padded})") != plain:
            raise RuntimeError("Core changed the descriptor or address for after(01)")
        print("Core normalized after(01) to after(1) with the same P2WSH address")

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


class Derived(NamedTuple):
    desc: str
    program: bytes
    address: str
    redeem: bytes
    witness: bytes
    root: bytes
    leaves: list[tuple[bytes, bytes]]


def derive(rpc, binary, body, index=0):
    info = json.loads(rpc("getdescriptorinfo", body))
    desc = f"{body}#{info['checksum']}"
    reply = run(binary, b"\x0c", pack("<BI", 3, index) + desc.encode("ascii"))
    # All fields in these fixtures use one-byte CompactSize.
    fields = []
    rest = reply[1:]
    for _ in range(reply[0]):
        end = 1 + rest[0]
        fields.append(rest[1:end])
        rest = rest[end:]
    if stack(*fields) != reply:
        raise RuntimeError(f"malformed descriptor fields for {desc}")
    checksum, program, address, redeem, witness, root, *leaves = fields
    if (checksum != info["checksum"].encode("ascii")
            or run(binary, b"\x0b", body.encode("ascii")) != checksum):
        raise RuntimeError(f"wrong checksum for {desc}")

    if body.startswith(("pk(", "multi(", "sortedmulti(")):
        # Bare descriptors have no address. Ask Core to mine the script directly.
        (block,) = json.loads(rpc("generatetodescriptor", "1", desc))
        coinbase = json.loads(rpc("getblock", block, "2"))["tx"][0]
        expected = coinbase["vout"][0]["scriptPubKey"]["hex"]
        destination = ""
    else:
        args = [json.dumps([index, index])] if info["isrange"] else []
        (destination,) = json.loads(rpc("deriveaddresses", desc, *args))
        expected = json.loads(rpc("validateaddress", destination))["scriptPubKey"]
    if program.hex() != expected or address.decode("ascii") != destination:
        raise RuntimeError(f"Core expected {expected} and {destination} for {desc} at {index}")
    return Derived(desc, program, destination, redeem, witness, root,
                   list(zip(leaves[::2], leaves[1::2], strict=True)))


def check_descriptors(rpc, binary):
    a, b = spends.G, TWO_G
    for body in (f"pk({a})", f"pkh({a})", f"wpkh({a})", f"sh(wpkh({a}))",
                 f"multi(2,{b},{a})", f"tr({INTERNAL})"):
        derive(rpc, binary, body)

    # BIP 383, BSD-2-Clause (vectors/BIP-NOTICES). The two keys encode the same point.
    # https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0383.mediawiki#L76-L83
    compressed = "03" + INTERNAL
    uncompressed = "04" + INTERNAL + "5b8dec5235a0fa8722476c7709c02559e3aa73aa03918ba2d492eea75abea235"
    mixed = f"sortedmulti(1,{uncompressed},{compressed})"
    expected = bytes.fromhex(f"5121{compressed}41{uncompressed}52ae")
    bare = derive(rpc, binary, mixed)
    wrapped = derive(rpc, binary, f"sh({mixed})")
    if bare.program != expected or wrapped.redeem != expected:
        raise RuntimeError("BIP 383 requires the compressed key first")

    # The two public keys on line 80 with the regtest extended-key version.
    first = "tpubDEnoLuPdBep9bzw5LoGYpsxUQYheRQ9gcgrJhJEcdKFB9cWQRyYmkCyRoTqeD4tJYiVVgt6A3rN6rWn9RYhR9sBsGxji29LYWHuKKbdb1ev"
    second = "tpubD8kCEZazE4vQhtmRjxmDDXFfyaL6vVX7k3pASqf3xX1J7Rzc5HLVzbtLvsgVDxERNiEJ8dibuSVCN1dxwex371qgPzhkGeMAzKe8T7ivSof"
    body = f"wsh(sortedmulti(2,[d34db33f/111h/222]{first}/*,[01020304]{second}/0/0/*))"
    for index in (0, 1, 2, 0x7fffffff):
        derived = derive(rpc, binary, body, index)
        # Ask Core to annotate a synthetic 10,000-satoshi output, without a wallet.
        inputs = json.dumps([{"txid": "11" * 32, "vout": 0}])
        outputs = json.dumps([{derived.address: str(Decimal(10_000) / spends.COIN)}])
        psbt = rpc("createpsbt", inputs, outputs).strip()
        scan = [{"desc": derived.desc, "range": [index, index]}]
        updated = rpc("utxoupdatepsbt", psbt, json.dumps(scan)).strip()
        (output,) = json.loads(rpc("decodepsbt", updated))["outputs"]
        paths = {(key["master_fingerprint"], key["path"]): bytes.fromhex(key["pubkey"])
                 for key in output["bip32_derivs"]}
        expected_keys = stack(
            b"\x01",
            paths["d34db33f", f"m/111h/222/{index}"],
            bytes.fromhex("d34db33f") + pack("<III", 0x80000000 | 111, 222, index),
            paths["01020304", f"m/0/0/{index}"],
            bytes.fromhex("01020304") + pack("<III", 0, 0, index),
        )
        request = pack("<BI", 3, index) + derived.desc.encode("ascii")
        if (run(binary, b"\x0d", request) != expected_keys
                or derived.witness.hex() != output["witness_script"]["hex"]):
            raise RuntimeError(f"wrong BIP 383 keys, origins or witness script at {index}")

    wrong = wrapped.desc[:-1] + ("q" if wrapped.desc[-1] != "q" else "p")
    reject(binary, b"\x0c", pack("<BI", 3, 0) + wrong.encode("ascii"), "changed checksum")
    try:
        rpc("getdescriptorinfo", wrong, stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as exc:
        if exc.returncode != 5 or b"checksum" not in exc.stderr.lower():
            raise
    else:
        raise RuntimeError("Core accepted a changed descriptor checksum")
    print("Core matched descriptor checksums, scripts, addresses and BIP 383 key ordering and paths")


def check_spend(rpc, binary, fragment, derived, coinbase, locktime=100, sequence=100):
    adapters = Path(binary).parent.parent
    output = coinbase["vout"][0]
    if output["value"] * spends.COIN != spends.SUBSIDY:
        raise RuntimeError("expected a 50 BTC regtest coinbase")
    program = derived.program
    if output["scriptPubKey"]["hex"] != program.hex():
        raise RuntimeError(f"wrong coinbase script for {derived.desc}")
    # Spend input zero and return the subsidy less 1,000 satoshis to the same script.
    outpoint = bytes.fromhex(coinbase["txid"])[::-1] + bytes(4)
    payment = pack("<Q", spends.SUBSIDY - spends.FEE) + short_field(program)
    tail = pack("<I", sequence) + b"\x01" + payment
    tx = pack("<i", 2) + b"\x01" + outpoint + b"\x00" + tail + pack("<I", locktime)

    # Compare Core's PSBT metadata, then use Rattle's scripts in the transaction.
    base = rpc("converttopsbt", tx.hex()).strip()
    updated = rpc("utxoupdatepsbt", base, json.dumps([derived.desc])).strip()
    (txin,) = json.loads(rpc("decodepsbt", updated))["inputs"]
    paths = [(bytes.fromhex(leaf["script"]), bytes.fromhex(control))
             for leaf in txin.get("taproot_scripts", []) for control in leaf["control_blocks"]]
    if (sorted(paths) != sorted(derived.leaves)
            or txin.get("taproot_merkle_root", "") != derived.root.hex()
            or txin.get("redeem_script", {}).get("hex", "") != derived.redeem.hex()
            or txin.get("witness_script", {}).get("hex", "") != derived.witness.hex()):
        raise RuntimeError(f"Core's spending data differs for {derived.desc}")
    script_sig = short_field(derived.redeem) if derived.redeem else b""
    body = b"\x01" + outpoint + short_field(script_sig) + tail
    amount = pack("<Q", spends.SUBSIDY)
    tap = derived.desc.startswith("tr(")
    if tap:
        # The signed multi_a leaf is last in source order in both Tap fixtures.
        script, control = derived.leaves[-1]
        suffix = (script, control)
        leaf_hash = run(adapters / "taproot/taproot", b"l", b"\xc0" + script)
        # SIGHASH_DEFAULT, one prevout, no annex, no OP_CODESEPARATOR.
        fields = b"\x01" + amount + short_field(program) + b"\x00" + leaf_hash + b"\xff" * 4
        flag = 0
    else:
        script = derived.witness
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

    def submit(witness, valid, commitment=suffix):
        full = bytes([witness[0] + len(commitment)]) + witness[1:]
        full += b"".join(short_field(item) for item in commitment)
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
    if tap:
        submit(witness, False, (script, bytes([control[0] ^ 1]) + control[1:]))
        if len(control) > 33:
            submit(witness, False, (script, control[:-1] + bytes([control[-1] ^ 1])))
    else:
        submit(witness, False, (script[:-1] + bytes([script[-1] ^ 1]),))


PREIMAGE = bytes(range(32))


def check_spends(rpc, binary):
    # BIP 379 public keys A, C, B. Leave the middle key unsigned.
    a, c, b = spends.G, THREE_G, TWO_G
    locked = f"and_v(v:after(100),and_v(v:older(100),and_v(v:sha256({sha256(PREIMAGE).hexdigest()}),pk({a}))))"
    funded = []
    threshold = f"thresh(2,pk({a}),s:pk({c}),s:pk({b}))"
    multi = f"multi(2,{a},{c},{b})"
    tap = f"multi_a(2,{a[2:]},{c[2:]},{b[2:]})"
    tree = f"{{pk({KEY_A[2:]}),{{pk({KEY_B[2:]}),{tap}}}}}"
    for fragment, body in (
        (locked, f"wsh({locked})"),
        (threshold, f"wsh({threshold})"),
        (multi, f"wsh({multi})"),
        (tap, f"tr({INTERNAL},{tap})"),
        (f"multi(2,{a},{b},{c})", f"sh(wsh(sortedmulti(2,{c},{b},{a})))"),
        (tap, f"tr({INTERNAL},{tree})"),
    ):
        derived = derive(rpc, binary, body)
        (block,) = json.loads(rpc("generatetodescriptor", "1", derived.desc))
        coinbase = json.loads(rpc("getblock", block, "2"), parse_float=Decimal)["tx"][0]
        funded.append((fragment, derived, coinbase))
    rpc("generatetodescriptor", "100", "raw(51)")

    for case in funded:
        check_spend(rpc, binary, *case)
    check_spend(rpc, binary, *funded[0], locktime=99)
    check_spend(rpc, binary, *funded[0], sequence=99)
    if json.loads(rpc("getrawmempool")):
        raise RuntimeError("expected the regtest mempool to stay empty")
    print("Core accepted Rattle WSH, nested sortedmulti and Tap spends and rejected mutated or early spends")


def check(rpc, binary):
    check_context(rpc, binary, 1)
    check_context(rpc, binary, 2)
    print("Core and Rattle matched wsh and tr Miniscript aliases, thresholds and type failures")
    check_descriptors(rpc, binary)
    check_spends(rpc, binary)


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
