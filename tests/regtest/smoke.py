import json
from pathlib import Path
import select
import socket
import subprocess
import tempfile


def run_node(port):
    with tempfile.TemporaryDirectory() as datadir:
        common = ["-chain=regtest", "-noconf", f"-datadir={datadir}", f"-rpcport={port}"]
        server = [
            "bitcoind", *common, "-disablewallet", "-networkactive=0", "-listen=0",
            "-dnsseed=0", "-fixedseeds=0", "-rpcbind=127.0.0.1", "-rpcallowip=127.0.0.1",
            "-printtoconsole=0", "-startupnotify=printf 1",
        ]

        def rpc(*args):
            return subprocess.check_output(
                ["bitcoin-cli", *common, "-rpcconnect=127.0.0.1", *args], timeout=40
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


def main():
    for _ in range(3):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]

        tip = run_node(port)
        if tip is not None:
            print(f"Bitcoin Core 32.2 regtest reached height 2 at {tip} and stopped cleanly")
            return
        print(f"RPC port {port} was already in use", flush=True)
    raise RuntimeError("RPC port collision on all three startup attempts")


if __name__ == "__main__":
    main()
