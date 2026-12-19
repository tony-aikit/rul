//! End-to-end CLI tests for `rul attest` (Rattle/AnTT-aligned assurance reports).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::todo)]
#![deny(clippy::unimplemented)]
#![deny(clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;

const SMALL_RUL: &str = "\
arena 0 len=4 lane=f64x8
node $a = ArenaInput f64x8 a=0
node $p = Mul f64x8 a=$a b=$a
node $s = ReduceSum f64x1 a=$p
output $s
";

fn run_attest(bin: &str, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(bin)
        .arg("attest")
        .args(args)
        .output()
        .map_err(|e| e.to_string())
}

fn plugin_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/desktop_host/rul_core/ai_rule_plugin.rul")
}

#[test]
fn test_cli_rul_attest_text_json_output_and_determinism() -> Result<(), String> {
    let rul_bin = env!("CARGO_BIN_EXE_rul");
    let work_dir =
        std::env::temp_dir().join(format!("rul_cli_attest_v14_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
    let rul_path = work_dir.join("small.rul");
    std::fs::write(&rul_path, SMALL_RUL).map_err(|e| e.to_string())?;
    let rul_arg = rul_path.to_string_lossy().into_owned();

    // 1. Human-readable report states both the runtime evidence and the boundary.
    let out_text = run_attest(rul_bin, &[&rul_arg])?;
    assert!(
        out_text.status.success(),
        "rul attest text failed: stderr={}",
        String::from_utf8_lossy(&out_text.stderr)
    );
    let text = String::from_utf8_lossy(&out_text.stdout).into_owned();
    assert!(text.starts_with("[RUL ATTEST OK]"));
    assert!(text.contains("| Mode=executable |"));
    assert!(text.contains("| Nodes=3 | Arenas=1 | Proofs=0 |"));
    assert!(text.contains("RuntimeVerifier: 7 runtime claims checked for this artifact"));
    assert!(text.contains("FormalModels: AnTT @ 3237c1496bb7566637d2bacf51c67d8c984d4e56"));
    assert!(text.contains("model-level only"));
    assert!(text.contains("Not claimed: functional/compiler correctness"));

    // 2. JSON report is a deterministic single-line RFC 8259 object.
    let out_json = run_attest(rul_bin, &["--json", &rul_arg])?;
    assert!(
        out_json.status.success(),
        "rul attest --json failed: stderr={}",
        String::from_utf8_lossy(&out_json.stderr)
    );
    let json = String::from_utf8_lossy(&out_json.stdout).into_owned();
    let trimmed = json.trim();
    assert!(trimmed.starts_with('{') && trimmed.ends_with('}'));
    assert!(!trimmed.contains('\n'));
    for needle in [
        "\"schema\":\"rul-assurance-v1\"",
        "\"tool\":\"rul\"",
        "\"mode\":\"executable\"",
        "\"graph_hash\":\"0x",
        "\"rl_binary_bytes\":128",
        "\"capability_mask\":\"0x0\"",
        "\"proof_assistant\":\"AnTT\"",
        "\"source_commit\":\"3237c1496bb7566637d2bacf51c67d8c984d4e56\"",
        "\"ci_job\":\"verify-rattle-assurance\"",
        "\"status\":\"model-checked-by-antt-in-ci\"",
        "not a refinement proof of the Rust implementation",
        "\"not_claimed\":[",
    ] {
        assert!(
            trimmed.contains(needle),
            "missing `{needle}` in JSON: {trimmed}"
        );
    }
    let out_json_again = run_attest(rul_bin, &["--json", &rul_arg])?;
    assert!(out_json_again.status.success());
    assert_eq!(
        out_json.stdout, out_json_again.stdout,
        "two attestation runs must be byte-identical"
    );

    // 3. `--output` writes exactly the emitted report and keeps stdout empty.
    let out_path = work_dir.join("small.attest.json");
    let out_arg = out_path.to_string_lossy().into_owned();
    let out_write = run_attest(rul_bin, &["--json", "--output", &out_arg, &rul_arg])?;
    assert!(
        out_write.status.success(),
        "rul attest --output failed: stderr={}",
        String::from_utf8_lossy(&out_write.stderr)
    );
    assert!(out_write.stdout.is_empty());
    let written = std::fs::read(&out_path).map_err(|e| e.to_string())?;
    assert_eq!(written, out_json.stdout);

    // 3a. `--verify` re-runs verification and compares the saved canonical JSON exactly.
    let verified = run_attest(rul_bin, &["--verify", &out_arg, &rul_arg])?;
    assert!(
        verified.status.success(),
        "rul attest --verify failed: stderr={}",
        String::from_utf8_lossy(&verified.stderr)
    );
    let verified_text = String::from_utf8_lossy(&verified.stdout).into_owned();
    assert!(verified_text.starts_with("[RUL ATTEST VERIFIED]"));
    assert!(verified_text.contains(&format!("Report={out_arg}")));
    let verified_json = run_attest(rul_bin, &["--json", "--verify", &out_arg, &rul_arg])?;
    assert!(verified_json.status.success());
    assert_eq!(verified_json.stdout, out_json.stdout);

    // 3b. A tampered report, wrong mode, or stale tool version is rejected fail-closed.
    let saved_json = String::from_utf8_lossy(&out_json.stdout).into_owned();
    let tampered_path = work_dir.join("tampered.attest.json");
    let tampered = saved_json.replace("\"mode\":\"executable\"", "\"mode\":\"shared\"");
    assert_ne!(tampered, saved_json);
    std::fs::write(&tampered_path, tampered).map_err(|e| e.to_string())?;
    let tampered_arg = tampered_path.to_string_lossy().into_owned();
    let verify_tampered = run_attest(rul_bin, &["--verify", &tampered_arg, &rul_arg])?;
    assert!(!verify_tampered.status.success());
    assert!(String::from_utf8_lossy(&verify_tampered.stderr).contains("does not match"));

    let stale_path = work_dir.join("stale.attest.json");
    let stale = saved_json.replacen("\"tool_version\":\"", "\"tool_version\":\"tampered", 1);
    assert_ne!(stale, saved_json);
    std::fs::write(&stale_path, stale).map_err(|e| e.to_string())?;
    let stale_arg = stale_path.to_string_lossy().into_owned();
    let verify_stale = run_attest(rul_bin, &["--json", "--verify", &stale_arg, &rul_arg])?;
    assert!(!verify_stale.status.success());
    let stale_out = String::from_utf8_lossy(&verify_stale.stdout).into_owned();
    assert!(stale_out.contains("\"status\":\"error\""));
    assert!(stale_out.contains("does not match"));

    let verify_wrong_mode = run_attest(rul_bin, &["--module", "--verify", &out_arg, &rul_arg])?;
    assert!(!verify_wrong_mode.status.success());
    assert!(String::from_utf8_lossy(&verify_wrong_mode.stderr).contains("does not match"));

    // 4. `--output` also works in text mode.
    let text_out = work_dir.join("small.attest.txt");
    let text_arg = text_out.to_string_lossy().into_owned();
    let out_text_write = run_attest(rul_bin, &["-o", &text_arg, &rul_arg])?;
    assert!(out_text_write.status.success());
    assert_eq!(
        std::fs::read_to_string(&text_out).map_err(|e| e.to_string())?,
        text
    );
    let verified_text_report = run_attest(rul_bin, &["--verify", &text_arg, &rul_arg])?;
    assert!(
        verified_text_report.status.success(),
        "verifying a saved text report failed: stderr={}",
        String::from_utf8_lossy(&verified_text_report.stderr)
    );

    // 5. Help advertises the new command.
    let help = Command::new(rul_bin)
        .arg("help")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("attest [--module|--shared] [--json]"));

    let _ = std::fs::remove_dir_all(&work_dir);
    Ok(())
}

#[test]
fn test_cli_rul_attest_modes_errors_and_fail_closed_behavior() -> Result<(), String> {
    let rul_bin = env!("CARGO_BIN_EXE_rul");
    let work_dir =
        std::env::temp_dir().join(format!("rul_cli_attest_v14_err_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;

    // 1. Module and shared modes select the matching production verifier.
    let plugin = plugin_path();
    let plugin_arg = plugin.to_string_lossy().into_owned();
    let mod_out = run_attest(rul_bin, &["--module", &plugin_arg])?;
    assert!(
        mod_out.status.success(),
        "attest --module failed: stderr={}",
        String::from_utf8_lossy(&mod_out.stderr)
    );
    let mod_text = String::from_utf8_lossy(&mod_out.stdout).into_owned();
    assert!(mod_text.contains("| Mode=module |"));
    assert!(mod_text.contains("StaticCost=None"));

    let shared_out = run_attest(rul_bin, &["--shared", "--json", &plugin_arg])?;
    assert!(
        shared_out.status.success(),
        "attest --shared failed: stderr={}",
        String::from_utf8_lossy(&shared_out.stderr)
    );
    let shared_json = String::from_utf8_lossy(&shared_out.stdout).into_owned();
    assert!(shared_json.contains("\"mode\":\"shared\""));
    assert!(!shared_json.contains("\"static_cost\":null"));

    // 2. Verification failure exits non-zero; JSON error branch stays valid single-line JSON.
    let bad_path = work_dir.join("bad.rul");
    std::fs::write(&bad_path, "node $a = ArenaInput f64x8 a=0\noutput $a\n")
        .map_err(|e| e.to_string())?;
    let bad_arg = bad_path.to_string_lossy().into_owned();
    let bad_json = run_attest(rul_bin, &["--json", &bad_arg])?;
    assert!(
        !bad_json.status.success(),
        "invalid program must fail closed"
    );
    let bad_json_text = String::from_utf8_lossy(&bad_json.stdout).into_owned();
    let bad_trimmed = bad_json_text.trim();
    assert!(bad_trimmed.starts_with('{') && bad_trimmed.ends_with('}'));
    assert!(!bad_trimmed.contains('\n'));
    assert!(bad_trimmed.contains("\"status\":\"error\""));
    assert!(bad_trimmed.contains("\"diagnostic\":{"));

    let bad_text = run_attest(rul_bin, &[&bad_arg])?;
    assert!(!bad_text.status.success());
    assert!(bad_text.stdout.is_empty());
    let bad_stderr = String::from_utf8_lossy(&bad_text.stderr).into_owned();
    assert!(bad_stderr.contains("Error:"));
    assert!(!bad_stderr.contains("panicked"));

    // 3. Missing/invalid arguments fail cleanly and unknown flags are rejected.
    let both_modes = run_attest(rul_bin, &["--module", "--shared", &bad_arg])?;
    assert!(!both_modes.status.success());
    assert!(String::from_utf8_lossy(&both_modes.stderr)
        .contains("cannot combine `--module` and `--shared`"));
    let unknown = run_attest(rul_bin, &["--bogus", &bad_arg])?;
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown flag `--bogus`"));
    let missing = run_attest(rul_bin, &["-o"])?;
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("missing output path"));
    let extra = run_attest(rul_bin, &[&bad_arg, &bad_arg])?;
    assert!(!extra.status.success());
    assert!(String::from_utf8_lossy(&extra.stderr).contains("unexpected extra argument"));
    let missing_verify = run_attest(rul_bin, &["--verify"])?;
    assert!(!missing_verify.status.success());
    assert!(String::from_utf8_lossy(&missing_verify.stderr).contains("missing report path"));
    let verify_and_output = run_attest(rul_bin, &["--verify", &bad_arg, "-o", &bad_arg, &bad_arg])?;
    assert!(!verify_and_output.status.success());
    assert!(String::from_utf8_lossy(&verify_and_output.stderr)
        .contains("cannot combine `--verify` and `--output`"));

    // 4. A nonexistent input returns a clean error, never a panic.
    let missing_file = work_dir.join("does-not-exist.rul");
    let missing_arg = missing_file.to_string_lossy().into_owned();
    let nonexistent = run_attest(rul_bin, &[&missing_arg])?;
    assert!(!nonexistent.status.success());
    let missing_stderr = String::from_utf8_lossy(&nonexistent.stderr).into_owned();
    assert!(missing_stderr.contains("Error:"));
    assert!(!missing_stderr.contains("panicked"));

    let _ = std::fs::remove_dir_all(&work_dir);
    Ok(())
}
