// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! Verification, package resolution, deterministic simulation, benchmark audit,
//! and canonical frontend CLI command handlers for `gift-cli`:
//! - [`cmd_smt_verify`][]: `gift_verifier::smt_worker_pool` + `gift_verifier::alethe_to_gfc1`
//! - [`cmd_pkg_resolve`][]: `gift_ops::pkg_resolver` (`gift.lock` v2 + PubGrub + Zero-RCE sandbox)
//! - [`cmd_dst_1000`][]: `gift_runtime_ledger::dst_1000_harness` (deterministic fault injection)
//! - [`cmd_eval_50`][]: `tests/eval/gift_eval_50_manifest.json` 50-task benchmark manifest audit
//! - [`cmd_p1_canonical`][]: `gift_v1_frontend::canonical_ir::P1CanonicalFrontend` P-1 checks

const MANIFEST_GIFT_LOCK: &str = "gift.lock";
const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use gift_ops::pkg_resolver::{
    GiftLockV2, LOCK_DIGEST_DOMAIN, PackageBuildInput, PackageManifest, PackageRegistry,
    PubGrubResolver, SemVer, VersionReq, ZeroRceBuildSandbox, compute_domain_blake3,
};
use gift_runtime_ledger::dst_1000_harness::{
    FaultSchedule, run_dst_1000_suite, run_dst_suite_with_schedule,
};
use gift_v1_frontend::canonical_ir::{
    GRAMMAR_PRODUCTION_COUNT, P1_KEYWORD_BUDGET, P1CanonicalFrontend,
};
use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_EFF_CAPABILITY_MISSING, ERR_E_EFF_CORE_M0_IMPURE, ERR_E_EFF_CPS_IN_NONCPS,
    ERR_E_EFF_UNHANDLED_EFFECT, ERR_E_INV_CONSERVATION_VIOLATED, ERR_E_IO_READ,
    ERR_E_LEX_BIDI_CONTROL, ERR_E_LEX_NO_BLOCK_COMMENT, ERR_E_LIT_DURATION_NO_DAYS,
    ERR_E_OBS_UNBOUNDED_CARDINALITY, ERR_E_REC_RETRY_NON_IDEMPOTENT, ERR_E_SYN_BLOCK_BRACE_ONLY,
    ERR_E_SYN_EXPECTED_ITEM, ERR_E_SYN_FORBIDDEN_OPT_CHAIN, ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
    ERR_E_SYN_NO_AT_ATTR, ERR_E_SYN_NO_SEMICOLON, ERR_E_SYN_UNEXPECTED_TOKEN,
    ERR_E_TYP_NON_EXHAUSTIVE_MATCH, ERR_E_TYP_RET_MISMATCH, ERR_E_VER_COUNTEREXAMPLE_FOUND,
    ERR_E_VER_LOOP_BOUND_EXCEEDED, ERR_E_VER_LOOP_NON_TERMINATING, ERR_E_VER_PROOF_TIMEOUT,
    ERR_E_VER_UNBOUNDED_FOR, ERR_E_W2_CERT, ERR_E_W2_HASH_COLL, ERR_E_W2_PANIC_CALL,
    ERR_E_W2_RECURSION, ERR_E_W2_STACK_OVERFLOW, ERR_E_W2_UNSAFE, ERR_E_ZONEA_RECURSIVE_ADT,
};
use gift_verifier::alethe_to_gfc1::{translate_alethe_str, verify_gfc1_proof_frame};
use gift_verifier::smt_worker_pool::{
    NamedAssertion, SmtQueryResult, SmtSolverKind, SmtWorkerConfig, SmtWorkerPool,
};
use serde::{Deserialize, Serialize};

const ERR_E_ALETHE_TRANSLATE: &str = "E-ALETHE-TRANSLATE";
const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_COL_CAPACITY_EXCEEDED: &str = "E-COL-CAPACITY-EXCEEDED";
const ERR_E_COL_UNBOUNDED_ALLOC: &str = "E-COL-UNBOUNDED-ALLOC";
const ERR_E_DST_FAILED: &str = "E-DST-FAILED";
const ERR_E_EVAL50_PARSE: &str = "E-EVAL50-PARSE";
const ERR_E_EVAL50_VALIDATION: &str = "E-EVAL50-VALIDATION";
const ERR_E_GFC1_ENCODE: &str = "E-GFC1-ENCODE";
const ERR_E_GFC1_VERIFY: &str = "E-GFC1-VERIFY";
const ERR_E_LIFT_UNSAFE_QUARANTINED: &str = "E-LIFT-UNSAFE-QUARANTINED";
const ERR_E_LIFT_UNSUPPORTED_CONSTRUCT: &str = "E-LIFT-UNSUPPORTED-CONSTRUCT";
const ERR_E_LIMIT_CLASS1_VIOLATION: &str = "E-LIMIT-CLASS1-VIOLATION";
const ERR_E_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";
const ERR_E_LOCK_DEPS: &str = "E-LOCK-DEPS";
const ERR_E_LOCK_PARSE: &str = "E-LOCK-PARSE";
const ERR_E_LOCK_ROUNDTRIP: &str = "E-LOCK-ROUNDTRIP";
const ERR_E_LOW_UNKNOWN_CALLEE: &str = "E-LOW-UNKNOWN-CALLEE";
const ERR_E_MIG_LEGACY_SURFACE_REMOVED: &str = "E-MIG-LEGACY-SURFACE-REMOVED";
const ERR_E_P1_CANONICAL: &str = "E-P1-CANONICAL";
const ERR_E_PKG_INIT: &str = "E-PKG-INIT";
const ERR_E_PKG_MANIFEST: &str = "E-PKG-MANIFEST";
const ERR_E_PKG_RESOLVE: &str = "E-PKG-RESOLVE";
const ERR_E_PKG_RESOLVE_FAILED: &str = "E-PKG-RESOLVE-FAILED";
const ERR_E_SMT_PARSE: &str = "E-SMT-PARSE";
const ERR_E_SMT_POOL: &str = "E-SMT-POOL";
const ERR_E_SMT_QUERY: &str = "E-SMT-QUERY";
const ERR_E_SMT_SOLVER_UNAVAILABLE: &str = "E-SMT-SOLVER-UNAVAILABLE";
const ERR_E_SMT_VERIFY_FAILED: &str = "E-SMT-VERIFY-FAILED";
const ERR_E_TOT_UNBOUNDED_LOOP: &str = "E-TOT-UNBOUNDED-LOOP";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNBOUND_VAR: &str = "E-TYP-UNBOUND-VAR";
const ERR_E_TYP_UNIT_MISMATCH: &str = "E-TYP-UNIT-MISMATCH";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

const DEFAULT_EVAL_50_MANIFEST: &str = "tests/eval/gift_eval_50_manifest.json";
const DEFAULT_DST_SEEDS: u64 = 1_000;
const DEFAULT_DST_STEPS: usize = 64;
const MAX_MANIFEST_ANCESTOR_DEPTH: usize = 64;

fn find_nearest_gift_toml_manifest(start: &Path) -> Option<PathBuf> {
    if start.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_GIFT_TOML) && start.is_file() {
        return Some(start.to_path_buf());
    }
    let mut dir_opt = if start.is_dir() {
        Some(start)
    } else {
        start.parent()
    };
    let mut depth = 0usize;
    while let Some(dir) = dir_opt {
        if depth >= MAX_MANIFEST_ANCESTOR_DEPTH {
            break;
        }
        let candidate = dir.join(MANIFEST_GIFT_TOML);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir_opt = dir.parent();
        depth += 1;
    }
    None
}

fn validate_gift_toml_class1_laws(path: &Path, raw: &str) -> Result<(), Vec<String>> {
    let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(raw)
        .map_err(|err| vec![format!("{err} (`{}`)", path.display())])?;
    manifest
        .limits
        .validate_class1_laws()
        .map_err(|violations| {
            violations
                .into_iter()
                .map(|v| format!("{v} (`{}`)", path.display()))
                .collect()
        })
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn emit_json_envelope<T: Serialize>(
    command: &str,
    ok: bool,
    value: &T,
    diagnostics: Vec<CliDiagnosticEntry>,
) -> i32 {
    let envelope = if ok {
        GiftCliJsonEnvelope::ok_json(command, value)
    } else {
        GiftCliJsonEnvelope::err_json(command, value, diagnostics)
    };
    match envelope.to_pretty_json() {
        Ok(rendered) => {
            println!("{rendered}");
            GiftExitCode::Ok.as_i32()
        }
        Err(err) => {
            eprintln!(
                "{}: failed to serialize command output: {err}",
                ERR_E_CLI_JSON
            );
            GiftExitCode::UsageOrIo.as_i32()
        }
    }
}

// ============================================================================
// 1. cmd_smt_verify
// ============================================================================

#[derive(Debug, Serialize)]
struct SmtVerifySummary {
    ok: bool,
    mode: String,
    solver: String,
    in_memory_fallback: bool,
    status: String,
    mus_labels: Vec<String>,
    solver_queries: usize,
    gfc1_verified: bool,
    gfc1_version: Option<u16>,
    gfc1_flags: Option<u16>,
    gfc1_opcode_count: Option<usize>,
    gfc1_encoded_bytes: Option<usize>,
    gfc1_digest_hex: Option<String>,
    detail: Option<String>,
}

fn parse_smt2_script(src: &str) -> (Vec<String>, Vec<NamedAssertion>) {
    let mut decls = Vec::new();
    let mut assertions = Vec::new();
    let mut idx = 0usize;

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with("(declare-") {
            decls.push(line.to_owned());
        } else if let Some(inner) = line
            .strip_prefix("(assert ")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            idx += 1;
            let trimmed = inner.trim();
            assertions.push(NamedAssertion::new(format!("a{idx}"), trimmed));
        }
    }
    (decls, assertions)
}

/// SMT verification & Alethe-to-GFC1 certificate translation command.
///
/// Defaults to invoking a real external solver (`z3` or `cvc5`); pass `--in-memory`
/// explicitly for offline deterministic in-memory test mode.
pub fn cmd_smt_verify(args: &[String]) -> i32 {
    let mut json = false;
    let mut strict = true;
    let mut in_memory = false;
    let mut solver = SmtSolverKind::Z3;
    let mut timeout_ms: u64 = 5_000;
    let mut smt2_path: Option<PathBuf> = None;
    let mut alethe_path: Option<PathBuf> = None;

    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc smt-verify [<query.smt2>] [--alethe <proof.alethe>] [--solver z3|cvc5] [--timeout-ms <N>] [--in-memory] [--strict|--no-strict] [--json]"
                );
                return GiftExitCode::Ok.as_i32();
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--in-memory" => {
                in_memory = true;
                i += 1;
            }
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--no-strict" => {
                strict = false;
                i += 1;
            }
            "--solver" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("smt-verify: missing value after --solver");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                solver = match val.as_str() {
                    "z3" | "Z3" => SmtSolverKind::Z3,
                    "cvc5" | "Cvc5" => SmtSolverKind::Cvc5,
                    other => {
                        eprintln!("smt-verify: unsupported solver `{other}` (expected z3 or cvc5)");
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                };
                i += 2;
            }
            "--timeout-ms" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("smt-verify: missing value after --timeout-ms");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                match val.parse::<u64>() {
                    Ok(ms) => timeout_ms = ms,
                    Err(err) => {
                        eprintln!("smt-verify: invalid --timeout-ms `{val}`: {err}");
                        return GiftExitCode::UsageOrIo.as_i32();
                    }
                }
                i += 2;
            }
            "--alethe" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("smt-verify: missing path after --alethe");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                alethe_path = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("smt-verify: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            pos => {
                if smt2_path.is_some() {
                    eprintln!("smt-verify: unexpected extra argument `{pos}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                smt2_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    if !in_memory && smt2_path.is_none() {
        eprintln!(
            "smt-verify: missing <query.smt2> argument for external solver mode (pass `--in-memory` for explicit offline test mode)"
        );
        return GiftExitCode::UsageOrIo.as_i32();
    }

    let mode = if in_memory {
        "in_memory_test".to_owned()
    } else {
        "external_solver".to_owned()
    };

    let cfg = SmtWorkerConfig::for_solver(solver)
        .with_timeout_ms(timeout_ms)
        .with_in_memory_fallback(in_memory);
    let pool = if in_memory {
        SmtWorkerPool::new_in_memory(cfg)
    } else {
        SmtWorkerPool::new(cfg)
    };
    let pool = match pool {
        Ok(p) => p,
        Err(err) => {
            if json {
                let summary = SmtVerifySummary {
                    ok: false,
                    mode,
                    solver: solver.binary_name().to_owned(),
                    in_memory_fallback: in_memory,
                    status: "unavailable".to_owned(),
                    mus_labels: Vec::new(),
                    solver_queries: 0,
                    gfc1_verified: false,
                    gfc1_version: None,
                    gfc1_flags: None,
                    gfc1_opcode_count: None,
                    gfc1_encoded_bytes: None,
                    gfc1_digest_hex: None,
                    detail: Some(err.to_string()),
                };
                let diags = vec![CliDiagnosticEntry::new(
                    ERR_E_SMT_SOLVER_UNAVAILABLE,
                    "error",
                    err.to_string(),
                )];
                let emit_code = emit_json_envelope("smt-verify", false, &summary, diags);
                if emit_code != GiftExitCode::Ok.as_i32() {
                    return emit_code;
                }
            } else {
                eprintln!(
                    "{}: {err} (install `{}` on PATH or pass `--in-memory` for offline test mode)",
                    ERR_E_SMT_POOL,
                    solver.binary_name()
                );
            }
            return GiftExitCode::Failure.as_i32();
        }
    };

    let (decls, assertions) = if let Some(path) = &smt2_path {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!(
                    "{}: failed to read `{}`: {err}",
                    ERR_E_IO_READ,
                    path.display()
                );
                return GiftExitCode::UsageOrIo.as_i32();
            }
        };
        let parsed = parse_smt2_script(&raw);
        if parsed.1.is_empty() {
            eprintln!(
                "{}: `{}` contains no `(assert ...)` statements",
                ERR_E_SMT_PARSE,
                path.display()
            );
            return GiftExitCode::UsageOrIo.as_i32();
        }
        parsed
    } else {
        (
            vec!["(declare-const balance Int)".to_owned()],
            vec![
                NamedAssertion::new("c_lower", "(>= balance 50)"),
                NamedAssertion::new("c_upper", "(<= balance 10)"),
                NamedAssertion::new("c_aux", "p_aux"),
            ],
        )
    };

    let query_res = match pool.check_sat_scoped(&decls, &assertions) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("{}: {err}", ERR_E_SMT_QUERY);
            return GiftExitCode::Failure.as_i32();
        }
    };

    let (status, mus_labels, solver_queries, mut alethe_proof, detail) = match query_res {
        SmtQueryResult::Sat => ("sat".to_owned(), Vec::new(), 1, None, None),
        SmtQueryResult::Unknown(reason) => {
            ("unknown".to_owned(), Vec::new(), 1, None, Some(reason))
        }
        SmtQueryResult::Unsat {
            unsat_core,
            alethe_proof,
        } => match pool.extract_mus_marco(&decls, &assertions) {
            Ok(mus) => (
                "unsat".to_owned(),
                mus.mus_labels,
                mus.solver_queries,
                mus.alethe_proof.or(alethe_proof),
                None,
            ),
            Err(_) => ("unsat".to_owned(), unsat_core, 1, alethe_proof, None),
        },
    };

    if let Some(path) = &alethe_path {
        match fs::read_to_string(path) {
            Ok(raw) => alethe_proof = Some(raw),
            Err(err) => {
                eprintln!(
                    "{}: failed to read `{}`: {err}",
                    ERR_E_IO_READ,
                    path.display()
                );
                return GiftExitCode::UsageOrIo.as_i32();
            }
        }
    }

    let mut gfc1_verified = false;
    let mut gfc1_version = None;
    let mut gfc1_flags = None;
    let mut gfc1_opcode_count = None;
    let mut gfc1_encoded_bytes = None;
    let mut gfc1_digest_hex = None;
    let mut final_detail = detail;

    if let Some(proof_str) = alethe_proof.as_deref() {
        match translate_alethe_str(proof_str, strict) {
            Ok(frame) => {
                if let Err(err) = verify_gfc1_proof_frame(&frame, strict) {
                    final_detail = Some(format!("{}: {err}", ERR_E_GFC1_VERIFY));
                } else {
                    match frame.encode() {
                        Ok(encoded) => {
                            gfc1_verified = true;
                            gfc1_version = Some(frame.version);
                            gfc1_flags = Some(frame.flags);
                            gfc1_opcode_count = Some(frame.step_opcodes.len());
                            gfc1_encoded_bytes = Some(encoded.len());
                            gfc1_digest_hex = Some(bytes_to_hex(&frame.digest));
                        }
                        Err(err) => {
                            final_detail = Some(format!("{}: {err}", ERR_E_GFC1_ENCODE));
                        }
                    }
                }
            }
            Err(err) => {
                final_detail = Some(format!("{}: {err}", ERR_E_ALETHE_TRANSLATE));
            }
        }
    }

    let ok = match status.as_str() {
        "unsat" => gfc1_verified,
        "sat" => false, // Counterexample found: sat MUST NEVER report ok=true (RT-04)
        _ => false,
    };

    let summary = SmtVerifySummary {
        ok,
        mode,
        solver: solver.binary_name().to_owned(),
        in_memory_fallback: pool.is_using_fallback(),
        status,
        mus_labels,
        solver_queries,
        gfc1_verified,
        gfc1_version,
        gfc1_flags,
        gfc1_opcode_count,
        gfc1_encoded_bytes,
        gfc1_digest_hex,
        detail: final_detail,
    };

    if json {
        let diags = if summary.ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_SMT_VERIFY_FAILED,
                "error",
                summary.detail.clone().unwrap_or_else(|| {
                    format!("SMT verification failed with status `{}`", summary.status)
                }),
            )]
        };
        let code = emit_json_envelope("smt-verify", summary.ok, &summary, diags);
        if code != GiftExitCode::Ok.as_i32() {
            return code;
        }
    } else {
        println!(
            "smt-verify {}: mode={} solver={} fallback={} status={} mus=[{}] queries={} gfc1_verified={} opcodes={} bytes={} digest={}",
            if summary.ok { "ok" } else { "failed" },
            summary.mode,
            summary.solver,
            summary.in_memory_fallback,
            summary.status,
            summary.mus_labels.join(","),
            summary.solver_queries,
            summary.gfc1_verified,
            summary.gfc1_opcode_count.unwrap_or(0),
            summary.gfc1_encoded_bytes.unwrap_or(0),
            summary.gfc1_digest_hex.as_deref().unwrap_or("-")
        );
        if let Some(msg) = &summary.detail {
            eprintln!("smt-verify detail: {msg}");
        }
    }

    if summary.ok {
        GiftExitCode::Ok.as_i32()
    } else {
        GiftExitCode::Failure.as_i32()
    }
}

// ============================================================================
// 2. cmd_pkg_resolve
// ============================================================================

#[derive(Debug, Serialize)]
struct PkgResolveSummary {
    ok: bool,
    mode: String,
    lock_version: u32,
    lock_integrity_ok: bool,
    lockfile_blake3: String,
    locked_package_count: usize,
    pubgrub_resolved_count: usize,
    diamond_isolated_cleanly: bool,
    sandbox_passed: bool,
    sandbox_violations: usize,
    sandbox_budget_blake3: String,
    detail: Option<String>,
}

fn build_demo_registry_and_roots() -> Result<(PackageRegistry, BTreeMap<String, VersionReq>), String>
{
    let mut registry = PackageRegistry::new();

    let mut ledger_deps = BTreeMap::new();
    ledger_deps.insert(
        "gift-numerics".to_owned(),
        VersionReq::parse("^1.0.0").map_err(|e| e.to_string())?,
    );
    registry.add_package(PackageManifest::new(
        "gift-numerics",
        SemVer::new(1, 0, 0),
        BTreeMap::new(),
    ));
    registry.add_package(PackageManifest::new(
        "gift-numerics",
        SemVer::new(1, 2, 0),
        BTreeMap::new(),
    ));
    registry.add_package(PackageManifest::new(
        "gift-ledger-core",
        SemVer::new(1, 0, 0),
        ledger_deps,
    ));

    let mut root_deps = BTreeMap::new();
    root_deps.insert(
        "gift-ledger-core".to_owned(),
        VersionReq::parse("^1.0.0").map_err(|e| e.to_string())?,
    );
    root_deps.insert(
        "gift-numerics".to_owned(),
        VersionReq::parse(">=1.0.0, <2.0.0").map_err(|e| e.to_string())?,
    );

    Ok((registry, root_deps))
}

fn strip_toml_quotes(val: &str) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return inner.to_owned();
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return inner.to_owned();
    }
    trimmed.to_owned()
}

fn extract_inline_table_field(table: &str, key: &str) -> Option<String> {
    let inner = table.trim().strip_prefix('{')?.strip_suffix('}')?;
    for part in inner.split(',') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            return Some(strip_toml_quotes(v));
        }
    }
    None
}

fn parse_pkg_gift_toml(raw: &str, fallback_name: &str) -> Result<PackageManifest, String> {
    let mut name = fallback_name.to_owned();
    let mut version_str = "0.1.0".to_owned();
    let mut section = String::new();
    let mut deps: BTreeMap<String, VersionReq> = BTreeMap::new();

    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = inner.trim().to_owned();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let raw_val = v.trim();
        match section.as_str() {
            "package" | "" => match key {
                "name" | "package_name" => name = strip_toml_quotes(raw_val),
                "version" => version_str = strip_toml_quotes(raw_val),
                _ => {}
            },
            "dependencies" => {
                let req_str = if raw_val.starts_with('{') {
                    extract_inline_table_field(raw_val, "version").unwrap_or_else(|| "*".to_owned())
                } else {
                    strip_toml_quotes(raw_val)
                };
                let req = VersionReq::parse(&req_str).map_err(|e| {
                    format!(
                        "{}: invalid dependency `{key}` = `{req_str}`: {e}",
                        ERR_E_PKG_MANIFEST
                    )
                })?;
                deps.insert(key.to_owned(), req);
            }
            _ => {}
        }
    }

    let version = SemVer::parse(&version_str).map_err(|e| {
        format!(
            "{}: invalid package version `{version_str}`: {e}",
            ERR_E_PKG_MANIFEST
        )
    })?;
    Ok(PackageManifest::new(name, version, deps))
}

fn register_lock_packages(registry: &mut PackageRegistry, lock: &GiftLockV2) -> Result<(), String> {
    for pkg in lock.packages.values() {
        if registry.get_manifest(&pkg.name, &pkg.version).is_some() {
            continue;
        }
        let mut deps = BTreeMap::new();
        for (dep_name, dep_ver) in &pkg.dependencies {
            let req = VersionReq::parse(dep_ver)
                .or_else(|_| SemVer::parse(dep_ver).map(VersionReq::exact))
                .map_err(|e| {
                    format!(
                        "{}: invalid locked dep `{dep_name}` = `{dep_ver}`: {e}",
                        ERR_E_LOCK_DEPS
                    )
                })?;
            deps.insert(dep_name.clone(), req);
        }
        registry.add_package(PackageManifest::new(
            pkg.name.clone(),
            pkg.version.clone(),
            deps,
        ));
    }
    Ok(())
}

fn load_workspace_registry_and_roots(
    pkg_dir: &Path,
    existing_lock: Option<&GiftLockV2>,
) -> Result<(PackageRegistry, BTreeMap<String, VersionReq>), String> {
    let mut registry = PackageRegistry::new();
    let mut root_deps: BTreeMap<String, VersionReq> = BTreeMap::new();

    let root_manifest_path = pkg_dir.join(MANIFEST_GIFT_TOML);
    let mut found_root_manifest = false;
    if root_manifest_path.is_file() {
        let raw = fs::read_to_string(&root_manifest_path).map_err(|err| {
            format!(
                "{}: failed to read `{}`: {err}",
                ERR_E_IO_READ,
                root_manifest_path.display()
            )
        })?;
        let fallback = pkg_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gift-workspace-root");
        validate_gift_toml_class1_laws(&root_manifest_path, &raw)
            .map_err(|errs| errs.join("; "))?;
        let manifest = parse_pkg_gift_toml(&raw, fallback)?;
        root_deps = manifest.dependencies.clone();
        registry.add_package(manifest);
        found_root_manifest = true;
    }

    for sub in ["packages", "crates", "deps"] {
        let sub_dir = pkg_dir.join(sub);
        if !sub_dir.is_dir() {
            continue;
        }
        let entries = fs::read_dir(&sub_dir).map_err(|err| {
            format!(
                "{}: failed to read dir `{}`: {err}",
                ERR_E_IO_READ,
                sub_dir.display()
            )
        })?;
        let mut sorted_children = BTreeSet::new();
        for entry in entries {
            let entry = entry.map_err(|err| format!("{}: {err}", ERR_E_IO_READ))?;
            sorted_children.insert(entry.path());
        }
        for child in sorted_children {
            let member_toml = child.join(MANIFEST_GIFT_TOML);
            if member_toml.is_file() {
                let raw = fs::read_to_string(&member_toml).map_err(|err| {
                    format!(
                        "{}: failed to read `{}`: {err}",
                        ERR_E_IO_READ,
                        member_toml.display()
                    )
                })?;
                let fallback = child
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("member");
                validate_gift_toml_class1_laws(&member_toml, &raw)
                    .map_err(|errs| errs.join("; "))?;
                let member = parse_pkg_gift_toml(&raw, fallback)?;
                registry.add_package(member);
            }
        }
    }

    if let Some(lock) = existing_lock {
        register_lock_packages(&mut registry, lock)?;
        if !found_root_manifest {
            for pkg in lock.packages.values() {
                root_deps.insert(pkg.name.clone(), VersionReq::exact(pkg.version.clone()));
            }
        }
    } else if !found_root_manifest {
        return Err(format!(
            "{}: no `gift.toml` found in `{}` (pass `--demo` only for built-in demonstration)",
            ERR_E_PKG_MANIFEST,
            pkg_dir.display()
        ));
    }

    Ok((registry, root_deps))
}

fn registry_and_roots_from_lock(
    lock: &GiftLockV2,
) -> Result<(PackageRegistry, BTreeMap<String, VersionReq>), String> {
    let mut registry = PackageRegistry::new();
    register_lock_packages(&mut registry, lock)?;
    let mut root_deps = BTreeMap::new();
    for pkg in lock.packages.values() {
        root_deps.insert(pkg.name.clone(), VersionReq::exact(pkg.version.clone()));
    }
    Ok((registry, root_deps))
}

fn collect_sandbox_files(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let entries = fs::read_dir(dir).map_err(|err| {
        format!(
            "{}: failed to read dir `{}`: {err}",
            ERR_E_IO_READ,
            dir.display()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("{}: {err}", ERR_E_IO_READ))?;
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Ok(content) = fs::read_to_string(&path) {
                files.insert(name, content);
            }
        }
    }
    Ok(files)
}

/// `gift.lock` v2 verification, PubGrub dependency resolution, and Zero-RCE sandbox audit.
pub fn cmd_pkg_resolve(args: &[String]) -> i32 {
    let mut json = false;
    let mut demo = false;
    let mut lock_path: Option<PathBuf> = None;
    let mut pkg_dir: Option<PathBuf> = None;

    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc pkg-resolve [<gift.lock>] [--lock <gift.lock>] [--pkg-dir <dir>] [--demo] [--json]"
                );
                return GiftExitCode::Ok.as_i32();
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--demo" => {
                demo = true;
                i += 1;
            }
            "--lock" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pkg-resolve: missing path after --lock");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                lock_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--pkg-dir" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pkg-resolve: missing directory after --pkg-dir");
                    return GiftExitCode::UsageOrIo.as_i32();
                };
                pkg_dir = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("pkg-resolve: unknown option `{flag}`");
                return GiftExitCode::UsageOrIo.as_i32();
            }
            pos => {
                if lock_path.is_some() {
                    eprintln!("pkg-resolve: unexpected extra argument `{pos}`");
                    return GiftExitCode::UsageOrIo.as_i32();
                }
                lock_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    if !demo && pkg_dir.is_none() && lock_path.is_none() {
        eprintln!(
            "pkg-resolve: missing `<gift.lock>` or `--pkg-dir <dir>` (pass `--demo` to run the built-in demonstration)"
        );
        return GiftExitCode::UsageOrIo.as_i32();
    }

    let effective_lock_path = lock_path.clone().or_else(|| {
        pkg_dir
            .as_ref()
            .map(|d| d.join(MANIFEST_GIFT_LOCK))
            .filter(|p| p.is_file())
    });

    let loaded_lock = if let Some(path) = &effective_lock_path {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!(
                    "{}: failed to read `{}`: {err}",
                    ERR_E_IO_READ,
                    path.display()
                );
                return GiftExitCode::UsageOrIo.as_i32();
            }
        };
        match GiftLockV2::from_canonical_str(&raw) {
            Ok(parsed) => Some(parsed),
            Err(err) => {
                eprintln!("{}: {err}", ERR_E_LOCK_PARSE);
                return GiftExitCode::Failure.as_i32();
            }
        }
    } else {
        None
    };

    let (mode, registry, root_deps) = if demo {
        match build_demo_registry_and_roots() {
            Ok((reg, roots)) => ("demo".to_owned(), reg, roots),
            Err(err) => {
                eprintln!("{}: {err}", ERR_E_PKG_INIT);
                return GiftExitCode::Failure.as_i32();
            }
        }
    } else if let Some(dir) = &pkg_dir {
        match load_workspace_registry_and_roots(dir, loaded_lock.as_ref()) {
            Ok((reg, roots)) => ("workspace".to_owned(), reg, roots),
            Err(err) => {
                eprintln!("{err}");
                return GiftExitCode::Failure.as_i32();
            }
        }
    } else if let Some(lock) = loaded_lock.as_ref() {
        match registry_and_roots_from_lock(lock) {
            Ok((reg, roots)) => ("lockfile".to_owned(), reg, roots),
            Err(err) => {
                eprintln!("{err}");
                return GiftExitCode::Failure.as_i32();
            }
        }
    } else {
        eprintln!("pkg-resolve: missing workspace or lockfile input");
        return GiftExitCode::UsageOrIo.as_i32();
    };

    let resolver = PubGrubResolver::with_default_policy();
    let resolved = match resolver.resolve(&registry, &root_deps) {
        Ok(graph) => graph,
        Err(err) => {
            eprintln!("{}: {err}", ERR_E_PKG_RESOLVE);
            return GiftExitCode::Failure.as_i32();
        }
    };

    let mut detail: Option<String> = None;
    let lock = if let Some(parsed) = loaded_lock {
        parsed
    } else {
        let sysroot = compute_domain_blake3(LOCK_DIGEST_DOMAIN, b"gift-sysroot-v1");
        let generated = GiftLockV2::from_resolved_graph(sysroot, &resolved, &registry);
        let canonical = generated.to_canonical_string();
        match GiftLockV2::from_canonical_str(&canonical) {
            Ok(roundtripped) => roundtripped,
            Err(err) => {
                eprintln!("{}: {err}", ERR_E_LOCK_ROUNDTRIP);
                return GiftExitCode::Failure.as_i32();
            }
        }
    };

    let lock_integrity_ok = match lock.verify_integrity() {
        Ok(()) => true,
        Err(err) => {
            detail = Some(err.to_string());
            false
        }
    };

    let sandbox_files = if let Some(dir) = &pkg_dir {
        match collect_sandbox_files(dir) {
            Ok(f) => f,
            Err(err) => {
                eprintln!("{err}");
                return GiftExitCode::UsageOrIo.as_i32();
            }
        }
    } else if demo {
        let mut defaults = BTreeMap::new();
        defaults.insert(
            "src/lib.gift".to_owned(),
            "unit Ledger { total: Int }
"
            .to_owned(),
        );
        defaults
    } else {
        BTreeMap::new()
    };

    let build_input = PackageBuildInput::pure_gift("gift-workspace-root", sandbox_files);
    let sandbox = ZeroRceBuildSandbox::new();
    let (sandbox_passed, sandbox_violations, sandbox_budget_blake3) =
        match sandbox.audit(&build_input) {
            Ok(report) => (
                report.passed,
                report.violations.len(),
                report.effective_budget_blake3,
            ),
            Err(err) => {
                detail = Some(match detail {
                    Some(prev) => format!("{prev}; {err}"),
                    None => err.to_string(),
                });
                (false, 1, String::new())
            }
        };

    let ok = lock_integrity_ok && resolved.diamond_report.isolated_cleanly && sandbox_passed;
    let summary = PkgResolveSummary {
        ok,
        mode,
        lock_version: lock.version,
        lock_integrity_ok,
        lockfile_blake3: lock.lockfile_blake3.clone(),
        locked_package_count: lock.packages.len(),
        pubgrub_resolved_count: resolved.nodes.len(),
        diamond_isolated_cleanly: resolved.diamond_report.isolated_cleanly,
        sandbox_passed,
        sandbox_violations,
        sandbox_budget_blake3,
        detail,
    };

    if json {
        let diags = if summary.ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_PKG_RESOLVE_FAILED,
                "error",
                summary.detail.clone().unwrap_or_else(|| {
                    "package resolution or sandbox verification failed".to_owned()
                }),
            )]
        };
        let code = emit_json_envelope("pkg-resolve", summary.ok, &summary, diags);
        if code != GiftExitCode::Ok.as_i32() {
            return code;
        }
    } else {
        println!(
            "pkg-resolve {}: mode={} lock_v={} integrity={} locked_pkgs={} pubgrub_nodes={} diamond_clean={} sandbox_passed={} violations={} lock_blake3={}",
            if summary.ok { "ok" } else { "failed" },
            summary.mode,
            summary.lock_version,
            summary.lock_integrity_ok,
            summary.locked_package_count,
            summary.pubgrub_resolved_count,
            summary.diamond_isolated_cleanly,
            summary.sandbox_passed,
            summary.sandbox_violations,
            summary.lockfile_blake3
        );
        if let Some(msg) = &summary.detail {
            eprintln!("pkg-resolve detail: {msg}");
        }
    }

    if summary.ok {
        GiftExitCode::Ok.as_i32()
    } else {
        GiftExitCode::Failure.as_i32()
    }
}

// ============================================================================
// 3. cmd_dst_1000
// ============================================================================

/// Deterministic seed fault-injection simulation harness command (`dst_1000_harness`).
pub fn cmd_dst_1000(args: &[String]) -> i32 {
    let mut json = false;
    let mut seeds: u64 = DEFAULT_DST_SEEDS;
    let mut steps_per_seed: usize = DEFAULT_DST_STEPS;
    let mut node_count: Option<u8> = None;

    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc dst-1000 [--seeds <N>] [--steps <M>] [--nodes <K>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--seeds" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("dst-1000: missing value after --seeds");
                    return 2;
                };
                match val.parse::<u64>() {
                    Ok(n) if n > 0 => seeds = n,
                    _ => {
                        eprintln!("dst-1000: invalid --seeds `{val}` (must be positive integer)");
                        return 2;
                    }
                }
                i += 2;
            }
            "--steps" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("dst-1000: missing value after --steps");
                    return 2;
                };
                match val.parse::<usize>() {
                    Ok(n) if n > 0 => steps_per_seed = n,
                    _ => {
                        eprintln!("dst-1000: invalid --steps `{val}` (must be positive integer)");
                        return 2;
                    }
                }
                i += 2;
            }
            "--nodes" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("dst-1000: missing value after --nodes");
                    return 2;
                };
                match val.parse::<u8>() {
                    Ok(n) if n >= 2 => node_count = Some(n),
                    _ => {
                        eprintln!("dst-1000: invalid --nodes `{val}` (must be integer >= 2)");
                        return 2;
                    }
                }
                i += 2;
            }
            other => {
                eprintln!("dst-1000: unknown argument `{other}`");
                return 2;
            }
        }
    }

    let report = match node_count {
        Some(nodes) => {
            let schedule = FaultSchedule {
                node_count: nodes,
                ..FaultSchedule::default()
            };
            run_dst_suite_with_schedule(seeds, steps_per_seed, schedule)
        }
        None => run_dst_1000_suite(seeds, steps_per_seed),
    };

    if json {
        let diags = if report.passed {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_DST_FAILED,
                "error",
                "deterministic simulation invariant failure",
            )]
        };
        let code = emit_json_envelope("dst-1000", report.passed, &report, diags);
        if code != GiftExitCode::Ok.as_i32() {
            return code;
        }
    } else {
        let total_faults: u64 = report.fault_counts.values().copied().sum();
        println!(
            "dst-1000 {}: seeds={}/{} steps_per_seed={} total_steps={} faults={} reserved={} committed={} aborted={} conflicts={} trace_digest=0x{:016x}",
            if report.passed { "ok" } else { "failed" },
            report.seeds_executed,
            report.seeds_requested,
            report.steps_per_seed,
            report.total_steps_executed,
            total_faults,
            report.total_vouchers_reserved,
            report.total_vouchers_committed,
            report.total_vouchers_aborted,
            report.total_conflicts_arbitrated,
            report.final_trace_digest
        );
        if let Some(ce) = &report.minimal_counterexample {
            eprintln!(
                "dst-1000 counterexample: seed={} step={} violation={:?}",
                ce.seed, ce.step, ce.violation
            );
        }
    }

    if report.passed {
        GiftExitCode::Ok.as_i32()
    } else {
        GiftExitCode::Failure.as_i32()
    }
}

// ============================================================================
// 4. cmd_eval_50
// ============================================================================

#[derive(Debug, Deserialize)]
struct Eval50DstDefaults {
    prng: String,
    min_seeds: u64,
    fault_classes: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Eval50TaskEntry {
    id: String,
    domain: String,
    zone: String,
    title: String,
    owner_spec: String,
    evidence_tier: String,
    difficulty: String,
    invariants: Vec<String>,
    dst_required: bool,
    dst_min_seeds: Option<u64>,
    oracle: String,
}

#[derive(Debug, Deserialize)]
struct Eval50Manifest {
    schema: String,
    suite_id: String,
    eval_track: String,
    owner_spec: String,
    syntax_standard: String,
    total_tasks: usize,
    domain_quotas: BTreeMap<String, usize>,
    dst_defaults: Eval50DstDefaults,
    tasks: Vec<Eval50TaskEntry>,
}

#[derive(Debug, Serialize)]
struct Eval50Summary {
    ok: bool,
    manifest_path: String,
    schema: String,
    suite_id: String,
    eval_track: String,
    owner_spec: String,
    syntax_standard: String,
    total_tasks: usize,
    dst_required_count: usize,
    dst_prng: String,
    dst_min_seeds: u64,
    dst_fault_class_count: usize,
    by_domain: BTreeMap<String, usize>,
    by_zone: BTreeMap<String, usize>,
    by_evidence_tier: BTreeMap<String, usize>,
    by_difficulty: BTreeMap<String, usize>,
    errors: Vec<String>,
}

/// Reads and validates the 50-task Gift-Eval-50 benchmark manifest and prints grouped statistics.
pub fn cmd_eval_50(args: &[String]) -> i32 {
    let mut json = false;
    let mut manifest_path: Option<PathBuf> = None;

    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("USAGE: giftc eval-50 [<manifest.json>] [--manifest <path>] [--json]");
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--manifest" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("eval-50: missing path after --manifest");
                    return 2;
                };
                manifest_path = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("eval-50: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if manifest_path.is_some() {
                    eprintln!("eval-50: unexpected extra argument `{pos}`");
                    return 2;
                }
                manifest_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let path = manifest_path.unwrap_or_else(|| PathBuf::from(DEFAULT_EVAL_50_MANIFEST));
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!(
                "{}: failed to read `{}`: {err}",
                ERR_E_IO_READ,
                path.display()
            );
            return 2;
        }
    };

    let manifest: Eval50Manifest = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(err) => {
            eprintln!(
                "{}: failed to parse `{}`: {err}",
                ERR_E_EVAL50_PARSE,
                path.display()
            );
            return 2;
        }
    };

    let mut errors = Vec::new();
    if manifest.tasks.len() != 50 {
        errors.push(format!(
            "expected exactly 50 tasks, found {}",
            manifest.tasks.len()
        ));
    }
    if manifest.total_tasks != manifest.tasks.len() {
        errors.push(format!(
            "declared total_tasks ({}) != actual tasks length ({})",
            manifest.total_tasks,
            manifest.tasks.len()
        ));
    }

    let mut seen_ids = BTreeSet::new();
    let mut by_domain: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_zone: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_evidence_tier: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_difficulty: BTreeMap<String, usize> = BTreeMap::new();
    let mut dst_required_count = 0usize;

    for task in &manifest.tasks {
        if !seen_ids.insert(task.id.as_str()) {
            errors.push(format!("duplicate task id `{}`", task.id));
        }
        if task.title.trim().is_empty()
            || task.owner_spec.trim().is_empty()
            || task.oracle.trim().is_empty()
        {
            errors.push(format!("task `{}` has empty required metadata", task.id));
        }
        if task.invariants.is_empty() {
            errors.push(format!("task `{}` declares no invariants", task.id));
        }
        if task.dst_required {
            dst_required_count += 1;
            let seeds = task.dst_min_seeds.unwrap_or(0);
            if seeds < manifest.dst_defaults.min_seeds {
                errors.push(format!(
                    "task `{}` requires DST but dst_min_seeds ({}) < default min_seeds ({})",
                    task.id, seeds, manifest.dst_defaults.min_seeds
                ));
            }
        }
        *by_domain.entry(task.domain.clone()).or_insert(0) += 1;
        *by_zone.entry(task.zone.clone()).or_insert(0) += 1;
        *by_evidence_tier
            .entry(task.evidence_tier.clone())
            .or_insert(0) += 1;
        *by_difficulty.entry(task.difficulty.clone()).or_insert(0) += 1;
    }

    for (domain, expected) in &manifest.domain_quotas {
        let actual = by_domain.get(domain).copied().unwrap_or(0);
        if actual != *expected {
            errors.push(format!(
                "domain quota mismatch for `{domain}`: expected {expected}, found {actual}"
            ));
        }
    }
    for domain in by_domain.keys() {
        if !manifest.domain_quotas.contains_key(domain) {
            errors.push(format!("unexpected domain `{domain}` not in domain_quotas"));
        }
    }

    let ok = errors.is_empty();
    let summary = Eval50Summary {
        ok,
        manifest_path: path.display().to_string(),
        schema: manifest.schema,
        suite_id: manifest.suite_id,
        eval_track: manifest.eval_track,
        owner_spec: manifest.owner_spec,
        syntax_standard: manifest.syntax_standard,
        total_tasks: manifest.tasks.len(),
        dst_required_count,
        dst_prng: manifest.dst_defaults.prng,
        dst_min_seeds: manifest.dst_defaults.min_seeds,
        dst_fault_class_count: manifest.dst_defaults.fault_classes.len(),
        by_domain,
        by_zone,
        by_evidence_tier,
        by_difficulty,
        errors,
    };

    if json {
        let diags: Vec<CliDiagnosticEntry> = summary
            .errors
            .iter()
            .map(|e| CliDiagnosticEntry::new(ERR_E_EVAL50_VALIDATION, "error", e.clone()))
            .collect();
        let code = emit_json_envelope("eval-50", summary.ok, &summary, diags);
        if code != GiftExitCode::Ok.as_i32() {
            return code;
        }
    } else {
        println!(
            "eval-50 {}: suite={} track={} std={} tasks={} dst_required={} prng={}",
            if summary.ok { "ok" } else { "failed" },
            summary.suite_id,
            summary.eval_track,
            summary.syntax_standard,
            summary.total_tasks,
            summary.dst_required_count,
            summary.dst_prng
        );
        let domain_line: Vec<String> = summary
            .by_domain
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let zone_line: Vec<String> = summary
            .by_zone
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let tier_line: Vec<String> = summary
            .by_evidence_tier
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let diff_line: Vec<String> = summary
            .by_difficulty
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        println!("  domains: {}", domain_line.join(", "));
        println!("  zones: {}", zone_line.join(", "));
        println!("  evidence_tiers: {}", tier_line.join(", "));
        println!("  difficulties: {}", diff_line.join(", "));
        for err in &summary.errors {
            eprintln!("eval-50 error: {err}");
        }
    }

    if summary.ok {
        GiftExitCode::Ok.as_i32()
    } else {
        GiftExitCode::Failure.as_i32()
    }
}

// ============================================================================
// 5. cmd_p1_canonical
// ============================================================================

#[derive(Debug, Serialize)]
struct P1CanonicalSummary {
    ok: bool,
    module: String,
    keyword_budget: usize,
    grammar_productions: usize,
    token_count: usize,
    cst_items: usize,
    hir_types: usize,
    hir_fns: usize,
    hir_units: usize,
    mir_stack_bytes: usize,
    wall2_tag: Option<String>,
    diagnostics: Vec<String>,
}

/// Canonical P-1 frontend check via `P1CanonicalFrontend` with structured diagnostics.
pub fn cmd_p1_canonical(args: &[String]) -> i32 {
    let mut json = false;
    let mut inline_src: Option<String> = None;
    let mut file_path: Option<PathBuf> = None;

    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc p1-canonical <file.gift> [--json] | giftc p1-canonical --inline <source> [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--inline" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("p1-canonical: missing source string after --inline");
                    return 2;
                };
                inline_src = Some(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("p1-canonical: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if file_path.is_some() {
                    eprintln!("p1-canonical: unexpected extra argument `{pos}`");
                    return 2;
                }
                file_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let (module_name, source, manifest_path_opt) = if let Some(src) = inline_src {
        ("inline_p1".to_owned(), src, None)
    } else if let Some(path) = file_path {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("p1_module")
            .to_owned();
        match fs::read_to_string(&path) {
            Ok(content) => {
                let manifest_path = find_nearest_gift_toml_manifest(&path);
                (stem, content, manifest_path)
            }
            Err(err) => {
                eprintln!(
                    "{}: failed to read `{}`: {err}",
                    ERR_E_IO_READ,
                    path.display()
                );
                return 2;
            }
        }
    } else {
        eprintln!("p1-canonical: missing <file.gift> or --inline <source>");
        return 2;
    };

    let frontend = P1CanonicalFrontend::new();
    let mut diagnostics = Vec::new();

    if let Some(manifest_path) = manifest_path_opt {
        match fs::read_to_string(&manifest_path) {
            Ok(raw_toml) => {
                if let Err(errs) = validate_gift_toml_class1_laws(&manifest_path, &raw_toml) {
                    diagnostics.extend(errs);
                }
            }
            Err(err) => {
                diagnostics.push(format!(
                    "[{}] failed to read `{}`: {err}",
                    ERR_E_IO_READ,
                    manifest_path.display()
                ));
            }
        }
    }

    if let Err(errs) = frontend.validate_surface(&source) {
        diagnostics.extend(errs);
    }

    let lex_out = frontend.lex_p1(&source);
    let token_count = lex_out.tokens.len();
    for d in &lex_out.diagnostics {
        diagnostics.push(format!(
            "[{}] {} ({}:{})",
            d.code, d.message, d.span.line, d.span.col
        ));
    }

    let cst_items = match frontend.parse_p1_cst(&source) {
        Ok(cst) => cst.items.len(),
        Err(errs) => {
            if diagnostics.is_empty() {
                diagnostics.extend(errs);
            }
            0
        }
    };

    let (hir_types, hir_fns, hir_units, mir_stack_bytes, wall2_tag) = if diagnostics.is_empty() {
        match frontend.check_p1_end_to_end(&module_name, &source) {
            Ok(report) => (
                report.hir_types,
                report.hir_fns,
                report.hir_units,
                report.mir_stack_bytes,
                Some(report.wall2_tag),
            ),
            Err(errs) => {
                diagnostics.extend(errs);
                (0, 0, 0, 0, None)
            }
        }
    } else {
        (0, 0, 0, 0, None)
    };

    let summary = P1CanonicalSummary {
        ok: diagnostics.is_empty(),
        module: module_name,
        keyword_budget: P1_KEYWORD_BUDGET,
        grammar_productions: GRAMMAR_PRODUCTION_COUNT,
        token_count,
        cst_items,
        hir_types,
        hir_fns,
        hir_units,
        mir_stack_bytes,
        wall2_tag,
        diagnostics,
    };

    if json {
        let diags: Vec<CliDiagnosticEntry> = summary
            .diagnostics
            .iter()
            .map(|d| CliDiagnosticEntry::new(ERR_E_P1_CANONICAL, "error", d.clone()))
            .collect();
        let code = emit_json_envelope("p1-canonical", summary.ok, &summary, diags);
        if code != GiftExitCode::Ok.as_i32() {
            return code;
        }
    } else if summary.ok {
        println!(
            "p1-canonical ok: module={} keywords={} productions={} tokens={} cst_items={} types={} fns={} units={} stack_bytes={} wall2_tag={}",
            summary.module,
            summary.keyword_budget,
            summary.grammar_productions,
            summary.token_count,
            summary.cst_items,
            summary.hir_types,
            summary.hir_fns,
            summary.hir_units,
            summary.mir_stack_bytes,
            summary.wall2_tag.as_deref().unwrap_or("-")
        );
    } else {
        eprintln!(
            "p1-canonical failed: module={} ({} diagnostic(s))",
            summary.module,
            summary.diagnostics.len()
        );
        for diag in &summary.diagnostics {
            eprintln!("  {diag}");
        }
    }

    if summary.ok {
        GiftExitCode::Ok.as_i32()
    } else {
        GiftExitCode::Failure.as_i32()
    }
}

// ============================================================================
// 6. cmd_explain
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct BuiltinExplainEntry {
    code: &'static str,
    domain: &'static str,
    title: &'static str,
    explanation: &'static str,
    fix: &'static str,
}

#[derive(Debug, Clone, Serialize)]
struct ExplainRecord {
    code: String,
    domain: String,
    title: String,
    explanation: String,
    fix: String,
    source: String,
}

#[derive(Debug, Deserialize)]
struct SpecErrorCodeEntry {
    code: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    summary: String,
}

#[derive(Debug, Deserialize)]
struct SpecErrorCodeCatalog {
    #[serde(default)]
    codes: Vec<SpecErrorCodeEntry>,
    #[serde(default)]
    diagnostics: Vec<SpecErrorCodeEntry>,
    #[serde(default)]
    errors: Vec<SpecErrorCodeEntry>,
    #[serde(default)]
    warnings: Vec<SpecErrorCodeEntry>,
}

const SPEC_ERROR_CODES_REL_PATH: &str = "docs/spec/ref/diagnostics.json";

const BUILTIN_EXPLAIN_ENTRIES: &[BuiltinExplainEntry] = &[
    // E-SYN-*
    BuiltinExplainEntry {
        code: ERR_E_SYN_NO_AT_ATTR,
        domain: "E-SYN",
        title: "Forbidden `@` attribute prefix",
        explanation: "The `@` attribute prefix is permanently removed from Gift P-1 surface syntax to keep the 22-keyword grammar zero-overload and deterministic.",
        fix: "Remove `@...` annotations and express contracts using canonical Gift keywords (`always`, `keep`, `never`, `port`, `within`).",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_NO_SEMICOLON,
        domain: "E-SYN",
        title: "Forbidden `;` statement terminator",
        explanation: "Gift uses deterministic newline statement separation (SPEC-M1 FE-02) and forbids C-style `;` terminators.",
        fix: "Remove trailing `;` characters and place each statement on its own line.",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_FORBIDDEN_OPT_CHAIN,
        domain: "E-SYN",
        title: "Forbidden `?.` optional chaining operator",
        explanation: "Implicit null-coalescing via `?.` obscures control flow and is banned in Gift P-1.",
        fix: "Use explicit `match`, `check ... else { ... }`, or postfix `?` propagation instead.",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_BLOCK_BRACE_ONLY,
        domain: "E-SYN",
        title: "Blocks must use `{ ... }` braces",
        explanation: "Colon-based indentation blocks were retired in Gift v2.4+; all block bodies require explicit curly braces.",
        fix: "Replace `: <indented block>` with `{ ... }` and run `giftc fmt <file.gift>`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_EXPECTED_ITEM,
        domain: "E-SYN",
        title: "Expected top-level declaration",
        explanation: "Top-level items must begin with a valid canonical Gift keyword (`type`, `unit`, `port`, `fn`, `decide`, `always`, `keep`, `never`, or `bind`).",
        fix: "Remove retired keywords such as `pub`, `let`, `var`, `if`, `while`, or `return` and use the P-1 22-keyword surface.",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_UNEXPECTED_TOKEN,
        domain: "E-SYN",
        title: "Unexpected token in LL(1) parser",
        explanation: "The single-token lookahead LL(1) parser encountered a token that cannot legally appear at this position.",
        fix: "Check for missing delimiters, retired keywords, or malformed expressions near the reported span.",
    },
    BuiltinExplainEntry {
        code: ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
        domain: "E-SYN",
        title: "Loop control keyword outside bounded `for` loop",
        explanation: "`break` and `continue` are loop-domain keywords valid only inside an enclosing bounded `for` loop.",
        fix: "Move `break`/`continue` inside a bounded `for` loop or replace early exit with `check ... else { ... }`.",
    },
    // E-LEX-*
    BuiltinExplainEntry {
        code: ERR_E_LEX_BIDI_CONTROL,
        domain: "E-LEX",
        title: "Trojan Source bidirectional Unicode control character",
        explanation: "Source text contains a forbidden Unicode Bidi control codepoint (e.g. U+202E RLO, CVE-2021-42574) that can visually spoof code structure.",
        fix: "Strip all bidirectional control characters from source files and string literals.",
    },
    BuiltinExplainEntry {
        code: ERR_E_LEX_NO_BLOCK_COMMENT,
        domain: "E-LEX",
        title: "Forbidden `/* ... */` block comment",
        explanation: "Gift physically forbids C-style block comments to keep line-oriented lexing and lossless formatting unambiguous.",
        fix: "Convert `/* ... */` comments to single-line `//`, `///`, or `//!` comments.",
    },
    // E-LIT-*
    BuiltinExplainEntry {
        code: ERR_E_LIT_DURATION_NO_DAYS,
        domain: "E-LIT",
        title: "Forbidden calendar day duration literal (`1d`)",
        explanation: "Calendar days are non-uniform due to DST and leap-second transitions; Gift duration literals only permit exact SI/clock units (`ns`, `us`, `ms`, `s`, `min`, `h`).",
        fix: "Replace `Nd` with an exact hour or second duration (for example, `24h` instead of `1d`).",
    },
    // E-TYP-*
    BuiltinExplainEntry {
        code: ERR_E_TYP_MISMATCH,
        domain: "E-TYP",
        title: "Expression type mismatch",
        explanation: "An operator, binding, or branch received operands of incompatible static types.",
        fix: "Align operand types explicitly or convert values using an explicit constructor/function.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TYP_RET_MISMATCH,
        domain: "E-TYP",
        title: "Return type mismatch",
        explanation: "The final expression in a function body does not match its declared `-> ReturnType` signature.",
        fix: "Update either the returned expression or the declared return type so they agree exactly.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TYP_UNKNOWN_TYPE,
        domain: "E-TYP",
        title: "Unknown or undeclared type",
        explanation: "The referenced type is neither a built-in Gift primitive nor declared in scope (note: non-deterministic hash maps and hash sets are forbidden).",
        fix: "Declare the `type`/`unit` in scope or use deterministic built-ins such as `BoundedMap`, `BTreeMap`, `Int`, `Bool`, `Text`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
        domain: "E-TYP",
        title: "Non-exhaustive `match` expression",
        explanation: "Maranget exhaustiveness checking found at least one unmatched value or variant witness.",
        fix: "Add arms for all remaining constructors, or add a wildcard `_ => ...` fallback arm for open types like `Int`/`Str`/`Text`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TYP_UNBOUND_VAR,
        domain: "E-TYP",
        title: "Unbound variable identifier",
        explanation: "An identifier was referenced before being introduced by a parameter, `bind` statement, or pattern.",
        fix: "Declare the variable with `bind name = ...` in an enclosing scope or fix the identifier spelling.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TYP_UNIT_MISMATCH,
        domain: "E-TYP",
        title: "Incompatible physical or currency `unit` dimensions",
        explanation: "Arithmetic or comparison mixed values of distinct nominal `unit` types (e.g. `USD` vs `EUR`).",
        fix: "Convert through an explicit typed conversion function before combining values of different units.",
    },
    // E-EFF-*
    BuiltinExplainEntry {
        code: ERR_E_EFF_CORE_M0_IMPURE,
        domain: "E-EFF",
        title: "Impure effect inside Zone A `core_m0`",
        explanation: "Zone A pure kernel functions must remain deterministic and I/O-free; invoking an external `port` directly violates three-zone isolation.",
        fix: "Keep Zone A functions pure and move external `port` interactions to a Zone B orchestrator declaring `! PortName`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_EFF_CAPABILITY_MISSING,
        domain: "E-EFF",
        title: "Missing `port` capability in effect row",
        explanation: "A function invokes an external `port` operation without listing that port in its `! PortName` effect signature.",
        fix: "Add `! PortName` to the enclosing function signature or pass pure data instead of performing I/O.",
    },
    BuiltinExplainEntry {
        code: ERR_E_EFF_UNHANDLED_EFFECT,
        domain: "E-EFF",
        title: "Unhandled effect in effect row",
        explanation: "An effect raised by a callee is neither propagated in the caller's effect row nor discharged by a handler.",
        fix: "Declare the effect in the caller's `! Effect` row or handle it at the Zone B boundary.",
    },
    BuiltinExplainEntry {
        code: ERR_E_EFF_CPS_IN_NONCPS,
        domain: "E-EFF",
        title: "CPS recovery construct inside synchronous `TxSync` region",
        explanation: "Recovery Law R8 forbids suspending constructs (`retry`, `compensate`, `within`, `parallel`) inside synchronous transactional critical sections.",
        fix: "Move CPS/async orchestration outside the synchronous `TxSync` block.",
    },
    // E-VER-* / E-TOT-* / E-INV-* / E-REC-* / E-OBS-* / E-ZONEA-* / E-LOW-*
    BuiltinExplainEntry {
        code: ERR_E_VER_UNBOUNDED_FOR,
        domain: "E-VER",
        title: "Unbounded `for` loop",
        explanation: "Zone A totality requires every `for` loop to carry a statically verifiable finite iteration upper bound.",
        fix: "Use a bounded range `for i in 0..N` or a strictly decreasing well-founded rank `by rank`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_VER_LOOP_NON_TERMINATING,
        domain: "E-VER",
        title: "Non-terminating loop step",
        explanation: "A `for` loop range has step `0` or a non-decreasing measure, preventing termination.",
        fix: "Provide a strictly positive step or a strictly decreasing rank expression.",
    },
    BuiltinExplainEntry {
        code: ERR_E_VER_LOOP_BOUND_EXCEEDED,
        domain: "E-VER",
        title: "Static loop bound exceeds policy ceiling",
        explanation: "The static iteration count or collection bound exceeds the configured deterministic execution budget.",
        fix: "Reduce the loop upper bound or partition work across bounded chunks.",
    },
    BuiltinExplainEntry {
        code: ERR_E_VER_PROOF_TIMEOUT,
        domain: "E-VER",
        title: "SMT verification budget exceeded",
        explanation: "The SMT portfolio solver exceeded its deterministic time/resource budget while discharging a proof obligation.",
        fix: "Strengthen intermediate `check` guards or split complex invariants into smaller lemmas.",
    },
    BuiltinExplainEntry {
        code: ERR_E_VER_COUNTEREXAMPLE_FOUND,
        domain: "E-VER",
        title: "Verification condition falsified",
        explanation: "The verifier constructed a concrete counterexample violating an `always`, `keep`, or `never` contract.",
        fix: "Inspect the counterexample values and tighten the transition guard or state update.",
    },
    BuiltinExplainEntry {
        code: ERR_E_TOT_UNBOUNDED_LOOP,
        domain: "E-TOT",
        title: "Unbounded loop violates Zone A totality",
        explanation: "Loop termination rank is not strictly decreasing toward a well-founded lower bound.",
        fix: "Ensure the `by <rank>` measure strictly decreases on every iteration or use a bounded range `0..N`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_INV_CONSERVATION_VIOLATED,
        domain: "E-INV",
        title: "State transition violates conservation invariant",
        explanation: "A state update broke a declared `always` conservation law (such as unilateral minting without matching debit).",
        fix: "Apply balanced double-entry updates so every `always` invariant holds after the transition.",
    },
    BuiltinExplainEntry {
        code: ERR_E_REC_RETRY_NON_IDEMPOTENT,
        domain: "E-REC",
        title: "Retry on non-idempotent (`L0NonIdempotent`) port",
        explanation: "Recovery Law R3 forbids automatic retries over side-effecting ports that lack an idempotency key (`>= L1KeyedIdempotent`).",
        fix: "Attach a deterministic idempotency key to the port contract or remove automatic retry.",
    },
    BuiltinExplainEntry {
        code: ERR_E_OBS_UNBOUNDED_CARDINALITY,
        domain: "E-OBS",
        title: "Unbounded metric label cardinality",
        explanation: "Binding high-cardinality dynamic values (such as `user_id: Text` or raw `Int`) as metric labels can exhaust telemetry memory.",
        fix: "Use a bounded enum label for metrics and move high-cardinality identifiers to structured trace spans.",
    },
    BuiltinExplainEntry {
        code: ERR_E_ZONEA_RECURSIVE_ADT,
        domain: "E-ZONEA",
        title: "Recursive ADT forbidden in Zone A",
        explanation: "Zone A `core_m0` enforces zero heap allocation and a static 16 KiB stack ceiling, disallowing unbounded recursive ADTs.",
        fix: "Use a flat arena/index representation in Zone A or move recursive tree structures to Zone B.",
    },
    BuiltinExplainEntry {
        code: ERR_E_LOW_UNKNOWN_CALLEE,
        domain: "E-LOW",
        title: "Call to undeclared function or port",
        explanation: "The lowered expression invokes a callee that is not declared as a local function or `port` boundary.",
        fix: "Declare the target `fn`/`decide` or expose external side effects through an explicit `port` declaration.",
    },
    // E-W2-*
    BuiltinExplainEntry {
        code: ERR_E_W2_UNSAFE,
        domain: "E-W2",
        title: "Wall 2 rejected `unsafe` construct in Rust-0",
        explanation: "The independent Wall 2 AST verifier enforces `#![forbid(unsafe_code)]` and rejects `unsafe`, `extern`, or `static mut`.",
        fix: "Isolate any FFI logic behind a quarantined Zone C adapter; never emit `unsafe` in Zone A/B artifacts.",
    },
    BuiltinExplainEntry {
        code: ERR_E_W2_HASH_COLL,
        domain: "E-W2",
        title: "Wall 2 rejected non-deterministic hash collection",
        explanation: "Randomized hash collections and `RandomState` introduce non-deterministic iteration order that breaks deterministic replay and DST.",
        fix: "Use deterministic `BTreeMap`, `BTreeSet`, or fixed-capacity `BoundedMap`/`BoundedSet`.",
    },
    BuiltinExplainEntry {
        code: ERR_E_W2_PANIC_CALL,
        domain: "E-W2",
        title: "Wall 2 rejected panicking operation",
        explanation: "Wall 2 forbids panicking unwrap/expect calls and unchecked indexing in generated Rust-0 code.",
        fix: "Handle all `Option`/`Result` cases exhaustively and use `.get()` for indexed access.",
    },
    BuiltinExplainEntry {
        code: ERR_E_W2_STACK_OVERFLOW,
        domain: "E-W2",
        title: "Wall 2 static stack frame exceeds 16 KiB ceiling",
        explanation: "Transitive call-graph stack estimation exceeded the hard 16,384-byte `no_std` Zone A stack limit.",
        fix: "Shrink large local arrays/structs or split oversized frames.",
    },
    BuiltinExplainEntry {
        code: ERR_E_W2_RECURSION,
        domain: "E-W2",
        title: "Wall 2 detected recursion cycle in Zone A",
        explanation: "Direct or mutual recursion prevents static stack-depth bounding in Zone A.",
        fix: "Rewrite recursive logic as a bounded `for` loop.",
    },
    BuiltinExplainEntry {
        code: ERR_E_W2_CERT,
        domain: "E-W2",
        title: "GFC1 v2 proof certificate verification failed",
        explanation: "The Wall 2 kernel checker rejected a GFC1 certificate due to digest mismatch, corrupt framing, or unproven step.",
        fix: "Re-run `giftc smt-verify` to regenerate a fresh, hash-bound GFC1 v2 certificate.",
    },
    // E-MIG-*
    BuiltinExplainEntry {
        code: ERR_E_MIG_LEGACY_SURFACE_REMOVED,
        domain: "E-MIG",
        title: "Retired 30-keyword legacy surface removed (ADR-068)",
        explanation: "Legacy keywords (`module`, `let`, `use`, `var`, `handle`) and checked-arithmetic operators (`+?`, `-?`, `*?`) were permanently removed.",
        fix: "Migrate the file to the canonical P-1 22-keyword surface (`fn`, `type`, `port`, `unit`, `bind`) using `giftc migrate <file.gift>`.",
    },
    // E-COL-*
    BuiltinExplainEntry {
        code: ERR_E_COL_UNBOUNDED_ALLOC,
        domain: "E-COL",
        title: "Unbounded heap collection forbidden in Zone A",
        explanation: "Dynamic heap-growing collections cannot be statically bounded in Zone A `core_m0`.",
        fix: "Replace with fixed-capacity `BoundedVec`, `BoundedMap`, or `BoundedSet`, or move to Zone B.",
    },
    BuiltinExplainEntry {
        code: ERR_E_COL_CAPACITY_EXCEEDED,
        domain: "E-COL",
        title: "Fixed-capacity collection bound exceeded",
        explanation: "A static collection initializer or insertion exceeded its declared capacity limit.",
        fix: "Increase the static capacity parameter within budget or guard insertions with `check`.",
    },
    // E-LIFT-*
    BuiltinExplainEntry {
        code: ERR_E_LIFT_UNSUPPORTED_CONSTRUCT,
        domain: "E-LIFT",
        title: "Legacy construct requires manual lifting review",
        explanation: "The semantic lifter encountered a source construct with no direct deterministic Zone A/B counterpart.",
        fix: "Inspect the emitted skeleton and rewrite the flagged region into explicit Gift `type`/`port`/`fn` contracts.",
    },
    BuiltinExplainEntry {
        code: ERR_E_LIFT_UNSAFE_QUARANTINED,
        domain: "E-LIFT",
        title: "Unsafe or FFI block quarantined to Zone C",
        explanation: "The lifter isolated `unsafe`, raw FFI, or non-deterministic I/O inside a Zone C firewall boundary.",
        fix: "Validate all `Untrusted<T>` inputs at the Zone C adapter before passing values into Zone A/B.",
    },
    // E-LIMIT-*
    BuiltinExplainEntry {
        code: ERR_E_LIMIT_CLASS1_VIOLATION,
        domain: "E-LIMIT",
        title: "Class 1 cross-table limit law violated in `gift.toml`",
        explanation: "One or more `[limits.*]` settings in `gift.toml` violate a mandatory physical, mathematical, or protocol Class 1 invariant (codec depth, observe ring_cap power-of-two, K8s grace budget, inbox retention, or resilience bounds).",
        fix: "Update the violating `[limits.*]` parameter in `gift.toml` so all 7 Class 1 laws hold.",
    },
    BuiltinExplainEntry {
        code: ERR_E_LIMIT_STACK_LAW,
        domain: "E-LIMIT",
        title: "Target-derived stack law violated in `gift.toml`",
        explanation: "A `[limits.targets.<name>]` or `[limits.core_m0]` stack budget violates `ptr_bytes in {4, 8}`, `thread_stack_bytes > 0`, or `1 <= effective_step_stack_bytes <= thread_stack_bytes / 4`.",
        fix: "Adjust `max_step_stack_bytes`, `thread_stack_bytes`, or `ptr_bytes` in `gift.toml` to satisfy the target-derived Class 1 stack law.",
    },
];

fn default_fix_for_domain(domain: &str) -> &'static str {
    match domain {
        "E-SYN" | "E-LEX" => {
            "Align source syntax with the canonical P-1 22-keyword grammar (`docs/spec/M1_LEXER_PHYSICAL.md`, `M2_SYNTAX_CST_FMT.md`) and run `giftc fmt`."
        }
        "E-TYP" | "E-PAR" => {
            "Verify declared types, exhaustive `match` arms, and MVS-2A pure value/slot rules."
        }
        "E-EFF" => {
            "Declare required `! PortName` capabilities on Zone B functions and keep Zone A `core_m0` kernels pure."
        }
        "E-REC" => {
            "Ensure retried or compensated operations satisfy Recovery Algebra idempotency (`>= L1KeyedIdempotent`) and nesting laws."
        }
        "E-INV" | "E-VER" | "E-TOT" => {
            "Strengthen guards or bounded loop measures so every `always`/`keep`/`never` obligation discharges cleanly."
        }
        "E-SEC" => {
            "Validate `Untrusted<T>` ingress at Zone C, redact `Secret<T>` outputs, and keep FFI out of Zone A."
        }
        "E-W2" => {
            "Ensure generated Rust-0 adheres to `#![forbid(unsafe_code)]`, deterministic collections, zero panics, and <= 16 KiB stack."
        }
        "E-M6" => {
            "Synchronize client/server GFI1 schema fingerprints and respect causal watermark / StaleView recovery transitions."
        }
        "E-LIMIT" => {
            "Adjust `[limits.*]` settings in `gift.toml` to satisfy all 7 Class 1 physical, stack, and protocol laws."
        }
        "E-SSOT" => {
            "Run `giftc docs-sync --verify-ssot` to repair traceability tags, broken links, or `.sync_lock.json` digests."
        }
        _ => {
            "Inspect the diagnostic span and consult `docs/spec/ref/diagnostics.json` for full specification details."
        }
    }
}

const EMBEDDED_SPEC_ERROR_CODES_JSON: &str =
    include_str!("../../../../docs/spec/ref/diagnostics.json");

fn build_explain_catalog() -> (BTreeMap<String, ExplainRecord>, BTreeMap<String, String>) {
    let mut entries: BTreeMap<String, ExplainRecord> = BTreeMap::new();
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();

    for item in BUILTIN_EXPLAIN_ENTRIES {
        entries.insert(
            item.code.to_owned(),
            ExplainRecord {
                code: item.code.to_owned(),
                domain: item.domain.to_owned(),
                title: item.title.to_owned(),
                explanation: item.explanation.to_owned(),
                fix: item.fix.to_owned(),
                source: "built-in".to_owned(),
            },
        );
    }

    if let Ok(catalog) =
        serde_json::from_str::<SpecErrorCodeCatalog>(EMBEDDED_SPEC_ERROR_CODES_JSON)
    {
        let all_entries = catalog
            .codes
            .into_iter()
            .chain(catalog.diagnostics)
            .chain(catalog.errors)
            .chain(catalog.warnings);
        for spec in all_entries {
            let canonical = spec.code.to_ascii_uppercase();
            for alias in &spec.aliases {
                aliases.insert(alias.to_ascii_uppercase(), canonical.clone());
            }
            if let Some(existing) = entries.get_mut(&canonical) {
                if !spec.source.is_empty() {
                    existing.source = format!("built-in + {}", spec.source);
                }
            } else {
                let source_label = if spec.source.is_empty() {
                    SPEC_ERROR_CODES_REL_PATH.to_owned()
                } else {
                    spec.source
                };
                let domain = if !spec.domain.is_empty() {
                    spec.domain
                } else if !spec.prefix.is_empty() {
                    spec.prefix
                } else {
                    canonical.split('-').take(2).collect::<Vec<_>>().join("-")
                };
                let explanation = if !spec.description.is_empty() {
                    spec.description
                } else {
                    spec.summary
                };
                let fix = default_fix_for_domain(&domain).to_owned();
                entries.insert(
                    canonical.clone(),
                    ExplainRecord {
                        code: canonical,
                        domain,
                        title: explanation.clone(),
                        explanation,
                        fix,
                        source: source_label,
                    },
                );
            }
        }
    }

    (entries, aliases)
}

/// Explains a Gift compiler diagnostic code (`giftc explain <E-CODE>` or `--list`).
///
/// Returns `0` on hit or `--list`, `1` on unknown error code, and `2` on missing/invalid arguments.
pub fn cmd_explain(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("USAGE: giftc explain <E-CODE> [--json] | giftc explain --list [--json]");
        return 2;
    }

    let mut list_all = false;
    let mut json = false;
    let mut target_code: Option<String> = None;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("USAGE: giftc explain <E-CODE> [--json] | giftc explain --list [--json]");
                return 0;
            }
            "--list" => list_all = true,
            "--json" => json = true,
            flag if flag.starts_with('-') => {
                eprintln!("explain: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if target_code.is_some() {
                    eprintln!("explain: unexpected extra argument `{pos}`");
                    return 2;
                }
                target_code = Some(pos.trim().to_ascii_uppercase());
            }
        }
    }

    let (entries, aliases) = build_explain_catalog();

    if list_all {
        if json {
            let list: Vec<&ExplainRecord> = entries.values().collect();
            return emit_json_envelope("explain", true, &list, Vec::new());
        }
        println!("Known Gift diagnostic codes ({}):", entries.len());
        for record in entries.values() {
            println!("  {:<34} {}", record.code, record.title);
        }
        return 0;
    }

    let Some(query) = target_code else {
        eprintln!("USAGE: giftc explain <E-CODE> [--json] | giftc explain --list [--json]");
        return 2;
    };

    let resolved_key = aliases.get(&query).cloned().unwrap_or(query.clone());
    let Some(record) = entries.get(&resolved_key) else {
        eprintln!(
            "explain: unknown error code `{query}` (run `giftc explain --list` to see available codes)"
        );
        return 1;
    };

    if json {
        return emit_json_envelope("explain", true, record, Vec::new());
    }

    println!("{} — {}", record.code, record.title);
    println!("Domain: {} | Source: {}", record.domain, record.source);
    println!();
    println!("Explanation:");
    println!("  {}", record.explanation);
    println!();
    println!("Fix:");
    println!("  {}", record.fix);
    0
}
