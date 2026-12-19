# Rul abstract safety models (AnTT / Rattle)

This standalone AnTT project contains small, independently machine-checked
models of selected rules used by Rul's single-pass verifier. AnTT is the proof
assistant from [`anthropics/rattle`](https://github.com/anthropics/rattle); it is
not Rattle's compiler or MIR logic.

## Check

From the Rul repository root:

```bash
./scripts/check_rattle_models.sh
```

The script uses a checkout of `anthropics/rattle` at pinned commit
`3237c1496bb7566637d2bacf51c67d8c984d4e56`, builds its `antt` binary with the
project's pinned Rust nightly if necessary, and runs `antt check --no-cache` on
`src`. The checkout lives at `.deps/rattle` (ignored by Git) by default; set
`RATTLE_DIR` to another checkout of the same commit and `RATTLE_ANTT_BIN` to an
existing built `antt` binary if desired.

CI runs the same script in the `verify-rattle-assurance` job of
`.github/workflows/rattle-assurance.yml`.

Last verified result: [CI run 50538684524](https://github.com/AIKitLLC/rul/actions/runs/50538684524)
on commit `e60b7a3` reported **5 modules, 27 declarations admitted, 0 rejected,
0 with holes** in `0.64 s`, using AnTT built from the pinned Rattle commit.

## Modules

| File | Abstract rule |
| :--- | :--- |
| `src/Topology.antt` | A successful forward-edge check (`operand < node`) implies the operand index is before the node index. |
| `src/Bounds.antt` | A successful bounds check (`i < arenaLen`) implies `i < arenaLen`. |
| `src/Capability.antt` | `allows req cap` means `(req & cap) == req`; allowed requests are subsets of the mask, containment is transitive, and adding grants preserves allowed requests. |
| `src/Token.antt` | A token version bump rejects the previous version, strictly increases the version, and raises it by `n` after `n` bumps. |

## Trust boundary

These are finite, abstract, model-level theorems over unbounded `ℕ`. They are
**not** a proof of the Rust verifier implementation, fixed-width `u16`
overflow, the assembler, code generation, memory layout, or program functional
correctness. AnTT itself is a research preview and remains in the trusted base.
See [`../../docs/RATTLE_FEASIBILITY.md`](../../docs/RATTLE_FEASIBILITY.md) for
the full assessment and the explicit non-claims emitted by `rul attest`.
