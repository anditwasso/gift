// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! Verification, package resolution, deterministic simulation, benchmark audit,
//! and canonical frontend CLI command handlers for `gift-cli`:
//! - [`cmd_smt_verify`]: `gift_verifier::smt_worker_pool` + `gift_verifier::alethe_to_gfc1`
//! - [`cmd_pkg_resolve`]: `gift_ops::pkg_resolver` (`gift.lock` v2 + PubGrub + Zero-RCE sandbox)
//! - [`cmd_dst_1000`]: `gift_runtime_ledger::dst_1000_harness` (deterministic fault injection)
//! - [`cmd_eval_50`]: `tests/eval/gift_eval_50_manifest.json` 50-task benchmark manifest audit
//! - [`cmd_p1_canonical`]: `gift_v1_frontend::p1_canonical::P1CanonicalFrontend` P-1 checks

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gift_ops::pkg_resolver::{
    GiftLockV2, LOCK_DIGEST_DOMAIN, PackageBuildInput, PackageManifest, PackageRegistry,
    PubGrubResolver, SemVer, VersionReq, ZeroRceBuildSandbox, compute_domain_blake3,
};
use gift_runtime_ledger::dst_1000_harness::{
    FaultSchedule, run_dst_1000_suite, run_dst_suite_with_schedule,
};
use gift_v1_frontend::p1_canonical::{
    GRAMMAR_PRODUCTION_COUNT, P1_KEYWORD_BUDGET, P1CanonicalFrontend,
};
use gift_verifier::alethe_to_gfc1::{translate_alethe_str, verify_gfc1_proof_frame};
use gift_verifier::smt_worker_pool::{
    NamedAssertion, SmtQueryResult, SmtSolverKind, SmtWorkerConfig, SmtWorkerPool,
};
use serde::{Deserialize, Serialize};

const DEFAULT_EVAL_50_MANIFEST: &str = "tests/eval/gift_eval_50_manifest.json";
const DEFAULT_DST_SEEDS: u64 = 1_000;
const DEFAULT_DST_STEPS: usize = 64;

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn emit_json<T: Serialize>(value: &T) -> i32 {
    match serde_json::to_string_pretty(value) {
        Ok(rendered) => {
            println!("{rendered}");
            0
        }
        Err(err) => {
            eprintln!("E-CLI-JSON: failed to serialize command output: {err}");
            1
        }
    }
}

// ============================================================================
// 1. cmd_smt_verify
// ============================================================================

#[derive(Debug, Serialize)]
struct SmtVerifySummary {
    ok: bool,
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

/// Offline SMT verification & Alethe-to-GFC1 certificate translation command.
pub fn cmd_smt_verify(args: &[String]) -> i32 {
    let mut json = false;
    let mut strict = true;
    let mut solver = SmtSolverKind::Z3;
    let mut timeout_ms: u64 = 5_000;
    let mut smt2_path: Option<PathBuf> = None;
    let mut alethe_path: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc smt-verify [<query.smt2>] [--alethe <proof.alethe>] [--solver z3|cvc5] [--timeout-ms <N>] [--strict|--no-strict] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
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
                    return 2;
                };
                solver = match val.as_str() {
                    "z3" | "Z3" => SmtSolverKind::Z3,
                    "cvc5" | "Cvc5" => SmtSolverKind::Cvc5,
                    other => {
                        eprintln!("smt-verify: unsupported solver `{other}` (expected z3 or cvc5)");
                        return 2;
                    }
                };
                i += 2;
            }
            "--timeout-ms" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("smt-verify: missing value after --timeout-ms");
                    return 2;
                };
                match val.parse::<u64>() {
                    Ok(ms) => timeout_ms = ms,
                    Err(err) => {
                        eprintln!("smt-verify: invalid --timeout-ms `{val}`: {err}");
                        return 2;
                    }
                }
                i += 2;
            }
            "--alethe" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("smt-verify: missing path after --alethe");
                    return 2;
                };
                alethe_path = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("smt-verify: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if smt2_path.is_some() {
                    eprintln!("smt-verify: unexpected extra argument `{pos}`");
                    return 2;
                }
                smt2_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let cfg = SmtWorkerConfig::for_solver(solver)
        .with_timeout_ms(timeout_ms)
        .with_in_memory_fallback(true);
    let pool = match SmtWorkerPool::new_in_memory(cfg) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("E-SMT-POOL: {err}");
            return 1;
        }
    };

    let (decls, assertions) = if let Some(path) = &smt2_path {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
                return 2;
            }
        };
        let parsed = parse_smt2_script(&raw);
        if parsed.1.is_empty() {
            eprintln!(
                "E-SMT-PARSE: `{}` contains no `(assert ...)` statements",
                path.display()
            );
            return 2;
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
            eprintln!("E-SMT-QUERY: {err}");
            return 1;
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
                eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
                return 2;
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
                    final_detail = Some(format!("E-GFC1-VERIFY: {err}"));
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
                            final_detail = Some(format!("E-GFC1-ENCODE: {err}"));
                        }
                    }
                }
            }
            Err(err) => {
                final_detail = Some(format!("E-ALETHE-TRANSLATE: {err}"));
            }
        }
    }

    let ok = match status.as_str() {
        "unsat" => gfc1_verified,
        "sat" => alethe_path.is_none() || gfc1_verified,
        _ => false,
    };

    let summary = SmtVerifySummary {
        ok,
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
        let code = emit_json(&summary);
        if code != 0 {
            return code;
        }
    } else {
        println!(
            "smt-verify {}: solver={} fallback={} status={} mus=[{}] queries={} gfc1_verified={} opcodes={} bytes={} digest={}",
            if summary.ok { "ok" } else { "failed" },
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

    if summary.ok { 0 } else { 1 }
}

// ============================================================================
// 2. cmd_pkg_resolve
// ============================================================================

#[derive(Debug, Serialize)]
struct PkgResolveSummary {
    ok: bool,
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

fn build_demo_registry_and_roots() -> Result<(PackageRegistry, BTreeMap<String, VersionReq>), String> {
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

fn collect_sandbox_files(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("E-IO-READ: failed to read dir `{}`: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("E-IO-READ: {err}"))?;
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
    let mut lock_path: Option<PathBuf> = None;
    let mut pkg_dir: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc pkg-resolve [<gift.lock>] [--lock <gift.lock>] [--pkg-dir <dir>] [--json]"
                );
                return 0;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--lock" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pkg-resolve: missing path after --lock");
                    return 2;
                };
                lock_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--pkg-dir" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pkg-resolve: missing directory after --pkg-dir");
                    return 2;
                };
                pkg_dir = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                eprintln!("pkg-resolve: unknown option `{flag}`");
                return 2;
            }
            pos => {
                if lock_path.is_some() {
                    eprintln!("pkg-resolve: unexpected extra argument `{pos}`");
                    return 2;
                }
                lock_path = Some(PathBuf::from(pos));
                i += 1;
            }
        }
    }

    let (registry, root_deps) = match build_demo_registry_and_roots() {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("E-PKG-INIT: {err}");
            return 1;
        }
    };

    let resolver = PubGrubResolver::with_default_policy();
    let resolved = match resolver.resolve(&registry, &root_deps) {
        Ok(graph) => graph,
        Err(err) => {
            eprintln!("E-PKG-RESOLVE: {err}");
            return 1;
        }
    };

    let mut detail: Option<String> = None;
    let lock = if let Some(path) = &lock_path {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
                return 2;
            }
        };
        match GiftLockV2::from_canonical_str(&raw) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!("E-LOCK-PARSE: {err}");
                return 1;
            }
        }
    } else {
        let sysroot = compute_domain_blake3(LOCK_DIGEST_DOMAIN, b"gift-sysroot-v1");
        let generated = GiftLockV2::from_resolved_graph(sysroot, &resolved, &registry);
        let canonical = generated.to_canonical_string();
        match GiftLockV2::from_canonical_str(&canonical) {
            Ok(roundtripped) => roundtripped,
            Err(err) => {
                eprintln!("E-LOCK-ROUNDTRIP: {err}");
                return 1;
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
                return 2;
            }
        }
    } else {
        let mut defaults = BTreeMap::new();
        defaults.insert(
            "src/lib.gift".to_owned(),
            "unit Ledger { total: Int }\n".to_owned(),
        );
        defaults
    };

    let build_input = PackageBuildInput::pure_gift("gift-workspace-root", sandbox_files);
    let sandbox = ZeroRceBuildSandbox::new();
    let (sandbox_passed, sandbox_violations, sandbox_budget_blake3) = match sandbox.audit(&build_input)
    {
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
        let code = emit_json(&summary);
        if code != 0 {
            return code;
        }
    } else {
        println!(
            "pkg-resolve {}: lock_v={} integrity={} locked_pkgs={} pubgrub_nodes={} diamond_clean={} sandbox_passed={} violations={} lock_blake3={}",
            if summary.ok { "ok" } else { "failed" },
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

    if summary.ok { 0 } else { 1 }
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
    while i < args.len() {
        match args[i].as_str() {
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
            let mut schedule = FaultSchedule::default();
            schedule.node_count = nodes;
            run_dst_suite_with_schedule(seeds, steps_per_seed, schedule)
        }
        None => run_dst_1000_suite(seeds, steps_per_seed),
    };

    if json {
        let code = emit_json(&report);
        if code != 0 {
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

    if report.passed { 0 } else { 1 }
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
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "USAGE: giftc eval-50 [<manifest.json>] [--manifest <path>] [--json]"
                );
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
            eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
            return 2;
        }
    };

    let manifest: Eval50Manifest = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(err) => {
            eprintln!(
                "E-EVAL50-PARSE: failed to parse `{}`: {err}",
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
        *by_evidence_tier.entry(task.evidence_tier.clone()).or_insert(0) += 1;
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
        let code = emit_json(&summary);
        if code != 0 {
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

    if summary.ok { 0 } else { 1 }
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
    while i < args.len() {
        match args[i].as_str() {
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

    let (module_name, source) = if let Some(src) = inline_src {
        ("inline_p1".to_owned(), src)
    } else if let Some(path) = file_path {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("p1_module")
            .to_owned();
        match fs::read_to_string(&path) {
            Ok(content) => (stem, content),
            Err(err) => {
                eprintln!("E-IO-READ: failed to read `{}`: {err}", path.display());
                return 2;
            }
        }
    } else {
        eprintln!("p1-canonical: missing <file.gift> or --inline <source>");
        return 2;
    };

    let frontend = P1CanonicalFrontend::new();
    let mut diagnostics = Vec::new();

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
        let code = emit_json(&summary);
        if code != 0 {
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

    if summary.ok { 0 } else { 1 }
}
