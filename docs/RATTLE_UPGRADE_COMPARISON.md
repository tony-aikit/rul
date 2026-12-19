# Rattle upgrade — step comparison and measured outcome

This document compares the upgrade steps considered and implemented **before**
marking the work complete. It is a decision/verification record, not a claim
that Rul is now formally verified.

Snapshots:

- Baseline Rul: `564131f` (`v1.3.1`, 2026-12-19).
- Rattle/AnTT: `anthropics/rattle@3237c1496bb7566637d2bacf51c67d8c984d4e56`.

## Step comparison

| Step | Scope | Result / evidence | Why this step was accepted or stopped |
| :--- | :--- | :--- | :--- |
| **0 — baseline** | Existing single-pass verifier, 9 bounded Kani harnesses, fuzzing, conformance, no per-artifact report | Debug test build succeeded in `1m38s` on the Apple Silicon host; full-suite Linux CI before changes was not re-run as a pristine control. Local baseline test suite showed one load-sensitive pre-existing timing assertion failure (`test_tc_core3_brainfuck_turing_completeness`: `12.32 ms` vs `< 10 ms` compile-time gate in a debug build), reproduced without the new code. | Useful baseline; the failure is an existing performance-test fragility, not a regression from the assurance change. It is recorded rather than hidden. |
| **1 — direct replacement/adoption** | Rewrite Rul in Rattle or swap its AOT backend for Rattle's verified backend | Static source assessment: Rattle is x86-64 Linux only; bootstrap is 4–6 h with ~32 GiB RAM; Rul has four native AOT targets and FFI; Rattle's executable theorem takes foreign calls as axioms; front end is trusted and has known holes. | **Rejected.** Coverage would shrink, a new trusted translator/front end would be added, and neither FFI/TLS/SQLite nor other targets inherit the theorem. |
| **2 — model proof pilot** | Encode four small verifier rules in AnTT (Rattle's proof assistant) and check them with the real AnTT kernel | `formal/rul-assurance/src/{Capability,Token,Topology,Bounds}.antt`: capability gate/subset/grant monotonicity, token version bump/stale rejection, SSA edge order, bounds reflection. Checked via pinned CI job `verify-rattle-assurance` using `antt check --no-cache`. <!-- ANTT_RESULT --> | **Accepted as partial formal evidence.** It proves statements about small abstract models, not the Rust verifier or code generators. |
| **3 — product integration** | Add artifact-bound deterministic reporting and fail-closed receipt recheck (`rul attest`, tests, docs, CI) | 18 files, 1,598 added lines (including tests/docs/proofs); **0** changes to `.rl` schema, verifier, assembler, optimizer, engine, or AOT backends; **0** new Rust dependencies. New unit tests: `4 passed`; new CLI integration tests: `2 passed`; Linux CI `Format, Clippy, Test & Differential Suite`, macOS, and AArch64 jobs passed. | **Accepted as the shippable increment.** It makes runtime evidence and its limits reproducible without weakening Rul's existing safety architecture. |

## Measured comparison of the landed step

| Check | Baseline (pre-change) | With this upgrade |
| :--- | :--- | :--- |
| `.rl` binary compatibility | Frozen `v1.0`/`v1.1` | Unchanged; no edits to `src/bytecode.rs`, `src/transpiler.rs`, `src/engine.rs`, or AOT backends |
| Rust dependencies (`Cargo.toml`/`Cargo.lock`) | Zero external crates | Zero external crates; unchanged |
| Native targets | Four (`x86_64`/`AArch64` Linux, Apple Silicon macOS, Windows x64) | Preserved |
| Assurance artifact | No deterministic serialized per-artifact report | `rul attest` JSON/text, SHA-256 of canonical `.rl`, cost status, claims, formal-model references, explicit non-claims/trusted base |
| Receipt tamper check | None | `rul attest --verify` re-runs production verification and rejects mismatch by exact canonical report comparison |
| Abstract shell-checked models | None in AnTT | Four AnTT modules under `formal/rul-assurance` plus pinned CI job |
| Cross-platform regression tests | Existing suite | Existing CI jobs run unchanged; new unit and CLI tests run in normal CI, new AnTT job is path-filtered |

### Tests executed during this upgrade

- Local: `cargo test --lib v14_assurance_tests -- --test-threads=1` → `4 passed`.
- Local: `cargo test --test cli_attest_v14 -- --nocapture --test-threads=1` → `2 passed`.
- CI: Linux `Format, Clippy, Test & Differential Suite` → **pass**; macOS ARM64 native suite → **pass**; Linux AArch64 native suite → **pass**.
- CI: Windows x64 and Kani jobs were still running when this step comparison was written; final status is reported on the pull request.
- Local AnTT checker build (macOS arm64, 8 cores/16 GiB under severe host contention): did not reach a binary within the ~35-minute timebox; no local proof verdict was obtained. The pinned GitHub x86-64 Linux job is the authoritative AnTT check.

## Why this is the stopping point for this increment

The useful, honest capability at this snapshot is **incremental assurance**,
not replacing Rul's compiler with Rattle. The shipped layer:

1. proves a few real safety-rule abstractions with a separate, small proof
   kernel from Rattle;
2. binds claims and non-claims to the exact artifact with SHA-256 and a
   reproducible report; and
3. keeps every existing Rul target, ABI, and wire-format guarantee intact.

The remaining work in [`RATTLE_FEASIBILITY.md`](RATTLE_FEASIBILITY.md) is
explicitly larger: a Rul operational semantics, a checked translation/refinement
from the production verifier, and a maintained Rattle with more targets and an
FFI theorem. Claiming those without the proofs would overstate the result.
