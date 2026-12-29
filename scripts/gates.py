#!/usr/bin/env python3
"""Run the repository gates once on a clean commit."""
import argparse
import ast
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]

# M0 adds the actual differential and Bitcoin Core commands here once those harnesses exist.
# Each entry is an argument list executed from the repository root.
INTEGRATION_COMMANDS = []

REQUIRED = [
    "AGENTS.md", "PLAN.md", ".codex/config.toml", ".codex/agents/verifier.toml",
    ".agents/skills/verification-checklist/SKILL.md", "tasks/TEMPLATE.md",
    "telemetry/schemas/verdict.schema.json", "telemetry/decisions.jsonl",
]


def git(*args, check=True):
    p = subprocess.run(["git", *args], cwd=ROOT, capture_output=True)
    if check and p.returncode:
        raise RuntimeError(p.stderr.decode(errors="replace").strip())
    return p


def clean_head():
    status = git("status", "--porcelain", "--untracked-files=all").stdout
    if status:
        raise RuntimeError("commit or remove working-tree changes before running gates")
    return git("rev-parse", "HEAD").stdout.decode().strip()


def repository_checks(base):
    for name in REQUIRED:
        if not (ROOT / name).is_file():
            raise RuntimeError(f"missing required file: {name}")
    tracked = [x for x in git("ls-files", "-z").stdout.decode().split("\0") if x]
    for name in tracked:
        p = ROOT / name
        if name.endswith(".py"):
            ast.parse(p.read_text(), filename=name)
        elif name.endswith(".toml"):
            tomllib.loads(p.read_text())
        elif name.endswith(".json"):
            json.loads(p.read_text())
        elif name.endswith(".jsonl") and name.startswith("telemetry/"):
            for n, line in enumerate(p.read_text().splitlines(), 1):
                if not line.strip():
                    raise RuntimeError(f"{name}:{n}: empty record")
                json.loads(line)

    if base is None:
        for candidate in ("origin/main", "main"):
            if git("rev-parse", "--verify", "--quiet", candidate, check=False).returncode == 0:
                base = candidate
                break
    if base:
        ancestor = git("merge-base", base, "HEAD").stdout.decode().strip()
        old = git("show", f"{ancestor}:telemetry/decisions.jsonl", check=False)
        if old.returncode == 0:
            current = (ROOT / "telemetry/decisions.jsonl").read_bytes()
            if not current.startswith(old.stdout):
                raise RuntimeError("telemetry/decisions.jsonl is append-only")
    git("diff", "--check", "HEAD")
    if base:
        git("diff", "--check", f"{base}...HEAD")
    return tracked


def proof_checks(tracked):
    # Approved exceptions are recorded by Hardik in telemetry/decisions.jsonl.
    approvals = set()
    for line in (ROOT / "telemetry/decisions.jsonl").read_text().splitlines():
        d = json.loads(line)
        if isinstance(d, dict) and d.get("kind") == "verification-exception" and d.get("approved_by") == "Hardik":
            approvals.add((d.get("file"), d.get("setting")))
    pattern = re.compile(
        r"\bproved\s*=\s*False\b|\bproves_on_build\s*=\s*False\b|"
        r"\bunproved(?:_tests)?\s*=\s*\[\s*[^\]\s]|"
        r"\baxioms\s*=\s*\[\s*[^\]\s]|--unproved\b|--define(?:=|\s+)checked=off\b|"
        r"--output_groups(?:=|\s+)code\b"
    )
    for name in tracked:
        p = Path(name)
        if p.name in ("BUILD", "BUILD.bazel", ".bazelrc", "MODULE.bazel") or p.suffix == ".bzl":
            text = (ROOT / p).read_text()
            for match in pattern.finditer(text):
                setting = match.group(0)
                if (name, setting) not in approvals:
                    raise RuntimeError(f"{name}: proof-disabling setting or axiom: {setting}")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--base", help="base revision for append-only and diff checks")
    ap.add_argument("--bootstrap", action="store_true",
                    help="check the initial documentation-only skeleton before M0.T01")
    args = ap.parse_args()
    head = clean_head()
    tracked = repository_checks(args.base)

    if args.bootstrap:
        # smoke/ holds only the toolchain smoke test that CI runs through scripts/rattle_smoke.py.
        sources = [p for p in tracked if Path(p).suffix in (".rt", ".antt") and not p.startswith("smoke/")]
        if (ROOT / "MODULE.bazel").exists() or sources:
            raise RuntimeError("--bootstrap is only for the initial skeleton; run the full gates")
        print(f"Bootstrap checks passed at {head}; no Rattle workspace exists yet")
        return

    if not (ROOT / "MODULE.bazel").is_file():
        raise RuntimeError("MODULE.bazel is missing; M0.T01 creates the workspace. Use --bootstrap only for the initial skeleton.")

    proof_checks(tracked)
    commands = [
        ["bazel", "build", "//..."],
        ["bazel", "test", "//..."],
    ]
    if (ROOT / "differential/Cargo.toml").is_file():
        commands.append(["cargo", "test", "--locked", "--manifest-path", "differential/Cargo.toml"])
    commands.extend(INTEGRATION_COMMANDS)

    env = dict(os.environ, CARGO_INCREMENTAL="0", PYTHONDONTWRITEBYTECODE="1")
    seen = set()
    for command in commands:
        key = tuple(command)
        if key in seen:
            continue
        seen.add(key)
        print("+ " + " ".join(command), flush=True)
        p = subprocess.run(command, cwd=ROOT, env=env)
        if p.returncode:
            raise RuntimeError(f"gate failed with exit code {p.returncode}: {' '.join(command)}")

    if clean_head() != head:
        raise RuntimeError("HEAD changed while gates were running")
    print(f"All gates passed at {head}")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError, SyntaxError) as e:
        sys.exit(f"gates: {e}")
