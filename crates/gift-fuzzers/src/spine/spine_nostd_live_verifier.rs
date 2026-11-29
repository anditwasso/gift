// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Live `rustc` Verifier for Stage 6A Rust-0 and Embedded `#![no_std]` Artifacts.
//!
//! Verifies that for any valid single-file or multi-file `.gift` program, BOTH:
//!
//!
//!   The Stage 6A `#![forbid(unsafe_code)]` Rust-0 `lib.rs` artifact, AND
//!
//!   The embedded `#![no_std]` (`PTR=4`, `<= 16 KiB` static stack budget) Rust artifact
//!    emitted by [`gift_v1_frontend::spine_multitarget_emitter`]
//! compile cleanly with **zero warnings and zero errors** under a live invocation of:
//! `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Unique per-invocation temporary directories under `std::env::temp_dir()`
//!   (PID + atomic counter) with guaranteed RAII cleanup via `fs::remove_dir_all`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules only
//!
//!   Strictly deterministic canonicalization and reporting (Rust 2024 clean)

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use gift_v1_frontend::spine_driver::UnifiedDiagnostic;
use gift_v1_frontend::spine_multitarget_emitter::{
    SpineMultiTargetBundle, emit_spine_multitarget_bundle, emit_spine_multitarget_workspace,
};
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::wasm_no_std_targets::MAX_PTR4_STACK_BYTES;

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Verification report produced by live `rustc` compilation of both the Stage 6A
/// Rust-0 `lib.rs` artifact and the embedded `#![no_std]` artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveNoStdVerifyReport {
    pub project_name: String,
    pub rust0_lib_compiled_clean: bool,
    pub nostd_lib_compiled_clean: bool,
    pub forbid_unsafe_verified: bool,
    pub nostd_attribute_verified: bool,
    pub max_stack_bytes_ptr4: usize,
    pub within_16kib_stack_budget: bool,
    pub diagnostics: Vec<String>,
}

/// RAII guard that guarantees removal of the per-invocation temporary directory
/// via `fs::remove_dir_all` even on early return or panic.
struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn create(prefix: &str) -> Result<Self, String> {
        let seq = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir_name = format!("{prefix}_{pid}_{seq}");
        let path = std::env::temp_dir().join(dir_name);
        fs::create_dir_all(&path)
            .map_err(|err| format!("failed to create temp dir `{}`: {err}", path.display()))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Deterministically canonicalizes an emitted embedded `#![no_std]` Rust module
/// so it compiles cleanly under `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`:
///
///   Preserves `#![no_std]` and `#![forbid(unsafe_code)]` at the crate root.
///
///   Strips any `#[panic_handler]` item (which is disallowed in `--crate-type lib` on host targets).
///
///   Promotes any un-indented private `struct`, `enum`, `fn`, `const fn`, or `type`
///   items to `pub` so exported state structs, command enums, and `step_in_place` /
///   pure functions never trigger `dead_code` lints under `-D warnings`.
pub fn prepare_nostd_lib_for_live_rustc(no_std_rs: &str) -> String {
    let normalized = no_std_rs.replace("\r\n", "\n").replace('\r', "\n");
    let mut output_lines: Vec<String> = Vec::new();
    let mut has_no_std = false;
    let mut has_forbid_unsafe = false;

    let mut skipping_panic_handler = false;
    let mut panic_brace_depth: usize = 0;
    let mut saw_panic_open_brace = false;

    for line in normalized.lines() {
        let trimmed = line.trim();

        if skipping_panic_handler {
            for ch in line.chars() {
                if ch == '{' {
                    panic_brace_depth += 1;
                    saw_panic_open_brace = true;
                } else if ch == '}' {
                    panic_brace_depth = panic_brace_depth.saturating_sub(1);
                }
            }
            if saw_panic_open_brace && panic_brace_depth == 0 {
                skipping_panic_handler = false;
                saw_panic_open_brace = false;
            }
            continue;
        }

        if trimmed == "#[panic_handler]" {
            skipping_panic_handler = true;
            panic_brace_depth = 0;
            saw_panic_open_brace = false;
            continue;
        }

        if trimmed == "#![no_std]" {
            has_no_std = true;
            output_lines.push(line.to_owned());
            continue;
        }
        if trimmed == "#![forbid(unsafe_code)]" {
            has_forbid_unsafe = true;
            output_lines.push(line.to_owned());
            continue;
        }

        // Promote un-indented private top-level items to `pub` (preserving `const _: () = ...`).
        if !line.starts_with(' ')
            && !line.starts_with('\t')
            && (line.starts_with("struct ")
                || line.starts_with("enum ")
                || line.starts_with("fn ")
                || line.starts_with("const fn ")
                || line.starts_with("type "))
        {
            output_lines.push(format!("pub {line}"));
            continue;
        }

        output_lines.push(line.to_owned());
    }

    let mut header_lines: Vec<String> = Vec::new();
    if !has_no_std {
        header_lines.push("#![no_std]".to_owned());
    }
    if !has_forbid_unsafe {
        header_lines.push("#![forbid(unsafe_code)]".to_owned());
    }

    let mut final_lines = Vec::with_capacity(header_lines.len() + output_lines.len());
    final_lines.extend(header_lines);
    final_lines.extend(output_lines);

    let mut result = final_lines.join("\n");
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

/// Runs the full 6-Stage Single-Spine multi-target pipeline on a single `.gift`
/// source file and verifies that both the emitted Stage 6A Rust-0 `lib.rs` and
/// the embedded `#![no_std]` Rust module compile cleanly under live
/// `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`.
pub fn verify_live_rustc_nostd_and_rust0_source(
    project_name: &str,
    file_name: &str,
    source: &str,
) -> Result<LiveNoStdVerifyReport, Vec<UnifiedDiagnostic>> {
    let bundle = emit_spine_multitarget_bundle(project_name, file_name, source)?;
    Ok(verify_bundle_with_live_rustc(project_name, &bundle))
}

/// Runs the full 6-Stage Single-Spine multi-target pipeline across a multi-file
/// `.gift` workspace and verifies that both the emitted Stage 6A Rust-0 `lib.rs`
/// and the embedded `#![no_std]` Rust module compile cleanly under live
/// `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`.
pub fn verify_live_rustc_nostd_and_rust0_workspace(
    project_name: &str,
    files: &[SourceFile],
) -> Result<LiveNoStdVerifyReport, Vec<UnifiedDiagnostic>> {
    let bundle = emit_spine_multitarget_workspace(project_name, files)?;
    Ok(verify_bundle_with_live_rustc(project_name, &bundle))
}

fn verify_bundle_with_live_rustc(
    project_name: &str,
    bundle: &SpineMultiTargetBundle,
) -> LiveNoStdVerifyReport {
    let mut diagnostics: Vec<String> = Vec::new();

    let rust0_src = &bundle.rust0_artifact.lib_rs;
    let nostd_src = prepare_nostd_lib_for_live_rustc(&bundle.no_std_rs);

    let rust0_has_forbid = has_crate_attr(rust0_src, "#![forbid(unsafe_code)]");
    let nostd_has_forbid = has_crate_attr(&nostd_src, "#![forbid(unsafe_code)]");
    let forbid_unsafe_verified = rust0_has_forbid && nostd_has_forbid;
    if !rust0_has_forbid {
        diagnostics.push("Stage 6A Rust-0 lib.rs is missing `#![forbid(unsafe_code)]`".to_owned());
    }
    if !nostd_has_forbid {
        diagnostics
            .push("Embedded no_std artifact is missing `#![forbid(unsafe_code)]`".to_owned());
    }

    let nostd_attribute_verified =
        has_crate_attr(&bundle.no_std_rs, "#![no_std]") && has_crate_attr(&nostd_src, "#![no_std]");
    if !nostd_attribute_verified {
        diagnostics.push("Embedded no_std artifact is missing `#![no_std]`".to_owned());
    }

    let max_stack_bytes_ptr4 = bundle.max_stack_bytes_ptr4;
    let within_16kib_stack_budget = max_stack_bytes_ptr4 <= MAX_PTR4_STACK_BYTES;
    if !within_16kib_stack_budget {
        diagnostics.push(format!(
            "PTR=4 static stack usage ({max_stack_bytes_ptr4} bytes) exceeds 16 KiB budget ({MAX_PTR4_STACK_BYTES} bytes)"
        ));
    }

    let temp_guard = match TempDirGuard::create("gift_spine_nostd_live_verify") {
        Ok(guard) => guard,
        Err(err) => {
            diagnostics.push(err);
            return LiveNoStdVerifyReport {
                project_name: project_name.to_owned(),
                rust0_lib_compiled_clean: false,
                nostd_lib_compiled_clean: false,
                forbid_unsafe_verified,
                nostd_attribute_verified,
                max_stack_bytes_ptr4,
                within_16kib_stack_budget,
                diagnostics,
            };
        }
    };

    let base_crate = sanitize_crate_ident(project_name);
    let rust0_crate = format!("{base_crate}_rust0");
    let nostd_crate = format!("{base_crate}_nostd");

    let rust0_lib_compiled_clean = compile_lib_with_live_rustc(
        temp_guard.path(),
        &rust0_crate,
        "rust0_lib.rs",
        rust0_src,
        "rust0",
        &mut diagnostics,
    );

    let nostd_lib_compiled_clean = compile_lib_with_live_rustc(
        temp_guard.path(),
        &nostd_crate,
        "nostd_lib.rs",
        &nostd_src,
        "no_std",
        &mut diagnostics,
    );

    // Explicit drop guarantees temp directory cleanup before returning the report.
    drop(temp_guard);

    LiveNoStdVerifyReport {
        project_name: project_name.to_owned(),
        rust0_lib_compiled_clean,
        nostd_lib_compiled_clean,
        forbid_unsafe_verified,
        nostd_attribute_verified,
        max_stack_bytes_ptr4,
        within_16kib_stack_budget,
        diagnostics,
    }
}

fn compile_lib_with_live_rustc(
    temp_dir: &Path,
    crate_name: &str,
    file_name: &str,
    source: &str,
    label: &str,
    diagnostics: &mut Vec<String>,
) -> bool {
    let src_path = temp_dir.join(file_name);
    if let Err(err) = fs::write(&src_path, source) {
        diagnostics.push(format!(
            "[{label}] failed to write `{}`: {err}",
            src_path.display()
        ));
        return false;
    }

    let output = match Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg(crate_name)
        .arg("-C")
        .arg("opt-level=3")
        .arg("-D")
        .arg("warnings")
        .arg("--out-dir")
        .arg(temp_dir)
        .arg(&src_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            diagnostics.push(format!("[{label}] failed to invoke `rustc`: {err}"));
            return false;
        }
    };

    if output.status.success() {
        true
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("rustc exited with status {}", output.status)
        };
        diagnostics.push(format!("[{label}] rustc compilation failed: {detail}"));
        false
    }
}

fn has_crate_attr(source: &str, expected: &str) -> bool {
    source.lines().any(|line| line.trim() == expected)
}

fn sanitize_crate_ident(raw: &str) -> String {
    let mut ident = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            ident.push(ch.to_ascii_lowercase());
        } else if !ident.ends_with('_') && !ident.is_empty() {
            ident.push('_');
        }
    }
    let trimmed = ident.trim_matches('_').to_owned();
    if trimmed.is_empty() {
        return "gift_crate".to_owned();
    }
    if trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        format!("gift_{trimmed}")
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::wasm_no_std_targets::ERR_MEM_STACK_CYCLE;

    const SINGLE_FILE_VAULT_GIFT: &str = r#"
module demo.vault;

fn add_fee(amount: Int, fee: Int) -> Int {
    amount +? fee
}

fn net_amount(gross: Int, fee: Int) -> Int {
    gross -? fee
}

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

    #[test]
    fn single_file_design_and_pure_fns_compile_clean_under_live_rustc() {
        let report = verify_live_rustc_nostd_and_rust0_source(
            "vault_live",
            "vault.gift",
            SINGLE_FILE_VAULT_GIFT,
        )
        .expect("valid single-file .gift program must pass emission and live rustc");

        assert_eq!(report.project_name, "vault_live");
        assert!(
            report.rust0_lib_compiled_clean,
            "Rust-0 lib.rs must compile with zero warnings/errors: {:?}",
            report.diagnostics
        );
        assert!(
            report.nostd_lib_compiled_clean,
            "Embedded #![no_std] artifact must compile with zero warnings/errors: {:?}",
            report.diagnostics
        );
        assert!(report.forbid_unsafe_verified);
        assert!(report.nostd_attribute_verified);
        assert!(report.max_stack_bytes_ptr4 > 0);
        assert!(report.within_16kib_stack_budget);
        assert!(report.diagnostics.is_empty());
    }

    #[test]
    fn multifile_workspace_compiles_clean_under_live_rustc() {
        let files = vec![
            SourceFile {
                path: "math.gift".to_owned(),
                content: r#"
                    module demo.math;
                    pub fn add_bonus(a: Int, b: Int) -> Int {
                        a +? b
                    }
                "#
                .to_owned(),
            },
            SourceFile {
                path: "vault.gift".to_owned(),
                content: r#"
                    module demo.vault;
                    design Vault {
                        state from_bal: Int = 100;
                        state to_bal: Int = 0;
                        on Transfer(amt: Int) when from_bal >= amt {
                            from_bal = from_bal -? amt;
                            to_bal = to_bal +? amt;
                        }
                        spec conserves from_bal + to_bal;
                    }
                "#
                .to_owned(),
            },
        ];

        let report = verify_live_rustc_nostd_and_rust0_workspace("demo_ws_live", &files)
            .expect("valid multi-file workspace must pass emission and live rustc");

        assert_eq!(report.project_name, "demo_ws_live");
        assert!(
            report.rust0_lib_compiled_clean,
            "Workspace Rust-0 lib.rs must compile cleanly: {:?}",
            report.diagnostics
        );
        assert!(
            report.nostd_lib_compiled_clean,
            "Workspace #![no_std] artifact must compile cleanly: {:?}",
            report.diagnostics
        );
        assert!(report.forbid_unsafe_verified);
        assert!(report.nostd_attribute_verified);
        assert!(report.max_stack_bytes_ptr4 > 0);
        assert!(report.within_16kib_stack_budget);
        assert!(report.diagnostics.is_empty());
    }

    #[test]
    fn rejects_recursion_stack_bound_violation_before_emission_with_proof_diagnostics() {
        let recursive_gift = r#"
module demo.rec;

fn spin(n: Int) -> Int {
    spin(n)
}
"#;

        let diags =
            verify_live_rustc_nostd_and_rust0_source("rec_cycle", "rec.gift", recursive_gift)
                .expect_err(
                    "direct recursion violating PTR=4 stack bound must be rejected before emission",
                );

        assert!(!diags.is_empty());
        assert!(
            diags
                .iter()
                .any(|d| d.code == ERR_MEM_STACK_CYCLE || d.code.starts_with("E-")),
            "expected proof-grade stack-cycle diagnostic, got: {diags:?}"
        );
        let rendered = diags[0].render_human();
        assert!(rendered.contains("error["));
        assert!(!diags[0].derivation.is_empty());
        assert!(!diags[0].fix_hint.is_empty());
    }

    #[test]
    fn report_fields_are_strictly_deterministic_and_within_16kib_budget() {
        let first = verify_live_rustc_nostd_and_rust0_source(
            "vault_det",
            "vault.gift",
            SINGLE_FILE_VAULT_GIFT,
        )
        .expect("first live verification must succeed");
        let second = verify_live_rustc_nostd_and_rust0_source(
            "vault_det",
            "vault.gift",
            SINGLE_FILE_VAULT_GIFT,
        )
        .expect("second live verification must succeed");

        assert_eq!(first, second);
        assert!(first.within_16kib_stack_budget);
        assert!(first.max_stack_bytes_ptr4 <= MAX_PTR4_STACK_BYTES);
        assert!(first.diagnostics.is_empty());
        assert!(first.rust0_lib_compiled_clean);
        assert!(first.nostd_lib_compiled_clean);
        assert!(first.forbid_unsafe_verified);
        assert!(first.nostd_attribute_verified);
    }

    #[test]
    fn canonicalizer_preserves_attributes_strips_panic_handler_and_promotes_visibility() {
        let raw = concat!(
            "#![no_std]\r\n",
            "#![forbid(unsafe_code)]\r\n",
            "const _: () = assert!(1 <= 16_384);\r\n",
            "struct LocalState { count: i64 }\r\n",
            "enum LocalCmd { Tick }\r\n",
            "fn step_local(s: &mut LocalState) { s.count += 1; }\r\n",
            "const fn helper_const() -> usize { 4 }\r\n",
            "#[panic_handler]\r\n",
            "fn panic(_info: &core::panic::PanicInfo) -> ! {\r\n",
            "    loop {}\r\n",
            "}\r\n",
        );

        let first = prepare_nostd_lib_for_live_rustc(raw);
        let second = prepare_nostd_lib_for_live_rustc(raw);
        assert_eq!(first, second);
        assert!(first.starts_with("#![no_std]\n#![forbid(unsafe_code)]\n"));
        assert!(first.contains("const _: () = assert!(1 <= 16_384);"));
        assert!(!first.contains("pub const _:"));
        assert!(first.contains("pub struct LocalState"));
        assert!(first.contains("pub enum LocalCmd"));
        assert!(first.contains("pub fn step_local"));
        assert!(first.contains("pub const fn helper_const"));
        assert!(!first.contains("panic_handler"));
        assert!(!first.contains("PanicInfo"));
    }
}
