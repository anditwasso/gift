// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Unit tests for the unified 6-stage single-spine compiler driver.

use super::*;
use crate::vm_full_compiler::VmVal;
const ERR_E_DESUGAR_AMBIGUOUS_VARIANT: &str = "E-DESUGAR-AMBIGUOUS-VARIANT";
const ERR_E_DESUGAR_MALFORMED_PIPE: &str = "E-DESUGAR-MALFORMED-PIPE";
const ERR_E_DESUGAR_SYNTAX: &str = "E-DESUGAR-SYNTAX";
const ERR_E_GEN_ARITY_MISMATCH: &str = "E-GEN-ARITY-MISMATCH";
const ERR_E_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";
const ERR_E_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_E_SYN_UNTERMINATED_STRING: &str = "E-SYN-UNTERMINATED-STRING";
const ERR_E_TYP_GENERIC_ARITY: &str = "E-TYP-GENERIC-ARITY";
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";
const ERR_E_VER_P1_PORTFOLIO_CONFLICT: &str = "E-VER-P1-PORTFOLIO-CONFLICT";

#[test]
fn spine_check_build_and_run_clean_program_end_to_end() {
    let src = r#"
        module demo.calc;

        fn add_bonus(a: Int, b: Int) -> Int {
            a +? b
        }

        fn main() -> Int {
            let x = add_bonus(19, 23);
            x
        }
    "#;

    let report = spine_check_source("calc.gift", src).expect("spine check must pass");
    assert_eq!(report.module_count, 1);
    assert_eq!(report.stages_passed.len(), 4);

    let built = spine_build_source("demo_calc", "calc.gift", src).expect("spine build must pass");
    assert!(
        built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );
    assert!(
        built
            .rust_artifact
            .cargo_toml
            .contains("edition = \"2024\"")
    );

    let vm_run = spine_run_source("calc.gift", src, "main").expect("spine run must pass");
    assert_eq!(vm_run.value, VmVal::Int(42));
    assert!(vm_run.fuel_used <= vm_run.wcf_upper);
}

#[test]
fn spine_rejects_at_attribute_with_proof_level_diagnostic() {
    let bad = "@pure fn f() -> Int { 1 }";
    let diags = spine_check_source("bad.gift", bad).unwrap_err();
    assert!(!diags.is_empty());
    let rendered = diags[0].render_human();
    assert!(rendered.contains("error["));
    assert!(rendered.contains("bad.gift"));
}

#[test]
fn spine_rejects_non_exhaustive_match_with_missing_witness() {
    let bad = r#"
        type Kind = A | B | C;
        fn f(k: Kind) -> Int {
            match k {
                Kind.A => 1,
                Kind.B => 2,
            }
        }
    "#;
    let diags = spine_check_source("match.gift", bad).unwrap_err();
    assert!(diags.iter().any(|d| d.code == ERR_E_PAT_NON_EXHAUSTIVE));
}

#[test]
fn spine_verifies_conserving_design_and_rejects_leaking_design() {
    let good = r#"
        design Vault {
            state from_bal: Int = 100;
            state to_bal: Int = 0;
            on Transfer(amt: Int) when from_bal >= amt {
                from_bal = from_bal -? amt;
                to_bal = to_bal +? amt;
            }
            spec conserves from_bal + to_bal;
        }
    "#;
    let rep = spine_check_source("vault.gift", good).expect("valid design must verify");
    assert_eq!(rep.wall2_designs_verified, 1);

    let weak_guard = r#"
        design WeakVault {
            state from_bal: Int = 100;
            state to_bal: Int = 0;
            on Transfer(amt: Int) when amt >= 0 {
                from_bal = from_bal -? amt;
                to_bal = to_bal +? amt;
            }
            spec conserves from_bal + to_bal;
        }
    "#;
    let diags = spine_check_source("weak.gift", weak_guard).unwrap_err();
    assert!(
        diags
            .iter()
            .any(|d| d.code == ERR_E_VER_NONNEG_VIOLATED && d.witness.is_some())
    );
}

#[test]
fn parse_desugar_diagnostic_extracts_code_span_witness_derivation_and_fix_hint() {
    let src = "fn id<T>(x: T) -> T { x }\nfn main() -> Int { id<Int, Bool>(1) }\n";
    let err = "[E-GEN-ARITY-MISMATCH] generic function `id` expects 1 type argument(s), found 2 (line 2, col 20)";
    let diag = parse_desugar_diagnostic("gen.gift", src, err);

    assert_eq!(diag.code, ERR_E_GEN_ARITY_MISMATCH);
    assert_eq!(diag.stage, STAGE_1_2);
    assert_eq!(diag.file, "gen.gift");
    assert_eq!(diag.line, 2);
    assert_eq!(diag.col, 20);
    assert_eq!(
        diag.message,
        "generic function `id` expects 1 type argument(s), found 2"
    );
    assert_eq!(diag.derivation.len(), 3);
    assert_eq!(
        diag.witness.as_deref(),
        Some("line 2: fn main() -> Int { id<Int, Bool>(1) }")
    );
    assert!(!diag.fix_hint.is_empty());

    let fallback = parse_desugar_diagnostic("raw.gift", "", "malformed desugar output");
    assert_eq!(fallback.code, ERR_E_DESUGAR_SYNTAX);
    assert_eq!(fallback.line, 1);
    assert_eq!(fallback.col, 1);
    assert_eq!(fallback.derivation.len(), 3);
    assert!(fallback.witness.is_some());
    assert!(!fallback.fix_hint.is_empty());
}

#[test]
fn spine_propagates_stage0_desugar_errors_directly_with_proof_diagnostics() {
    let ambiguous = r#"
type A = Shared | OnlyA;
type B = Shared | OnlyB;
fn main() -> Int {
let x = .Shared;
0
}
"#;
    let diags = spine_check_source("ambig.gift", ambiguous).unwrap_err();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_DESUGAR_AMBIGUOUS_VARIANT);
    assert_eq!(diags[0].stage, STAGE_1_2);
    assert!(diags[0].line >= 1 && diags[0].col >= 1);
    assert_eq!(diags[0].derivation.len(), 3);
    assert!(
        diags[0]
            .witness
            .as_deref()
            .is_some_and(|w| w.contains(".Shared"))
    );
    assert!(!diags[0].fix_hint.is_empty());

    let bad_arity = r#"
fn same<T>(a: T, b: T) -> T { a }
fn main() -> Int {
same<Int, Bool>(10, 20)
}
"#;
    let arity_diags = spine_check_source("arity.gift", bad_arity).unwrap_err();
    assert_eq!(arity_diags.len(), 1);
    assert_eq!(arity_diags[0].code, ERR_E_TYP_GENERIC_ARITY);
    assert_eq!(arity_diags[0].stage, STAGE_1_2);
    assert_eq!(arity_diags[0].derivation.len(), 3);
    assert!(arity_diags[0].witness.is_some());
    assert!(!arity_diags[0].fix_hint.is_empty());

    let bad_pipe = "fn f(x: Int) -> Int { x |> }\n";
    let pipe_diags = spine_check_source("pipe.gift", bad_pipe).unwrap_err();
    assert_eq!(pipe_diags.len(), 1);
    assert_eq!(pipe_diags[0].code, ERR_E_DESUGAR_MALFORMED_PIPE);
    assert_eq!(pipe_diags[0].stage, STAGE_1_2);
    assert!(pipe_diags[0].witness.is_some());
}

#[test]
fn spine_preserves_stage1_unterminated_string_code_without_regression() {
    let bad_str = "fn bad_str() -> Int {\n    let s = \"unterminated;\n    1\n}";
    let diags = spine_check_source("bad_str.gift", bad_str).unwrap_err();
    assert!(
        diags
            .iter()
            .any(|d| d.code == ERR_E_SYN_UNTERMINATED_STRING),
        "expected Stage 1 E-SYN-UNTERMINATED-STRING, got: {diags:?}"
    );
}

mod p1_driver_tests {
    use super::*;

    const VALID_P1_SOURCE: &str = r#"
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
"#;

    #[test]
    fn spine_p1_check_build_and_run_end_to_end() {
        let checked = spine_p1_check_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 check must pass Stages 1-5");
        assert_eq!(checked.hir_types, 1);
        assert_eq!(checked.hir_fns, 1);
        assert_eq!(checked.hir_units, 1);
        assert!(checked.mir_stack_bytes > 0 && checked.mir_stack_bytes <= 16_384);
        assert!(checked.wall2_tag.starts_with("GFC1-V2-P1:"));
        assert_eq!(checked.rust0_bytes, 0);
        assert_eq!(checked.vm_steps, 0);
        assert!(checked.maranget_exhaustive);
        assert!(checked.nll_borrow_clean);

        let serialized =
            serde_json::to_string(&checked).expect("SpineP1FullReport must serialize cleanly");
        let deserialized: SpineP1FullReport =
            serde_json::from_str(&serialized).expect("SpineP1FullReport must deserialize cleanly");
        assert_eq!(deserialized, checked);

        let (built_report, rust0_src) = spine_p1_build_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 build must pass Stages 1-6A");
        assert!(rust0_src.starts_with("#![forbid(unsafe_code)]"));
        assert!(rust0_src.contains("pub struct Order"));
        assert!(rust0_src.contains("pub struct Vault"));
        assert!(rust0_src.contains("Wall 2 Proof Erasure & Layout Plan"));
        assert_eq!(built_report.rust0_bytes, rust0_src.len());
        assert!(built_report.rust0_bytes > 0);
        assert!(built_report.maranget_exhaustive);
        assert!(built_report.nll_borrow_clean);

        let ran = spine_p1_run_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 run must pass Stages 1-6B");
        assert_eq!(ran.hir_types, 1);
        assert_eq!(ran.hir_fns, 1);
        assert_eq!(ran.hir_units, 1);
        assert!(ran.rust0_bytes > 0);
        assert_eq!(ran.vm_steps, 0, "a library has no executed VM entry");
        assert_eq!(ran.wall2_tag, checked.wall2_tag);
        assert_eq!(ran.rust0_bytes, built_report.rust0_bytes);
        assert_eq!(
            ran.mir_opt_folded_constants,
            checked.mir_opt_folded_constants
        );
        assert_eq!(ran.mir_opt_gvn_eliminated, checked.mir_opt_gvn_eliminated);
        assert_eq!(
            ran.mir_opt_hoisted_invariants,
            checked.mir_opt_hoisted_invariants
        );
        assert_eq!(ran.mir_opt_dce_removed, checked.mir_opt_dce_removed);
        assert_eq!(ran.proof_erased_checks, checked.proof_erased_checks);
        assert_eq!(
            ran.layout_padding_bytes_saved,
            checked.layout_padding_bytes_saved
        );
        assert_eq!(ran.sso_strings_inlined, checked.sso_strings_inlined);
        assert_eq!(ran.scaled_i64_decimals, checked.scaled_i64_decimals);
        assert_eq!(
            ran.auto_boxed_enum_variants,
            checked.auto_boxed_enum_variants
        );
        assert_eq!(ran.small_stack_maps, checked.small_stack_maps);
        assert_eq!(ran.fused_iter_pipelines, checked.fused_iter_pipelines);
    }

    #[test]
    fn spine_p1_run_reports_only_executed_bytecode_steps() {
        let source = "fn main() -> Int {\n  37\n}\n";
        let checked = spine_p1_compile_source("executable", source)
            .expect("the executable source should check");
        let run = crate::spine_stage6_vm::run_program_on_vm(checked.program(), "main", None)
            .expect("main should execute");
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(37));
        let report = spine_p1_run_source("executable", source).expect("the pipeline should run main");
        assert_eq!(report.vm_steps, run.steps_executed);
        assert!(report.vm_steps > 0);
    }

    #[test]
    fn spine_p1_wires_mir_opt_and_zero_padding_layout_into_rust0() {
        let padded_src = r#"
type PaddedOrder(active: Bool, amount: Int, flagged: Bool)

fn compute(p: PaddedOrder) -> Int {
    bind base = 10 + 20
    bind unused = 99
    p.amount + base
}
"#;
        let (report, rust0_src) = spine_p1_build_source("p1_padded_demo", padded_src)
            .expect("P-1 padded build must pass");
        assert!(report.maranget_exhaustive);
        assert!(report.nll_borrow_clean);
        assert!(report.mir_opt_folded_constants >= 1);
        assert!(report.mir_opt_dce_removed >= 1);
        assert_eq!(report.layout_padding_bytes_saved, 8);
        assert!(rust0_src.contains("#[derive(Debug, Copy, Clone, PartialEq, Eq)]"));
        let amount_pos = rust0_src
            .find("pub amount:")
            .expect("amount field must be emitted");
        let active_pos = rust0_src
            .find("pub active:")
            .expect("active field must be emitted");
        assert!(
            amount_pos < active_pos,
            "zero-padding layout must reorder 8-byte `amount` before 1-byte `active`"
        );
        assert!(
            rust0_src.contains("wrapping_add"),
            "Wall 2 proof-erased Rust-0 codegen must lower proven-safe `10 + 20` to `wrapping_add`"
        );
        assert!(
            rust0_src.contains("proof-erased by Wall 2"),
            "Wall 2 proof-erased Rust-0 codegen must annotate erased arithmetic"
        );
    }

    #[test]
    fn spine_p1_portfolio_verification_uses_ag_cache_and_rejects_conflicts() {
        let clean_src = r#"
unit RiskVault {
    exposure: Int = 100
    limit: Int = 1000
    always exposure >= 0
    always exposure <= limit
    never exposure > limit
}
"#;
        let first = spine_p1_check_source("p1_risk_vault", clean_src)
            .expect("consistent QF_IDL bounds must pass portfolio verification");
        let second = spine_p1_check_source("p1_risk_vault", clean_src)
            .expect("repeated verification must succeed via Assume-Guarantee cache");
        assert_eq!(first, second);

        let conflicting_src = r#"
unit BrokenVault {
    balance: Int = 10
    always balance >= 20
    always balance <= 5
}
"#;
        let errs = spine_p1_check_source("p1_broken_vault", conflicting_src)
            .expect_err("conflicting invariants must be rejected by 3-tier SMT portfolio");
        assert!(
            errs.iter()
                .any(|e| e.contains(ERR_E_VER_P1_PORTFOLIO_CONFLICT)),
            "expected E-VER-P1-PORTFOLIO-CONFLICT, got: {errs:?}"
        );
    }

    #[test]
    fn spine_p1_rejects_semicolon_and_at_attribute() {
        let bad = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let errs = spine_p1_run_source("p1_bad", bad)
            .expect_err("P-1 driver must reject forbidden semicolon and `@` attribute");
        assert!(!errs.is_empty());
    }

    #[test]
    fn strip_rust_comments_and_strings_handles_raw_strings_and_utf8() {
        let sample = concat!(
            r##"
let a = r"unsafe { unmatched";
let b = r#"contains "quotes" and unsafe"#;
let c = br#"raw bytes unsafe"#;
"##,
            "let caf\u{00E9}_\u{65E5}\u{672C}\u{8A9E} = 42;\nlet ch = '\u{00E9}';\n"
        );
        let stripped = crate::rust_lex::strip_rust_comments_and_strings(sample);
        assert!(
            !stripped.contains("unsafe"),
            "raw strings must be stripped: {stripped}"
        );
        assert!(
            stripped.contains("caf\u{00E9}_\u{65E5}\u{672C}\u{8A9E}"),
            "UTF-8 identifiers must be preserved: {stripped}"
        );
        assert!(
            !stripped.contains('\''),
            "char literal must be stripped: {stripped}"
        );
    }

    #[test]
    fn spine_p1_writes_system_spec_summary_into_report_and_rust0_output() {
        let (report, rust0_src) = spine_p1_build_source("p1_vault_demo", VALID_P1_SOURCE)
            .expect("P-1 build must emit SystemSpecIR summary");
        assert_eq!(report.system_spec_summary.service_name, "p1-vault-demo");
        assert!(report.system_spec_summary.zone_a_pure_core);
        assert_eq!(report.system_spec_summary.gates_evaluated, 8);
        assert_eq!(report.system_spec_summary.gates_passed, 8);
        assert!(!report.system_spec_summary.build_isolation_compliant);
        assert!(!report.system_spec_summary.report_digest_sha256.is_empty());
        assert!(
            rust0_src.contains("SystemSpecIR Summary:"),
            "emitted Rust-0 artifact must retain SystemSpecIR summary header"
        );
    }

    #[test]
    fn spine_build_preserves_stage3_to_5_context_and_applies_mir_folding() {
        let src = r#"
            module demo.opt;

            fn main() -> Int {
                let dead = 99;
                10 +? 32
            }
        "#;
        let built = spine_build_source("demo_opt", "opt.gift", src)
            .expect("spine build with constant folding and dead let must pass");
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("// Spine Stage 3-5 Context:"),
            "Stage 6A Rust-0 artifact must record Stage 3-5 compiled context"
        );
        assert!(
            !built.rust_artifact.lib_rs.contains("let dead"),
            "Stage 4 MIR DCE must eliminate dead pure binding before Stage 6A emission"
        );
        let vm_run = spine_run_source("opt.gift", src, "main")
            .expect("Stage 6B VM run on MIR-optimized unit must pass");
        assert_eq!(vm_run.value, crate::vm_full_compiler::VmVal::Int(42));
    }
}

mod config_and_consistency_tests {
    use super::*;
    use crate::workspace_manifest::LimitsConfig;

    const SIMPLE_CALC_SRC: &str = r#"
        module demo.cfg;

        fn main() -> Int {
            let dead = 99;
            10 +? 32
        }
    "#;

    const PADDED_P1_SRC: &str = r#"
type PaddedOrder(active: Bool, amount: Int, flagged: Bool)

fn compute(p: PaddedOrder) -> Int {
    bind base = 10 + 20
    bind unused = 99
    p.amount + base
}
"#;

    #[test]
    fn pipeline_config_resolves_workspace_limits_and_enforces_class1_law() {
        let default_cfg = SpinePipelineConfig::default();
        assert_eq!(
            default_cfg.target_stack_policy.target_profile,
            "embedded_ptr4"
        );
        assert_eq!(default_cfg.target_stack_policy.ptr_bytes, 4);
        assert_eq!(default_cfg.max_step_stack_bytes, 16_384);
        assert_eq!(default_cfg.effective_max_step_stack_bytes(), 16_384);
        assert!(default_cfg.validate().is_ok());

        let limits = LimitsConfig::default();
        let server_cfg = SpinePipelineConfig::from_workspace_limits(&limits, "server")
            .expect("server profile must satisfy Class 1 laws");
        assert_eq!(server_cfg.target_stack_policy.target_profile, "server");
        assert_eq!(server_cfg.target_stack_policy.ptr_bytes, 8);
        assert_eq!(server_cfg.max_step_stack_bytes, 524_288);

        let musl_cfg = SpinePipelineConfig::from_workspace_limits(&limits, "musl")
            .expect("musl profile must satisfy Class 1 laws");
        assert_eq!(musl_cfg.max_step_stack_bytes, 32_768);

        let invalid_zero = SpinePipelineConfig::default().with_max_step_stack_bytes(0);
        let check_errs = spine_check_source_with_config("cfg.gift", SIMPLE_CALC_SRC, &invalid_zero)
            .expect_err("zero step stack budget must be rejected by Class 1 law");
        assert!(
            check_errs.iter().any(|d| d.code == ERR_E_LIMIT_STACK_LAW),
            "expected E-LIMIT-STACK-LAW, got: {check_errs:?}"
        );

        let p1_errs = spine_p1_check_source_with_config("cfg_p1", PADDED_P1_SRC, &invalid_zero)
            .expect_err("zero step stack budget must be rejected by P-1 pipeline");
        assert!(
            p1_errs.iter().any(|e| e.contains(ERR_E_LIMIT_STACK_LAW)),
            "expected E-LIMIT-STACK-LAW in P-1 errors, got: {p1_errs:?}"
        );

        let over_quarter = SpinePipelineConfig::default().with_max_step_stack_bytes(16_385);
        assert!(
            over_quarter.validate().is_err(),
            "max_step_stack_bytes > thread_stack_bytes / 4 must fail Class 1 validation"
        );
    }

    #[test]
    fn tight_target_stack_budget_is_enforced_consistently_across_both_pipelines() {
        let tight_cfg = SpinePipelineConfig::default().with_max_step_stack_bytes(8);

        let check_errs = spine_check_source_with_config("tight.gift", SIMPLE_CALC_SRC, &tight_cfg)
            .expect_err("tight 8-byte stack budget must fail Stage 4 check");
        assert!(
            check_errs
                .iter()
                .any(|d| d.code == ERR_E_MEM_STACK_EXCEEDED),
            "expected E-MEM-STACK-EXCEEDED, got: {check_errs:?}"
        );

        let build_errs =
            spine_build_source_with_config("demo_tight", "tight.gift", SIMPLE_CALC_SRC, &tight_cfg)
                .expect_err("tight 8-byte stack budget must fail Stage 4 build");
        assert!(
            build_errs
                .iter()
                .any(|d| d.code == ERR_E_MEM_STACK_EXCEEDED),
            "expected E-MEM-STACK-EXCEEDED on build, got: {build_errs:?}"
        );

        let p1_errs = spine_p1_check_source_with_config("tight_p1", PADDED_P1_SRC, &tight_cfg)
            .expect_err("tight 8-byte stack budget must fail P-1 Stage 4 check");
        assert!(
            p1_errs.iter().any(|e| e.contains(ERR_E_MEM_STACK_EXCEEDED)),
            "expected E-MEM-STACK-EXCEEDED in P-1 pipeline, got: {p1_errs:?}"
        );
    }

    #[test]
    fn pipeline_config_threads_limits_and_optimization_flags_end_to_end() {
        let limits = LimitsConfig::default();
        let server_cfg = SpinePipelineConfig::from_workspace_limits(&limits, "server")
            .expect("server config must be valid");

        let default_check =
            spine_check_source("cfg.gift", SIMPLE_CALC_SRC).expect("default check must pass");
        let cfg_check = spine_check_source_with_config(
            "cfg.gift",
            SIMPLE_CALC_SRC,
            &SpinePipelineConfig::default(),
        )
        .expect("default config check must pass");
        assert_eq!(default_check, cfg_check);

        let built_server =
            spine_build_source_with_config("demo_cfg", "cfg.gift", SIMPLE_CALC_SRC, &server_cfg)
                .expect("server build must pass");
        assert!(
            built_server
                .rust_artifact
                .lib_rs
                .contains("target_profile=server, stack_budget_bytes=524288"),
            "Stage 6A Rust-0 artifact must record threaded target profile and stack budget"
        );

        let vm_server =
            spine_run_source_with_config("cfg.gift", SIMPLE_CALC_SRC, "main", &server_cfg)
                .expect("VM run under server config must pass");
        assert_eq!(vm_server.value, VmVal::Int(42));

        let no_mir_opt_cfg = SpinePipelineConfig {
            enable_mir_opt: false,
            ..SpinePipelineConfig::default()
        };
        let built_unopt = spine_build_source_with_config(
            "demo_unopt",
            "cfg.gift",
            SIMPLE_CALC_SRC,
            &no_mir_opt_cfg,
        )
        .expect("build with enable_mir_opt=false must pass");
        assert!(
            built_unopt.rust_artifact.lib_rs.contains("let _dead"),
            "disabling enable_mir_opt must preserve the binding and its RHS; codegen may prefix its name to satisfy Rust warnings"
        );

        let p1_no_opt_cfg = SpinePipelineConfig {
            enable_mir_opt: false,
            enable_proof_erasure: false,
            enable_layout_opt: false,
            ..SpinePipelineConfig::default()
        };
        let (p1_rep, p1_rust0) =
            spine_p1_build_source_with_config("p1_no_opt", PADDED_P1_SRC, &p1_no_opt_cfg)
                .expect("P-1 build with opt flags disabled must pass");
        assert_eq!(p1_rep.mir_opt_folded_constants, 0);
        assert_eq!(p1_rep.mir_opt_dce_removed, 0);
        assert_eq!(p1_rep.proof_erased_checks, 0);
        assert_eq!(p1_rep.layout_padding_bytes_saved, 0);
        assert!(
            !p1_rust0.contains("proof-erased by Wall 2"),
            "disabling enable_proof_erasure must suppress Wall 2 proof-erased annotations"
        );
    }
}
