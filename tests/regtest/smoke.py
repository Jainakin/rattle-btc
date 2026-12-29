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

    from contextlib import ExitStack

    for conflict in [True, False]:
        nodes, dirs, listeners = [], [], []
        with ExitStack() as stack:
            def fail_start(args, *pos, **kwargs):
                if args[0] != "bitcoind":
                    raise RuntimeError("Unexpected RPC before startup")
                dirs.append(Path(next(a.split("=")[1] for a in args if a.startswith("-datadir="))))
                if conflict:
                    port = int(next(a.split("=")[1] for a in args if a.startswith("-rpcport=")))
                    sock = stack.enter_context(socket.socket())
                    sock.bind(("127.0.0.1", port))
                    sock.listen()
                    listeners.append(sock)
                else:
                    args = [*args, "-invalid-regtest-smoke-option"]
                node = launch(args, *pos, **kwargs)
                nodes.append(node)
                return node

            with patch("subprocess.Popen", fail_start):
                try:
                    main()
                except RuntimeError as e:
                    if conflict and "collision on all three" not in str(e):
                        raise
                    if not conflict and "failed to start (status 1)" not in str(e):
                        raise
                    print(f"Expected failure: {e}", flush=True)
                else:
                    raise RuntimeError("Expected startup to fail")
            assert len(nodes) == len(set(dirs)) == (3 if conflict else 1)
            assert all(node.returncode == 1 for node in nodes)
            assert all(not d.exists() for d in dirs)
            assert not select.select(listeners, [], [], 0)[0]
            print(f"Reaped {len(nodes)} failed child processes and removed their datadirs")
