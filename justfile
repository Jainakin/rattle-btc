export CARGO_INCREMENTAL := "0"

default:
    @just --list

gates:
    python3 -B scripts/gates.py

bootstrap-check:
    python3 -B scripts/gates.py --bootstrap

verify: gates

# Block until CI for a PR, or for the local HEAD, finishes.
watch-ci pr="":
    python3 -B scripts/watch_ci.py {{pr}}

# Push the current task branch and block on its off-Mac Rattle checks in CI.
ci:
    #!/usr/bin/env bash
    set -euo pipefail
    branch=$(git branch --show-current)
    if [ -z "$branch" ] || [ "$branch" = main ]; then
        echo "ci: run this from a task branch" >&2
        exit 1
    fi
    if [ "$(gh api repos/Jainakin/rattle-btc --jq .private)" != false ]; then
        echo "ci: repository is not public; refusing to spend private CI minutes" >&2
        exit 1
    fi
    git push -u origin "$branch"
    python3 -B scripts/watch_ci.py

# Prove and run the smoke test on an x86-64 Linux host with an upstream checkout.
smoke upstream:
    python3 -B scripts/rattle_smoke.py "{{upstream}}"

retire worktree:
    python3 -B scripts/retire_worktree.py "{{worktree}}"

prune:
    python3 -B scripts/cache_prune.py
