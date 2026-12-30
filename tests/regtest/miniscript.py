"""Compare typed Miniscript with Bitcoin Core on offline regtest."""

import json
import subprocess
import sys

import smoke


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


def check(rpc, binary):
    check_context(rpc, binary, 1)
    check_context(rpc, binary, 2)
    print("Core and Rattle matched wsh and tr Miniscript aliases, thresholds and type failures")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
