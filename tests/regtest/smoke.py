"""Mine two blocks on an isolated Bitcoin Core regtest node."""

import json
import socket
import subprocess
import tempfile


def main():
    with tempfile.TemporaryDirectory() as datadir:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]

        common = ["-chain=regtest", "-noconf", f"-datadir={datadir}", f"-rpcport={port}"]
        server = [
            "bitcoind", *common, "-disablewallet", "-networkactive=0", "-listen=0",
            "-dnsseed=0", "-fixedseeds=0", "-rpcbind=127.0.0.1", "-rpcallowip=127.0.0.1",
            "-printtoconsole=0",
        ]

        def rpc(*args):
            return subprocess.check_output(
                ["bitcoin-cli", *common, "-rpcconnect=127.0.0.1", *args], timeout=40
            )

        with subprocess.Popen(server) as node:
            try:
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
            finally:
                if node.returncode is None:
                    node.terminate()
                    try:
                        node.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        node.kill()

    print(f"Bitcoin Core 32.2 regtest reached height 2 at {hashes[-1]} and stopped cleanly")


if __name__ == "__main__":
    import select
    from unittest.mock import patch

    launch = subprocess.Popen
    with socket.socket() as other:
        def collide(args, *pos, **kwargs):
            if args[0] == "bitcoind" and other.getsockname()[1] == 0:
                port = int(next(a.split("=")[1] for a in args if a.startswith("-rpcport=")))
                other.bind(("127.0.0.1", port))
                other.listen()
                print(f"Occupied the selected RPC port {port} before bitcoind launch", flush=True)
            return launch(args, *pos, **kwargs)

        with patch("subprocess.Popen", collide):
            try:
                main()
            finally:
                if select.select([other], [], [], 0)[0]:
                    raise RuntimeError("CLI connected to the competing listener")
        if other.getsockname()[1] == 0:
            raise RuntimeError("Missing competing listener")
        print("No connection reached the competing listener")
