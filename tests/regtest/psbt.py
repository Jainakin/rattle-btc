"""Exchange public PSBT test data with an isolated Bitcoin Core 32.2 node."""

from base64 import b64decode, b64encode
from decimal import Decimal
import json
import subprocess
import sys

import smoke
import spends


CORE_LIMIT = 0x02000000
SCOPES = ("global", "input", "output")


def run(binary, op, data):
    return subprocess.check_output([binary], input=op + data, timeout=30)


def round_trip(binary, raw):
    text = run(binary, b"E", raw)
    if text != b64encode(raw) or run(binary, b"D", text) != raw or run(binary, b"B", raw) != raw:
        raise RuntimeError("PSBT reserialization changed the input")
    return text.decode("ascii")


def example(version, scope, proprietary, number):
    # One synthetic outpoint, one satoshi to OP_TRUE. No signing or broadcast.
    prev = b"\x11" * 32
    if version == 0:
        tx = (bytes.fromhex("0200000001") + prev +
              bytes.fromhex("0000000000ffffffff010100000000000000015100000000"))
        maps = [bytes([1, 0, len(tx)]) + tx, b"", b""]
    else:
        maps = [
            bytes.fromhex("01fb0402000000010204020000000104010101050101"),
            bytes.fromhex("010e20") + prev + bytes.fromhex("010f0400000000"),
            bytes.fromhex("010308010000000000000001040151"),
        ]

    # Type or subtype, with optional one-byte proprietary identifier "A".
    tag = b"\xfe" + number.to_bytes(4, "little") if number <= 0xffffffff else b"\xff" + number.to_bytes(8, "little")
    key = (b"\xfc\x01A" if proprietary else b"") + tag
    maps[SCOPES.index(scope)] += bytes([len(key)]) + key + b"\x01\x42"
    return b"psbt\xff" + b"".join(m + b"\x00" for m in maps), key


def shared_range(rpc, binary, version):
    ins = json.dumps([{"txid": "11" * 32, "vout": 0}])
    outs = json.dumps([{"data": "cafe"}])
    created = rpc("createpsbt", ins, outs, "0", "false", "2", str(version)).strip()
    text = round_trip(binary, b64decode(created, validate=True))
    decoded = json.loads(rpc("decodepsbt", text))
    if decoded["psbt_version"] != version or len(decoded["inputs"]) != 1 or len(decoded["outputs"]) != 1:
        raise RuntimeError("Core creation and decoding disagree")

    for scope in SCOPES:
        for proprietary in (False, True):
            raw, key = example(version, scope, proprietary, CORE_LIMIT)
            reply = json.loads(rpc("decodepsbt", round_trip(binary, raw)))
            fields = reply if scope == "global" else reply[scope + "s"][0]
            if proprietary:
                (entry,) = fields["proprietary"]
                if entry["subtype"] != CORE_LIMIT or entry["identifier"] != "41" or entry["value"] != "42":
                    raise RuntimeError("changed proprietary field")
            elif fields["unknown"][key.hex()] != "42":
                raise RuntimeError("changed unknown field")
    print(f"Core and Rattle round-tripped PSBTv{version} and matched all six fields at {CORE_LIMIT}")


def core_rejects(rpc, text, reason):
    try:
        rpc("decodepsbt", text, stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as exc:
        if exc.returncode != 22 or b"error code: -22\n" not in exc.stderr or reason not in exc.stderr:
            raise
    else:
        raise RuntimeError(f"Core accepted a PSBT that should fail with {reason!r}")


def above_core_limit(rpc, binary, version):
    for scope in SCOPES:
        for proprietary in (False, True):
            for number in (CORE_LIMIT + 1, 2**64 - 1):
                raw, _ = example(version, scope, proprietary, number)
                text = round_trip(binary, raw)
                core_rejects(rpc, text, b"ReadCompactSize(): size too large")
    print(f"Rattle preserved 12 PSBTv{version} identifiers above the Core limit. Core returned -22 for each.")


def create(rpc, binary, version, txid, vout):
    inputs = json.dumps([{"txid": txid, "vout": vout}])
    args = (inputs, json.dumps([{"data": "cafe"}]), "42", "false", "2")
    tx = bytes.fromhex(rpc("createrawtransaction", *args).decode())
    made = run(binary, b"C", bytes([version]) + tx)
    if b64encode(made) != rpc("createpsbt", *args, str(version)).strip():
        raise RuntimeError(f"Rattle and Core created different PSBTv{version} bytes")
    return made


def short_field(data):
    if len(data) >= 253:
        raise ValueError("fixture exceeds one-byte CompactSize")
    return bytes([len(data)]) + data


def update(binary, packet, tag, value):
    # Input zero, then one key/value pair followed by the original maps.
    return run(binary, b"U", bytes(5) + bytes([1, tag]) + short_field(value) + packet)


def check_funding(rpc, binary):
    # Public generator, with no wallet or signing. The coinbase is only looked up.
    generator = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"
    block, = json.loads(rpc("generatetodescriptor", "1", f"wpkh({generator})"))
    coinbase = json.loads(rpc("getblock", block, "2"), parse_float=Decimal)["tx"][0]
    coin = 100_000_000
    output = coinbase["vout"][0]
    if output["scriptPubKey"]["type"] != "witness_v0_keyhash" or output["value"] * coin != 50 * coin:
        raise RuntimeError("expected a 50 BTC regtest P2WPKH coinbase")
    script = bytes.fromhex(output["scriptPubKey"]["hex"])
    reward = (50 * coin).to_bytes(8, "little") + short_field(script)

    # Synthetic SegWit transaction. Output 1 pays 12345 satoshis to the same script.
    selected = (12345).to_bytes(8, "little") + short_field(script)
    full = (bytes.fromhex("02000000000101") + b"\x11" * 32 + bytes.fromhex("0000000000ffffffff02")
            + bytes.fromhex("01000000000000000151") + selected + bytes.fromhex("01014200000000"))
    prev = json.loads(rpc("decoderawtransaction", full.hex()), parse_float=Decimal)
    txid = bytes.fromhex(prev["txid"])[::-1]
    wtxid = bytes.fromhex(prev["hash"])[::-1]

    def decode(text):
        return json.loads(rpc("decodepsbt", text), parse_float=Decimal)

    for version in (0, 2):
        base = create(rpc, binary, version, coinbase["txid"], 0)
        core = rpc("utxoupdatepsbt", b64encode(base)).strip()
        updated = update(binary, base, 1, reward)
        # Core emits the v2 witness UTXO before the outpoint. Rattle appends it.
        if decode(core) != decode(round_trip(binary, updated)):
            raise RuntimeError(f"PSBTv{version} witness UTXO differs from the regtest UTXO set")

        base = create(rpc, binary, version, prev["txid"], 1)
        funded = update(binary, update(binary, base, 0, full), 1, selected)
        item, = decode(round_trip(binary, funded))["inputs"]
        previous = item["non_witness_utxo"]
        witness = item["witness_utxo"]
        if (previous["txid"] != prev["txid"] or previous["hash"] != prev["hash"]
                or witness["amount"] * coin != 12345 or witness["scriptPubKey"]["hex"] != script.hex()
                or previous["vout"][1]["value"] != witness["amount"]
                or previous["vout"][1]["scriptPubKey"] != witness["scriptPubKey"]):
            raise RuntimeError(f"Core decoded inconsistent PSBTv{version} funding data")

        # v2 separates the txid and little-endian vout with the 0x0f field header.
        header = b"" if version == 0 else b"\x01\x0f\x04"
        point = txid + header + (1).to_bytes(4, "little")
        if funded.count(point) != 1:
            raise RuntimeError("expected one outpoint in the funding fixture")
        for bad, reason in (
            (wtxid + point[32:], b"Non-witness UTXO does not match outpoint hash"),
            (txid + header + (2).to_bytes(4, "little"), b"Input specifies output index that does not exist"),
        ):
            broken = funded.replace(point, bad)
            core_rejects(rpc, b64encode(broken), reason)
            result = subprocess.run([binary], input=b"B" + broken, stdout=subprocess.PIPE, timeout=30)
            if result.returncode != 2 or result.stdout:
                raise RuntimeError(f"Rattle did not reject PSBTv{version} with {reason!r}")
        print(f"PSBTv{version} matched Core creation, UTXO lookup and both outpoint rejections")


def sign_and_combine(rpc, binary):
    """Fund from a watch-only wallet, sign in Rattle and let Core verify."""
    def call(*args):
        return json.loads(rpc(*args), parse_float=Decimal)

    call("createwallet", "psbt-watch", "true", "true")
    if call("getwalletinfo")["private_keys_enabled"]:
        raise RuntimeError("PSBT watch wallet must not contain private keys")
    descriptors = [
        call("getdescriptorinfo", desc)["descriptor"] for _, desc, _ in spends.CASES
    ]
    entries = [{"desc": desc, "timestamp": "now"} for desc in descriptors]
    imported = call("importdescriptors", json.dumps(entries))
    if len(imported) != len(entries) or not all(item["success"] for item in imported):
        raise RuntimeError("watch descriptor import failed")

    coins = []
    for desc in descriptors:
        block, = call("generatetodescriptor", "1", desc)
        coinbase = call("getblock", block, "2")["tx"][0]
        coins.append((coinbase["txid"], coinbase["vout"][0]["scriptPubKey"]["address"]))
    call("generatetodescriptor", "100", "raw(51)")

    for (case, _, kind), (txid, address) in zip(spends.CASES, coins, strict=True):
        ins = json.dumps([{"txid": txid, "vout": 0}])
        # Return the subsidy to the same public descriptor, less 1000 sats.
        outs = json.dumps([{address: "49.99999000"}])
        for version in (0, 2):
            base = rpc("createpsbt", ins, outs, "0", "false", "2", str(version)).strip()
            wallet = call("walletprocesspsbt", base, "false", "DEFAULT", "true", "false")
            if wallet["complete"]:
                raise RuntimeError("watch-only wallet supplied a complete transaction")
            raw = b64decode(wallet["psbt"], validate=True)
            mode, flag = (1, 0) if case == b"t" else (0, 1)
            # Public scalar 1 corresponds to the generator in spends.CASES.
            signed = run(binary, b"S", bytes(4) + bytes([mode, flag]) + (1).to_bytes(32, "big") + raw)

            # A second participant adds an unknown global field.
            other = raw[:5] + bytes.fromhex("02f04101ab") + raw[5:]
            def combine(a, b):
                if len(a) > 0xffff:
                    raise ValueError("regtest PSBT exceeds fixture framing")
                size = bytes([len(a)]) if len(a) < 253 else b"\xfd" + len(a).to_bytes(2, "little")
                return run(binary, b"M", size + a + b)

            merged = combine(signed, other)
            if merged != combine(other, signed) or merged != combine(merged, merged):
                raise RuntimeError("Combiner changed the bytes across orders or self-merge")
            text = round_trip(binary, merged)
            core = rpc("combinepsbt", json.dumps([b64encode(x).decode() for x in (signed, other)]))
            decoded = call("decodepsbt", text)
            if (decoded["psbt_version"] != version or decoded["unknown"]["f041"] != "ab"
                    or decoded != call("decodepsbt", core.strip())):
                raise RuntimeError(f"Core and Rattle disagree on PSBTv{version} {kind} combination")
            analysis = call("analyzepsbt", text)
            if analysis["fee"] * spends.COIN != spends.FEE or not analysis["inputs"][0]["has_utxo"]:
                raise RuntimeError("Core did not find the expected prevout and fee")
            final = call("finalizepsbt", text)
            if not final["complete"]:
                raise RuntimeError(f"Core could not finalize PSBTv{version} {kind}")
            tx = call("decoderawtransaction", final["hex"])
            txin, = tx["vin"]
            if txin["txid"] != txid or txin["vout"] != 0:
                raise RuntimeError("unexpected finalized outpoint")
            valid, = call("testmempoolaccept", json.dumps([final["hex"]]))
            if valid["allowed"] is not True or valid["fees"]["base"] * spends.COIN != spends.FEE:
                raise RuntimeError(f"Core rejected PSBTv{version} {kind}")
            altered = spends.corrupt_signature(bytes.fromhex(final["hex"]), txin, case)
            invalid, = call("testmempoolaccept", json.dumps([altered.hex()]))
            if invalid["allowed"] is not False or "script" not in invalid["reject-reason"].lower():
                raise RuntimeError("Core did not reject the mutated signature")
            print(f"Core verified PSBTv{version} {kind} combination and rejected its mutated signature")
    if call("getrawmempool"):
        raise RuntimeError("regtest mempool must remain empty")


def check(rpc, binary):
    for version in (0, 2):
        shared_range(rpc, binary, version)
    for version in (0, 2):
        above_core_limit(rpc, binary, version)
    check_funding(rpc, binary)
    sign_and_combine(rpc, binary)


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]), wallet=True)
