---
name: verification-checklist
description: Deterministic verification checklist for Rattle, AnTT proofs, Bitcoin consensus, BIP vectors and differential tests.
---

# Verification checklist

1. **Revision.** Confirm the checkout is clean and gate results match the full head SHA.
   Full gates run bazel build //... and bazel test //..., plus Rust differential tests.
   On macOS the evidence is a successful ci workflow run for that SHA and its log.
2. **Rattle and AnTT.** Check that every changed target and its dependencies are proved.
   Reject proved = False, --unproved, checked=off, code-only builds, holes, sorry, axioms,
   FFI assumptions and skipped tests unless Hardik explicitly approved that exact exception
   in telemetry/decisions.jsonl. A .dev run is not a proof verdict.
3. **Specifications.** Compare specs/ and requires/ensures contracts with the cited Bitcoin
   consensus rule or BIP. Check that preconditions do not exclude valid inputs and that
   postconditions state the required behavior rather than a trivial truth.
4. **Bitcoin consensus and BIPs.** Check byte identity, internal versus display hash order,
   canonical encodings, integer bounds, network separation, signature rules and rejection
   of malformed input. Trace expected values to official vectors or independent references.
5. **Differential tests.** Confirm pinned Rust references and Bitcoin Core versions.
   Check that valid, invalid and boundary cases actually ran, and that any disagreement
   is reported. Regtest nodes must use isolated temporary data.
6. **Dependencies.** Confirm each new dependency is pinned and has an audit decision covering
   security, license, proof coverage and API fit.
7. **Repository integrity.** Check that telemetry/decisions.jsonl only gained appended
   records and that no real secrets or unrelated files are committed.
8. **Verdict.** Apply the review rounds and severity rubric in .codex/agents/verifier.toml.
   Return JSON matching telemetry/schemas/verdict.schema.json, with the number of vectors
   checked in vectors_checked.
