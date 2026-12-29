#!/usr/bin/env python3
"""Retire one merged task worktree, preserving its telemetry in the primary checkout."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


def run(args, cwd, check=True):
    p = subprocess.run(args, cwd=cwd, capture_output=True)
    if check and p.returncode:
        raise RuntimeError(f"{' '.join(map(str, args))}: {p.stderr.decode(errors='replace').strip()}")
    return p


def git(cwd, *args):
    return run(["git", "-C", str(cwd), *args], cwd).stdout.decode().strip()


def worktrees(cwd):
    raw = run(["git", "worktree", "list", "--porcelain", "-z"], cwd).stdout.decode()
    result, item = [], {}
    for field in raw.split("\0"):
        if field:
            key, _, value = field.partition(" ")
            item[key] = value
        elif item:
            result.append(item)
            item = {}
    if item:
        result.append(item)
    return result


def inside(path, parent):
    return path == parent or parent in path.parents


def busy(path):
    lsof = shutil.which("lsof") or ("/usr/sbin/lsof" if os.path.exists("/usr/sbin/lsof") else None)
    if not lsof:
        raise RuntimeError("lsof is required to check whether a directory is in use")
    args = [lsof, "-t", "+D", str(path)] if path.is_dir() else [lsof, "-t", "--", str(path)]
    p = subprocess.run(args, capture_output=True)
    if p.stdout.strip():
        return True
    if p.returncode not in (0, 1):
        raise RuntimeError(f"could not check open files in {path}")
    return False


def merged_pr(primary, branch, head=None):
    p = run(["gh", "pr", "list", "--head", branch, "--base", "main", "--state", "merged",
             "--json", "number,headRefName,headRefOid,state", "--limit", "100"], primary)
    for pr in json.loads(p.stdout):
        if pr["headRefName"] == branch and pr["state"] == "MERGED":
            if head is None or pr["headRefOid"] == head:
                return pr
    raise RuntimeError(f"no merged PR matches {branch}" + (f" at {head}" if head else ""))


def task_id(branch):
    m = re.fullmatch(r"refs/heads/agent/(M\d+\.T\d+)", branch)
    if not m:
        raise RuntimeError(f"not a task branch: {branch}")
    return m.group(1)


def check_destination(primary, dest):
    for p in [dest, *dest.parents]:
        if p == primary:
            break
        if p.is_symlink():
            raise RuntimeError(f"symlink in telemetry destination: {p}")
        if p != dest and p.exists() and not p.is_dir():
            raise RuntimeError(f"not a directory: {p}")


def plan_telemetry(primary, wt, task):
    src = wt / "telemetry"
    writes = []
    if not src.exists() and not src.is_symlink():
        return writes
    if src.is_symlink():
        raise RuntimeError(f"telemetry is a symlink: {src}")
    for root, subdirs, files in os.walk(src):
        rootp = Path(root)
        for name in subdirs + files:
            if (rootp / name).is_symlink():
                raise RuntimeError(f"symlink in telemetry: {rootp / name}")
        for name in files:
            p = rootp / name
            if not p.is_file():
                raise RuntimeError(f"unsupported telemetry file: {p}")
            rel = p.relative_to(wt)
            dest = primary / rel
            check_destination(primary, dest)
            data = p.read_bytes()
            if not dest.exists():
                writes.append((dest, data))
                continue
            if not dest.is_file():
                raise RuntimeError(f"cannot preserve telemetry file: {dest}")
            old = dest.read_bytes()
            if old == data:
                continue
            if rel == Path("telemetry/decisions.jsonl"):
                if old.startswith(data):
                    continue
                if data.startswith(old):
                    writes.append((dest, data))
                    continue
                base = git(wt, "merge-base", "HEAD", git(primary, "rev-parse", "HEAD"))
                b = run(["git", "show", f"{base}:telemetry/decisions.jsonl"], wt, check=False)
                common = b.stdout if b.returncode == 0 else b""
                if not old.startswith(common) or not data.startswith(common):
                    raise RuntimeError("decisions.jsonl history changed; refusing to merge telemetry")
                existing = old[len(common):].splitlines()
                additions = [x for x in data[len(common):].splitlines() if x not in existing]
                if additions:
                    prefix = old if not old or old.endswith(b"\n") else old + b"\n"
                    writes.append((dest, prefix + b"".join(x + b"\n" for x in additions)))
                continue
            backup = primary / "telemetry" / "runs" / "retired" / task / rel.relative_to("telemetry")
            check_destination(primary, backup)
            if backup.exists():
                if backup.is_file() and backup.read_bytes() == data:
                    continue
                raise RuntimeError(f"conflicting telemetry backup: {backup}")
            writes.append((backup, data))
    return writes


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("worktree", type=Path)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()
    cwd = Path.cwd().resolve()
    trees = worktrees(cwd)
    primary = Path(trees[0]["worktree"]).resolve()
    if args.worktree.is_symlink():
        raise RuntimeError("worktree path is a symlink")
    wt = args.worktree.resolve()
    entry = next((t for t in trees if Path(t["worktree"]).resolve() == wt), None)
    if entry is None:
        raise RuntimeError(f"not a registered worktree: {wt}")
    if wt == primary:
        raise RuntimeError("refusing to remove the primary checkout")
    if inside(cwd, wt):
        raise RuntimeError("run this command from the primary checkout")
    if "locked" in entry or "prunable" in entry:
        raise RuntimeError("worktree is locked or unavailable")
    branch = entry.get("branch", "")
    task = task_id(branch)
    head = git(wt, "rev-parse", "HEAD")
    pr = merged_pr(primary, branch.removeprefix("refs/heads/"), head)
    status = run(["git", "-C", str(wt), "status", "--porcelain", "-z", "--untracked-files=all"], wt).stdout
    if status:
        raise RuntimeError("worktree has uncommitted or untracked files; commit or preserve them first")
    if busy(wt):
        raise RuntimeError(f"worktree is in use: {wt}")

    for root, subdirs, files in os.walk(wt):
        rp = Path(root)
        for name in subdirs + files:
            p = rp / name
            if name == ".git" and rp != wt:
                raise RuntimeError(f"nested Git repository in worktree: {p}")
            if p.is_dir() and not p.is_symlink() and os.path.ismount(p):
                raise RuntimeError(f"mounted directory in worktree: {p}")
            if name == "telemetry" and rp != wt and not inside(rp, wt / "telemetry"):
                raise RuntimeError(f"nested telemetry directory: {p}")

    writes = plan_telemetry(primary, wt, task)
    common = Path(git(primary, "rev-parse", "--path-format=absolute", "--git-common-dir"))
    if args.dry_run:
        print(f"Would retire {wt} ({task}, PR #{pr['number']}); preserve {len(writes)} telemetry files")
        return

    # Bazel stores outputs outside the worktree. Remove only this idle worktree's output base.
    if (wt / "MODULE.bazel").is_file() and (wt / "bazel-out").is_symlink():
        if not shutil.which("bazel"):
            raise RuntimeError("bazel is needed to remove this worktree's Bazel outputs")
        run(["bazel", "clean", "--expunge"], wt)

    for dest, data in writes:
        dest.parent.mkdir(parents=True, exist_ok=True)
        if dest == primary / "telemetry" / "decisions.jsonl" and dest.exists():
            old = dest.read_bytes()
            if not data.startswith(old):
                raise RuntimeError("decisions.jsonl changed during retirement")
            with dest.open("ab") as f:
                f.write(data[len(old):])
        else:
            with dest.open("xb") as f:
                f.write(data)
        if dest.read_bytes() != data:
            raise RuntimeError(f"telemetry preservation failed: {dest}")

    git(primary, "worktree", "remove", str(wt))
    local = run(["git", "rev-parse", "--verify", branch], primary, check=False)
    if local.returncode == 0 and local.stdout.decode().strip() == head:
        git(primary, "branch", "-D", branch.removeprefix("refs/heads/"))
    record = common / "rattle-btc-retired"
    record.mkdir(exist_ok=True)
    (record / task).write_text(json.dumps({"task": task, "head": head, "pr": pr["number"]}) + "\n")
    print(f"Retired {wt}; telemetry preserved in {primary / 'telemetry'}")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError, KeyError) as e:
        sys.exit(f"retire_worktree: {e}")
