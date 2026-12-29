# AGENTS.md: rattle-btc

Read this file and PLAN.md before working. This file wins if a task conflicts with it.
Use pstack 0.15.51: pstack:poteto-mode for implementation, /architect before coding,
/blast-radius for follow-up reviews, and /unslop for prose. This repository's rules override
pstack defaults where they differ.

Every role, including main, factory, owners and verifiers, uses gpt-6.3-astra with ultra
reasoning effort. Set CARGO_INCREMENTAL=0 for all Rust differential-test crates.

## Project rules

- Build the six libraries in PLAN.md order. Start as one Bazel monorepo; separate repositories
  under the proposed rattle-bitcoin organization require Hardik's decision.
- Bitcoin consensus rules and official BIPs define expected behavior. Bitcoin Core is the
  reference implementation. Rust Bitcoin libraries are API references and differential oracles.
  If references disagree, stop and report the discrepancy with a reproduction.
- Use integer satoshis and checked arithmetic. Make network, fee rate and signing assumptions
  explicit. Never use real funds, mnemonics or private keys; only public test vectors and
  disposable regtest keys are allowed.
- Pin the Rattle toolchain and every dependency to a full commit. Do not add a dependency
  before its security, license, AnTT coverage and API review is recorded.
- Rattle is an unaudited research preview targeting x86-64 Linux. Do not claim production
  readiness, constant-time behavior, or secret wiping unless separately established.

## Task loop

1. One task = one branch agent/<TASK_ID> = one worktree = one draft PR.
   Create worktrees outside the primary checkout, under ../rattle-btc-worktrees/<TASK_ID>.
   Open the PR early with gh pr create --draft. main never merges or pushes to main;
   only factory merges after independent review and green CI.
2. Before coding, copy tasks/TEMPLATE.md to tasks/<TASK_ID>.md and write a short /architect
   sketch: types, signatures, state owners, AnTT contracts and invariants, and concrete
   finish conditions.
3. Red, then green: write BIP test vectors, differential tests and AnTT proof obligations
   first and observe the expected failure. Then implement until they pass. Take expected
   values from official vectors or independent references, never from the code under test.
4. Iterate with fast targeted checks: bazel run //<crate>:<crate>.dev lists open proof goals
   but gives no verdict; bazel test //<crate>:<test> runs a specific test.
   rattle build --unproved and unproved targets are not acceptable final evidence.
   On macOS, commit and run just ci to execute Rattle checks off the Mac (see CI below).
5. Commit, then run python3 -B scripts/gates.py once on the clean commit. Rerun only if the
   commit changes afterward. The initial skeleton may use --bootstrap.
   On macOS, run just ci instead: the green CI run for that exact commit is the gate evidence.
6. Start a fresh read-only verifier using .codex/agents/verifier.toml. Give it the task file,
   base and head SHAs, gate output (on macOS, the CI run URL and its log), and for later
   rounds the previous verdict and head SHA.
7. Run python3 -B scripts/watch_ci.py <PR> on the pushed commit, then hand off to factory.

## CI

Rattle builds, proofs and tests run in GitHub Actions on ubuntu-24.04, never on the Mac.
.github/workflows/ci.yml runs on every push. It verifies the pinned compiler by SHA-256,
fetches the pinned upstream commit, installs the compiler at $RATTLE_UPSTREAM/rattle/build/rattle,
proves and runs smoke/ with scripts/rattle_smoke.py, and runs scripts/gates.py.

- just ci pushes the current task branch and blocks on gh run watch for that commit.
  just watch-ci [PR] only waits. Both exit nonzero unless CI succeeded.
- Read failures with gh run view <run-id> --log-failed. Save the log for the verifier under
  telemetry/runs/<TASK_ID>/ with gh run view <run-id> --log.
- To change the compiler source, edit RATTLE_URL and RATTLE_DOWNLOAD_SHA256 in ci.yml.
  Keep RATTLE_BIN_SHA256 unless the upstream commit changes. Never drop a checksum.
- CI runs only while this repository is public. Do not add paid or self-hosted runners.
- This repository is public. Keep secrets, personal data, local absolute paths, Codex thread
  IDs and names of private repositories out of commits, PR bodies and comments.

Follow pstack:poteto-mode lifecycle: resume the existing owner inside an active or dirty
checkout. Across clean committed rounds, use a fresh owner if context is heavy. Always use
a fresh read-only verifier, with 0 nested subagents by default; at most 1 read-only helper
is allowed when the diff exceeds 1,500 LOC.

## Review

- Round 1: exhaustive review of main..HEAD against the task and its finish conditions.
- Round 2+: /blast-radius scoped delta. Check prior blockers and majors, prev_head_sha..HEAD,
  and direct callers and invariants. No cold sweep. New Round 2+ findings are allowed only
  for reproducible blocker or major issues with command or proof output.
- blocker/major: an actual Bitcoin consensus, BIP, byte-identity, serialization, cryptographic,
  AnTT proof, public API or CI failure; loss of funds; secret exposure; or an incompatible
  dependency license.
- minor: theoretical local-script TOCTOU, style, or defensive nits. Never reject for minors.
  Record them in the PR and fix them together in one batched follow-up PR before the next
  milestone checkpoint. A minor gets its own PR only if it blocks later work or changes a
  vector that later work depends on.

The verifier returns JSON matching telemetry/schemas/verdict.schema.json. Save verdicts under
telemetry/runs/<TASK_ID>/.

## Keep the workflow lean

scripts/ is frozen against speculative Rejection-to-Guard changes. Do not add a new script,
guard or meta-test just because a review found a problem. Apply pstack's subtract-before-you-add:
fix the root cause, prefer types or behavioral tests, and remove dead code first. Change
scripts only to wire in the real M0 toolchain and tests, or to fix a demonstrated workflow
failure that cannot be fixed more simply.

PR bodies contain the goal, a short summary, gate results, the verifier verdict, limitations,
and links to artifact paths. Never embed base-93/LZMA log blobs or large raw logs.

## Dual-chat handoff

- main builds; factory reviews, answers questions, merges and assigns the next task.
- main never uses interactive question dialogs. For a question, failure or completed PR,
  main sends plain text with codex queue --thread <factory-thread-id> --message "...",
  then ends its turn. Include the task, PR, full head SHA and artifact paths.
- factory responds through the same queue to main. Keep at most one pending message per
  thread; combine messages if necessary. No polling loops or external watchers.
- One-way isolation: main never reads factory's ~/.codex/sessions/* files or other session
  records. factory communicates with main only through queued messages.
- Wait for CI with python3 -B scripts/watch_ci.py <PR>, a blocking process that uses no
  model tokens while waiting.
- If ~/.codex/FACTORY_PAUSED exists, both chats stop immediately and queue no further work.
  Check it at the start of every turn, before pushing, before merging and before cleanup.
- factory stops and asks Hardik at every milestone checkpoint in PLAN.md and on failures
  it cannot resolve within the existing scope. Record Hardik's checkpoint approval in
  telemetry/decisions.jsonl before starting the next milestone.

## Post-merge cleanup

After every PR merge, before starting the next task, factory instructs main to run from the
primary checkout:

1. python3 -B scripts/retire_worktree.py <worktree>
2. python3 -B scripts/cache_prune.py
3. Delete that merged task's /private/tmp/rattle-btc-<task>* scratch directory, if any remains.
   Use the lowercase task ID: /private/tmp/rattle-btc-m0.t01 or
   /private/tmp/rattle-btc-m0.t01-<suffix>. Delete only the exact merged task's paths;
   never touch active tasks' directories.
4. Run docker builder prune -f if Docker was used by that task. Defer this if another project
   is building with Docker, because the build cache is shared by the Docker daemon.
   Never prune Docker volumes or networks.

Keep ~/.cargo, telemetry/, .git/ and refs/bootstrap/* untouched. Preserve telemetry from a
retired worktree by copying it into the primary checkout, which retire_worktree.py does.
If cleanup refuses, report the reason instead of forcing deletion.

## Hard rules

- Never weaken gates or proofs. sorry, holes, axioms, unproved targets, disabled proofs and
  skipped tests are forbidden without explicit Hardik sign-off recorded in
  telemetry/decisions.jsonl.
- Never force-push. Never pay for CI or other services.
- telemetry/decisions.jsonl is strictly append-only. Append one JSON object per line with
  at, task, kind and decision fields.
- Do not create GitHub repositories or organizations without Hardik's approval.
