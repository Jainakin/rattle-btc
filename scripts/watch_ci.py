#!/usr/bin/env python3
"""Block on GitHub Actions runs for a pull request's current head, or for the local HEAD."""
import argparse
import json
import subprocess
import sys
import time


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def pr_info(pr):
    return json.loads(gh("pr", "view", str(pr), "--json", "headRefOid,headRefName,url"))


def runs(sha):
    data = json.loads(gh("run", "list", "--commit", sha, "--limit", "100", "--json",
                         "databaseId,workflowName,workflowDatabaseId,event,headSha,status,conclusion,url,createdAt"))
    latest = {}
    for r in sorted(data, key=lambda x: x["databaseId"], reverse=True):
        if r["headSha"] == sha and r["event"] in ("pull_request", "push"):
            latest.setdefault((r["workflowName"], r["event"]), r)
    return list(latest.values())


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("pr", type=int, nargs="?", help="pull request number; omit to watch the local HEAD")
    ap.add_argument("--timeout", type=int, default=7200, help="seconds to wait")
    args = ap.parse_args()
    deadline = time.monotonic() + args.timeout
    def current():
        if args.pr is None:
            return subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        return pr_info(args.pr)["headRefOid"]

    sha = current()

    found = runs(sha)
    discovery_end = min(deadline, time.monotonic() + 120)
    while not found and time.monotonic() < discovery_end:
        time.sleep(5)
        found = runs(sha)
    if not found:
        raise RuntimeError(f"no CI runs found for {sha}")

    watched = set()
    while True:
        for r in found:
            rid = r["databaseId"]
            if rid in watched:
                continue
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("timed out waiting for CI")
            p = subprocess.run(
                ["gh", "run", "watch", str(rid), "--exit-status", "--compact", "--interval", "15"],
                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, timeout=remaining,
            )
            watched.add(rid)
            if p.returncode:
                raise RuntimeError(f"CI failed: {r['url']}\n{p.stderr.strip()}")
        found = runs(sha)
        if all(r["databaseId"] in watched for r in found):
            break

    if current() != sha:
        raise RuntimeError("head commit changed while waiting for CI")
    if not found:
        raise RuntimeError(f"no CI runs remain for {sha}")
    for r in found:
        if r["status"] != "completed" or r["conclusion"] != "success":
            raise RuntimeError(f"CI did not succeed: {r['url']} ({r['status']}, {r['conclusion']})")
        print(f"PASS {r['workflowName']}: {r['url']}")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError, subprocess.SubprocessError) as e:
        sys.exit(f"watch_ci: {e}")
