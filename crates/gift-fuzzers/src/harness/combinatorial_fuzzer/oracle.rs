//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use gift_v1_frontend::{Program, check_program, parse};

const ERR_PREFIX_ANY: &str = "E-";
const ERR_PREFIX_VER: &str = "E-VER-";
const ERR_TYP_MISMATCH: &str = "E-TYP-MISMATCH";

use super::{
    FuzzCaseKind, FuzzOracleReport, GeneratedGiftCase, generate_combinatorial_corpus,
    generate_design_and_borrow_corpus, generate_ergonomic_combinatorial_corpus,
};

// ============================================================================
// 6-Stage Single-Spine 3-Way Oracle Execution Harness
// ============================================================================

enum CaseVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

/// Evaluates a single `.gift` fuzz case through the unified 6-stage single spine:
/// `spine_check_source` (Stages 1-5) -> `spine_build_source` (Stage 6A Rust-0) ->
/// `spine_run_source` (Stage 6B full-feature `gift-vm` with `wcf_upper` fuel bound).
fn evaluate_single_case_spine(case: &GeneratedGiftCase) -> CaseVerdict {
    let file_name = format!("fuzz_case_{:016x}.gift", case.seed);
    let crate_name = format!("fuzz_case_{:016x}", case.seed);

    // Oracle Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                let has_canonical_code = diags
                    .iter()
                    .any(|d| !d.code.is_empty() && d.code.starts_with(ERR_PREFIX_ANY));
                return if has_canonical_code {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(
                        "invalid case rejected by spine_check_source without canonical E-* code"
                            .to_string(),
                    )
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return CaseVerdict::Failed(
                    "invalid case unexpectedly passed 6-stage spine_check_source".to_string(),
                );
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 codegen must emit `#![forbid(unsafe_code)]` Rust 2024 source.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return CaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return CaseVerdict::Failed("Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string());
    }
    let expected_fn_sig = format!("pub fn {}", case.expected_entry);
    if !built.rust_artifact.lib_rs.contains(&expected_fn_sig) {
        return CaseVerdict::Failed(format!(
            "Rust-0 output missing expected entry `{expected_fn_sig}`"
        ));
    }

    // Oracle Leg 3: Stage 6B full-feature `gift-vm` execution must stay within `wcf_upper`
    // and match `expected_int_result` bit-for-bit.
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return CaseVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual_val) if actual_val == expected_val => {
                        CaseVerdict::ValidPassed
                    }
                    VmVal::Int(actual_val) => CaseVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual_val}"
                    )),
                    other => CaseVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                CaseVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
            }
        }
    } else {
        CaseVerdict::ValidPassed
    }
}

/// Run the 3-way combinatorial oracle with caller-supplied Rust-0 emitter and VM
/// runner closures (preserved for pluggable backend harnesses).
pub fn run_combinatorial_oracle_with_backend<FRust, FVm>(
    base_seed: u64,
    count: usize,
    mut emit_rust0: FRust,
    mut run_vm: FVm,
) -> FuzzOracleReport
where
    FRust: FnMut(&Program) -> Result<String, String>,
    FVm: FnMut(&Program, &str) -> Result<i128, String>,
{
    let corpus = generate_combinatorial_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_case_custom(case, &mut emit_rust0, &mut run_vm)
        }));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

fn evaluate_single_case_custom<FRust, FVm>(
    case: &GeneratedGiftCase,
    emit_rust0: &mut FRust,
    run_vm: &mut FVm,
) -> CaseVerdict
where
    FRust: FnMut(&Program) -> Result<String, String>,
    FVm: FnMut(&Program, &str) -> Result<i128, String>,
{
    match parse(&case.source) {
        Err(parse_diag) => {
            if !case.expect_valid {
                if !parse_diag.code.is_empty() && parse_diag.code.starts_with(ERR_PREFIX_ANY) {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(format!(
                        "invalid case rejected at parse without canonical E-* code: `{}`",
                        parse_diag.code
                    ))
                }
            } else {
                CaseVerdict::Failed(format!("valid case failed to parse: {parse_diag}"))
            }
        }
        Ok(prog) => match check_program(&prog) {
            Err(diags) => {
                if !case.expect_valid {
                    let has_canonical_code = diags
                        .iter()
                        .any(|d| !d.code.is_empty() && d.code.starts_with(ERR_PREFIX_ANY));
                    if has_canonical_code {
                        CaseVerdict::InvalidRejected
                    } else {
                        CaseVerdict::Failed(
                            "invalid case rejected by check_program without canonical E-* diagnostic code"
                                .to_string(),
                        )
                    }
                } else {
                    let joined: Vec<String> = diags.iter().map(ToString::to_string).collect();
                    CaseVerdict::Failed(format!(
                        "valid case failed static check: {}",
                        joined.join("; ")
                    ))
                }
            }
            Ok(summary) => {
                if !case.expect_valid {
                    return CaseVerdict::Failed(
                        "invalid case unexpectedly passed both parse and check_program".to_string(),
                    );
                }
                if !summary.checked_ok {
                    return CaseVerdict::Failed(
                        "check_program returned Ok but summary.checked_ok == false".to_string(),
                    );
                }

                let rust0_src = match emit_rust0(&prog) {
                    Ok(src) => src,
                    Err(err) => {
                        return CaseVerdict::Failed(format!("Rust-0 codegen failed: {err}"));
                    }
                };
                if !rust0_src.contains("#![forbid(unsafe_code)]") {
                    return CaseVerdict::Failed(
                        "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
                    );
                }
                let expected_fn_sig = format!("pub fn {}", case.expected_entry);
                if !rust0_src.contains(&expected_fn_sig) {
                    return CaseVerdict::Failed(format!(
                        "Rust-0 output missing expected entry `{expected_fn_sig}`"
                    ));
                }

                if let Some(expected_val) = case.expected_int_result {
                    match run_vm(&prog, &case.expected_entry) {
                        Ok(actual_val) if actual_val == expected_val => CaseVerdict::ValidPassed,
                        Ok(actual_val) => CaseVerdict::Failed(format!(
                            "VM result mismatch: expected {expected_val}, got {actual_val}"
                        )),
                        Err(err) => CaseVerdict::Failed(format!("VM execution failed: {err}")),
                    }
                } else {
                    CaseVerdict::ValidPassed
                }
            }
        },
    }
}

fn evaluate_corpus_spine(corpus: &[GeneratedGiftCase]) -> FuzzOracleReport {
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_case_spine(case)));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically
/// generated `.gift` programs seeded from `base_seed`.
///
/// Pipeline per generated `.gift` source:
/// `catch_unwind` -> `spine_check_source` (Stages 1-5) -> `spine_build_source` (Stage 6A Rust-0)
///
///   -> `spine_run_source` (Stage 6B full-feature `gift-vm`).
pub fn run_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_combinatorial_corpus(base_seed, count);
    evaluate_corpus_spine(&corpus)
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically
/// generated ergonomic `.gift` programs (`|>` pipes, `|x|` inline pipe closures,
/// `A | B` or-patterns, `.Variant` leading-dot inference, and `{ ..base, field: val }`
/// record spreads) desugared and verified through the unified 6-stage `spine_driver`.
pub fn run_ergonomic_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_ergonomic_combinatorial_corpus(base_seed, count);
    evaluate_corpus_spine(&corpus)
}

fn evaluate_single_design_or_borrow_case(case: &GeneratedGiftCase) -> CaseVerdict {
    let file_name = format!("design_borrow_case_{:016x}.gift", case.seed);
    let crate_name = format!("design_borrow_case_{:016x}", case.seed);
    let is_design_case = case.source.contains("design ");
    let is_borrow_string_case = case.source.contains(": String");

    // Oracle Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, live Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                let expected_diag_ok = if case.kind == FuzzCaseKind::InvalidTypeMismatch {
                    diags.iter().any(|d| d.code == ERR_TYP_MISMATCH)
                } else {
                    diags.iter().any(|d| d.code.starts_with(ERR_PREFIX_VER))
                };
                return if expected_diag_ok {
                    CaseVerdict::InvalidRejected
                } else {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    CaseVerdict::Failed(format!(
                        "invalid design/borrow case rejected with unexpected diagnostic codes: {codes:?}"
                    ))
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid design/borrow case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return CaseVerdict::Failed(
                    "invalid design/borrow case unexpectedly passed 6-stage spine_check_source"
                        .to_string(),
                );
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
            if is_design_case && check_report.wall2_designs_verified == 0 {
                return CaseVerdict::Failed(
                    "valid design case reported wall2_designs_verified == 0".to_string(),
                );
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 codegen checks `#![forbid(unsafe_code)]`,
    // single-writer `#[repr(C)]` + `step_in_place` for `design` (no blind `#[repr(align(64))]`),
    // and borrow-first `label: &str` for `String` parameters.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return CaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return CaseVerdict::Failed("Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string());
    }
    let expected_fn_sig = format!("pub fn {}", case.expected_entry);
    if !built.rust_artifact.lib_rs.contains(&expected_fn_sig) {
        return CaseVerdict::Failed(format!(
            "Rust-0 output missing expected entry `{expected_fn_sig}`"
        ));
    }
    if is_design_case {
        if !built.rust_artifact.lib_rs.contains("#[repr(C)]") {
            return CaseVerdict::Failed("Rust-0 design output missing `#[repr(C)]`".to_string());
        }
        if built.rust_artifact.lib_rs.contains("#[repr(align(64))]") {
            return CaseVerdict::Failed(
                "Rust-0 design output must not emit blind `#[repr(align(64))]`".to_string(),
            );
        }
        if !built.rust_artifact.lib_rs.contains("step_in_place") {
            return CaseVerdict::Failed("Rust-0 design output missing `step_in_place`".to_string());
        }
    }
    if is_borrow_string_case && !built.rust_artifact.lib_rs.contains("label: &str") {
        return CaseVerdict::Failed(
            "Rust-0 borrow-first String output missing `label: &str`".to_string(),
        );
    }

    // Oracle Leg 3: Stage 6B full-feature `gift-vm` execution on `main`.
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return CaseVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual_val) if actual_val == expected_val => {
                        CaseVerdict::ValidPassed
                    }
                    VmVal::Int(actual_val) => CaseVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual_val}"
                    )),
                    other => CaseVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                CaseVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
            }
        }
    } else {
        CaseVerdict::ValidPassed
    }
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically generated
/// stateful `design` (Wall 2 conservation/non-negativity + single-writer `#[repr(C)]`
/// `step_in_place`) and borrow-first `String` (`label: &str`) `.gift` programs.
pub fn run_design_and_borrow_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_design_and_borrow_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_design_or_borrow_case(case)
        }));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

/// Run the Phase D+ high-scale 2,000-case deterministic multi-feature combinatorial oracle
/// combining 1,500 core combinatorial `.gift` cases and 500 ergonomic sugar `.gift` cases
/// through the unified 6-stage single spine.
pub fn run_phase_d_plus_2000_case_oracle(base_seed: u64) -> FuzzOracleReport {
    const CORE_COUNT: usize = 1_500;
    const ERGONOMIC_COUNT: usize = 500;

    let core_report = run_combinatorial_oracle(base_seed, CORE_COUNT);
    let ergonomic_report =
        run_ergonomic_combinatorial_oracle(base_seed ^ 0xD650_0500_A5A5_5A5A, ERGONOMIC_COUNT);

    let mut failures =
        Vec::with_capacity(core_report.failures.len() + ergonomic_report.failures.len());
    for f in core_report.failures {
        failures.push(format!("[core] {f}"));
    }
    for f in ergonomic_report.failures {
        failures.push(format!("[ergonomic] {f}"));
    }

    FuzzOracleReport {
        total_cases: core_report.total_cases + ergonomic_report.total_cases,
        valid_passed: core_report.valid_passed + ergonomic_report.valid_passed,
        invalid_rejected_with_diag: core_report.invalid_rejected_with_diag
            + ergonomic_report.invalid_rejected_with_diag,
        panics_caught: core_report.panics_caught + ergonomic_report.panics_caught,
        failures,
    }
}

/// Count how many generated cases fall into each `FuzzCaseKind` bucket (deterministic `BTreeMap`).
pub fn corpus_kind_histogram(cases: &[GeneratedGiftCase]) -> BTreeMap<FuzzCaseKind, usize> {
    let mut counts = BTreeMap::new();
    for case in cases {
        *counts.entry(case.kind).or_insert(0) += 1;
    }
    counts
}
