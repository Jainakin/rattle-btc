# rattle-btc

An experiment in building Bitcoin libraries in [Rattle](https://github.com/anthropics/rattle) with AnTT proofs, aiming at equivalents of rust-bitcoin, rust-miniscript and BDK.

This repository is at the setup stage. It has a plan, workflow files and a toolchain smoke test, and no library code yet. Rattle is an unaudited research preview.

- [PLAN.md](PLAN.md): milestones and scope
- [AGENTS.md](AGENTS.md): development workflow
- [smoke/](smoke): a small proved program that CI builds and runs

## CI

Rattle needs x86-64 Linux with AVX2, so checks run in GitHub Actions. The workflow verifies a pinned compiler by SHA-256 and takes the logic libraries from the matching upstream commit.

On an x86-64 Linux host, with the compiler at `UPSTREAM/rattle/build/rattle`:

```sh
python3 -B scripts/rattle_smoke.py UPSTREAM
```
