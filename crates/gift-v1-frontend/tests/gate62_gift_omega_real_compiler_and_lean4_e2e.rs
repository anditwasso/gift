// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Gate 62 — Gift Ω (The Causal Reality Language) Real Executable Compiler &
//! Lean 4 Mechanized Bridge End-to-End Verification Gate.
//!
//! Proves on real Gift Ω source code (0 `@`, 0 `;`, 0 `+?`/`-?`/`*?`, 0 `let`/`var`,
//! 0 `fn`/`design`/`spec`, 0 `perform`/`with`, 12 frozen keywords):
//! 1. 6-line `Vault` entity elaborates -> Wall 2 GFC1 proof -> multi-seed DST ->
//!    clean `#![forbid(unsafe_code)]` Rust 2024 codegen.
//! 2. Weak guard in Gift Ω is caught by Wall 2 Stage 5.
//! 3. Pure arithmetic + chained inequality (`0 < x <= hi`) + `String` auto-inference
//!    + `port`/`bind` world boundary execute bit-exactly on `gift-vm`.
//! 4. Compiler-synthesized optimal bit-width & padding-optimal struct layout
//!    (`0..256 -> u8`, `8750 bps` = 87.50% memory savings vs `i64`).
//! 5. 200-case combinatorial Gift Ω fuzzer + 15-case live `rustc --edition 2024
//!    -C opt-level=3 -D warnings` vs `gift-vm` 3-way differential oracle passes
//!    with 0 failures and 0 warnings.
//! 6. Both Lean 4 mechanized bridge modules (`Gift14_Complete44LL1Grammar.lean`
//!    and `Gift49_OmegaElaborationSoundness.lean`) exist in-repo and contain
//!    zero `sorry`, zero custom `axiom`, and zero `unsafe` proofs.

use std::path::Path;

use gift_v1_frontend::omega_bitwidth_synth::{
    OptimalRustInt, ValueInterval, synthesize_entity_layout, synthesize_optimal_int,
};
use gift_v1_frontend::omega_elaborator::{compile_and_run_omega, elaborate_omega_to_core};
use gift_v1_frontend::omega_fuzzer::{run_omega_combinatorial_fuzzer, verify_omega_surface_hygiene};
use gift_v1_frontend::omega_lexer::{FROZEN_OMEGA_KEYWORDS, banned_legacy_keyword_hint, lex_omega};
use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::vm_full_compiler::VmVal;

#[test]
fn gate62_1_six_line_vault_elaborates_proves_wall2_and_passes_dst() {
    let omega_vault = "\
Vault:
  buyer = 100
  seller = 0
  always buyer >= 0 && seller >= 0
  keep buyer + seller
  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt
";
    verify_omega_surface_hygiene(omega_vault).expect("Vault must be 100% pure Gift Omega");
    let tokens = lex_omega(omega_vault).expect("Vault must lex cleanly");
    assert!(!tokens.is_empty());

    let report =
        elaborate_omega_to_core(omega_vault).expect("Vault must elaborate to canonical core");
    let dst = verify_and_simulate_design_spine("gate62_vault", &report.canonical_core_source, 8, 50)
        .expect("Elaborated Vault must pass Wall 2 + 8x50 DST");
    assert!(dst.all_invariants_held, "DST must hold all invariants");
    assert!(dst.designs_simulated >= 1, "At least 1 design simulated");

    // Weak guard must be caught by Stage 5 Wall 2
    let weak_vault = "\
Vault:
  buyer = 100
  seller = 0
  always buyer >= 0 && seller >= 0
  keep buyer + seller
  pay(amt) when amt > 0:
    buyer -= amt
    seller += amt
";
    let weak_report =
        elaborate_omega_to_core(weak_vault).expect("Weak Vault should elaborate to core");
    let weak_dst =
        verify_and_simulate_design_spine("gate62_weak_vault", &weak_report.canonical_core_source, 4, 20);
    let caught = match weak_dst {
        Err(_) => true,
        Ok(res) => !res.all_invariants_held,
    };
    assert!(caught, "Weak Vault guard must be rejected by Wall 2");
}

#[test]
fn gate62_2_pure_rules_string_inference_and_port_bind_vm_execution() {
    let omega_prog = "\
port Audit:
  log(code)

bind Audit:
  log(code) = code + 100

classify(tier, amt) =
  when tier == \"vip\" && 0 < amt <= 1000: \"express\"
  else: \"standard\"

main() =
  tag = Audit.log(7)
  when classify(\"vip\", 250) == \"express\": tag
  else: 0
";
    verify_omega_surface_hygiene(omega_prog).expect("Program must be 100% pure Gift Omega");
    let (_elab, build, vm_run) = compile_and_run_omega(omega_prog, "main")
        .expect("Gift Omega port/bind + String + chained inequality must compile and run");
    assert_eq!(vm_run.value, VmVal::Int(107));
    assert!(build.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]"));
}

#[test]
fn gate62_3_bitwidth_synthesis_and_frozen_12_keywords() {
    assert_eq!(FROZEN_OMEGA_KEYWORDS.len(), 12);
    assert!(banned_legacy_keyword_hint("let").is_some());
    assert!(banned_legacy_keyword_hint("fn").is_some());
    assert!(banned_legacy_keyword_hint("unsafe").is_some());

    let byte_ty = synthesize_optimal_int(ValueInterval::half_open(0, 256));
    assert_eq!(byte_ty, OptimalRustInt::U8);

    let layout = synthesize_entity_layout(
        "PixelPacket",
        &[
            ("r".to_string(), ValueInterval::half_open(0, 256)),
            ("g".to_string(), ValueInterval::half_open(0, 256)),
            ("b".to_string(), ValueInterval::half_open(0, 256)),
            ("a".to_string(), ValueInterval::half_open(0, 256)),
        ],
        None,
    );
    assert_eq!(
        layout.memory_saved_bps, 8750,
        "4x u8 vs 4x i64 must save 87.50% (8750 bps)"
    );
    assert_eq!(layout.optimal_packed_bytes, 4);
}

#[test]
fn gate62_4_omega_200_case_fuzzer_and_15_live_rustc_o3_zero_warnings() {
    let report = run_omega_combinatorial_fuzzer(0x2026_0E6A_0062, 200, 15);
    assert_eq!(
        report.failed_cases, 0,
        "200-case Gift Omega fuzzer failed: {:?}",
        report.failures
    );
    assert_eq!(report.passed_cases, 200);
    assert_eq!(report.live_rustc_verified, 15);
    assert_eq!(report.dst_verified, 50);
}

#[test]
fn gate62_5_lean4_omega_bridge_zero_sorry_zero_axiom_audit() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lean_dir = manifest_dir.join("../../proofs/lean4");
    let f14 = lean_dir.join("Gift14_Complete44LL1Grammar.lean");
    let f49 = lean_dir.join("Gift49_OmegaElaborationSoundness.lean");
    let f50 = lean_dir.join("Gift50_FrontEndLocalityAndContracts.lean");

    assert!(f14.exists(), "Missing {}", f14.display());
    assert!(f49.exists(), "Missing {}", f49.display());
    assert!(f50.exists(), "Missing {}", f50.display());

    for file in [&f14, &f49, &f50] {
        let content = std::fs::read_to_string(file).expect("read lean file");
        let mut in_block_comment = false;
        for (idx, line) in content.lines().enumerate() {
            let mut stripped = String::new();
            let bytes = line.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if !in_block_comment && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'-' {
                    in_block_comment = true;
                    i += 2;
                } else if in_block_comment && i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'/' {
                    in_block_comment = false;
                    i += 2;
                } else if !in_block_comment && i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
                    break;
                } else {
                    if !in_block_comment {
                        stripped.push(bytes[i] as char);
                    }
                    i += 1;
                }
            }
            let trimmed = stripped.trim();
            assert!(
                !trimmed.starts_with("axiom "),
                "{}:{} contains custom axiom",
                file.display(),
                idx + 1
            );
            assert!(
                !trimmed.contains("sorry"),
                "{}:{} contains sorry",
                file.display(),
                idx + 1
            );
            assert!(
                !trimmed.starts_with("unsafe "),
                "{}:{} contains unsafe",
                file.display(),
                idx + 1
            );
        }
    }
}
