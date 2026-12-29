#!/usr/bin/env python3
"""Prove, compile and run the toolchain smoke test with the Rattle compiler.

Usage: python3 -B scripts/rattle_smoke.py UPSTREAM [WORK]

UPSTREAM is a checkout of anthropics/rattle with the compiler at rattle/build/rattle.
The logic libraries come from that checkout, laid out as upstream's Bazel rules do.
The smoke crate has no dependencies, so this needs neither Bazel nor the standard library.
"""
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "smoke" / "src" / "main.rt"
PROOF = f"Lib.antt={ROOT / 'smoke' / 'proofs' / 'Lib.antt'}"


def call_table(upstream, dest):
    """Rebuild RattleCallTable the way upstream's logic/linux/table/call_table.bzl does."""
    lock = upstream / "rattle/logic/linux/table/model.lock"
    children = {}
    for line in lock.read_text().splitlines():
        digest, path = line.split("  ", 1)
        text = (upstream / "x86-model" / path).read_bytes().decode()
        if text.startswith("-- Copyright "):
            lines = text.split("\n")
            for at, header in enumerate(lines):
                if header.startswith(("-- SPDX-License-Identifier: ", "-- Modified by ")):
                    text = "\n".join(lines[at + 1:])
                    break
                if not header.startswith("--"):
                    break
        if hashlib.sha256(text.encode()).hexdigest() != digest:
            sys.exit(f"smoke: {path} does not match upstream's lock")
        for old in ("X86", "X86User"):
            text = re.sub(rf"(?<![A-Za-z0-9_]){old}\.(?=[A-Z])", "RattleCallTable.", text)
        module = path.split("/", 3)[3]
        out = dest / module
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(text.encode())
        parent = dest
        for part in module.removesuffix(".antt").split("/"):
            children.setdefault(parent, {})[f"pub mod {part}\n"] = None
            parent = parent / part
    for parent, mods in children.items():
        if not Path(f"{parent}.antt").exists():
            (parent / "Lib.antt").write_text("".join(mods))
    return dest


def logic(upstream, work):
    rattle = upstream / "rattle"
    own = dict(re.findall(r'name = "(\w+)",\s*folder = "([^"]+)"', (rattle / "antt/BUILD.bazel").read_text()))
    entries = re.findall(r'"//([^"]+)": "(\w+)"', (rattle / "bazel/BUILD.bazel").read_text())
    if not entries:
        sys.exit("smoke: found no logic libraries in upstream bazel/BUILD.bazel")
    hashes, words = [], []
    for label, name in entries:
        if label.startswith("antt:"):
            folder = rattle / "antt" / own[label[5:]] / "src"
        elif label == "logic/linux/table":
            folder = call_table(upstream, work / "call-table" / "src")
        else:
            folder = rattle / label / "src"
        files = sorted(p.relative_to(folder).as_posix() for p in folder.rglob("*.antt"))
        body = b"".join((folder / f).read_bytes() + b"\0" for f in files)
        digest = hashlib.sha256(len(body).to_bytes(8, "little") + body).hexdigest()
        hashes.append(" ".join([name, digest, *files]) + "\n")
        words += ["--logic", f"{name}={folder}"]
    (work / "logic.hashes").write_text("".join(hashes))
    return ["--logic-hashes", str(work / "logic.hashes"), *words]


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    upstream = Path(sys.argv[1]).resolve()
    work = Path(sys.argv[2] if len(sys.argv) == 3 else tempfile.mkdtemp(prefix="rattle-smoke-")).resolve()
    work.mkdir(parents=True, exist_ok=True)
    compiler = upstream / "rattle/build/rattle"
    common = ["--crate-name", "smoke", "--threads", str(os.cpu_count() or 4), *logic(upstream, work)]
    checked = work / "checked-logic"
    checked.mkdir(exist_ok=True)

    def step(name, output, *args, **kw):
        extra = [] if name == "logic" else ["--checked-logic", str(checked)]
        print(f"+ rattle {name} {Path(args[-1]).name if args else ''}".rstrip(), flush=True)
        return subprocess.run([str(compiler), name, *common, *extra, "--output", str(output), *map(str, args)], **kw)

    step("logic", checked, check=True)
    theorem, program = work / "smoke.theorem", work / "smoke"
    step("theorem", theorem, "--antt", PROOF, SOURCE, check=True)
    step("verdict", program, theorem, check=True)
    subprocess.run([str(program)], check=True, timeout=30)
    print("Proved smoke program exited 0")

    # The same program with a false contract must be refused by the prover.
    text = SOURCE.read_text()
    if "result ≡ 0" not in text:
        sys.exit("smoke: expected the contract 'result ≡ 0'")
    broken = work / "broken.rt"
    broken.write_text(text.replace("result ≡ 0", "result ≡ 1"))
    p = step("theorem", work / "broken.theorem", "--antt", PROOF, broken, capture_output=True, text=True)
    if p.returncode != 1 or "compiler bug" in p.stderr or "goal" not in p.stderr:
        sys.exit(f"smoke: broken contract was not refused as expected (exit {p.returncode})\n{p.stderr}")
    print("Broken contract refused, as expected")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as e:
        sys.exit(f"smoke: {Path(e.cmd[0]).name} {e.cmd[1] if len(e.cmd) > 1 else ''} failed with exit code {e.returncode}")
