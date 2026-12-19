//! Tests for the Rattle/AnTT-aligned assurance report (`rul attest`).

use crate::assurance::{
    AssuranceMode, AssuranceReport, FORMAL_MODELS, RATTLE_CHECK_COMMAND, RATTLE_CI_JOB,
    RATTLE_PINNED_COMMIT, RATTLE_REPOSITORY, RUNTIME_CLAIMS,
};
use crate::transpiler::assemble_rul;
use crate::verifier::verify_program;

const SMALL_RUL: &str = "\
arena 0 len=4 lane=f64x8
node $a = ArenaInput f64x8 a=0
node $p = Mul f64x8 a=$a b=$a
node $s = ReduceSum f64x1 a=$p
output $s
";

#[test]
fn test_v14_assurance_report_is_deterministic_and_bound_to_artifact() -> Result<(), String> {
    let program = assemble_rul(SMALL_RUL).map_err(|e| e.to_string())?;
    let expected_summary = verify_program(&program).map_err(|e| e.to_string())?;

    let report =
        AssuranceReport::attest(&program, AssuranceMode::Executable).map_err(|e| e.to_string())?;
    assert_eq!(report.summary, expected_summary);
    assert_eq!(report.mode, AssuranceMode::Executable);
    assert_eq!(report.graph_hash, program.compute_graph_hash());
    assert_eq!(
        report.rl_sha256,
        crate::aot_macos::sha256_digest(&program.to_rl_bytes())
    );
    assert_eq!(report.arenas, 1);
    assert_eq!(report.nodes, 3);
    assert_eq!(report.proofs, 0);
    assert_eq!(report.rl_binary_bytes, 64 + 4 * 16);

    let json_a = report.to_json(Some("src/small.rul"));
    let json_b = report.to_json(Some("src/small.rul"));
    assert_eq!(json_a, json_b, "assurance JSON must be deterministic");
    assert!(!json_a.contains('\n'), "JSON must be one line");
    assert!(json_a.starts_with("{\"schema\":\"rul-assurance-v1\""));
    assert!(json_a.contains("\"mode\":\"executable\""));
    assert!(json_a.contains("\"file\":\"src/small.rul\""));
    assert!(json_a.contains(&format!("\"graph_hash\":\"{:#018x}\"", report.graph_hash)));
    assert!(json_a.contains("\"rl_sha256\":\""));
    assert!(json_a.contains("\"rl_binary_bytes\":128"));
    assert!(json_a.contains("\"capability_mask\":\"0x0\""));
    assert!(json_a.contains("\"counts\":{\"arenas\":1,\"proofs\":0,\"nodes\":3,"));
    assert!(json_a.contains("\"verified_summary\":{\"node_count\":3,"));
    assert!(json_a.contains("\"cost_status\":\"bounded\""));
    assert!(json_a.contains("\"proof_assistant\":\"AnTT\""));
    assert!(json_a.contains(RATTLE_REPOSITORY));
    assert!(json_a.contains(RATTLE_PINNED_COMMIT));
    assert!(json_a.contains(RATTLE_CHECK_COMMAND));
    assert!(json_a.contains(RATTLE_CI_JOB));
    assert!(json_a.contains("\"status\":\"checked-for-this-artifact\""));
    assert!(json_a.contains("\"status\":\"model-checked-by-antt-in-ci\""));
    assert!(json_a.contains("not a refinement proof of the Rust implementation"));
    assert!(json_a.contains("\"not_claimed\":["));
    assert!(json_a.contains("functional correctness of the program"));
    assert!(json_a.contains("\"trusted_base\":["));
    assert_eq!(RUNTIME_CLAIMS.len(), 7);
    assert_eq!(FORMAL_MODELS.len(), 6);
    for claim in RUNTIME_CLAIMS {
        assert!(json_a.contains(&format!("\"id\":\"{}\"", claim.id)));
    }
    for model in FORMAL_MODELS {
        assert!(json_a.contains(&format!("\"theorem\":\"{}\"", model.theorem)));
        assert!(json_a.contains(&format!("\"path\":\"{}\"", model.path)));
    }

    let json_none = report.to_json(None);
    assert!(json_none.contains("\"file\":null"));
    Ok(())
}

#[test]
fn test_v14_assurance_json_escapes_file_and_text_states_boundary() -> Result<(), String> {
    let program = assemble_rul(SMALL_RUL).map_err(|e| e.to_string())?;
    let report =
        AssuranceReport::attest(&program, AssuranceMode::Executable).map_err(|e| e.to_string())?;
    let weird = "dir/quote\"and\\slash\n.rul";
    let json = report.to_json(Some(weird));
    assert!(json.contains("dir/quote\\\"and\\\\slash\\n.rul"));
    assert!(!json.contains(&format!("\"file\":\"{weird}\"")));

    let text = report.to_text(Some("src/small.rul"));
    assert!(text.starts_with("[RUL ATTEST OK] src/small.rul | Mode=executable"));
    assert!(text.contains("RuntimeVerifier: 7 runtime claims checked for this artifact"));
    assert!(text.contains("FormalModels: AnTT @ 3237c1496bb7566637d2bacf51c67d8c984d4e56"));
    assert!(text.contains("model-level only"));
    assert!(text.contains("Not claimed: functional/compiler correctness"));
    assert!(text.contains("Model[rul_assurance.Capability.allows_implies_subset]"));
    assert_eq!(AssuranceReport::not_claimed().len(), 7);
    assert_eq!(AssuranceReport::trusted_base().len(), 5);
    Ok(())
}

#[test]
fn test_v14_assurance_modes_use_corresponding_production_verifier() -> Result<(), String> {
    let plugin_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/desktop_host/rul_core/ai_rule_plugin.rul");
    let source = std::fs::read_to_string(&plugin_path).map_err(|e| e.to_string())?;
    let program = assemble_rul(&source).map_err(|e| e.to_string())?;

    let module_report =
        AssuranceReport::attest(&program, AssuranceMode::Module).map_err(|e| e.to_string())?;
    assert_eq!(module_report.mode, AssuranceMode::Module);
    assert!(module_report.summary.static_cost.is_none());
    assert_eq!(module_report.cost_status(), "deferred-module");
    assert!(module_report
        .to_json(Some("plugin.rul"))
        .contains("\"mode\":\"module\""));

    let shared_report = AssuranceReport::attest(&program, AssuranceMode::SharedLibrary)
        .map_err(|e| e.to_string())?;
    assert_eq!(shared_report.mode, AssuranceMode::SharedLibrary);
    assert!(shared_report.summary.static_cost.is_some());
    assert_eq!(shared_report.cost_status(), "bounded");
    assert!(shared_report
        .to_json(Some("plugin.rul"))
        .contains("\"mode\":\"shared\""));

    let diverge_source = "cap DIVERGE\nnode $c = ConstI64 i64x1 const_i64=7\noutput $c\n";
    let diverge = assemble_rul(diverge_source).map_err(|e| e.to_string())?;
    let diverge_report =
        AssuranceReport::attest(&diverge, AssuranceMode::Executable).map_err(|e| e.to_string())?;
    assert!(diverge_report.summary.static_cost.is_none());
    assert_eq!(diverge_report.cost_status(), "unbounded-cap-diverge");
    assert!(diverge_report
        .to_json(Some("diverge.rul"))
        .contains("\"cost_status\":\"unbounded-cap-diverge\""));
    Ok(())
}

#[test]
fn test_v14_assurance_fails_closed_with_same_diagnostic_as_verifier() -> Result<(), String> {
    let bad_rul = "\
node $a = ArenaInput f64x8 a=0
output $a
";
    let program = assemble_rul(bad_rul).map_err(|e| e.to_string())?;
    let expected = verify_program(&program);
    assert!(expected.is_err(), "test fixture must be invalid");

    let report = AssuranceReport::attest(&program, AssuranceMode::Executable);
    assert_eq!(report.err(), expected.err());
    Ok(())
}
