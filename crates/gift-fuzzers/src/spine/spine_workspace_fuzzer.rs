// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Deterministic Grammar-Guided Multi-File `.gift` Workspace Combinatorial Fuzzer,
//! 3-Way Workspace Oracle, and Live `rustc --edition 2024 -C opt-level=3 -D warnings`
//! vs `gift-vm` Batch Differential Harness.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (`spine_workspace_compiler`,
//!   `spine_stage1_cst_hir`, `combinatorial_fuzzer`, `vm_full_compiler`)
//!
//!   Strictly deterministic `SplitMix64` PRNG
//!
//!   Deterministic `BTreeMap` / `BTreeSet` collections only (zero `HashMap` / `HashSet`)
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   Zero `#[allow(dead_code)]` in emitted Rust-0 differential batches: every generated
//!   enum variant, record field, and cross-module helper function is constructed and
//!   referenced from `pub fn main() -> Int`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::combinatorial_fuzzer::{LiveRustcDiffReport, SplitMix64};

const ERR_E_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
const ERR_E_VIS_PRIVATE: &str = "E-VIS-PRIVATE";
const ERR_E_PKG_PRIVATE_ACCESS: &str = "E-PKG-PRIVATE-ACCESS";
use gift_v1_frontend::spine_driver::UnifiedDiagnostic;
use gift_v1_frontend::spine_incremental_salsa_bridge::SpineIncrementalSession;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::spine_workspace_compiler::{compile_workspace_spine, run_workspace_on_vm};
use gift_v1_frontend::vm_full_compiler::VmVal;

/// Process-local monotonic counter for collision-free temporary directories during
/// concurrent live `rustc` workspace differential batches.
static WS_LIVE_DIFF_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Workspace Fuzzer & Oracle Types
// ============================================================================

/// A deterministically generated multi-file `.gift` workspace test case and its
/// expected compile/execution oracle verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWorkspaceCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub files: Vec<SourceFile>,
    pub expected_int_result: Option<i128>,
    pub expected_error_prefix: Option<String>,
}

/// Aggregate result of running the 3-way multi-file workspace oracle across a
/// deterministically generated workspace corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFuzzReport {
    pub total_workspaces: usize,
    pub valid_passed: usize,
    pub invalid_rejected_with_diag: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

#[path = "../harness/corpus_parts/workspace_fuzzer_corpus.rs"]
mod workspace_fuzzer_corpus;
#[path = "../harness/corpus_parts/workspace_fuzzer_normalizer.rs"]
mod workspace_fuzzer_normalizer;

pub use workspace_fuzzer_corpus::{
    generate_cross_module_generics_workspace_corpus, generate_stateful_design_workspace_corpus,
    generate_workspace_corpus,
};
use workspace_fuzzer_corpus::{
    generate_valid_cross_module_generic_diamond, generate_valid_cross_module_generic_selector,
    generate_valid_cross_module_generic_settlement, generate_valid_four_file_diamond,
    generate_valid_three_file_classic, generate_valid_three_file_pipe,
    generate_valid_two_file_compact,
};
pub use workspace_fuzzer_normalizer::normalize_cross_module_generics_in_workspace;

// ============================================================================
// 3-Way Multi-File Workspace Oracle
// ============================================================================

enum WorkspaceVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

fn is_proof_grade_diag(d: &UnifiedDiagnostic) -> bool {
    !d.code.is_empty()
        && !d.stage.is_empty()
        && !d.file.is_empty()
        && d.line >= 1
        && d.col >= 1
        && !d.derivation.is_empty()
        && !d.fix_hint.is_empty()
}

fn evaluate_single_workspace(idx: usize, case: &GeneratedWorkspaceCase) -> WorkspaceVerdict {
    let crate_name = format!("ws_fuzz_{idx}_{:016x}", case.seed);

    match compile_workspace_spine(&crate_name, &case.files) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid workspace returned Err with empty diagnostics".to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix
                && !diags.iter().any(|d| d.code.starts_with(prefix.as_str()))
            {
                let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                return WorkspaceVerdict::Failed(format!(
                    "expected diagnostic prefix `{prefix}`, got {codes:?}"
                ));
            }

            // Verify VM path rejects the invalid workspace consistently.
            if run_workspace_on_vm(&case.files, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid workspace unexpectedly passed compile_workspace_spine".to_string(),
                );
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid workspace missing expected_int_result".to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&case.files, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated multi-file `.gift` workspaces
/// through `compile_workspace_spine` and `run_workspace_on_vm` inside
/// `std::panic::catch_unwind`.
pub fn run_workspace_combinatorial_oracle(base_seed: u64, count: usize) -> WorkspaceFuzzReport {
    let corpus = generate_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_workspace(idx, case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Workspace Batch Oracle
// ============================================================================

/// Strips crate-level `#![forbid(unsafe_code)]` and inner doc comments `//!` so a
/// generated workspace `lib.rs` can be embedded cleanly inside `pub mod ws_N { ... }`
/// while the enclosing batch driver crate enforces `#![forbid(unsafe_code)]` globally.
fn strip_crate_header_for_ws_module(lib_rs: &str) -> String {
    let mut body = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed == "#![forbid(unsafe_code)]" || trimmed.starts_with("//!") {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body.replace("pub fn main(", "pub fn gift_main(")
}

/// Generates `valid_workspace_count` valid multi-file `.gift` workspaces (spanning
/// 2-, 3-, and 4-file DAGs), runs each on `run_workspace_on_vm`, compiles each with
/// `compile_workspace_spine`, bundles all emitted Rust-0 libraries into
/// `pub mod ws_0 { ... } pub mod ws_1 { ... }` in a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` invocation, executes the compiled
/// native binary, and verifies 100% bit-exact parity with `gift-vm` and the oracle.
pub fn run_workspace_live_rustc_differential_batch(
    base_seed: u64,
    valid_workspace_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_workspace_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed ^ 0x5753_D1FF_2026_1125);
    let mut bundled_rs = String::with_capacity(valid_workspace_count * 2400 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (ws_index, ws_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> =
        Vec::with_capacity(valid_workspace_count);

    for idx in 0..valid_workspace_count {
        let ws_seed = master_rng.next_u64();
        let mut ws_rng = SplitMix64::new(ws_seed);
        let case = match idx % 4 {
            0 => generate_valid_three_file_classic(ws_seed, &mut ws_rng),
            1 => generate_valid_three_file_pipe(ws_seed, &mut ws_rng),
            2 => generate_valid_four_file_diamond(ws_seed, &mut ws_rng),
            _ => generate_valid_two_file_compact(ws_seed, &mut ws_rng),
        };
        let crate_name = format!("ws_live_diff_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match run_workspace_on_vm(&case.files, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "workspace #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "workspace #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{:016x}): run_workspace_on_vm failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let compiled = match compile_workspace_spine(&crate_name, &case.files) {
            Ok(out) => out,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "workspace #{idx} (seed=0x{:016x}): compile_workspace_spine failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !compiled
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "workspace #{idx} (seed=0x{:016x}): emitted Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod ws_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"WS:{idx}:{{}}\", ws_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_ws_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_workspace_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report.rustc_warnings_or_errors.push(format!(
            "failed to create temp dir {}: {err}",
            tmp_dir.display()
        ));
        return report;
    }

    let rs_path = tmp_dir.join("ws_batch_driver.rs");
    let bin_path = tmp_dir.join("ws_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    if !compile_out.status.success() {
        report
            .rustc_warnings_or_errors
            .push(if stderr_text.is_empty() {
                format!("rustc exited with status {}", compile_out.status)
            } else {
                stderr_text
            });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report.parity_mismatches.push(format!(
                "failed to execute compiled workspace batch binary: {err}"
            ));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled workspace batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("WS:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next())
                && let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
            {
                native_results.insert(idx, val);
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{seed:016x}): missing native output line for WS:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// 5-Module Diamond DAG Workspace Generator & Incremental GFI1 Edit Fuzzer
// ============================================================================

/// Aggregate result of running deterministic 3-step incremental `GFI1` edit sequences
/// (cold build -> body-only edit -> signature edit) across 5-module diamond workspaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalWorkspaceFuzzReport {
    pub sequences_tested: usize,
    pub body_edit_early_cutoffs_verified: usize,
    pub signature_edit_rechecks_verified: usize,
    pub vm_parity_after_edits_verified: usize,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone)]
struct DiamondWorkspaceParams {
    left_w0: i128,
    left_w1: i128,
    left_w2: i128,
    left_bias: i128,
    right_w0: i128,
    right_w1: i128,
    right_w2: i128,
    right_bias: i128,
    p0: i128,
    f0: i128,
    p1: i128,
    f1: i128,
    p2: i128,
    f2: i128,
    body_edit_delta: i128,
}

impl DiamondWorkspaceParams {
    fn from_seed(seed: u64) -> Self {
        let mut rng = SplitMix64::new(seed ^ 0xD1A0_0005_2026_1125);
        Self {
            left_w0: rng.range_i128(2, 8),
            left_w1: rng.range_i128(2, 8),
            left_w2: rng.range_i128(2, 8),
            left_bias: rng.range_i128(1, 35),
            right_w0: rng.range_i128(1, 7),
            right_w1: rng.range_i128(1, 7),
            right_w2: rng.range_i128(1, 7),
            right_bias: rng.range_i128(1, 30),
            p0: rng.range_i128(10, 75),
            f0: rng.range_i128(1, 25),
            p1: rng.range_i128(10, 75),
            f1: rng.range_i128(1, 25),
            p2: rng.range_i128(10, 75),
            f2: rng.range_i128(1, 25),
            body_edit_delta: rng.range_i128(1, 25),
        }
    }

    fn eval_left(&self, principal: i128, fee: i128, tier: usize, left_bias: i128) -> i128 {
        let w = match tier {
            0 => self.left_w0,
            1 => self.left_w1,
            _ => self.left_w2,
        };
        (principal * w) + (fee + left_bias)
    }

    fn eval_right(&self, principal: i128, fee: i128, tier: usize) -> i128 {
        let w = match tier {
            0 => self.right_w0,
            1 => self.right_w1,
            _ => self.right_w2,
        };
        (principal + fee) * w + self.right_bias
    }

    fn expected_sum(&self, left_bias: i128) -> i128 {
        let q0 =
            self.eval_left(self.p0, self.f0, 0, left_bias) + self.eval_right(self.p0, self.f0, 0);
        let q1 =
            self.eval_left(self.p1, self.f1, 1, left_bias) + self.eval_right(self.p1, self.f1, 1);
        let q2 =
            self.eval_left(self.p2, self.f2, 2, left_bias) + self.eval_right(self.p2, self.f2, 2);
        q0 + q1 + q2
    }
}

fn build_diamond_workspace_files(
    params: &DiamondWorkspaceParams,
    left_bias: i128,
    include_extra_left_marker: bool,
) -> Vec<SourceFile> {
    let types_src = "module pkg.types;\n\n\
        pub type Tier = V0 | V1 | V2;\n\
        pub type Order = { principal: Int, fee: Int, tier: Tier };\n"
        .to_string();

    let extra_marker = if include_extra_left_marker {
        "\npub fn extra_left_marker() -> Int {\n    1\n}\n"
    } else {
        ""
    };

    let left_src = format!(
        "module pkg.left;\n\n\
         use pkg.types;\n\n\
         pub fn compute_left_quote(o: Order) -> Int {{\n\
         \x20   let adjusted_fee = o.fee +? {left_bias};\n\
         \x20   match o.tier {{\n\
         \x20       Tier.V0 => (o.principal *? {lw0}) +? adjusted_fee,\n\
         \x20       Tier.V1 => (o.principal *? {lw1}) +? adjusted_fee,\n\
         \x20       Tier.V2 => (o.principal *? {lw2}) +? adjusted_fee,\n\
         \x20   }}\n\
         }}\n\
         {extra_marker}",
        lw0 = params.left_w0,
        lw1 = params.left_w1,
        lw2 = params.left_w2,
    );

    let right_src = format!(
        "module pkg.right;\n\n\
         use pkg.types;\n\n\
         pub fn compute_right_risk(o: Order) -> Int {{\n\
         \x20   let base_exposure = o.principal +? o.fee;\n\
         \x20   match o.tier {{\n\
         \x20       Tier.V0 => (base_exposure *? {rw0}) +? {rb},\n\
         \x20       Tier.V1 => (base_exposure *? {rw1}) +? {rb},\n\
         \x20       Tier.V2 => (base_exposure *? {rw2}) +? {rb},\n\
         \x20   }}\n\
         }}\n",
        rw0 = params.right_w0,
        rw1 = params.right_w1,
        rw2 = params.right_w2,
        rb = params.right_bias,
    );

    let agg_src = "module pkg.agg;\n\n\
        use pkg.types;\n\
        use pkg.left;\n\
        use pkg.right;\n\n\
        pub fn aggregate_order(o: Order) -> Int {\n\
        \x20   compute_left_quote(o) +? compute_right_risk(o)\n\
        }\n"
    .to_string();

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.agg;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let o0 = Order {{ principal: {p0}, fee: {f0}, tier: Tier.V0 }};\n\
         \x20   let o1 = Order {{ principal: {p1}, fee: {f1}, tier: Tier.V1 }};\n\
         \x20   let o2 = Order {{ principal: {p2}, fee: {f2}, tier: Tier.V2 }};\n\
         \x20   let s0 = aggregate_order(o0);\n\
         \x20   let s1 = aggregate_order(o1);\n\
         \x20   let s2 = aggregate_order(o2);\n\
         \x20   (s0 +? s1) +? s2\n\
         }}\n",
        p0 = params.p0,
        f0 = params.f0,
        p1 = params.p1,
        f1 = params.f1,
        p2 = params.p2,
        f2 = params.f2,
    );

    vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: app_src,
        },
        SourceFile {
            path: "src/aggregator.gift".to_string(),
            content: agg_src,
        },
        SourceFile {
            path: "src/right_risk.gift".to_string(),
            content: right_src,
        },
        SourceFile {
            path: "src/left_pricing.gift".to_string(),
            content: left_src,
        },
        SourceFile {
            path: "src/types.gift".to_string(),
            content: types_src,
        },
    ]
}

/// Deterministically generates a 5-module diamond dependency DAG workspace:
/// `src/types.gift` -> `{src/left_pricing.gift, src/right_risk.gift}` ->
/// `src/aggregator.gift` -> `src/app.gift`.
///
/// Every `Tier` variant (`V0`, `V1`, `V2`), every `Order` field (`principal`, `fee`, `tier`),
/// and every cross-module function is constructed and referenced from `pub fn main() -> Int`,
/// guaranteeing zero warnings under `rustc --edition 2024 -C opt-level=3 -D warnings`.
pub fn generate_diamond_workspace_case(seed: u64) -> GeneratedWorkspaceCase {
    let params = DiamondWorkspaceParams::from_seed(seed);
    let expected = params.expected_sum(params.left_bias);
    let files = build_diamond_workspace_files(&params, params.left_bias, false);

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

struct DiamondSequenceOutcome {
    body_edit_early_cutoff_ok: bool,
    vm_parity_after_edit_ok: bool,
    signature_edit_recheck_ok: bool,
    failures: Vec<String>,
}

fn evaluate_incremental_diamond_sequence(seq_idx: usize, seq_seed: u64) -> DiamondSequenceOutcome {
    let mut outcome = DiamondSequenceOutcome {
        body_edit_early_cutoff_ok: false,
        vm_parity_after_edit_ok: false,
        signature_edit_recheck_ok: false,
        failures: Vec::new(),
    };

    let params = DiamondWorkspaceParams::from_seed(seq_seed);
    let initial_files = build_diamond_workspace_files(&params, params.left_bias, false);
    let initial_expected = params.expected_sum(params.left_bias);

    let mut session = SpineIncrementalSession::new();

    // Step 1: Cold Build — all 5 modules must be checked.
    let run1 = match session.check_workspace_incremental(&initial_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 cold build failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    if run1.modules_rechecked.len() != 5 {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 expected 5 modules_rechecked, got {} ({:?})",
            run1.modules_rechecked.len(),
            run1.modules_rechecked
        ));
        return outcome;
    }

    match run_workspace_on_vm(&initial_files, "main") {
        Ok(vm_run) => {
            if vm_run.fuel_used > vm_run.wcf_upper {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM fuel {} exceeded wcf_upper {}",
                    vm_run.fuel_used, vm_run.wcf_upper
                ));
                return outcome;
            }
            if vm_run.value != VmVal::Int(initial_expected) {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM mismatch: expected Int({initial_expected}), got {:?}",
                    vm_run.value
                ));
                return outcome;
            }
        }
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM execution failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    }

    // Step 2: Body-Only Edit in `src/left_pricing.gift` — mutate arithmetic constant
    // without changing the signature. Downstream `src/app.gift` and `src/aggregator.gift`
    // must be shielded by `GFI1` early cutoff, and VM execution must match the updated oracle.
    let edited_left_bias = params.left_bias + params.body_edit_delta;
    let edited_files = build_diamond_workspace_files(&params, edited_left_bias, false);
    let expected_after_body_edit = params.expected_sum(edited_left_bias);

    let run2 = match session.check_workspace_incremental(&edited_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 body edit failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    let only_left_rechecked = run2.modules_rechecked == vec!["src/left_pricing.gift".to_string()];
    let app_early_cutoff = !run2.modules_early_cutoff.is_empty()
        && run2
            .modules_early_cutoff
            .iter()
            .any(|p| p == "src/app.gift")
        && run2
            .modules_early_cutoff
            .iter()
            .any(|p| p == "src/aggregator.gift");

    if only_left_rechecked && app_early_cutoff {
        outcome.body_edit_early_cutoff_ok = true;
    } else {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 GFI1 early cutoff mismatch: rechecked={:?}, early_cutoff={:?}",
            run2.modules_rechecked, run2.modules_early_cutoff
        ));
    }

    match run_workspace_on_vm(&edited_files, "main") {
        Ok(vm_run) => {
            if vm_run.fuel_used > vm_run.wcf_upper {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM fuel {} exceeded wcf_upper {}",
                    vm_run.fuel_used, vm_run.wcf_upper
                ));
            } else if vm_run.value == VmVal::Int(expected_after_body_edit) {
                outcome.vm_parity_after_edit_ok = true;
            } else {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM parity mismatch: expected Int({expected_after_body_edit}), got {:?}",
                    vm_run.value
                ));
            }
        }
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM execution failed: {}",
                rendered.join("; ")
            ));
        }
    }

    // Step 3: Signature Edit in `src/left_pricing.gift` — add `pub fn extra_left_marker() -> Int { 1 }`
    // changing the `GFI1` export signature hash. Downstream dependents (`src/aggregator.gift` and
    // `src/app.gift`) must be invalidated and rechecked.
    let sig_edited_files = build_diamond_workspace_files(&params, edited_left_bias, true);
    let run3 = match session.check_workspace_incremental(&sig_edited_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 3 signature edit failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    let rechecked_left = run3
        .modules_rechecked
        .iter()
        .any(|p| p == "src/left_pricing.gift");
    let rechecked_agg = run3
        .modules_rechecked
        .iter()
        .any(|p| p == "src/aggregator.gift");
    let rechecked_app = run3.modules_rechecked.iter().any(|p| p == "src/app.gift");
    let no_early_cutoff = run3.modules_early_cutoff.is_empty();

    if rechecked_left && rechecked_agg && rechecked_app && no_early_cutoff {
        outcome.signature_edit_recheck_ok = true;
    } else {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 3 signature edit invalidation mismatch: rechecked={:?}, early_cutoff={:?}",
            run3.modules_rechecked, run3.modules_early_cutoff
        ));
    }

    outcome
}

/// Runs `sequence_count` deterministic 3-step incremental edit sequences over 5-module
/// diamond workspaces (`types` -> `{left_pricing, right_risk}` -> `aggregator` -> `app`):
///
///   Cold build: verifies all 5 modules are checked.
///
///   Body-only edit in `src/left_pricing.gift`: verifies `GFI1` early cutoff shields
///    downstream `src/aggregator.gift` and `src/app.gift`, and verifies `gift-vm` parity
///    against the updated analytical oracle.
///
///   Signature edit in `src/left_pricing.gift` (`pub fn extra_left_marker() -> Int { 1 }`):
///    verifies downstream dependents are invalidated and rechecked.
pub fn run_incremental_diamond_workspace_fuzzer(
    base_seed: u64,
    sequence_count: usize,
) -> IncrementalWorkspaceFuzzReport {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x1A2C_D1A0_2026_1125);
    let mut report = IncrementalWorkspaceFuzzReport {
        sequences_tested: 0,
        body_edit_early_cutoffs_verified: 0,
        signature_edit_rechecks_verified: 0,
        vm_parity_after_edits_verified: 0,
        failures: Vec::new(),
    };

    for seq_idx in 0..sequence_count {
        let seq_seed = master_rng.next_u64();
        report.sequences_tested += 1;

        match catch_unwind(AssertUnwindSafe(|| {
            evaluate_incremental_diamond_sequence(seq_idx, seq_seed)
        })) {
            Err(_) => {
                report.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}): incremental fuzzer panicked"
                ));
            }
            Ok(outcome) => {
                if outcome.body_edit_early_cutoff_ok {
                    report.body_edit_early_cutoffs_verified += 1;
                }
                if outcome.vm_parity_after_edit_ok {
                    report.vm_parity_after_edits_verified += 1;
                }
                if outcome.signature_edit_recheck_ok {
                    report.signature_edit_rechecks_verified += 1;
                }
                report.failures.extend(outcome.failures);
            }
        }
    }

    report
}

// ============================================================================
// Multi-Module Stateful `design` Workspace 3-Way Oracle
// ============================================================================

fn evaluate_single_stateful_design_workspace(
    idx: usize,
    case: &GeneratedWorkspaceCase,
) -> WorkspaceVerdict {
    let crate_name = format!("ws_design_fuzz_{idx}_{:016x}", case.seed);

    match compile_workspace_spine(&crate_name, &case.files) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid stateful design workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace returned Err with empty diagnostics"
                        .to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix
                && !diags.iter().any(|d| d.code.starts_with(prefix.as_str()))
            {
                let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                return WorkspaceVerdict::Failed(format!(
                    "expected diagnostic prefix `{prefix}`, got {codes:?}"
                ));
            }

            if run_workspace_on_vm(&case.files, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace unexpectedly passed compile_workspace_spine"
                        .to_string(),
                );
            }

            if output.check_report.wall2_designs_verified < 1 {
                return WorkspaceVerdict::Failed(format!(
                    "valid stateful design workspace reported wall2_designs_verified = {} (expected >= 1)",
                    output.check_report.wall2_designs_verified
                ));
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("#[repr(C)]") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact missing `#[repr(C)]`".to_string(),
                );
            }

            if output.rust_artifact.lib_rs.contains("#[repr(align(64))]") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact must not emit blind `#[repr(align(64))]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("step_in_place") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact missing `step_in_place`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid stateful design workspace missing expected_int_result".to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&case.files, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid stateful design workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated multi-file stateful `design`
/// `.gift` workspaces through the 3-way oracle (`compile_workspace_spine` with
/// Wall 2 `wall2_designs_verified >= 1` + single-writer `#[repr(C)]`
/// Rust-0 verification, `run_workspace_on_vm`, and analytical `i128` parity)
/// inside `std::panic::catch_unwind`.
pub fn run_stateful_design_workspace_oracle(base_seed: u64, count: usize) -> WorkspaceFuzzReport {
    let corpus = generate_stateful_design_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_stateful_design_workspace(idx, case)
        }));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "stateful design workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "stateful design workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Cross-Module Generic & Polymorphic Workspace 3-Way Oracle & Live Rustc Batch
// ============================================================================

fn evaluate_single_cross_module_generics_workspace(
    idx: usize,
    case: &GeneratedWorkspaceCase,
) -> WorkspaceVerdict {
    let crate_name = format!("ws_gen_fuzz_{idx}_{:016x}", case.seed);
    let normalized = normalize_cross_module_generics_in_workspace(&case.files);

    match compile_workspace_spine(&crate_name, &normalized) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid cross-module generic workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace returned Err with empty diagnostics"
                        .to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix {
                let matched = if prefix == ERR_E_NAM_UNDEFINED {
                    diags.iter().any(|d| {
                        d.code.starts_with(ERR_E_NAM_UNDEFINED)
                            || d.code.starts_with(ERR_E_VIS_PRIVATE)
                            || d.code.starts_with(ERR_E_PKG_PRIVATE_ACCESS)
                    })
                } else {
                    diags.iter().any(|d| d.code.starts_with(prefix.as_str()))
                };
                if !matched {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    return WorkspaceVerdict::Failed(format!(
                        "expected diagnostic prefix `{prefix}`, got {codes:?}"
                    ));
                }
            }

            if run_workspace_on_vm(&normalized, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace unexpectedly passed compile_workspace_spine"
                        .to_string(),
                );
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid cross-module generic workspace missing expected_int_result"
                            .to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&normalized, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid cross-module generic workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated cross-module generic `.gift`
/// workspaces through `normalize_cross_module_generics_in_workspace`,
/// `compile_workspace_spine`, and `run_workspace_on_vm` inside
/// `std::panic::catch_unwind`.
pub fn run_cross_module_generics_workspace_oracle(
    base_seed: u64,
    count: usize,
) -> WorkspaceFuzzReport {
    let corpus = generate_cross_module_generics_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_cross_module_generics_workspace(idx, case)
        }));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

/// Generates `valid_count` valid cross-module generic `.gift` workspaces,
/// normalizes cross-module generics, runs each on `run_workspace_on_vm`,
/// compiles each with `compile_workspace_spine`, bundles all emitted Rust-0
/// libraries into a single `rustc --edition 2024 -C opt-level=3 -D warnings`
/// native binary, executes it, and verifies 100% bit-exact parity across
/// native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_cross_module_generics_workspace_live_rustc_batch(
    base_seed: u64,
    valid_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD68_C602_2026_1125);
    let mut bundled_rs = String::with_capacity(valid_count * 2600 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let ws_seed = master_rng.next_u64();
        let mut ws_rng = SplitMix64::new(ws_seed);
        let case = match idx % 3 {
            0 => generate_valid_cross_module_generic_settlement(ws_seed, &mut ws_rng),
            1 => generate_valid_cross_module_generic_selector(ws_seed, &mut ws_rng),
            _ => generate_valid_cross_module_generic_diamond(ws_seed, &mut ws_rng),
        };
        let normalized = normalize_cross_module_generics_in_workspace(&case.files);
        let crate_name = format!("ws_gen_live_diff_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match run_workspace_on_vm(&normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "cross-module generic workspace #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "cross-module generic workspace #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): run_workspace_on_vm failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let compiled = match compile_workspace_spine(&crate_name, &normalized) {
            Ok(out) => out,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): compile_workspace_spine failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !compiled
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "cross-module generic workspace #{idx} (seed=0x{:016x}): emitted Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod ws_gen_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"WSG:{idx}:{{}}\", ws_gen_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_ws_gen_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report.rustc_warnings_or_errors.push(format!(
            "failed to create temp dir {}: {err}",
            tmp_dir.display()
        ));
        return report;
    }

    let rs_path = tmp_dir.join("ws_gen_batch_driver.rs");
    let bin_path = tmp_dir.join("ws_gen_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    if !compile_out.status.success() {
        report
            .rustc_warnings_or_errors
            .push(if stderr_text.is_empty() {
                format!("rustc exited with status {}", compile_out.status)
            } else {
                stderr_text
            });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report.parity_mismatches.push(format!(
                "failed to execute compiled cross-module generic batch binary: {err}"
            ));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled cross-module generic batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("WSG:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next())
                && let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
            {
                native_results.insert(idx, val);
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{seed:016x}): missing native output line for WSG:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "../harness/corpus_parts/tests/workspace_fuzzer_tests.rs"]
mod tests;
