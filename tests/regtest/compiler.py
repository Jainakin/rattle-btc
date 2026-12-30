"""Check compiled policies against Core and fixed rust-miniscript regtest addresses."""

import json
import subprocess
import sys

import smoke
from miniscript import INTERNAL, KEY_A, KEY_B


# Bitcoin Core 32.2, MIT (vectors/compact-size/COPYING). Strip parity for Tap.
# https://github.com/bitcoin/bitcoin/blob/361336edc54e2215eb48f2f0bbd8974327817145/src/test/miniscript_tests.cpp#L619
KEY_C = "03fff97bd5755eeea420453a14355235d382f6472f8568a18b2f057a1460297556"


def check_context(rpc, binary, op):
    tap = op == 5
    a, b, c = (key[2:] if tap else key for key in (KEY_A, KEY_B, KEY_C))

    def compile_policy(policy):
        request = bytes([op]) + policy.encode("ascii")
        return subprocess.run([binary], input=request, stdout=subprocess.PIPE, timeout=30)

    def descriptor(fragment):
        return f"tr({INTERNAL},{fragment})" if tap else f"wsh({fragment})"

    def case(policy, expected, wsh, tr):
        size, address = tr if tap else wsh
        result = compile_policy(policy)
        if result.returncode or result.stdout != size.to_bytes(8, "big") + expected.encode("ascii"):
            raise RuntimeError(f"expected {size} bytes and {expected} for {policy}, got {result}")
        desc = descriptor(result.stdout[8:].decode("ascii"))
        info = json.loads(rpc("getdescriptorinfo", desc))
        derived = json.loads(rpc("deriveaddresses", f"{desc}#{info['checksum']}"))
        if derived != [address]:
            raise RuntimeError(f"expected {address} for {desc}, got {derived}")

    # BIP 379, CC0-1.0. Use the script bytes alone, without a length prefix.
    # https://github.com/bitcoin/bips/blob/a7f91321f25b5be8d93e901775621c21519e80b7/bip-0379.md#L75-L105
    # rust-miniscript 13.2.0, CC0-1.0. Parse each expected wsh or single-leaf tr,
    # then use Miniscript::encode().len() and Descriptor::address(Network::Regtest).
    # https://github.com/rust-bitcoin/rust-miniscript/tree/783da445c66e72ffd956be8d3c9de5f776e2cde4
    case(f"and(pk({a}),after(144))", f"and_v(v:pk({a}),after(144))",
         (39, "bcrt1qmd2djds43l5mhnm5apsrd73zqsstq3wsv9pwrv9a4kj2yzc7qazq2jjery"),
         (38, "bcrt1p6fag8mr6vfj9erxl44ldnqc4645ncez3yy7uqltcqxlx978pmqvsjm9es3"))
    case(f"or(pk({a}),pk({b}))", f"or_b(pk({a}),s:pk({b}))",
         (72, "bcrt1qd8zxvw55ddy664gmufv5378fwygq6uegkm9zwz349knudghmaf7qyl6y78"),
         (70, "bcrt1pg7jv7ajkme0xt8tcjrgvr4x9494289xj27dhzx3rfrdeljd8prxs9shy73"))
    multi = "multi_a" if tap else "multi"
    case(f"thresh(2,pk({a}),pk({b}),pk({c}))", f"{multi}(2,{a},{b},{c})",
         (105, "bcrt1qv65xkx477htd0kewhe2uy7uglqqu7uaqcj6w86agpgfryre8808qku9wva"),
         (104, "bcrt1pqg8xz5dqu866nkmeywlgfuknh2vquzxfw42a8cp3xhpnheu529zqx7q3sr"))

    unsigned = "after(144)"
    result = compile_policy(unsigned)
    if (result.returncode, result.stdout) != (2, b""):
        raise RuntimeError(f"expected rejection of {unsigned}, got {result}")
    try:
        rpc("getdescriptorinfo", descriptor(unsigned), stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as exc:
        if exc.returncode != 5 or b"witnesses without signature exist" not in exc.stderr:
            raise
    else:
        raise RuntimeError(f"Core accepted {descriptor(unsigned)}")


def check(rpc, binary):
    check_context(rpc, binary, 4)
    check_context(rpc, binary, 5)
    print("Core matched six compiled regtest addresses and rejected both unsigned scripts")


if __name__ == "__main__":
    smoke.main(lambda rpc: check(rpc, sys.argv[1]))
