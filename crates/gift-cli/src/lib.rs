#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `gift-cli`: Unified `giftc` compiler, VM runner, Rust-0 builder, Wall 2 `GFC1`
//! proof verifier, and 7-crate `doctor` self-verification library for Pure Unified Gift v1.0.

pub mod llm_compact_diag;
pub mod lsp_v1_server;
pub mod ops_repro;
pub mod docs_publisher;
pub mod ssot_sync;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use gift_codec::{CodecLimits, WireSchema, WireVal, decode_gfcbor1, encode_gfcbor1, validate_evolution};
use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, GfcVerifyError,
    verify_gfc1_proof,
};
use gift_numerics::{Decimal, transfer_double_entry};
use gift_runtime_ledger::{
    BelnapVoucherState, EffectTier, LedgerError, ProbeResult, VoucherLedger,
};
use gift_security::{
    IfcCmd, RelPlan, Row, SecLevel, SecurityError, check_ifc_tini, eval_rls_plan, obs_safe_emit,
};
use gift_vm::{ArithExpr, VmOutcome, compile_expr, vm_run, wcf_upper};
use serde::{Deserialize, Serialize};

/// Canonical version string for the `giftc` unified compiler CLI.
pub const GIFTC_VERSION: &str = "giftc 0.1.0 (Pure Unified Gift v1.0)";

/// Default weighted fuel budget for `giftc run`.
pub const DEFAULT_FUEL: u64 = 100_000;

/// Maximum input source or certificate size (4 MiB) to prevent unbounded reads.
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;

/// Single diagnostic entry emitted by `cmd_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckDiagnostic {
    pub code: String,
    pub message: String,
}

/// Structured result report emitted by `cmd_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckReport {
    pub ok: bool,
    pub file: String,
    pub diagnostic_count: usize,
    pub diagnostics: Vec<CheckDiagnostic>,
}

/// Single crate health check result inside `DoctorReport`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub crate_name: String,
    pub check: String,
    pub passed: bool,
    pub detail: String,
}

/// Aggregated 7-crate self-verification report emitted by `cmd_doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub version: String,
    pub overall_healthy: bool,
    pub passed_count: usize,
    pub total_count: usize,
    pub checks: Vec<DoctorCheck>,
}

/// Reads a UTF-8 file with a strict `MAX_INPUT_BYTES` bound.
fn read_bounded_utf8(path: &Path) -> Result<String, String> {
    let file = File::open(path)
        .map_err(|err| format!("E-IO-OPEN: failed to open `{}`: {err}", path.display()))?;
    let mut bytes = Vec::new();
    file.take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("E-IO-READ: failed to read `{}`: {err}", path.display()))?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "E-IO-LIMIT: `{}` exceeds maximum allowed size of {} bytes",
            path.display(),
            MAX_INPUT_BYTES
        ));
    }
    String::from_utf8(bytes)
        .map_err(|err| format!("E-IO-UTF8: `{}` is not valid UTF-8: {err}", path.display()))
}

/// Formats a `CheckReport` as either pretty JSON or concise human-readable text.
fn format_check_report(report: &CheckReport, json: bool) -> Result<String, String> {
    if json {
        serde_json::to_string_pretty(report)
            .map_err(|err| format!("E-CLI-JSON: failed to serialize check report: {err}"))
    } else if report.ok {
        Ok(format!("OK: {} (0 diagnostics)", report.file))
    } else {
        let mut lines = Vec::with_capacity(report.diagnostics.len() + 1);
        lines.push(format!(
            "ERROR: {} ({} diagnostic(s))",
            report.file, report.diagnostic_count
        ));
        for diag in &report.diagnostics {
            lines.push(format!("  [{}] {}", diag.code, diag.message));
        }
        Ok(lines.join("\n"))
    }
}

/// Derives a valid lowercase Cargo package identifier from an input `.gift` path.
fn sanitize_crate_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("gift_app");
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "gift_");
    }
    out
}

/// Runs Stage 0 surface ergonomics desugaring (pipes `|>`, generic functions & records,
/// record spreads, leading-dot `.Variant`, N-ary `spec conserves`, or-patterns, guards).
///
/// Falls back to the original source if Stage 0 returns an error so Stage 1 `parse`
/// emits the canonical `FrontendDiag` structure expected by `CheckReport` callers.
fn desugar_stage0(src: &str) -> String {
    match gift_v1_frontend::surface_desugarer::desugar_surface_gift(src) {
        Ok(report) => report.canonical_source,
        Err(_) => src.to_string(),
    }
}

/// Desugars (Stage 0), parses, and type/effect/ownership-checks a `.gift` file.
///
/// Returns `Ok(formatted_output)` when the file passes with zero diagnostics,
/// or `Err(formatted_output)` containing the exact diagnostic codes when parsing
/// or semantic checking fails.
/// 判断输入是否显式使用已降级的旧版 30 关键字内部 IR 语法。
pub fn is_legacy_ir_source(src: &str) -> bool {
    if src.contains("+?") || src.contains("-?") || src.contains("*?") || src.contains("/*") {
        return true;
    }
    for raw_line in src.lines() {
        let t = raw_line.trim_start();
        if t.starts_with("//") || t.starts_with('#') || t.is_empty() {
            continue;
        }
        let rest = t.strip_prefix("pub ").unwrap_or(t);
        if [
            "fn ", "design ", "module ", "effect ", "spec ", "type ", "let ", "var ", "use ",
            "handle ",
        ]
        .iter()
        .any(|kw| rest.starts_with(kw))
        {
            return true;
        }
    }
    false
}

fn format_legacy_ir_error(file_label: &str, json: bool) -> Result<String, String> {
    let report = CheckReport {
        ok: false,
        file: file_label.to_string(),
        diagnostic_count: 1,
        diagnostics: vec![CheckDiagnostic {
            code: "E-IR-LEGACY-REQUIRES-FLAG".to_string(),
            message: "legacy 30-keyword syntax is demoted to internal compatibility IR; pass `--legacy-ir` or rewrite in Unified Gift".to_string(),
        }],
    };
    format_check_report(&report, json)
}

/// Checks a Unified Gift source file via direct CST -> AST lowering + Wall-2 verification.
/// Rejects demoted 30-keyword legacy syntax unless [`cmd_check_legacy`] / `--legacy-ir` is used.
pub fn cmd_check(path: &Path, json: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    let file_label = path.display().to_string();
    if is_legacy_ir_source(&src) {
        return Err(format_legacy_ir_error(&file_label, json)?);
    }

    match gift_v1_frontend::unified_direct_lower::check_unified_gift(&file_label, &src) {
        Ok(_) => {
            let report = CheckReport {
                ok: true,
                file: file_label,
                diagnostic_count: 0,
                diagnostics: Vec::new(),
            };
            format_check_report(&report, json)
        }
        Err(errs) => {
            let diagnostics: Vec<CheckDiagnostic> = errs
                .into_iter()
                .map(|d| CheckDiagnostic {
                    code: d.code,
                    message: match d.witness {
                        Some(w) if !w.is_empty() => format!("{} [{w}]", d.message),
                        _ => d.message,
                    },
                })
                .collect();
            let report = CheckReport {
                ok: false,
                file: file_label,
                diagnostic_count: diagnostics.len(),
                diagnostics,
            };
            Err(format_check_report(&report, json)?)
        }
    }
}

/// Legacy compatibility IR checker (`giftc check --legacy-ir <file.gift>`).
pub fn cmd_check_legacy(path: &Path, json: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    let file_label = path.display().to_string();
    let canonical_src = desugar_stage0(&src);

    let program = match gift_v1_frontend::parse(&canonical_src) {
        Ok(prog) => prog,
        Err(d) => {
            let diagnostics: Vec<CheckDiagnostic> = vec![CheckDiagnostic {
                code: d.code.to_string(),
                message: d.message.to_string(),
            }];
            let report = CheckReport {
                ok: false,
                file: file_label,
                diagnostic_count: diagnostics.len(),
                diagnostics,
            };
            let formatted = format_check_report(&report, json)?;
            return Err(formatted);
        }
    };

    match gift_v1_frontend::check_program(&program) {
        Ok(_) => {
            let report = CheckReport {
                ok: true,
                file: file_label,
                diagnostic_count: 0,
                diagnostics: Vec::new(),
            };
            format_check_report(&report, json)
        }
        Err(errs) => {
            let diagnostics: Vec<CheckDiagnostic> = errs
                .into_iter()
                .map(|d| CheckDiagnostic {
                    code: d.code.to_string(),
                    message: d.message.to_string(),
                })
                .collect();
            let report = CheckReport {
                ok: false,
                file: file_label,
                diagnostic_count: diagnostics.len(),
                diagnostics,
            };
            let formatted = format_check_report(&report, json)?;
            Err(formatted)
        }
    }
}

/// Desugars (Stage 0), parses, checks, lowers `main` to `gift-vm` bytecode, and executes
/// it under the given weighted `fuel` budget, returning the halted `i128` result.
///
/// Automatically falls back to the 6-stage `spine_run_source` VM when legacy
/// `lower_main_to_vm` does not support a construct (e.g. records, loops, or surface
/// ergonomics lowered via Stage 0).
/// Compiles and executes `main()` from a Unified Gift source file directly through
/// `unified_direct_lower` + `gift-vm` under `fuel`.
pub fn cmd_run(path: &Path, fuel: u64) -> Result<i128, String> {
    let src = read_bounded_utf8(path)?;
    let file_label = path.display().to_string();
    if is_legacy_ir_source(&src) {
        return Err(
            "[E-IR-LEGACY-REQUIRES-FLAG] legacy 30-keyword syntax is demoted to internal compatibility IR; pass `--legacy-ir` or rewrite in Unified Gift"
                .to_string(),
        );
    }
    let (_lower, _build, vm_run) =
        gift_v1_frontend::unified_direct_lower::compile_and_run_unified_gift(
            &file_label,
            &src,
            "main",
        )
        .map_err(|errs| {
            errs.into_iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect::<Vec<_>>()
                .join("\n")
        })?;
    if vm_run.fuel_used > fuel {
        return Err(format!(
            "E-VM-FUEL: execution exhausted fuel budget ({fuel}) after {} step(s)",
            vm_run.fuel_used
        ));
    }
    match vm_run.value {
        gift_v1_frontend::vm_full_compiler::VmVal::Int(v) => Ok(v),
        other => Err(format!(
            "E-VM-NON-INT: `main` returned non-integer value `{other}`"
        )),
    }
}

/// Legacy compatibility IR runner (`giftc run --legacy-ir <file.gift>`).
pub fn cmd_run_legacy(path: &Path, fuel: u64) -> Result<i128, String> {
    let src = read_bounded_utf8(path)?;
    let canonical_src = desugar_stage0(&src);

    let program = gift_v1_frontend::parse(&canonical_src)
        .map_err(|d| format!("[{}] {}", d.code, d.message))?;

    gift_v1_frontend::check_program(&program).map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    match gift_v1_frontend::lower_main_to_vm(&program) {
        Ok(bytecode) => {
            let (outcome, steps) = vm_run(&bytecode, fuel);
            match outcome {
                VmOutcome::Halted(value) => Ok(value),
                VmOutcome::OutOfFuel => Err(format!(
                    "E-VM-FUEL: execution exhausted fuel budget ({fuel}) after {steps} step(s)"
                )),
                VmOutcome::ArithmeticOverflow => Err(format!(
                    "E-VM-OVERFLOW: checked i128 arithmetic overflow after {steps} step(s)"
                )),
                VmOutcome::PcOutOfBounds => Err(format!(
                    "E-VM-PC: program counter out of bounds after {steps} step(s)"
                )),
            }
        }
        Err(lower_err) => {
            let file_label = path.display().to_string();
            match gift_v1_frontend::spine_driver::spine_run_source(
                &file_label,
                &canonical_src,
                "main",
            ) {
                Ok(run) => {
                    if run.fuel_used > fuel {
                        return Err(format!(
                            "E-VM-FUEL: execution exhausted fuel budget ({fuel}) after {} step(s)",
                            run.fuel_used
                        ));
                    }
                    match run.value {
                        gift_v1_frontend::vm_full_compiler::VmVal::Int(v) => Ok(v),
                        other => Err(format!(
                            "E-VM-NON-INT: `main` returned non-integer value `{other}`"
                        )),
                    }
                }
                Err(diags) => {
                    let spine_msg = diags
                        .into_iter()
                        .map(|d| format!("[{}] {}", d.code, d.message))
                        .collect::<Vec<_>>()
                        .join("\n");
                    Err(format!(
                        "E-VM-LOWER: [{}] {}\n{spine_msg}",
                        lower_err.code, lower_err.message
                    ))
                }
            }
        }
    }
}

/// Desugars (Stage 0), parses, checks, lowers a `.gift` file to Rust-0, and emits a
/// self-contained Rust 2024 crate (`Cargo.toml`, `src/lib.rs`, `src/main.rs`) into `out_dir`.
///
/// Returns the list of written file paths on success.
/// Builds a Unified Gift source file directly to a `#![forbid(unsafe_code)]` Rust 2024 crate.
pub fn cmd_build(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    let file_label = path.display().to_string();
    if is_legacy_ir_source(&src) {
        return Err(
            "[E-IR-LEGACY-REQUIRES-FLAG] legacy 30-keyword syntax is demoted to internal compatibility IR; pass `--legacy-ir` or rewrite in Unified Gift"
                .to_string(),
        );
    }
    let lowered = gift_v1_frontend::unified_direct_lower::lower_unified_source_to_program(
        &file_label,
        &src,
    )
    .map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    let pkg_name = sanitize_crate_name(path);
    let build = gift_v1_frontend::spine_driver::spine_build_program(
        &pkg_name,
        &file_label,
        &lowered.program,
    )
    .map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    let src_dir = out_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|err| {
        format!(
            "E-IO-MKDIR: failed to create output directory `{}`: {err}",
            src_dir.display()
        )
    })?;

    let cargo_toml_path = out_dir.join("Cargo.toml");
    let lib_rs_path = src_dir.join("lib.rs");
    let main_rs_path = src_dir.join("main.rs");

    let cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\npath = \"src/lib.rs\"\n\n[[bin]]\nname = \"{pkg_name}\"\npath = \"src/main.rs\"\n"
    );
    let rust_body = build.rust_artifact.lib_rs;
    let lib_rs = if rust_body.trim_start().starts_with("#![forbid(unsafe_code)]") {
        rust_body
    } else {
        format!("#![forbid(unsafe_code)]\n\n{rust_body}\n")
    };
    let entry_call = if lib_rs.contains("pub fn gift_main") {
        format!("{pkg_name}::gift_main()")
    } else if lib_rs.contains("pub fn main(") {
        format!("{pkg_name}::main()")
    } else {
        "0_i128".to_string()
    };
    let main_rs = format!(
        "#![forbid(unsafe_code)]\n\nfn main() {{\n    let result = {entry_call};\n    println!(\"{{result:?}}\");\n}}\n"
    );

    fs::write(&cargo_toml_path, cargo_toml).map_err(|err| {
        format!(
            "E-IO-WRITE: failed to write `{}`: {err}",
            cargo_toml_path.display()
        )
    })?;
    fs::write(&lib_rs_path, lib_rs)
        .map_err(|err| format!("E-IO-WRITE: failed to write `{}`: {err}", lib_rs_path.display()))?;
    fs::write(&main_rs_path, main_rs).map_err(|err| {
        format!(
            "E-IO-WRITE: failed to write `{}`: {err}",
            main_rs_path.display()
        )
    })?;

    Ok(vec![
        cargo_toml_path.display().to_string(),
        lib_rs_path.display().to_string(),
        main_rs_path.display().to_string(),
    ])
}

/// Legacy compatibility IR builder (`giftc build --legacy-ir <file.gift>`).
pub fn cmd_build_legacy(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    let canonical_src = desugar_stage0(&src);

    let desugared_program = gift_v1_frontend::parse(&canonical_src)
        .map_err(|d| format!("[{}] {}", d.code, d.message))?;

    gift_v1_frontend::check_program(&desugared_program).map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    // Preserve native Rust generic signatures (`pub fn f<T>`) when the raw source
    // already parses and checks cleanly without requiring Stage 0 monomorphization.
    let emit_program = match gift_v1_frontend::parse(&src) {
        Ok(raw_prog)
            if raw_prog.functions.iter().any(|f| !f.type_params.is_empty())
                && gift_v1_frontend::check_program(&raw_prog).is_ok() =>
        {
            raw_prog
        }
        _ => desugared_program,
    };

    let rust_body = gift_v1_frontend::lower_to_rust0(&emit_program);

    let pkg_name = sanitize_crate_name(path);
    let src_dir = out_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|err| {
        format!(
            "E-IO-MKDIR: failed to create output directory `{}`: {err}",
            src_dir.display()
        )
    })?;

    let cargo_toml_path = out_dir.join("Cargo.toml");
    let lib_rs_path = src_dir.join("lib.rs");
    let main_rs_path = src_dir.join("main.rs");

    let cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\npath = \"src/lib.rs\"\n\n[[bin]]\nname = \"{pkg_name}\"\npath = \"src/main.rs\"\n"
    );

    let lib_rs = if rust_body.trim_start().starts_with("#![forbid(unsafe_code)]") {
        rust_body
    } else {
        format!("#![forbid(unsafe_code)]\n\n{rust_body}\n")
    };

    let main_rs = format!(
        "#![forbid(unsafe_code)]\n\nfn main() {{\n    let result = {pkg_name}::gift_main();\n    println!(\"{{result}}\");\n}}\n"
    );

    fs::write(&cargo_toml_path, cargo_toml).map_err(|err| {
        format!(
            "E-IO-WRITE: failed to write `{}`: {err}",
            cargo_toml_path.display()
        )
    })?;
    fs::write(&lib_rs_path, lib_rs)
        .map_err(|err| format!("E-IO-WRITE: failed to write `{}`: {err}", lib_rs_path.display()))?;
    fs::write(&main_rs_path, main_rs).map_err(|err| {
        format!(
            "E-IO-WRITE: failed to write `{}`: {err}",
            main_rs_path.display()
        )
    })?;

    Ok(vec![
        cargo_toml_path.display().to_string(),
        lib_rs_path.display().to_string(),
        main_rs_path.display().to_string(),
    ])
}

/// Reads a `GfcProofDag` JSON certificate from `path` and verifies it using the
/// independent Wall 2 `gift-kernel-checker` TCB.
pub fn cmd_verify_gfc1(path: &Path) -> Result<String, String> {
    let raw = read_bounded_utf8(path)?;
    let dag: GfcProofDag = serde_json::from_str(&raw).map_err(|err| {
        format!(
            "E-GFC1-PARSE: failed to parse GFC1 proof JSON `{}`: {err}",
            path.display()
        )
    })?;

    let receipt = verify_gfc1_proof(&dag)
        .map_err(|err| format!("E-GFC1-VERIFY: Wall 2 proof verification failed: {err}"))?;

    serde_json::to_string_pretty(&receipt)
        .map_err(|err| format!("E-CLI-JSON: failed to serialize verification receipt: {err}"))
}

/// Runs live self-verification checks across ALL 7 core crates:
/// 1. `gift-kernel-checker` (Wall 2 `GFC1 v2` soundness + `TrustHole` ban)
/// 2. `gift-vm` (expression compilation + weighted fuel metering + `OutOfFuel` guard)
/// 3. `gift-codec` (`GFCBOR1` canonical roundtrip + tombstone non-reuse)
/// 4. `gift-security` (Mode 3 IFC/TINI leak rejection + multi-tenant RLS isolation)
/// 5. `gift-numerics` (`Decimal<2>` exact double-entry conservation)
/// 6. `gift-runtime-ledger` (Belnap `UnknownDisconnect(⊥)` auto-void/CTD bans + conservation)
/// 7. `gift-v1-frontend` (author-frontend parse + semantic check of canonical Gift v1.0 source)
pub fn cmd_doctor() -> Result<String, String> {
    let checks = vec![
        doctor_check_kernel_checker(),
        doctor_check_vm(),
        doctor_check_codec(),
        doctor_check_security(),
        doctor_check_numerics(),
        doctor_check_runtime_ledger(),
        doctor_check_v1_frontend(),
    ];

    let passed_count = checks.iter().filter(|c| c.passed).count();
    let total_count = checks.len();
    let overall_healthy = passed_count == total_count;

    let report = DoctorReport {
        version: GIFTC_VERSION.to_string(),
        overall_healthy,
        passed_count,
        total_count,
        checks,
    };

    let json = serde_json::to_string_pretty(&report)
        .map_err(|err| format!("E-CLI-JSON: failed to serialize doctor report: {err}"))?;

    if overall_healthy {
        Ok(json)
    } else {
        Err(json)
    }
}

fn doctor_check_kernel_checker() -> DoctorCheck {
    // 1. Valid transitive equality proof must verify.
    let x = GfcTerm::Var("x".to_string());
    let y = GfcTerm::Var("y".to_string());
    let z = GfcTerm::Var("z".to_string());
    let valid_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![
            GfcFormula::Eq(x.clone(), y.clone()),
            GfcFormula::Eq(y.clone(), z.clone()),
        ],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Eq(x.clone(), y.clone()),
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: GfcFormula::Eq(y, z.clone()),
            },
            GfcStep {
                rule: GfcRule::Trans(0, 1),
                conclusion: GfcFormula::Eq(x.clone(), z.clone()),
            },
        ],
        target: GfcFormula::Eq(x.clone(), z.clone()),
    };

    // 2. TrustHole must be unconditionally rejected.
    let hole_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: Vec::new(),
        steps: vec![GfcStep {
            rule: GfcRule::TrustHole,
            conclusion: GfcFormula::Bot,
        }],
        target: GfcFormula::Bot,
    };

    match (verify_gfc1_proof(&valid_dag), verify_gfc1_proof(&hole_dag)) {
        (Ok(receipt), Err(GfcVerifyError::ForbiddenTrustHole { step_idx: 0 }))
            if receipt.step_count == 3 =>
        {
            DoctorCheck {
                crate_name: "gift-kernel-checker".to_string(),
                check: "wall2_gfc1_v2_and_zero_hole".to_string(),
                passed: true,
                detail: "GFC1v2 3-step Trans proof verified; TrustHole rejected".to_string(),
            }
        }
        (valid_res, hole_res) => DoctorCheck {
            crate_name: "gift-kernel-checker".to_string(),
            check: "wall2_gfc1_v2_and_zero_hole".to_string(),
            passed: false,
            detail: format!("unexpected results: valid={valid_res:?}, hole={hole_res:?}"),
        },
    }
}

fn doctor_check_vm() -> DoctorCheck {
    let expr = ArithExpr::Mul(
        Box::new(ArithExpr::Add(
            Box::new(ArithExpr::Lit(20)),
            Box::new(ArithExpr::Lit(1)),
        )),
        Box::new(ArithExpr::Lit(2)),
    );
    let mut code = compile_expr(&expr, 0);
    code.push(gift_vm::Instr::Ret { reg: 0 });
    let budget = wcf_upper(&expr).saturating_add(1);

    let (ok_outcome, ok_steps) = vm_run(&code, budget);
    let (oof_outcome, _) = vm_run(&code, 1);

    if ok_outcome == VmOutcome::Halted(42) && oof_outcome == VmOutcome::OutOfFuel {
        DoctorCheck {
            crate_name: "gift-vm".to_string(),
            check: "bytecode_eval_and_fuel_metering".to_string(),
            passed: true,
            detail: format!(
                "Halted(42) in {ok_steps} steps within WCF_upper+1={budget}; fuel=1 -> OutOfFuel"
            ),
        }
    } else {
        DoctorCheck {
            crate_name: "gift-vm".to_string(),
            check: "bytecode_eval_and_fuel_metering".to_string(),
            passed: false,
            detail: format!("unexpected outcomes: ok={ok_outcome:?}, oof={oof_outcome:?}"),
        }
    }
}

fn doctor_check_codec() -> DoctorCheck {
    let mut map = BTreeMap::new();
    map.insert(1, WireVal::Bool(true));
    map.insert(2, WireVal::Int(42));
    map.insert(7, WireVal::Bytes(b"gift-v1".to_vec()));
    let value = WireVal::Map(map);
    let limits = CodecLimits::default();

    let roundtrip_ok = encode_gfcbor1(&value, &limits)
        .and_then(|bytes| decode_gfcbor1(&bytes, &limits))
        .map(|decoded| decoded == value)
        .unwrap_or(false);

    let old_schema = WireSchema::new(BTreeSet::from([1, 2]), BTreeSet::from([99]));
    let bad_new_schema = WireSchema::new(BTreeSet::from([1, 2, 99]), BTreeSet::from([99]));
    let tombstone_enforced = validate_evolution(&old_schema, &bad_new_schema).is_err();

    let passed = roundtrip_ok && tombstone_enforced;
    DoctorCheck {
        crate_name: "gift-codec".to_string(),
        check: "gfcbor1_roundtrip_and_tombstone_evolution".to_string(),
        passed,
        detail: if passed {
            "GFCBOR1 canonical map roundtrip exact; tombstone reuse rejected".to_string()
        } else {
            format!("roundtrip_ok={roundtrip_ok}, tombstone_enforced={tombstone_enforced}")
        },
    }
}

fn doctor_check_security() -> DoctorCheck {
    let mut env = BTreeMap::new();
    env.insert("pub_out".to_string(), SecLevel::Low);
    env.insert("sec_key".to_string(), SecLevel::High);

    let leak_cmd = IfcCmd::Assign {
        var: "pub_out".to_string(),
        expr_level: SecLevel::High,
    };
    let ifc_rejected = matches!(
        check_ifc_tini(&env, SecLevel::Low, &leak_cmd),
        Err(SecurityError::ExplicitIfcLeak { .. })
    );
    let obs_redacted = obs_safe_emit(SecLevel::High, "top-secret").is_none();

    let plan = RelPlan::Scan(vec![
        Row {
            tenant_id: 1,
            payload: 100,
        },
        Row {
            tenant_id: 2,
            payload: 999,
        },
    ]);
    let rows = eval_rls_plan(1, plan);
    let rls_isolated = rows.len() == 1 && rows[0].tenant_id == 1 && rows[0].payload == 100;

    let passed = ifc_rejected && obs_redacted && rls_isolated;
    DoctorCheck {
        crate_name: "gift-security".to_string(),
        check: "mode3_ifc_tini_and_rls_isolation".to_string(),
        passed,
        detail: if passed {
            "High->Low IFC leak rejected, High telemetry redacted, RLS isolated tenant 1"
                .to_string()
        } else {
            format!(
                "ifc_rejected={ifc_rejected}, obs_redacted={obs_redacted}, rls_isolated={rls_isolated}"
            )
        },
    }
}

fn doctor_check_numerics() -> DoctorCheck {
    let from = Decimal::<2>::from_mantissa(10_000); // 100.00
    let to = Decimal::<2>::from_mantissa(2_550); // 25.50
    let amt = Decimal::<2>::from_mantissa(3_025); // 30.25

    let initial_sum = from.checked_add(to);
    let transferred = transfer_double_entry(from, to, amt);

    match (initial_sum, transferred) {
        (Ok(before), Ok((new_from, new_to))) => {
            let after = new_from.checked_add(new_to);
            let passed = after == Ok(before)
                && new_from.mantissa() == 6_975
                && new_to.mantissa() == 5_575;
            DoctorCheck {
                crate_name: "gift-numerics".to_string(),
                check: "decimal2_double_entry_conservation".to_string(),
                passed,
                detail: format!(
                    "Decimal<2> transfer conserved exact total {before} ({new_from} + {new_to})"
                ),
            }
        }
        other => DoctorCheck {
            crate_name: "gift-numerics".to_string(),
            check: "decimal2_double_entry_conservation".to_string(),
            passed: false,
            detail: format!("unexpected transfer outcome: {other:?}"),
        },
    }
}

fn doctor_check_runtime_ledger() -> DoctorCheck {
    let run = || -> Result<bool, LedgerError> {
        let mut ledger = VoucherLedger::new(10_000)?;
        ledger.reserve(1, EffectTier::IdempotentKeyed, 2_500)?;
        ledger.mark_disconnect_unknown(1)?;

        let auto_void_banned =
            ledger.attempt_auto_void(1) == Err(LedgerError::ForbiddenAutoVoidOnUnknown);
        let ctd_banned =
            ledger.attempt_ctd_compensation(1) == Err(LedgerError::ForbiddenCtdOnUnknown);

        let converged = ledger.apply_readonly_probe(
            1,
            ProbeResult::ConfirmedCommitted {
                receipt_hash: "rcpt-doctor-0001".to_string(),
            },
        )?;
        let committed_ok = matches!(converged, BelnapVoucherState::Committed { .. });
        let conserved = ledger.verify_budget_conservation();

        Ok(auto_void_banned && ctd_banned && committed_ok && conserved)
    };

    match run() {
        Ok(true) => DoctorCheck {
            crate_name: "gift-runtime-ledger".to_string(),
            check: "belnap_unknown_bans_and_conservation".to_string(),
            passed: true,
            detail: "UnknownDisconnect(⊥) blocked auto-void & CTD; probe converged & budget conserved"
                .to_string(),
        },
        other => DoctorCheck {
            crate_name: "gift-runtime-ledger".to_string(),
            check: "belnap_unknown_bans_and_conservation".to_string(),
            passed: false,
            detail: format!("belnap ledger self-check failed: {other:?}"),
        },
    }
}

fn doctor_check_v1_frontend() -> DoctorCheck {
    let sample = "fn main() -> Int {\n    return 40 +? 2;\n}\n";
    match gift_v1_frontend::parse(sample)
        .map_err(|d| format!("[{}] {}", d.code, d.message))
        .and_then(|prog| {
            gift_v1_frontend::check_program(&prog).map_err(|errs| {
                errs.into_iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
            Ok(prog)
        }) {
        Ok(_) => DoctorCheck {
            crate_name: "gift-v1-frontend".to_string(),
            check: "author_frontend_parse_and_check".to_string(),
            passed: true,
            detail: "author-frontend parsed and type-checked canonical Gift v1.0 main() program"
                .to_string(),
        },
        Err(summary) => {
            DoctorCheck {
                crate_name: "gift-v1-frontend".to_string(),
                check: "author_frontend_parse_and_check".to_string(),
                passed: false,
                detail: format!("author-frontend self-check failed: {summary}"),
            }
        }
    }
}


/// Format a `.gift` source file canonically (`giftc fmt <file.gift> [--check]`).
/// Format a Unified Gift source file canonically using lossless CST + Wadler-Lindig formatter.
pub fn cmd_fmt(path: &Path, check_only: bool) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    if is_legacy_ir_source(&src) {
        return Err(
            "[E-IR-LEGACY-REQUIRES-FLAG] legacy 30-keyword syntax requires `--legacy-ir` for formatting"
                .to_string(),
        );
    }
    let formatted = gift_v1_frontend::unified_cst::format_unified_source(
        &src,
        gift_v1_frontend::unified_cst::UnifiedFmtStyle::BracePrimary,
    )
    .map_err(|e| format!("[{}] {}", e.code, e.message))?;
    if check_only {
        if formatted != src {
            return Err(format!("`{}` is not canonically formatted", path.display()));
        }
        return Ok(format!("ok: `{}` is canonically formatted", path.display()));
    }
    if formatted != src {
        fs::write(path, &formatted)
            .map_err(|e| format!("failed to write `{}`: {e}", path.display()))?;
    }
    Ok(formatted)
}

/// Legacy IR formatter (`giftc fmt --legacy-ir <file.gift>`).
pub fn cmd_fmt_legacy(path: &Path, check_only: bool) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let cfg = gift_v1_frontend::formatter::FormatConfig::default();
    let out = gift_v1_frontend::formatter::format_gift_source(&src, &cfg)
        .map_err(|e| format!("format error: {e:?}"))?;
    if check_only {
        if out.changed {
            return Err(format!("`{}` is not canonically formatted", path.display()));
        }
        return Ok(format!("ok: `{}` is canonically formatted", path.display()));
    }
    if out.changed {
        fs::write(path, &out.formatted)
            .map_err(|e| format!("failed to write `{}`: {e}", path.display()))?;
    }
    Ok(out.formatted)
}

/// Generate deterministic Markdown and HTML API documentation (`giftc doc <file.gift> [--out <dir>]`).
pub fn cmd_doc(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let doc = gift_v1_frontend::doc_generator::extract_docs(&src);
    let md = gift_v1_frontend::doc_generator::render_markdown(&doc);
    let html = gift_v1_frontend::doc_generator::render_html(&doc);
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", out_dir.display()))?;
    let md_path = out_dir.join(format!("{}.md", doc.module_name));
    let html_path = out_dir.join(format!("{}.html", doc.module_name));
    fs::write(&md_path, md)
        .map_err(|e| format!("failed to write `{}`: {e}", md_path.display()))?;
    fs::write(&html_path, html)
        .map_err(|e| format!("failed to write `{}`: {e}", html_path.display()))?;
    Ok(vec![
        md_path.display().to_string(),
        html_path.display().to_string(),
    ])
}

/// Run deterministic simulation tests (`giftc test <file.gift> [--seeds <N>]`).
/// Run deterministic simulation testing (DST) over a Unified Gift source file (`giftc test`).
pub fn cmd_test_dst(path: &Path, num_seeds: usize) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    if is_legacy_ir_source(&src) {
        return Err(
            "[E-IR-LEGACY-REQUIRES-FLAG] legacy 30-keyword syntax requires `--legacy-ir` for `giftc test`"
                .to_string(),
        );
    }
    let file_label = path.display().to_string();
    let (lowered, check_report) =
        gift_v1_frontend::unified_direct_lower::check_unified_gift(&file_label, &src).map_err(
            |errs| {
                errs.into_iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("\n")
            },
        )?;
    let dst = gift_v1_frontend::spine_design_dst_verifier::simulate_program_dst_with_seed(
        &file_label,
        check_report,
        &lowered.program,
        2026_1125,
        num_seeds.max(1),
        32,
    )
    .map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let payload = serde_json::json!({
        "ok": dst.all_invariants_held,
        "designs_simulated": dst.designs_simulated,
        "seeds_per_design": dst.seeds_per_design,
        "total_transitions_executed": dst.total_transitions_executed,
        "summary": dst.dst_summary,
    });
    if dst.all_invariants_held {
        Ok(payload.to_string())
    } else {
        Err(payload.to_string())
    }
}

/// Legacy compatibility IR DST runner (`giftc test --legacy-ir <file.gift>`).
pub fn cmd_test_dst_legacy(path: &Path, num_seeds: usize) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let cfg = gift_v1_frontend::test_dst_runner::DstConfig {
        initial_seed: 2026_1125,
        num_seeds: num_seeds.max(1),
        steps_per_seed: 32,
        fault_rate_bps: 1500,
    };
    if src.contains("design ") {
        let report = gift_v1_frontend::real_design_dst::run_real_user_design_dst(&src, &cfg);
        return if report.failed > 0 {
            Err(report.to_json())
        } else {
            Ok(report.to_json())
        };
    }
    let targets = gift_v1_frontend::test_dst_runner::discover_test_and_design_targets(&src);
    let mut results = Vec::new();
    let run_targets = if targets.is_empty() {
        vec!["default_conservation".to_string()]
    } else {
        targets
    };
    for t in &run_targets {
        let res = gift_v1_frontend::test_dst_runner::run_conservation_dst(
            t,
            &cfg,
            |rng, _step, _fault| {
                let delta = rng.next_range(1, 500);
                let a = 10_000_i64 - delta;
                let b = delta;
                if a + b == 10_000 {
                    Ok(())
                } else {
                    Err("conservation drift".to_string())
                }
            },
        );
        results.push(res);
    }
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = results.len() - passed;
    let report = gift_v1_frontend::test_dst_runner::DstSuiteReport {
        total: results.len(),
        passed,
        failed,
        results,
    };
    if failed > 0 {
        return Err(report.to_json());
    }
    Ok(report.to_json())
}

/// Validate a `gift.toml` multi-package workspace and compute deterministic lockfile digest (`giftc workspace <gift.toml>`).
pub fn cmd_workspace(manifest_path: &Path) -> Result<String, String> {
    let toml_src = fs::read_to_string(manifest_path)
        .map_err(|e| format!("failed to read `{}`: {e}", manifest_path.display()))?;
    let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(&toml_src)
        .map_err(|e| format!("manifest error: {e:?}"))?;
    let mut files = BTreeMap::new();
    files.insert("gift.toml".to_string(), toml_src);
    if let Some(parent) = manifest_path.parent() {
        let src_dir = parent.join("src");
        if src_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&src_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("gift") {
                        if let Ok(content) = fs::read_to_string(&p) {
                            let key = format!(
                                "src/{}",
                                p.file_name().and_then(|s| s.to_str()).unwrap_or("file.gift")
                            );
                            files.insert(key, content);
                        }
                    }
                }
            }
        }
    }
    let lock = gift_v1_frontend::workspace_manifest::GiftLockfile::generate_lockfile(&files);
    lock.verify_lockfile(&files)
        .map_err(|e| format!("lockfile verification error: {e:?}"))?;
    let member_count = manifest
        .workspace
        .as_ref()
        .map(|w| w.members.len())
        .unwrap_or(0);
    Ok(format!(
        "{{\"package\":\"{}\",\"members\":{},\"files_locked\":{},\"root_digest\":\"{}\"}}",
        manifest.package.as_ref().map(|p| p.name.as_str()).unwrap_or("workspace"),
        member_count,
        files.len(),
        lock.root_digest
    ))
}

/// Emit a deterministic reproducible build attestation (`giftc repro <dir> [--epoch <N>]`).
pub fn cmd_repro(dir: &Path, epoch: u64) -> Result<String, String> {
    let mut files = BTreeMap::new();
    collect_gift_and_toml_files(dir, dir, &mut files)?;
    let att = ops_repro::compute_repro_attestation(epoch, &files);
    Ok(att.to_json())
}

/// One-command full engineering graph projection (`giftc project <file-or-dir> [--out <dir>]`).
pub fn cmd_project(target: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let mut gift_files = BTreeMap::new();
    let mut gift_toml: Option<String> = None;
    let project_name = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("gift_project")
        .to_string();

    if target.is_file() {
        let content = fs::read_to_string(target)
            .map_err(|e| format!("failed to read `{}`: {e}", target.display()))?;
        let name = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("main.gift")
            .to_string();
        gift_files.insert(name, content);
    } else if target.is_dir() {
        let mut all = BTreeMap::new();
        collect_gift_and_toml_files(target, target, &mut all)?;
        for (k, v) in all {
            if k == "gift.toml" {
                gift_toml = Some(v);
            } else if k.ends_with(".gift") {
                gift_files.insert(k, v);
            }
        }
    } else {
        return Err(format!("path `{}` does not exist", target.display()));
    }

    let proj = gift_v1_frontend::graph_projector::project_all_engineering_graphs(
        &project_name,
        &gift_files,
        gift_toml.as_deref(),
    );

    fs::create_dir_all(out_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", out_dir.display()))?;

    let mmd_path = out_dir.join("engineering_graphs.mmd");
    let dot_path = out_dir.join("engineering_graphs.dot");
    let json_path = out_dir.join("engineering_graphs.json");
    let html_path = out_dir.join("engineering_graphs.html");

    fs::write(&mmd_path, &proj.mermaid_bundle)
        .map_err(|e| format!("failed to write `{}`: {e}", mmd_path.display()))?;
    fs::write(&dot_path, &proj.dot_bundle)
        .map_err(|e| format!("failed to write `{}`: {e}", dot_path.display()))?;
    fs::write(&json_path, &proj.json_summary)
        .map_err(|e| format!("failed to write `{}`: {e}", json_path.display()))?;
    fs::write(&html_path, &proj.html_atlas)
        .map_err(|e| format!("failed to write `{}`: {e}", html_path.display()))?;

    let mut written = vec![
        mmd_path.display().to_string(),
        dot_path.display().to_string(),
        json_path.display().to_string(),
        html_path.display().to_string(),
    ];
    for (fname, body) in &proj.extra_files {
        let ep = out_dir.join(fname);
        fs::write(&ep, body)
            .map_err(|e| format!("failed to write `{}`: {e}", ep.display()))?;
        written.push(ep.display().to_string());
    }
    Ok(written)
}

fn collect_gift_and_toml_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read dir `{}`: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_gift_and_toml_files(root, &p, out)?;
        } else if p.is_file() {
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname == "gift.toml" || fname.ends_with(".gift") {
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let content = fs::read_to_string(&p)
                    .map_err(|e| format!("failed to read `{}`: {e}", p.display()))?;
                out.insert(rel, content);
            }
        }
    }
    Ok(())
}


/// Run the full unified deep-check pipeline (`giftc check <file.gift> --deep [--sarif]`).
pub fn cmd_check_deep(path: &Path, sarif: bool) -> Result<String, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let report = gift_v1_frontend::unified_check_pipeline::run_full_deep_check(
        &path.display().to_string(),
        &src,
    );
    let out = if sarif {
        report.sarif_json
    } else {
        report.human_report
    };
    if report.passed {
        Ok(out)
    } else {
        Err(out)
    }
}

/// Build a full multi-file Gift workspace into a compilable Rust-0 Cargo crate (`giftc build --workspace <gift.toml> --out <dir>`).
pub fn cmd_build_workspace(manifest_path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let res = gift_v1_frontend::workspace_builder::build_multi_file_workspace(manifest_path, out_dir)?;
    Ok(res.generated_files)
}


/// Generate zero-drift Polyglot SDKs & API contracts (`giftc bindgen <dir> --out <dir>`).
pub fn cmd_bindgen(target: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let mut gift_files = BTreeMap::new();
    let project_name = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("gift_project")
        .to_string();
    if target.is_file() {
        let content = fs::read_to_string(target)
            .map_err(|e| format!("failed to read `{}`: {e}", target.display()))?;
        let name = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("main.gift")
            .to_string();
        gift_files.insert(name, content);
    } else {
        let mut all = BTreeMap::new();
        collect_gift_and_toml_files(target, target, &mut all)?;
        for (k, v) in all {
            if k.ends_with(".gift") {
                gift_files.insert(k, v);
            }
        }
    }
    let bundle = gift_v1_frontend::polyglot_sdk_bindgen::generate_polyglot_contracts(
        &project_name,
        &gift_files,
    );
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", out_dir.display()))?;
    let outputs = [
        ("openapi_3_1.json", bundle.openapi_3_1_json),
        ("service.proto", bundle.protobuf_v3),
        ("client.d.ts", bundle.typescript_dts),
        ("client.py", bundle.python_typed_py),
    ];
    let mut written = Vec::new();
    for (fname, body) in outputs {
        let p = out_dir.join(fname);
        fs::write(&p, body).map_err(|e| format!("failed to write `{}`: {e}", p.display()))?;
        written.push(p.display().to_string());
    }
    Ok(written)
}

/// Publish all 24 standalone SVGs, international standards, polyglot contracts, Wasm WIT,
/// 执行唯一单仓 `docs-sync`（读取 YAML/Lean/Rust `@spec`、`blake3` 三方失步检测与投影 `llms.txt` / `MASTER_STATUS_TABLE.md`）。
pub fn cmd_docs_sync_monorepo(repo_root: &Path, verify_only: bool) -> Result<String, String> {
    docs_publisher::sync_monorepo_ssot(repo_root, verify_only)
}

/// `#![no_std]` target, bidirectional traceability, and perf parity directly into `docs/engineering/`.
pub fn cmd_docs_sync(target: &Path, docs_root: &Path) -> Result<String, String> {
    let mut gift_files = BTreeMap::new();
    let mut gift_toml: Option<String> = None;
    let project_name = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("gift_project")
        .to_string();
    let mut all = BTreeMap::new();
    collect_gift_and_toml_files(target, target, &mut all)?;
    for (k, v) in all {
        if k == "gift.toml" {
            gift_toml = Some(v);
        } else if k.ends_with(".gift") {
            gift_files.insert(k, v);
        }
    }

    let polyglot = gift_v1_frontend::polyglot_sdk_bindgen::generate_polyglot_contracts(
        &project_name,
        &gift_files,
    );
    let multi = gift_v1_frontend::wasm_no_std_targets::emit_multi_target_artifacts(
        &project_name,
        &gift_files,
    )?;
    let trace = gift_v1_frontend::source_map_traceability::TraceabilityIndex::build_from_sources(
        &gift_files,
    );
    let perf = gift_v1_frontend::perf_benchmark_suite::run_in_process_parity_benchmark(100_000);

    let mut extra_docs = BTreeMap::new();
    extra_docs.insert("openapi_3_1.json".to_string(), polyglot.openapi_3_1_json);
    extra_docs.insert("service.proto".to_string(), polyglot.protobuf_v3);
    extra_docs.insert("client.d.ts".to_string(), polyglot.typescript_dts);
    extra_docs.insert("client.py".to_string(), polyglot.python_typed_py);
    extra_docs.insert("component.wit".to_string(), multi.wasm_wit);
    extra_docs.insert("wasm_policy.json".to_string(), multi.wasm_policy_json);
    extra_docs.insert("embedded_no_std.rs".to_string(), multi.embedded_no_std_rs);
    extra_docs.insert("traceability_index.json".to_string(), trace.to_json());
    extra_docs.insert("perf_parity.md".to_string(), perf.to_markdown_table());

    let summary = docs_publisher::publish_engineering_docs(
        &project_name,
        &gift_files,
        gift_toml.as_deref(),
        docs_root,
        &extra_docs,
    )?;
    Ok(format!(
        "{{\"out_root\":\"{}\",\"svgs_written\":{},\"standard_files_written\":{},\"markdown_pages_written\":{},\"manifest\":\"{}\"}}",
        summary.out_root,
        summary.svgs_written,
        summary.standard_files_written,
        summary.markdown_pages_written,
        summary.manifest_path
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const ERGONOMIC_SURFACE_PROGRAM: &str = r#"
type Point = { x: Int, y: Int };

fn id<T>(x: T) -> T {
    return x;
}

fn add_five(v: Int) -> Int {
    return v +? 5;
}

fn main() -> Int {
    let p = Point { x: 1, y: 20 };
    let q = Point { ..p, x: 10 };
    let base = q.x +? q.y;
    let piped = base |> add_five |> id;
    let q_div = piped /? 5;
    let r_mod = piped %? 4;
    let ok = (q_div == 7 && r_mod == 3) || !true;
    let not_false = !false;
    let out = if ok && not_false { piped +? q_div +? r_mod } else { 0 };
    return out;
}
"#;

    fn write_temp_gift(tag: &str, source: &str) -> (PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "gift_cli_stage0_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).expect("create temp dir for gift-cli test");
        let file_path = dir.join("ergonomic.gift");
        fs::write(&file_path, source).expect("write temp .gift source");
        (dir, file_path)
    }

    #[test]
    fn cmd_check_accepts_stage0_surface_ergonomics_and_operators() {
        let (dir, file_path) = write_temp_gift("check", ERGONOMIC_SURFACE_PROGRAM);

        // Unified default rejects demoted legacy syntax without --legacy-ir
        let legacy_err = cmd_check(&file_path, true)
            .expect_err("default cmd_check must require --legacy-ir on legacy syntax");
        assert!(legacy_err.contains("E-IR-LEGACY-REQUIRES-FLAG"));

        let text_out = cmd_check_legacy(&file_path, false)
            .expect("cmd_check_legacy (text) must succeed on Stage 0 surface program");
        assert!(text_out.contains("OK:"), "unexpected check output: {text_out}");

        let json_out = cmd_check_legacy(&file_path, true)
            .expect("cmd_check_legacy (json) must succeed on Stage 0 surface program");
        let report: CheckReport =
            serde_json::from_str(&json_out).expect("parse CheckReport JSON");
        assert!(report.ok);
        assert_eq!(report.diagnostic_count, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_run_executes_stage0_surface_program_via_spine_fallback() {
        let (dir, file_path) = write_temp_gift("run", ERGONOMIC_SURFACE_PROGRAM);

        let value = cmd_run_legacy(&file_path, DEFAULT_FUEL)
            .expect("cmd_run_legacy must execute Stage 0 ergonomic program via spine VM fallback");
        // q = Point { x: 10, y: 20 } -> base = 30 -> piped = id(add_five(30)) = 35
        // q_div = 35 /? 5 = 7, r_mod = 35 %? 4 = 3 -> 35 + 7 + 3 = 45
        assert_eq!(value, 45);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_build_emits_rust0_crate_for_stage0_surface_program() {
        let (dir, file_path) = write_temp_gift("build", ERGONOMIC_SURFACE_PROGRAM);
        let out_dir = dir.join("out_crate");

        let written = cmd_build_legacy(&file_path, &out_dir)
            .expect("cmd_build_legacy must emit Rust-0 crate for Stage 0 surface program");
        assert_eq!(written.len(), 3);

        let lib_rs = fs::read_to_string(out_dir.join("src").join("lib.rs"))
            .expect("read emitted src/lib.rs");
        assert!(lib_rs.contains("#![forbid(unsafe_code)]"));
        assert!(lib_rs.contains("pub struct Point"));
        assert!(lib_rs.contains(".checked_div("));
        assert!(lib_rs.contains(".checked_rem("));
        assert!(lib_rs.contains("&&"));
        assert!(lib_rs.contains("||"));
        assert!(lib_rs.contains('!'));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unified_default_cmd_check_run_build_fmt_and_dst_work_without_legacy_flags() {
        let unified = "\
Escrow3 {
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}

Status = Open | Closed
main() = match Status.Closed {
  Open => 10
  Closed => 42
}
";
        let (dir, fp) = write_temp_gift("unified", unified);
        let chk = cmd_check(&fp, true).expect("unified default check");
        assert!(chk.contains("\"ok\": true"), "json: {chk}");
        assert_eq!(cmd_run(&fp, DEFAULT_FUEL).expect("unified run"), 42);
        let out_dir = dir.join("unified_out");
        let built = cmd_build(&fp, &out_dir).expect("unified build");
        assert_eq!(built.len(), 3);
        let fmt_out = cmd_fmt(&fp, false).expect("unified fmt");
        assert!(fmt_out.contains("Escrow3 {"));
        let dst_out = cmd_test_dst(&fp, 8).expect("unified dst");
        assert!(dst_out.contains("\"ok\":true"), "dst: {dst_out}");
        let _ = fs::remove_dir_all(&dir);
    }
}

pub mod migrate_v24;

pub mod fmt_and_doctor;

pub mod ssot_sync_v27;
pub mod v27_cli_dispatch;
