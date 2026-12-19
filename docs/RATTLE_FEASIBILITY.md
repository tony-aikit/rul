# Upgrading Rul with Rattle: feasibility assessment and adopted path

Status: research/engineering decision record for `v1.4` assurance work.

Snapshots reviewed:

- Rul `564131f` (`v1.3.1` main at the start of this work).
- [`anthropics/rattle`](https://github.com/anthropics/rattle) at `3237c1496bb7566637d2bacf51c67d8c984d4e56` ("Initial release", 2026-12-17).

## Executive verdict

Rattle is **not a drop-in upgrade** for Rul and cannot replace Rul's compiler or
AOT backends at this snapshot. It is a research preview limited to x86-64
Linux, its executable guarantees stop at an unverified FFI boundary, and its
toolchain bootstrap needs an x86-64 Linux host with roughly 32 GiB of RAM and
4–6 hours. Rul instead spans Linux x86-64/AArch64, macOS AArch64, and Windows
x86-64 executables and shared libraries (`src/aot.rs`, four `AotTarget`
variants).

The feasible, high-value integration is Rattle's **assurance architecture**:

1. small independently checked proof-kernel models written in AnTT, the proof
   assistant Rattle uses for its logic; and
2. a deterministic, artifact-bound assurance report (`rul attest`) that states
   exactly what was checked, which abstract models exist, and what is **not**
   claimed.

This work ships both, plus a pinned CI job that checks the AnTT models. It does
not pretend that an abstract AnTT theorem is a refinement proof of Rust code or
of the native backends.

## What Rattle actually provides

| Component | Reusable for Rul? | Why |
| :--- | :--- | :--- |
| Rattle source language and compiler | No, not wholesale | Rust-like surface language with contracts; Rattle only targets x86-64 Linux without glibc; no stable Rust embedding API; main compiler build is Bazel-based. |
| Verified MIR → x86-64 Linux backend | No direct reuse | The refinement theorem is tied to Rattle MIR and a model of x86-64/Linux. Rul has 105 frozen opcodes, three additional native targets, regions, capabilities, concurrency, syscalls, FFI, and shared-library ABIs; translating Rul into Rattle MIR would add a new trusted translator. |
| Functional contracts/proof generation | Only as a design reference for a future Rul contract language | Rul has runtime `AssertContract` checks and structural sidecar proof witnesses, not a functional specification/proof calculus. Rattle's standard library contracts and proof generation are incomplete (`rattle/docs/GUIDE.md`, "What is missing"). |
| AnTT proof assistant | Yes, as an external checker for abstract Rul safety models | AnTT has a small kernel, a Rust package/CLI, and an independent slow checker. Models must be Rul-specific; Rattle's existing MIR logic is not reusable. |
| Threat-model/claim-ledger discipline | Yes | Rattle separates verified claims from trust assumptions and reports axioms; `rul attest` adopts the same explicit-boundary approach. |

## Candidate paths compared

| Path | Benefit | Blocker / cost | Decision |
| :--- | :--- | :--- | :--- |
| Rewrite Rul in Rattle | Memory-safety proofs, contracts, one language | Loses 3 of 4 native targets; missing language features and stdlib coverage; FFI not covered by executable theorem; multi-engineer-year effort | Reject |
| Replace/augment Rul AOT with Rattle backend | Potentially verified x86-64 Linux machine code | New translator must encode all Rul semantics and is itself trusted; Rattle supports only one OS/CPU; no drop-in integration | Reject as product path; optional future pure-kernel research spike only |
| Port selected Rul kernels to Rattle | Strong per-kernel theorem with Rattle backend | A second implementation can drift; calling it from Rul crosses FFI, so Rul's executable gains no end-to-end guarantee; narrow pure subset | Future proof-of-value experiment only |
| AnTT-mechanized Rul verifier invariants + Rattle-style assurance report | Directly uses Rattle's proof assistant; no wire-format change; keeps all Rul targets; makes evidence and limits explicit | Models are abstract and do not prove the Rust executable or AOT backends; full Rul semantics remains a long-term research program | **Adopt now** |

## Hard evidence behind the decision

- Rattle's landing README labels it an unmaintained, unaudited research
  preview; its compiler README requires an x86-64 Linux host with AVX2, about
  16 GiB of RAM and 10 GB of disk, and bootstrapping takes 4–6 hours with
  32 GiB of RAM. Its supported target is x86-64 Linux only
  (`rattle/README.md`).
- Rattle proves properties of its MIR and links the backend theorem to a model
  of x86-64/Linux. Calls to foreign code turn contracts into axioms; one false
  axiom voids every guarantee (`rattle/docs/THREAT_MODEL.md`, "With foreign
  code"). Stack/heap exhaustion and side channels are outside the general
  guarantee.
- Rattle's trusted base includes AnTT, its source-to-MIR front end, its logical
  definitions, the machine model, the driver, and the built executable. The
  documented front end has known miscompilations and the threat model lists
  known holes (`rattle/docs/THREAT_MODEL.md`).
- AnTT itself is a standalone Apache-2.0 proof checker with its own kernel,
  elaborator, library, and slow recheck path (`antt/README.md`). It is the only
  part of the Rattle repository that is practical to adopt without also
  adopting Rattle's language, MIR, or x86-64-only backend.
- Rul's assurance baseline is already substantial: single-pass structural
  verification (`src/verifier.rs`), nine bounded Kani harnesses
  (`src/kani_proofs.rs`), 93 structured diagnostics, deterministic fuzzing, and
  differential/conformance tests. What was missing was an input-bound,
  reproducible report that explicitly connects runtime checks, separate formal
  models, and non-claims.
- Licences are compatible: Rattle/AnTT are Apache-2.0; Rul is
  MIT OR Apache-2.0. No Rattle code is vendored by this change; the pinned
  checkout is used only by the optional formal-model CI job.

## What ships in the adopted path

### 1. `rul attest`: artifact-bound assurance report

`rul attest [--module|--shared] [--json] [--output <path>] [file]` verifies the
input through the normal production entry point (`verify_program`,
`verify_module`, or `verify_shared_library`) and emits a deterministic JSON or
text report. `rul attest --verify <saved-report> [--module|--shared] [file]`
re-runs the verifier and compares the saved report byte-for-byte with a freshly
generated canonical report. The report contains:

- `rl_sha256`: SHA-256 of the canonical `.rl` image (header, capability mask,
  output selection, arenas, proofs, nodes, and all sections);
- the existing `graph_hash`, canonical byte length, counts, capability mask,
  output shape/element, zero-bounds-check summary, and bounded static cost when
  available;
- an explicit cost status (`bounded`, `unbounded-cap-diverge`,
  `deferred-module`, or `unavailable`) instead of conflating `null`;
- runtime-checked claims tied to the production verifier;
- AnTT theorem identifiers and the pinned Rattle commit that checks them; and
- explicit `not_claimed` and `trusted_base` lists.

The output is intentionally time-free and path-normalized only where the caller
provides the label. Running `rul attest` again on the same input yields
byte-identical JSON. `--verify` fails closed on a changed input, mode, schema,
tool version, or any other report field.

### 2. AnTT abstract safety models under `formal/rul-assurance`

The standalone AnTT project checks selected abstract rules used by Rul's
verifier: topological forward edges, version bump/stale-version rejection,
refinement-bounds arithmetic, and capability-mask gating. It is a model-level
proof over simple unbounded-Nat abstractions: it does not model fixed-width
u16 overflow, heap layout, the Rust implementation, the assembler, the AOT
code generators, or Rul program functional correctness.

The pinned CI job `verify-rattle-assurance` checks these modules using the real
AnTT binary built from Rattle commit
`3237c1496bb7566637d2bacf51c67d8c984d4e56`. The final run (CI run
`50538684524`, commit `e60b7a3`) reported **5 modules, 27 declarations admitted,
0 rejected, 0 with holes** in `0.64 s`.

### 3. Explicit boundary

The following remain outside the guarantee and must not be inferred from an OK
attestation:

- functional correctness of the verified program;
- correctness/refinement of `.rul` assembly, optimization, interpretation, or
  AOT code generation;
- termination when `CAP_DIVERGE` is set;
- resource exhaustion, timing side channels, OS/hardware faults, or FFI behavior;
- AnTT's own soundness (research preview); and
- a machine-checked link between the AnTT models and the Rust verifier.

## What would make deeper Rattle adoption viable

1. Rattle gaining maintained status and support for more targets/ABIs and a
   stable embeddable compiler interface.
2. A verified FFI story, or a proof-carrying FFI boundary that does not discard
   the executable theorem.
3. A Rul operational semantics and a translation/refinement theorem connecting
   the production verifier (or a rewritten verified verifier) to it.
4. An independent slow-kernel recheck of Rul's certificate terms with no cache
   reuse for the final verdict.

Until then, replacing Rul's verified-by-construction verifier and multi-target
backends with Rattle would reduce coverage while adding a new trusted front end.

## Sources

- [`anthropics/rattle` README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/README.md)
- [`rattle` README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md)
- [`rattle` threat model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md)
- [`antt` README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/antt/README.md)
- Rul [`src/verifier.rs`](../src/verifier.rs), [`src/kani_proofs.rs`](../src/kani_proofs.rs), [`src/aot.rs`](../src/aot.rs), and [`src/assurance.rs`](../src/assurance.rs).
