#!/usr/bin/env python3
"""Prune retired tasks' scratch directories and stale local build caches."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
from retire_worktree import busy, git, inside, merged_pr, worktrees

TMP = Path("/private/tmp")
SCRATCH = re.compile(r"rattle-btc-(m\d+\.t\d+)(?:[-_.].*)?", re.IGNORECASE)


def protected(path, trees):
    if path.is_symlink():
        return "symlink"
    if path.stat().st_uid != os.getuid():
        return "owned by another user"
    for t in trees:
        wt = Path(t["worktree"]).resolve()
        if inside(wt, path) or inside(path, wt / "telemetry") or inside(path, wt / ".git"):
            return "contains or belongs to a protected checkout path"
    if inside(Path.cwd().resolve(), path):
        return "current directory"
    if path.is_dir():
        for root, dirs, files in os.walk(path):
            rp = Path(root)
            if os.path.ismount(rp):
                return "contains a mount point"
            for name in dirs + files:
                if name in (".git", "telemetry"):
                    return f"contains protected {name}"
    return None


def stale(path, cutoff):
    if path.lstat().st_mtime >= cutoff:
        return False
    for root, dirs, files in os.walk(path):
        for name in dirs + files:
            if (Path(root) / name).lstat().st_mtime >= cutoff:
                return False
    return True


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--task", help="also clean scratch for this merged task, e.g. M0.T01")
    ap.add_argument("--days", type=int, default=7, help="age after which local build caches are stale")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()
    if args.days < 0:
        ap.error("--days must be non-negative")

    trees = worktrees(Path.cwd())
    primary = Path(trees[0]["worktree"]).resolve()
    common = Path(git(primary, "rev-parse", "--path-format=absolute", "--git-common-dir"))
    records = common / "rattle-btc-retired"
    tasks = {p.name.upper() for p in records.iterdir()} if records.is_dir() else set()
    if args.task:
        task = args.task.upper()
        if not re.fullmatch(r"M\d+\.T\d+", task):
            ap.error("--task must look like M0.T01")
        tasks.add(task)

    active = set()
    for t in trees:
        branch = t.get("branch", "")
        if branch.startswith("refs/heads/agent/"):
            active.add(branch.removeprefix("refs/heads/agent/").upper())
    branches = git(primary, "for-each-ref", "--format=%(refname:short)", "refs/heads/agent/").splitlines()
    active.update(b.removeprefix("agent/").upper() for b in branches)

    candidates = []
    verified = {}
    if TMP.is_dir():
        for p in sorted(TMP.iterdir()):
            match = SCRATCH.fullmatch(p.name)
            if not match:
                continue
            task = match.group(1).upper()
            if task not in tasks:
                continue
            if task in active:
                print(f"Keep {p}: {task} still has a local branch or worktree")
                continue
            if task not in verified:
                try:
                    merged_pr(primary, f"agent/{task}")
                    verified[task] = True
                except RuntimeError as e:
                    print(f"Keep {p}: {e}")
                    verified[task] = False
            if verified[task]:
                candidates.append(p)

    cutoff = time.time() - args.days * 86400
    # Only known generated directories in the primary checkout. Never touch shared caches.
    for rel in ["target", "differential/target", "build"]:
        p = primary / rel
        if not p.exists() and not p.is_symlink():
            continue
        if p.is_symlink():
            print(f"Keep {p}: symlink")
            continue
        if not p.is_dir():
            continue
        tracked = git(primary, "ls-files", "--", rel)
        ignored = subprocess.run(["git", "check-ignore", "-q", "--", rel + "/"], cwd=primary).returncode == 0
        if tracked or not ignored:
            print(f"Keep {p}: tracked or not ignored")
            continue
        if stale(p, cutoff):
            candidates.append(p)

    for p in candidates:
        reason = protected(p, trees)
        if not reason and busy(p):
            reason = "in use"
        if reason:
            print(f"Keep {p}: {reason}")
            continue
        print(("Would remove " if args.dry_run else "Remove ") + str(p))
        if not args.dry_run:
            if p.is_dir():
                shutil.rmtree(p)
            else:
                p.unlink()


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError) as e:
        sys.exit(f"cache_prune: {e}")
