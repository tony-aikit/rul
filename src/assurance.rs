//! Rattle/AnTT-aligned assurance reports for verified Rul programs.
//!
//! This module does **not** change the frozen `.rl` wire format and does not
//! duplicate the verifier. It runs the existing single-pass verifier in the
//! requested mode and emits a deterministic, machine-readable account of:
//! - which properties were checked for this specific artifact at runtime;
//! - which abstract safety rules have separate machine-checked models in AnTT
//!   (the proof assistant from `anthropics/rattle`); and
//! - what neither layer proves (the explicit assurance boundary).
//!
//! The AnTT models are deliberately reported as *model-level* evidence. They
//! are checked independently by `antt check` in CI and are not a refinement
//! proof of the Rust implementation or of the native code generators.

use std::fmt::Write as _;

use crate::aot_macos::sha256_digest;
use crate::bytecode::{RulProgram, RL_FRAME_SIZE, RL_HEADER_SIZE};
use crate::diagnostics::escape_json_string;
use crate::verifier::{
    verify_module, verify_program, verify_shared_library, StaticCostSummary, VerifiedSummary,
    VerifyDiagnostic,
};

/// Stable schema identifier for [`AssuranceReport::to_json`].
pub const ASSURANCE_SCHEMA: &str = "rul-assurance-v1";
/// Exact upstream Rattle commit whose AnTT proof assistant checks the models.
pub const RATTLE_REPOSITORY: &str = "https://github.com/anthropics/rattle";
/// Pinned `anthropics/rattle` commit used by the `verify-rattle-assurance` CI job.
pub const RATTLE_PINNED_COMMIT: &str = "3237c1496bb7566637d2bacf51c67d8c984d4e56";
/// Repository-relative path of the standalone AnTT model project.
pub const RATTLE_FORMAL_PROJECT: &str = "formal/rul-assurance";
/// Command that rechecks the models when AnTT's libraries are mounted.
pub const RATTLE_CHECK_COMMAND: &str = "antt check --no-cache formal/rul-assurance/src";
/// CI job that checks the AnTT models on a pinned upstream Rattle checkout.
pub const RATTLE_CI_JOB: &str = "verify-rattle-assurance";

/// Verification mode selected for an assurance report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssuranceMode {
    /// Self-contained executable (`verify_program`).
    Executable,
    /// Linkable module with possible unresolved imports (`verify_module`).
    Module,
    /// `RLFX` shared library (`verify_shared_library`).
    SharedLibrary,
}

impl AssuranceMode {
    /// Stable lowercase name used by JSON, text, and CLI flags.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executable => "executable",
            Self::Module => "module",
            Self::SharedLibrary => "shared",
        }
    }

    /// Runs the production verifier entry point for this mode.
    ///
    /// # Errors
    /// Returns the exact [`VerifyDiagnostic`] from the production verifier.
    pub fn verify(self, program: &RulProgram) -> Result<VerifiedSummary, VerifyDiagnostic> {
        match self {
            Self::Executable => verify_program(program),
            Self::Module => verify_module(program),
            Self::SharedLibrary => verify_shared_library(program),
        }
    }
}

/// One safety property that the production verifier checks for the artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssuranceClaim {
    /// Stable claim identifier.
    pub id: &'static str,
    /// Plain-language definition of what is checked.
    pub statement: &'static str,
    /// Production check used for this specific artifact.
    pub runtime_evidence: &'static str,
    /// Optional matching abstract AnTT theorem, when a model exists.
    pub formal_model: Option<&'static str>,
}

/// Runtime-checked properties directly relevant to Rattle's safety thesis.
///
/// These claims are scoped to the decoded artifact accepted by the verifier.
/// They are not compiler-correctness, functional-correctness, or liveness
/// claims, and FFI/OS behavior remains outside the guarantee.
pub const RUNTIME_CLAIMS: &[AssuranceClaim] = &[
    AssuranceClaim {
        id: "ssa-topological-order",
        statement: "Every operand references a strictly earlier SSA node in its scope.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: Some("Topology.antt::operand_precedes_node"),
    },
    AssuranceClaim {
        id: "arena-token-linear-ownership",
        statement: "Arena read leases and affine consumes obey the versioned token discipline and fail closed on stale versions or overflow.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: Some("Token.antt::bump-rejects-old"),
    },
    AssuranceClaim {
        id: "bounds-and-refinement-proofs",
        statement: "Shapes, arena lengths, slices, gathers, and refinement witnesses satisfy the verifier's bounds rules without overflow.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: Some("Bounds.antt::in_bounds_index_lt_arena_len"),
    },
    AssuranceClaim {
        id: "capability-gating",
        statement: "Capability-gated operations are accepted only when every required capability bit is granted in the header mask.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: Some("Capability.antt::allows_implies_subset"),
    },
    AssuranceClaim {
        id: "region-typestate",
        statement: "Region ownership, leases, moves, drops, and branch joins follow the verifier's typestate table.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: None,
    },
    AssuranceClaim {
        id: "typed-control-flow-and-locals",
        statement: "Structured control flow, local initialization/type consistency, and operand shapes are checked in one forward pass.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: None,
    },
    AssuranceClaim {
        id: "module-link-contracts",
        statement: "Imported/exported signatures, frame contracts, and capability ceilings are checked; module mode may defer unresolved imports until link.",
        runtime_evidence: "rul::verifier::verify_program_core",
        formal_model: None,
    },
];

/// An independently machine-checked abstract AnTT theorem shipped with Rul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormalModel {
    /// Short identifier used to link runtime claims to formal models.
    pub id: &'static str,
    /// Repository-relative path of the AnTT source file.
    pub path: &'static str,
    /// Fully qualified theorem name imported from the module's root.
    pub theorem: &'static str,
    /// Human-readable statement of what the theorem proves.
    pub statement: &'static str,
}

/// Abstract safety models checked by AnTT, the proof assistant from Rattle.
///
/// These entries describe model-level theorems about the verifier's rules,
/// not a proof of the Rust executable. See the explicit boundary returned by
/// [`AssuranceReport::not_claimed`].
pub const FORMAL_MODELS: &[FormalModel] = &[
    FormalModel {
        id: "Topology.antt::operand_precedes_node",
        path: "formal/rul-assurance/src/Topology.antt",
        theorem: "rul_assurance.Topology.operand_precedes_node",
        statement: "If the modelled edge-ok check (operand < node) is true, the operand index is strictly before the node index.",
    },
    FormalModel {
        id: "Token.antt::bump-rejects-old",
        path: "formal/rul-assurance/src/Token.antt",
        theorem: "rul_assurance.Token.bump-rejects-old",
        statement: "In the unbounded-Nat version model, bumping the version by one makes the previous version no longer accepted.",
    },
    FormalModel {
        id: "Token.antt::bump-version-strict",
        path: "formal/rul-assurance/src/Token.antt",
        theorem: "rul_assurance.Token.bump-version-strict",
        statement: "A modelled version bump strictly increases the version.",
    },
    FormalModel {
        id: "Token.antt::bumpN-version",
        path: "formal/rul-assurance/src/Token.antt",
        theorem: "rul_assurance.Token.bumpN-version",
        statement: "After n modelled bumps, the version equals its initial value plus n.",
    },
    FormalModel {
        id: "Bounds.antt::in_bounds_index_lt_arena_len",
        path: "formal/rul-assurance/src/Bounds.antt",
        theorem: "rul_assurance.Bounds.in_bounds_index_lt_arena_len",
        statement: "If the modelled in_bounds check (i < arenaLen) returns true, the index is strictly below the arena length.",
    },
    FormalModel {
        id: "Capability.antt::allows_implies_subset",
        path: "formal/rul-assurance/src/Capability.antt",
        theorem: "rul_assurance.Capability.allows_implies_subset",
        statement: "When (request AND mask) equals request, every bit set in the request is also set in the mask.",
    },
];

const NOT_CLAIMED: &[&str] = &[
    "functional correctness of the program",
    "correctness or refinement of the .rul assembler, optimizer, interpreter, or AOT code generators",
    "termination when CAP_DIVERGE is set",
    "absence of resource exhaustion, timing side channels, or faults in FFI, the OS, or hardware",
    "soundness of Rattle/AnTT itself; it is a research preview and its kernel is in the trusted base",
    "a machine-checked refinement connecting the abstract AnTT models to the Rust verifier implementation",
    "authenticity or signer identity; the report is unsigned and can be regenerated by anyone",
];

const TRUSTED_BASE: &[&str] = &[
    "Rust compiler and standard library used to build rul",
    "Rul parser/assembler, decoder, and the Rust verifier implementation that runs for this artifact",
    "AnTT kernel and elaborator for the separate abstract-model checks",
    "Kani solver and harnesses for the separate bounded model-checking CI job",
    "OS scheduler, CPU, dynamic loader, and any linked FFI libraries when applicable",
];

/// Deterministic assurance report for one verified Rul artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssuranceReport {
    /// Verification mode used.
    pub mode: AssuranceMode,
    /// Deterministic 64-bit FNV-1a graph hash of the decoded program body.
    pub graph_hash: u64,
    /// SHA-256 of the canonical `.rl` image (binds header, capabilities, output, and all sections).
    pub rl_sha256: [u8; 32],
    /// Canonical `.rl` image length in bytes for this decoded program.
    pub rl_binary_bytes: usize,
    /// Header capability mask.
    pub capability_mask: u64,
    /// Number of arena descriptors.
    pub arenas: usize,
    /// Number of proof-table entries.
    pub proofs: usize,
    /// Number of instruction frames.
    pub nodes: usize,
    /// Section 5a constant-data length.
    pub const_data_bytes: usize,
    /// Section 5b link-metadata length.
    pub link_meta_bytes: usize,
    /// Section 5c FFI-metadata length.
    pub ffi_meta_bytes: usize,
    /// Section 5d export-metadata length.
    pub export_meta_bytes: usize,
    /// Exact summary returned by the production verifier.
    pub summary: VerifiedSummary,
}

impl AssuranceReport {
    /// Verifies `program` in `mode` and builds a deterministic assurance report.
    ///
    /// # Errors
    /// Returns the exact production [`VerifyDiagnostic`] if verification fails.
    pub fn attest(program: &RulProgram, mode: AssuranceMode) -> Result<Self, VerifyDiagnostic> {
        let summary = mode.verify(program)?;
        let rl_bytes = program.to_rl_bytes();
        let rl_binary_bytes = RL_HEADER_SIZE
            .saturating_add(
                program
                    .arenas
                    .len()
                    .saturating_add(program.proofs.len())
                    .saturating_add(program.nodes.len())
                    .saturating_mul(RL_FRAME_SIZE),
            )
            .saturating_add(program.const_data.len())
            .saturating_add(program.link_meta.len())
            .saturating_add(program.ffi_meta.len())
            .saturating_add(program.export_meta.len());
        let rl_sha256 = sha256_digest(&rl_bytes);
        Ok(Self {
            mode,
            graph_hash: program.compute_graph_hash(),
            rl_sha256,
            rl_binary_bytes,
            capability_mask: program.capability_mask,
            arenas: program.arenas.len(),
            proofs: program.proofs.len(),
            nodes: program.nodes.len(),
            const_data_bytes: program.const_data.len(),
            link_meta_bytes: program.link_meta.len(),
            ffi_meta_bytes: program.ffi_meta.len(),
            export_meta_bytes: program.export_meta.len(),
            summary,
        })
    }

    /// Explicit properties that this attestation does **not** establish.
    #[must_use]
    pub fn not_claimed() -> &'static [&'static str] {
        NOT_CLAIMED
    }

    /// Explicit trusted components for this attestation.
    #[must_use]
    pub fn trusted_base() -> &'static [&'static str] {
        TRUSTED_BASE
    }

    /// Renders the report as one RFC 8259 JSON object (no trailing newline).
    #[must_use]
    pub fn to_json(&self, file_label: Option<&str>) -> String {
        let file_json = match file_label {
            Some(file) => format!("\"{}\"", escape_json_string(file)),
            None => "null".to_owned(),
        };
        let shape = escape_json_string(&format!("{:?}", self.summary.output_shape));
        let elem = escape_json_string(&format!("{:?}", self.summary.output_elem));
        let cost_json = format_static_cost_json(self.summary.static_cost);
        let cost_status = self.cost_status();
        let rl_sha256 = self.rl_sha256_hex();
        let claims_json = RUNTIME_CLAIMS
            .iter()
            .map(|claim| {
                let model_json = match claim.formal_model {
                    Some(model) => format!("\"{}\"", escape_json_string(model)),
                    None => "null".to_owned(),
                };
                format!(
                    "{{\"id\":\"{}\",\"status\":\"checked-for-this-artifact\",\"statement\":\"{}\",\"runtime_evidence\":\"{}\",\"formal_model\":{model_json}}}",
                    escape_json_string(claim.id),
                    escape_json_string(claim.statement),
                    escape_json_string(claim.runtime_evidence),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let models_json = FORMAL_MODELS
            .iter()
            .map(|model| {
                format!(
                    "{{\"id\":\"{}\",\"path\":\"{}\",\"theorem\":\"{}\",\"statement\":\"{}\",\"status\":\"model-checked-by-antt-in-ci\"}}",
                    escape_json_string(model.id),
                    escape_json_string(model.path),
                    escape_json_string(model.theorem),
                    escape_json_string(model.statement),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let not_claimed_json = json_string_array(NOT_CLAIMED);
        let trusted_json = json_string_array(TRUSTED_BASE);
        format!(
            "{{\"schema\":\"{ASSURANCE_SCHEMA}\",\"tool\":\"rul\",\"tool_version\":\"{}\",\"mode\":\"{}\",\"file\":{file_json},\"graph_hash\":\"{:#018x}\",\"rl_sha256\":\"{rl_sha256}\",\"rl_binary_bytes\":{},\"capability_mask\":\"{:#x}\",\"counts\":{{\"arenas\":{},\"proofs\":{},\"nodes\":{},\"const_data_bytes\":{},\"link_meta_bytes\":{},\"ffi_meta_bytes\":{},\"export_meta_bytes\":{}}},\"verified_summary\":{{\"node_count\":{},\"fusion_groups\":{},\"output_shape\":\"{shape}\",\"output_elem\":\"{elem}\",\"zero_runtime_bounds_checks\":{},\"cost_status\":\"{cost_status}\",\"static_cost\":{cost_json}}},\"claims\":[{claims_json}],\"formal_models\":{{\"proof_assistant\":\"AnTT\",\"source_repository\":\"{RATTLE_REPOSITORY}\",\"source_commit\":\"{RATTLE_PINNED_COMMIT}\",\"project_path\":\"{RATTLE_FORMAL_PROJECT}\",\"check_command\":\"{RATTLE_CHECK_COMMAND}\",\"ci_job\":\"{RATTLE_CI_JOB}\",\"relationship\":\"partial abstraction: independent abstract models of selected verifier rules, not a refinement proof of the Rust implementation\",\"theorems\":[{models_json}]}},\"not_claimed\":{not_claimed_json},\"trusted_base\":{trusted_json}}}",
            env!("CARGO_PKG_VERSION"),
            self.mode.as_str(),
            self.graph_hash,
            self.rl_binary_bytes,
            self.capability_mask,
            self.arenas,
            self.proofs,
            self.nodes,
            self.const_data_bytes,
            self.link_meta_bytes,
            self.ffi_meta_bytes,
            self.export_meta_bytes,
            self.summary.node_count,
            self.summary.fusion_groups,
            self.summary.zero_runtime_bounds_checks,
        )
    }

    /// Renders a compact human-readable assurance report.
    #[must_use]
    pub fn to_text(&self, file_label: Option<&str>) -> String {
        let file = file_label.unwrap_or("<memory>");
        let mut out = String::new();
        let _ = writeln!(
            out,
            "[RUL ATTEST OK] {file} | Mode={} | GraphHash={:#018x} | RLSha256={} | RLBytes={} | Nodes={} | Arenas={} | Proofs={} | CapabilityMask={:#x}",
            self.mode.as_str(),
            self.graph_hash,
            self.rl_sha256_hex(),
            self.rl_binary_bytes,
            self.nodes,
            self.arenas,
            self.proofs,
            self.capability_mask,
        );
        let _ = writeln!(
            out,
            "  RuntimeVerifier: {} runtime claims checked for this artifact | CostStatus={} | StaticCost={}",
            RUNTIME_CLAIMS.len(),
            self.cost_status(),
            format_static_cost_text(self.summary.static_cost),
        );
        let _ = writeln!(
            out,
            "  FormalModels: AnTT @ {} | separately checked by `{}` in CI job {} | model-level only",
            RATTLE_PINNED_COMMIT, RATTLE_CHECK_COMMAND, RATTLE_CI_JOB,
        );
        for claim in RUNTIME_CLAIMS {
            let _ = writeln!(out, "  Claim[{}]: {}", claim.id, claim.statement);
        }
        for model in FORMAL_MODELS {
            let _ = writeln!(out, "  Model[{}]: {}", model.theorem, model.statement);
        }
        let _ = writeln!(
            out,
            "  Not claimed: functional/compiler correctness, CAP_DIVERGE termination, resource/side-channel/FFI/OS guarantees, AnTT soundness, or a refinement proof from AnTT models to the Rust implementation"
        );
        out
    }

    /// Distinguishes bounded, cap-diverge, deferred-module, and unavailable static cost.
    #[must_use]
    pub fn cost_status(&self) -> &'static str {
        if self.summary.static_cost.is_some() {
            "bounded"
        } else if self.mode == AssuranceMode::Module {
            "deferred-module"
        } else if (self.capability_mask & crate::bytecode::CAP_DIVERGE) != 0 {
            "unbounded-cap-diverge"
        } else {
            "unavailable"
        }
    }

    /// Lowercase hex encoding of [`Self::rl_sha256`].
    #[must_use]
    pub fn rl_sha256_hex(&self) -> String {
        hex_lower(&self.rl_sha256)
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        if let Some(hi) = HEX.get(usize::from(byte >> 4)) {
            out.push(char::from(*hi));
        }
        if let Some(lo) = HEX.get(usize::from(byte & 0x0f)) {
            out.push(char::from(*lo));
        }
    }
    out
}

fn json_string_array(values: &[&str]) -> String {
    let items = values
        .iter()
        .map(|value| format!("\"{}\"", escape_json_string(value)))
        .collect::<Vec<_>>()
        .join(",");
    format!("[{items}]")
}

fn format_static_cost_json(cost: Option<StaticCostSummary>) -> String {
    match cost {
        Some(cost) => format!(
            "{{\"worst_case_steps\":{},\"max_call_depth\":{},\"max_stack_units\":{},\"max_stack_bytes\":{},\"max_region_bytes\":{}}}",
            cost.worst_case_steps,
            cost.max_call_depth,
            cost.max_stack_units,
            cost.max_stack_bytes,
            cost.max_region_bytes,
        ),
        None => "null".to_owned(),
    }
}

fn format_static_cost_text(cost: Option<StaticCostSummary>) -> String {
    match cost {
        Some(cost) => format!(
            "Some(steps={}, depth={}, stack_units={}, stack_bytes={}, region_bytes={})",
            cost.worst_case_steps,
            cost.max_call_depth,
            cost.max_stack_units,
            cost.max_stack_bytes,
            cost.max_region_bytes,
        ),
        None => "None".to_owned(),
    }
}
