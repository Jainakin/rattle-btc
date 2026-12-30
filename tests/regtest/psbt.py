"""Exchange public PSBT test data with an isolated Bitcoin Core 32.2 node."""

from base64 import b64decode, b64encode
import json
import subprocess
import sys

import smoke


CORE_LIMIT = 0x02000000
SCOPES = ("global", "input", "output")


def round_trip(binary, raw):
    def run(op, data):
        return subprocess.check_output([binary], input=op + data, timeout=30)

    text = run(b"E", raw)
    if text != b64encode(raw) or run(b"D", text) != raw or run(b"B", raw) != raw:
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


def above_core_limit(rpc, binary, version):
    for scope in SCOPES:
        for proprietary in (False, True):
            for number in (CORE_LIMIT + 1, 2**64 - 1):
                raw, _ = example(version, scope, proprietary, number)
                text = round_trip(binary, raw)
                try:
                    rpc("decodepsbt", text, stderr=subprocess.PIPE)
                except subprocess.CalledProcessError as exc:
                    if (exc.returncode != 22 or b"error code: -22\n" not in exc.stderr
                            or b"ReadCompactSize(): size too large" not in exc.stderr):
                        raise
                else:
                    raise RuntimeError("Core's PSBT identifier ceiling changed")
    print(f"Rattle preserved 12 PSBTv{version} identifiers above the Core limit. Core returned -22 for each.")


def check(rpc, binary):
    for version in (0, 2):
        shared_range(rpc, binary, version)
    for version in (0, 2):
        above_core_limit(rpc, binary, version)


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
