import json
from pathlib import Path
import select
import socket
import subprocess
import tempfile


def check_script_classes(rpc):
    path = Path(__file__).resolve().parents[2] / "vectors/script/classes.txt"
    rows = path.read_text().splitlines()
    if not rows:
        raise RuntimeError("no script classification cases")
    for row in rows:
        expected, script = row.split()
        actual = json.loads(rpc("decodescript", script))["type"]
        if actual != expected:
            raise RuntimeError(f"decodescript {script} returned {actual}, expected {expected}")
    print(f"Bitcoin Core matched {len(rows)} script classifications")


def check_script_execution(rpc):
    """Test Core's 15 ADD 16 EQUAL cases on a mature P2SH coinbase without signing."""
    redeem = "5f936087"
    address = json.loads(rpc("decodescript", redeem))["p2sh"]
    blocks = json.loads(rpc("generatetoaddress", "101", address))
    coinbase = json.loads(rpc("getblock", blocks[0], "2"))["tx"][0]
    txid = bytes.fromhex(coinbase["txid"])[::-1].hex()
    p2sh = coinbase["vout"][0]["scriptPubKey"]["hex"]
    vsize = 89
    sats_per_vbyte = 1
    value = (5_000_000_000 - vsize * sats_per_vbyte).to_bytes(8, "little").hex()

    def try_spend(opcode):
        tx = (
            f"0200000001{txid}00000000"
            f"06{opcode}04{redeem}ffffffff"
            f"01{value}17{p2sh}00000000"
        )
        (result,) = json.loads(rpc("testmempoolaccept", json.dumps([tx])))
        return result

    valid = try_spend("51")
    if valid["allowed"] is not True or valid["vsize"] != vsize:
        raise RuntimeError(f"expected a valid {vsize} vB OP_1 spend, got {valid}")
    invalid = try_spend("52")
    if (invalid["allowed"] is not False
            or "false/empty top stack element" not in invalid["reject-reason"]):
        raise RuntimeError(f"expected OP_2 to evaluate to false, got {invalid}")
    print("Bitcoin Core accepted OP_1 and rejected OP_2 in the P2SH spend check")


def check_scripts(rpc):
    check_script_classes(rpc)
    check_script_execution(rpc)


def run_node(port, check, *, wallet=False):
    with tempfile.TemporaryDirectory() as datadir:
        common = ["-chain=regtest", "-noconf", f"-datadir={datadir}", f"-rpcport={port}"]
        server = [
            "bitcoind", *common, f"-disablewallet={int(not wallet)}", "-networkactive=0", "-listen=0",
            "-dnsseed=0", "-fixedseeds=0", "-rpcbind=127.0.0.1", "-rpcallowip=127.0.0.1",
            "-printtoconsole=0", "-startupnotify=printf 1",
        ]

        def rpc(*args, stderr=None):
            return subprocess.check_output(
                ["bitcoin-cli", *common, "-rpcconnect=127.0.0.1", *args], timeout=40, stderr=stderr
            )

        node = subprocess.Popen(server, stdout=subprocess.PIPE)
        with node.stdout:
            try:
                if not select.select([node.stdout], [], [], 30)[0]:
                    raise TimeoutError("bitcoind startup timed out")
                if node.stdout.read(1) != b"1":
                    status = node.wait(timeout=10)
                    log = Path(datadir, "regtest", "debug.log")
                    busy = f"Unable to bind to 127.0.0.1:{port} on this computer."
                    if status == 1 and log.is_file() and busy in log.read_text():
                        return None
                    raise RuntimeError(f"bitcoind failed to start (status {status})")

                network = json.loads(rpc("-rpcwait", "-rpcwaittimeout=30", "getnetworkinfo"))
                if network["version"] != 320200:
                    raise RuntimeError(f"expected Bitcoin Core 32.2, got {network['version']}")
                if network["networkactive"] is not False or network["connections"] != 0:
                    raise RuntimeError("regtest node is not offline")

                initial = json.loads(rpc("getblockchaininfo"))
                if initial["chain"] != "regtest" or initial["blocks"] != 0:
                    raise RuntimeError("expected a fresh regtest chain at height 0")

                hashes = json.loads(rpc("generatetodescriptor", "2", "raw(51)"))
                tip = json.loads(rpc("getblockchaininfo"))
                if len(hashes) != 2 or tip["blocks"] != 2 or tip["bestblockhash"] != hashes[-1]:
                    raise RuntimeError("regtest tip does not match the two mined blocks")

                check(rpc)
                rpc("stop")
                if node.wait(timeout=30) != 0:
                    raise RuntimeError(f"bitcoind exited with status {node.returncode}")
                return hashes[-1]
            finally:
                if node.returncode is None:
                    node.terminate()
                    try:
                        node.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        node.kill()
                        node.wait(timeout=10)


def main(check=check_scripts, *, wallet=False):
    for _ in range(3):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]

        tip = run_node(port, check, wallet=wallet)
        if tip is not None:
            print(f"Bitcoin Core 32.2 regtest verified block 2 at {tip} and stopped cleanly")
            return
        print(f"RPC port {port} was already in use", flush=True)
    raise RuntimeError("RPC port collision on all three startup attempts")


if __name__ == "__main__":
    main()
