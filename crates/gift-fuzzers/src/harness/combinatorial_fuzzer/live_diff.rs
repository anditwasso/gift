//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_2K: usize = 2_048;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use gift_v1_frontend::spine_driver::{spine_build_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;

use super::core_generators::generate_valid_multifeature_program;
use super::{LiveRustcDiffReport, SplitMix64};

/// Process-local monotonic counter to guarantee collision-free temp directories
/// when multiple live `rustc` differential batches execute concurrently.
static LIVE_DIFF_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch Oracle
// ============================================================================

/// Strips crate-level `#![forbid(unsafe_code)]` and inner doc comments `//!` so a
/// generated `lib.rs` can be embedded cleanly inside an inline `mod case_N { ... }`
/// while the enclosing batch driver crate enforces `#![forbid(unsafe_code)]` globally.
fn strip_crate_header_for_module(lib_rs: &str) -> String {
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

/// Generates `valid_case_count` diverse valid multi-feature `.gift` programs (each combining
/// arithmetic, branches, `var`/`for` loops, records, enums, `match`, and helper calls),
/// executes each on `spine_run_source` (`gift-vm`), emits Rust-0 via `spine_build_source`,
/// bundles all generated modules into ONE single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` compilation invocation, executes the
/// compiled native binary, and verifies 100% bit-exact output agreement between native
/// `rustc -O3` and `gift-vm` across every generated program.
pub fn run_live_rustc_differential_batch(
    base_seed: u64,
    valid_case_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_case_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed);
    let mut bundled_rs = String::with_capacity(valid_case_count * BUF_CAP_2K + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (case_index, case_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_case_count);

    for idx in 0..valid_case_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = generate_valid_multifeature_program(case_seed, &mut case_rng);
        let file_name = format!("live_diff_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("live_diff_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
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
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    // Emit single driver `main()` executing every bundled module and printing bit-exact results.
    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = LIVE_DIFF_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_case_count,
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

    let rs_path = tmp_dir.join("batch_driver.rs");
    let bin_path = tmp_dir.join("batch_driver_bin");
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
            report
                .parity_mismatches
                .push(format!("failed to execute compiled batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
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
                    "case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
    }

    report
}
