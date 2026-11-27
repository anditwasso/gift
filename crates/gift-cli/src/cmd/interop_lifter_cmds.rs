// SPDX-License-Identifier: MPL-2.0
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
#![forbid(unsafe_code)]

//! Interoperability lifting, shadow comparison, trace remapping, and external SMT
//! bridge CLI command handlers for `gift-cli`:
//! - [`cmd_lift_repo`]: Multi-language 3-Zone repository scanner & Zone A/B `.gift` semantic lifter
//! - [`cmd_compare_repo`]: Differential shadow verification corpus evaluator & scorecard renderer
//! - [`cmd_remap_trace`]: Bidirectional `.gift` <-> Rust-0 panic backtrace & flamegraph remapper
//! - [`cmd_smt_check`]: External SMT-LIB2 script emitter & counterexample back-translator
//! - [`cmd_holes_triage`]: Deterministic 500-hole risk/fan-in/heat triage ranker
//! - [`cmd_sync_upstream`]: 3-way semantic merge & `gift-lift.lock.json` upstream synchronizer

use std::collections::BTreeMap;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use gift_v1_frontend::p1_ast_semantic_lifter::{SourceDialect, lift_source_to_gift};
use gift_v1_frontend::p1_bidirectional_sourcemap::{
    BidirectionalSourceMap, remap_folded_flamegraph, remap_panic_backtrace,
};
use gift_v1_frontend::p1_differential_shadow_oracle::{
    CodeMetricComparison, ShadowCase, evaluate_shadow_corpus, render_shadow_scorecard_markdown,
};
use gift_v1_frontend::p1_repo_lifter_scanner::{
    ForeignLang, LiftZone, is_safe_rel_path, render_scan_markdown, scan_directory_on_disk,
};
use gift_v1_frontend::p1_smtlib2_solver_bridge::{
    SmtQuerySpec, SolverBackend, emit_smtlib2_script, translate_smt_response,
};
use gift_v1_frontend::p1_lift_sync_triage::{
    GiftLiftLockfile, HoleTriageInput, HumanSymbolSnapshot, UpstreamSymbolSnapshot,
    rank_holes_for_triage, render_sync_markdown, render_triage_markdown, sync_upstream_lockfile,
};
use crate::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use serde::{Deserialize, Serialize};

const USAGE_LIFT_REPO: &str =
    "Usage: giftc lift-repo <repo_dir> [--out <dir>] [--json]";
const USAGE_COMPARE_REPO: &str =
    "Usage: giftc compare-repo <corpus_json> [--json]";
const USAGE_REMAP_TRACE: &str =
    "Usage: giftc remap-trace --map <sourcemap.json> [--flamegraph] <trace_file>";
const USAGE_SMT_CHECK: &str =
    "Usage: giftc smt-check --query <spec.json> [--backend <z3|cvc5|alt-ergo>] [--response <stdout.txt>] [--json]";
const USAGE_HOLES_TRIAGE: &str =
    "Usage: giftc holes-triage <holes_json> [--top <N>] [--json]";
const USAGE_SYNC_UPSTREAM: &str =
    "Usage: giftc sync-upstream <sync_manifest_json> [--out-lock <gift-lift.lock.json>] [--json]";

/// Maximum input file size accepted by CLI file readers (8 MiB).
const MAX_INPUT_BYTES: u64 = 8 * 1024 * 1024;

fn read_to_string_bounded(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|err| format!("{err}"))?;
    if meta.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "file exceeds maximum input limit of {MAX_INPUT_BYTES} bytes ({} bytes)",
            meta.len()
        ));
    }
    let file = fs::File::open(path).map_err(|err| format!("{err}"))?;
    let mut limited = file.take(MAX_INPUT_BYTES + 1);
    let mut buf = Vec::new();
    limited
        .read_to_end(&mut buf)
        .map_err(|err| format!("{err}"))?;
    if buf.len() as u64 > MAX_INPUT_BYTES {
        return Err(format!(
            "file exceeds maximum input limit of {MAX_INPUT_BYTES} bytes"
        ));
    }
    String::from_utf8(buf).map_err(|err| format!("invalid UTF-8: {err}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParseOutcome<T> {
    Help,
    Parsed(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiftRepoArgs {
    repo_dir: String,
    out_dir: Option<String>,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompareRepoArgs {
    corpus_json: String,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RemapTraceArgs {
    map_path: String,
    flamegraph: bool,
    trace_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SmtCheckArgs {
    query_path: String,
    backend: SolverBackend,
    response_path: Option<String>,
    json: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ShadowCorpusInput {
    project_name: String,
    cases: Vec<ShadowCase>,
    metrics: CodeMetricComparison,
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
            eprintln!("E-CLI-JSON: {err}");
            GiftExitCode::UsageOrIo.as_i32()
        }
    }
}

fn print_preserving_newline(text: &str) {
    if text.ends_with('\n') {
        print!("{text}");
    } else if !text.is_empty() {
        println!("{text}");
    }
}

fn foreign_lang_to_dialect(lang: ForeignLang) -> SourceDialect {
    match lang {
        ForeignLang::Rust => SourceDialect::Rust,
        ForeignLang::Go => SourceDialect::Go,
        ForeignLang::TypeScript => SourceDialect::TypeScript,
        ForeignLang::Python => SourceDialect::Python,
        ForeignLang::Cpp => SourceDialect::C,
    }
}

fn derive_module_name(rel_path: &str) -> String {
    let without_ext = match rel_path.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => rel_path,
    };
    let mut name = String::with_capacity(without_ext.len());
    for ch in without_ext.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            name.push(ch.to_ascii_lowercase());
        } else {
            name.push('_');
        }
    }
    let trimmed = name.trim_matches('_');
    if trimmed.is_empty() {
        String::from("lifted_module")
    } else {
        trimmed.to_owned()
    }
}

fn lifted_output_rel_path(rel_path: &str, disambiguate_ext: bool) -> PathBuf {
    let path = Path::new(rel_path);
    if !disambiguate_ext {
        return path.with_extension("gift");
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("lifted");
    if ext.is_empty() {
        return path.with_extension("gift");
    }
    let disambiguated_name = format!("{stem}_{ext}.gift");
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(disambiguated_name),
        _ => PathBuf::from(disambiguated_name),
    }
}

fn parse_lift_repo_args(args: &[String]) -> Result<ParseOutcome<LiftRepoArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut repo_dir: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                if i + 1 >= args.len() {
                    return Err(String::from("E-LIFT-REPO-ARGS: --out requires a directory path"));
                }
                out_dir = Some(args[i + 1].clone());
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("E-LIFT-REPO-ARGS: unknown option `{other}`"));
            }
            positional => {
                if repo_dir.is_some() {
                    return Err(format!(
                        "E-LIFT-REPO-ARGS: unexpected positional argument `{positional}`"
                    ));
                }
                repo_dir = Some(positional.to_owned());
                i += 1;
            }
        }
    }

    let Some(repo_dir) = repo_dir else {
        return Err(String::from("E-LIFT-REPO-ARGS: missing <repo_dir>"));
    };

    Ok(ParseOutcome::Parsed(LiftRepoArgs {
        repo_dir,
        out_dir,
        json,
    }))
}

/// `giftc lift-repo <repo_dir> [--out <dir>] [--json]`
pub fn cmd_lift_repo(args: &[String]) -> i32 {
    let opts = match parse_lift_repo_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_LIFT_REPO}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_LIFT_REPO}");
            return 2;
        }
    };

    let repo_root = Path::new(&opts.repo_dir);
    let report = match scan_directory_on_disk(repo_root) {
        Ok(rep) => rep,
        Err(err) => {
            eprintln!("E-LIFT-REPO-SCAN: {err}");
            return 1;
        }
    };

    let mut lifted_files: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(out_dir) = opts.out_dir.as_deref() {
        let out_root = Path::new(out_dir);
        if let Err(err) = fs::create_dir_all(out_root) {
            eprintln!(
                "E-IO-MKDIR: failed to create `{}`: {err}",
                out_root.display()
            );
            return 1;
        }
        let canonical_out_root = match fs::canonicalize(out_root) {
            Ok(path) => path,
            Err(err) => {
                eprintln!(
                    "E-IO-PATH: failed to canonicalize `{}`: {err}",
                    out_root.display()
                );
                return 1;
            }
        };

        let mut stem_counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for unit in &report.units {
            if !matches!(
                unit.zone,
                LiftZone::ZoneAPureCore | LiftZone::ZoneBIoPort
            ) {
                continue;
            }
            let base_out = Path::new(&unit.rel_path).with_extension("gift");
            let entry = stem_counts.entry(base_out).or_insert(0);
            *entry += 1;
        }

        for unit in &report.units {
            if !matches!(
                unit.zone,
                LiftZone::ZoneAPureCore | LiftZone::ZoneBIoPort
            ) {
                continue;
            }
            if !is_safe_rel_path(&unit.rel_path) {
                eprintln!(
                    "E-LIFT-REPO-PATH: unsafe relative source path `{}`",
                    unit.rel_path
                );
                return 1;
            }
            let src_path = repo_root.join(&unit.rel_path);
            let source = match read_to_string_bounded(&src_path) {
                Ok(text) => text,
                Err(err) => {
                    eprintln!(
                        "E-IO-READ: failed to read `{}`: {err}",
                        src_path.display()
                    );
                    return 1;
                }
            };
            let module_name = derive_module_name(&unit.rel_path);
            let dialect = foreign_lang_to_dialect(unit.lang);
            let lifted = lift_source_to_gift(&module_name, dialect, &source);

            let base_out = Path::new(&unit.rel_path).with_extension("gift");
            let collides = stem_counts.get(&base_out).copied().unwrap_or(0) > 1;
            let rel_out = lifted_output_rel_path(&unit.rel_path, collides);
            let rel_out_str = rel_out.to_string_lossy().into_owned();
            if !is_safe_rel_path(&rel_out_str) {
                eprintln!(
                    "E-LIFT-REPO-PATH: unsafe relative output path `{rel_out_str}`"
                );
                return 1;
            }

            let full_out = canonical_out_root.join(&rel_out);
            let Some(parent) = full_out.parent() else {
                eprintln!(
                    "E-LIFT-REPO-PATH: missing parent directory for `{}`",
                    full_out.display()
                );
                return 1;
            };
            if let Err(err) = fs::create_dir_all(parent) {
                eprintln!(
                    "E-IO-MKDIR: failed to create `{}`: {err}",
                    parent.display()
                );
                return 1;
            }
            let canonical_parent = match fs::canonicalize(parent) {
                Ok(path) => path,
                Err(err) => {
                    eprintln!(
                        "E-IO-PATH: failed to canonicalize `{}`: {err}",
                        parent.display()
                    );
                    return 1;
                }
            };
            if !canonical_parent.starts_with(&canonical_out_root) {
                eprintln!(
                    "E-LIFT-REPO-PATH: output path escapes out_root: `{}`",
                    canonical_parent.display()
                );
                return 1;
            }
            let Some(file_name) = full_out.file_name() else {
                eprintln!(
                    "E-LIFT-REPO-PATH: missing file name for `{}`",
                    full_out.display()
                );
                return 1;
            };
            let safe_final_out = canonical_parent.join(file_name);
            if !safe_final_out.starts_with(&canonical_out_root) {
                eprintln!(
                    "E-LIFT-REPO-PATH: resolved output escapes out_root: `{}`",
                    safe_final_out.display()
                );
                return 1;
            }
            if let Ok(existing_meta) = fs::symlink_metadata(&safe_final_out) {
                if existing_meta.file_type().is_symlink() {
                    eprintln!(
                        "E-LIFT-REPO-PATH: refusing to overwrite symlink `{}`",
                        safe_final_out.display()
                    );
                    return 1;
                }
            }
            if let Err(err) = fs::write(&safe_final_out, &lifted.gift_source) {
                eprintln!(
                    "E-IO-WRITE: failed to write `{}`: {err}",
                    safe_final_out.display()
                );
                return 1;
            }
            lifted_files.insert(rel_out_str, lifted.decide_holes.len());
        }
    }

    if opts.json {
        return emit_json_envelope("lift-repo", true, &report, Vec::new());
    }

    let markdown = render_scan_markdown(&report);
    print_preserving_newline(&markdown);
    if let Some(out_dir) = opts.out_dir.as_deref() {
        println!(
            "\n## Lifted Zone A/B Files (`{out_dir}`): {} written",
            lifted_files.len()
        );
        for (rel_gift, hole_count) in &lifted_files {
            println!("- `{rel_gift}` (decide holes: {hole_count})");
        }
    }
    0
}

fn parse_compare_repo_args(args: &[String]) -> Result<ParseOutcome<CompareRepoArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut corpus_json: Option<String> = None;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("E-COMPARE-REPO-ARGS: unknown option `{other}`"));
            }
            positional => {
                if corpus_json.is_some() {
                    return Err(format!(
                        "E-COMPARE-REPO-ARGS: unexpected positional argument `{positional}`"
                    ));
                }
                corpus_json = Some(positional.to_owned());
                i += 1;
            }
        }
    }

    let Some(corpus_json) = corpus_json else {
        return Err(String::from("E-COMPARE-REPO-ARGS: missing <corpus_json>"));
    };

    Ok(ParseOutcome::Parsed(CompareRepoArgs { corpus_json, json }))
}

/// `giftc compare-repo <corpus_json> [--json]`
pub fn cmd_compare_repo(args: &[String]) -> i32 {
    let opts = match parse_compare_repo_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_COMPARE_REPO}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_COMPARE_REPO}");
            return 2;
        }
    };

    let raw = match read_to_string_bounded(Path::new(&opts.corpus_json)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.corpus_json);
            return 1;
        }
    };

    let corpus: ShadowCorpusInput = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("E-COMPARE-REPO-JSON: invalid shadow corpus JSON: {err}");
            return 1;
        }
    };

    let report = evaluate_shadow_corpus(&corpus.project_name, &corpus.cases, corpus.metrics);
    if opts.json {
        let diags = if report.verdict_pass {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                "E-COMPARE-REPO-DIVERGENCE",
                "error",
                "shadow corpus verdict failed",
            )]
        };
        let json_status = emit_json_envelope("compare-repo", report.verdict_pass, &report, diags);
        if json_status != GiftExitCode::Ok.as_i32() {
            return json_status;
        }
    } else {
        let markdown = render_shadow_scorecard_markdown(&report);
        print_preserving_newline(&markdown);
    }

    if report.verdict_pass { GiftExitCode::Ok.as_i32() } else { GiftExitCode::Failure.as_i32() }
}

fn parse_remap_trace_args(args: &[String]) -> Result<ParseOutcome<RemapTraceArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut map_path: Option<String> = None;
    let mut flamegraph = false;
    let mut trace_file: Option<String> = None;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--map" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-REMAP-TRACE-ARGS: --map requires a sourcemap JSON path",
                    ));
                }
                map_path = Some(args[i + 1].clone());
                i += 2;
            }
            "--flamegraph" => {
                flamegraph = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("E-REMAP-TRACE-ARGS: unknown option `{other}`"));
            }
            positional => {
                if trace_file.is_some() {
                    return Err(format!(
                        "E-REMAP-TRACE-ARGS: unexpected positional argument `{positional}`"
                    ));
                }
                trace_file = Some(positional.to_owned());
                i += 1;
            }
        }
    }

    let Some(map_path) = map_path else {
        return Err(String::from(
            "E-REMAP-TRACE-ARGS: missing required --map <sourcemap.json>",
        ));
    };
    let Some(trace_file) = trace_file else {
        return Err(String::from("E-REMAP-TRACE-ARGS: missing <trace_file>"));
    };

    Ok(ParseOutcome::Parsed(RemapTraceArgs {
        map_path,
        flamegraph,
        trace_file,
    }))
}

/// `giftc remap-trace --map <sourcemap.json> [--flamegraph] <trace_file>`
pub fn cmd_remap_trace(args: &[String]) -> i32 {
    let opts = match parse_remap_trace_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_REMAP_TRACE}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_REMAP_TRACE}");
            return 2;
        }
    };

    let map_json = match read_to_string_bounded(Path::new(&opts.map_path)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.map_path);
            return 1;
        }
    };

    let sourcemap = match BidirectionalSourceMap::from_json(&map_json) {
        Ok(map) => map,
        Err(err) => {
            eprintln!("E-REMAP-SOURCEMAP: invalid sourcemap `{}`: {err}", opts.map_path);
            return 1;
        }
    };

    let trace_raw = match read_to_string_bounded(Path::new(&opts.trace_file)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.trace_file);
            return 1;
        }
    };

    let remapped = if opts.flamegraph {
        remap_folded_flamegraph(&sourcemap, &trace_raw)
    } else {
        remap_panic_backtrace(&sourcemap, &trace_raw)
    };
    print_preserving_newline(&remapped);
    0
}

fn parse_solver_backend(raw: &str) -> Result<SolverBackend, String> {
    match raw {
        "z3" => Ok(SolverBackend::Z3),
        "cvc5" => Ok(SolverBackend::Cvc5),
        "alt-ergo" => Ok(SolverBackend::AltErgo),
        other => Err(format!(
            "E-SMT-CHECK-BACKEND: unsupported backend `{other}` (expected z3, cvc5, or alt-ergo)"
        )),
    }
}

#[derive(Debug, Serialize)]
struct SmtCheckQueryOnlyOutput {
    mode: &'static str,
    backend: &'static str,
    query_id: String,
    smtlib2_script: String,
}

#[derive(Debug, Serialize)]
struct SmtCheckResponseVerifiedOutput {
    mode: &'static str,
    backend: &'static str,
    translation: gift_v1_frontend::p1_smtlib2_solver_bridge::TranslatedCounterexample,
}

fn parse_smt_check_args(args: &[String]) -> Result<ParseOutcome<SmtCheckArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut query_path: Option<String> = None;
    let mut backend = SolverBackend::Z3;
    let mut response_path: Option<String> = None;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--query" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-SMT-CHECK-ARGS: --query requires a spec JSON path",
                    ));
                }
                query_path = Some(args[i + 1].clone());
                i += 2;
            }
            "--backend" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-SMT-CHECK-ARGS: --backend requires one of z3|cvc5|alt-ergo",
                    ));
                }
                backend = parse_solver_backend(&args[i + 1])?;
                i += 2;
            }
            "--response" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-SMT-CHECK-ARGS: --response requires a solver stdout path",
                    ));
                }
                response_path = Some(args[i + 1].clone());
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            other => {
                return Err(format!("E-SMT-CHECK-ARGS: unexpected argument `{other}`"));
            }
        }
    }

    let Some(query_path) = query_path else {
        return Err(String::from(
            "E-SMT-CHECK-ARGS: missing required --query <spec.json>",
        ));
    };

    Ok(ParseOutcome::Parsed(SmtCheckArgs {
        query_path,
        backend,
        response_path,
        json,
    }))
}

/// `giftc smt-check --query <spec.json> [--backend <z3|cvc5|alt-ergo>] [--response <stdout.txt>] [--json]`
pub fn cmd_smt_check(args: &[String]) -> i32 {
    let opts = match parse_smt_check_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_SMT_CHECK}");
            return GiftExitCode::Ok.as_i32();
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_SMT_CHECK}");
            return GiftExitCode::UsageOrIo.as_i32();
        }
    };

    let spec_raw = match read_to_string_bounded(Path::new(&opts.query_path)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.query_path);
            return GiftExitCode::Failure.as_i32();
        }
    };

    let spec: SmtQuerySpec = match serde_json::from_str(&spec_raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("E-SMT-CHECK-JSON: invalid SmtQuerySpec JSON: {err}");
            return GiftExitCode::Failure.as_i32();
        }
    };

    if let Some(resp_path) = opts.response_path.as_deref() {
        let raw_stdout = match read_to_string_bounded(Path::new(resp_path)) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("E-IO-READ: failed to read `{resp_path}`: {err}");
                return GiftExitCode::Failure.as_i32();
            }
        };
        let translated = translate_smt_response(&spec, &raw_stdout);
        let payload = SmtCheckResponseVerifiedOutput {
            mode: "response_verified",
            backend: opts.backend.as_str(),
            translation: translated,
        };
        return emit_json_envelope("smt-check", true, &payload, Vec::new());
    }

    let script = emit_smtlib2_script(&spec, opts.backend);
    if opts.json {
        let payload = SmtCheckQueryOnlyOutput {
            mode: "query_only",
            backend: opts.backend.as_str(),
            query_id: spec.query_id,
            smtlib2_script: script,
        };
        return emit_json_envelope("smt-check", true, &payload, Vec::new());
    }
    println!("; mode: \"query_only\"");
    print_preserving_newline(&script);
    GiftExitCode::Ok.as_i32()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HolesTriageArgs {
    holes_json: String,
    top: Option<usize>,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SyncUpstreamArgs {
    manifest_json: String,
    out_lock: Option<String>,
    json: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum HolesTriagePayload {
    Direct(Vec<HoleTriageInput>),
    Wrapped { holes: Vec<HoleTriageInput> },
}

#[derive(Debug, Clone, Deserialize)]
struct SyncUpstreamManifest {
    lockfile: GiftLiftLockfile,
    upstream_commit: String,
    #[serde(default)]
    human_symbols: BTreeMap<String, HumanSymbolSnapshot>,
    #[serde(default)]
    upstream_symbols: BTreeMap<String, UpstreamSymbolSnapshot>,
}

fn parse_holes_triage_args(args: &[String]) -> Result<ParseOutcome<HolesTriageArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut holes_json: Option<String> = None;
    let mut top: Option<usize> = None;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--top" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-HOLES-TRIAGE-ARGS: --top requires a positive integer",
                    ));
                }
                let parsed = args[i + 1].parse::<usize>().map_err(|_| {
                    format!(
                        "E-HOLES-TRIAGE-ARGS: invalid --top value `{}` (expected positive integer)",
                        args[i + 1]
                    )
                })?;
                if parsed == 0 {
                    return Err(String::from(
                        "E-HOLES-TRIAGE-ARGS: --top must be greater than 0",
                    ));
                }
                top = Some(parsed);
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("E-HOLES-TRIAGE-ARGS: unknown option `{other}`"));
            }
            positional => {
                if holes_json.is_some() {
                    return Err(format!(
                        "E-HOLES-TRIAGE-ARGS: unexpected positional argument `{positional}`"
                    ));
                }
                holes_json = Some(positional.to_owned());
                i += 1;
            }
        }
    }

    let Some(holes_json) = holes_json else {
        return Err(String::from("E-HOLES-TRIAGE-ARGS: missing <holes_json>"));
    };

    Ok(ParseOutcome::Parsed(HolesTriageArgs {
        holes_json,
        top,
        json,
    }))
}

/// `giftc holes-triage <holes_json> [--top <N>] [--json]`
pub fn cmd_holes_triage(args: &[String]) -> i32 {
    let opts = match parse_holes_triage_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_HOLES_TRIAGE}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_HOLES_TRIAGE}");
            return 2;
        }
    };

    let raw = match read_to_string_bounded(Path::new(&opts.holes_json)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.holes_json);
            return 1;
        }
    };

    let payload: HolesTriagePayload = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("E-HOLES-TRIAGE-JSON: invalid holes JSON: {err}");
            return 1;
        }
    };
    let holes = match payload {
        HolesTriagePayload::Direct(list) => list,
        HolesTriagePayload::Wrapped { holes } => holes,
    };

    let mut ranked = rank_holes_for_triage(&holes);
    if let Some(limit) = opts.top {
        ranked.truncate(limit);
    }

    if opts.json {
        return emit_json_envelope("holes-triage", true, &ranked, Vec::new());
    }

    let markdown = render_triage_markdown(&ranked, opts.top);
    print_preserving_newline(&markdown);
    0
}

fn parse_sync_upstream_args(args: &[String]) -> Result<ParseOutcome<SyncUpstreamArgs>, String> {
    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
    }

    let mut manifest_json: Option<String> = None;
    let mut out_lock: Option<String> = None;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--out-lock" => {
                if i + 1 >= args.len() {
                    return Err(String::from(
                        "E-SYNC-UPSTREAM-ARGS: --out-lock requires a file path",
                    ));
                }
                out_lock = Some(args[i + 1].clone());
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("E-SYNC-UPSTREAM-ARGS: unknown option `{other}`"));
            }
            positional => {
                if manifest_json.is_some() {
                    return Err(format!(
                        "E-SYNC-UPSTREAM-ARGS: unexpected positional argument `{positional}`"
                    ));
                }
                manifest_json = Some(positional.to_owned());
                i += 1;
            }
        }
    }

    let Some(manifest_json) = manifest_json else {
        return Err(String::from(
            "E-SYNC-UPSTREAM-ARGS: missing <sync_manifest_json>",
        ));
    };

    Ok(ParseOutcome::Parsed(SyncUpstreamArgs {
        manifest_json,
        out_lock,
        json,
    }))
}

/// `giftc sync-upstream <sync_manifest_json> [--out-lock <gift-lift.lock.json>] [--json]`
pub fn cmd_sync_upstream(args: &[String]) -> i32 {
    let opts = match parse_sync_upstream_args(args) {
        Ok(ParseOutcome::Help) => {
            println!("{USAGE_SYNC_UPSTREAM}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(parsed)) => parsed,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{USAGE_SYNC_UPSTREAM}");
            return 2;
        }
    };

    let raw = match read_to_string_bounded(Path::new(&opts.manifest_json)) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("E-IO-READ: failed to read `{}`: {err}", opts.manifest_json);
            return 1;
        }
    };

    let manifest: SyncUpstreamManifest = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("E-SYNC-UPSTREAM-JSON: invalid sync manifest JSON: {err}");
            return 1;
        }
    };

    let report = sync_upstream_lockfile(
        &manifest.lockfile,
        &manifest.upstream_commit,
        &manifest.human_symbols,
        &manifest.upstream_symbols,
    );

    if let Some(out_lock_path) = opts.out_lock.as_deref() {
        let out_path = Path::new(out_lock_path);
        if let Ok(meta) = fs::symlink_metadata(out_path) {
            if meta.file_type().is_symlink() {
                eprintln!(
                    "E-SYNC-UPSTREAM-PATH: refusing to overwrite symlink `{}`",
                    out_path.display()
                );
                return 1;
            }
        }
        let lock_json = match report.updated_lockfile.to_canonical_json() {
            Ok(rendered) => rendered,
            Err(err) => {
                eprintln!("{err}");
                return 1;
            }
        };
        if let Err(err) = fs::write(out_path, lock_json) {
            eprintln!(
                "E-IO-WRITE: failed to write `{}`: {err}",
                out_path.display()
            );
            return 1;
        }
    }

    if opts.json {
        let ok = report.conflict_count == 0;
        let diags = if ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                "E-SYNC-UPSTREAM-CONFLICT",
                "error",
                format!("{} upstream merge conflict(s) detected", report.conflict_count),
            )]
        };
        let json_status = emit_json_envelope("sync-upstream", ok, &report, diags);
        if json_status != GiftExitCode::Ok.as_i32() {
            return json_status;
        }
    } else {
        let markdown = render_sync_markdown(&report);
        print_preserving_newline(&markdown);
    }

    if report.conflict_count == 0 { GiftExitCode::Ok.as_i32() } else { GiftExitCode::Failure.as_i32() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::p1_bidirectional_sourcemap::SpanMapping;
    use gift_v1_frontend::p1_smtlib2_solver_bridge::{SmtLogic, SourceVarBinding};

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn fresh_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gift_interop_lifter_cmds_{}_{}",
            std::process::id(),
            label
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn help_flags_return_zero_on_all_commands() {
        assert_eq!(cmd_lift_repo(&s(&["-h"])), 0);
        assert_eq!(cmd_lift_repo(&s(&["--help"])), 0);
        assert_eq!(cmd_compare_repo(&s(&["-h"])), 0);
        assert_eq!(cmd_compare_repo(&s(&["--help"])), 0);
        assert_eq!(cmd_remap_trace(&s(&["-h"])), 0);
        assert_eq!(cmd_remap_trace(&s(&["--help"])), 0);
        assert_eq!(cmd_smt_check(&s(&["-h"])), 0);
        assert_eq!(cmd_smt_check(&s(&["--help"])), 0);
    }

    #[test]
    fn parse_lift_repo_args_valid_and_errors() {
        assert_eq!(
            parse_lift_repo_args(&s(&["./repo", "--out", "./out", "--json"])),
            Ok(ParseOutcome::Parsed(LiftRepoArgs {
                repo_dir: String::from("./repo"),
                out_dir: Some(String::from("./out")),
                json: true,
            }))
        );
        assert!(parse_lift_repo_args(&s(&[])).is_err());
        assert!(parse_lift_repo_args(&s(&["./repo", "--out"])).is_err());
        assert!(parse_lift_repo_args(&s(&["./repo", "--bogus"])).is_err());
        assert!(parse_lift_repo_args(&s(&["./repo", "./extra"])).is_err());
        assert_eq!(cmd_lift_repo(&s(&[])), 2);
        assert_eq!(cmd_lift_repo(&s(&["./repo", "--out"])), 2);
    }

    #[test]
    fn parse_compare_repo_args_valid_and_errors() {
        assert_eq!(
            parse_compare_repo_args(&s(&["corpus.json", "--json"])),
            Ok(ParseOutcome::Parsed(CompareRepoArgs {
                corpus_json: String::from("corpus.json"),
                json: true,
            }))
        );
        assert!(parse_compare_repo_args(&s(&[])).is_err());
        assert!(parse_compare_repo_args(&s(&["--unknown"])).is_err());
        assert!(parse_compare_repo_args(&s(&["a.json", "b.json"])).is_err());
        assert_eq!(cmd_compare_repo(&s(&[])), 2);
        assert_eq!(cmd_compare_repo(&s(&["--unknown"])), 2);
    }

    #[test]
    fn parse_remap_trace_args_valid_and_errors() {
        assert_eq!(
            parse_remap_trace_args(&s(&["--map", "s.json", "--flamegraph", "perf.folded"])),
            Ok(ParseOutcome::Parsed(RemapTraceArgs {
                map_path: String::from("s.json"),
                flamegraph: true,
                trace_file: String::from("perf.folded"),
            }))
        );
        assert!(parse_remap_trace_args(&s(&[])).is_err());
        assert!(parse_remap_trace_args(&s(&["--map"])).is_err());
        assert!(parse_remap_trace_args(&s(&["--map", "s.json"])).is_err());
        assert!(parse_remap_trace_args(&s(&["trace.txt"])).is_err());
        assert_eq!(cmd_remap_trace(&s(&["trace.txt"])), 2);
        assert_eq!(cmd_remap_trace(&s(&["--map", "s.json"])), 2);
    }

    #[test]
    fn parse_smt_check_args_valid_and_errors() {
        assert_eq!(
            parse_smt_check_args(&s(&[
                "--query",
                "q.json",
                "--backend",
                "cvc5",
                "--response",
                "out.txt",
            ])),
            Ok(ParseOutcome::Parsed(SmtCheckArgs {
                query_path: String::from("q.json"),
                backend: SolverBackend::Cvc5,
                response_path: Some(String::from("out.txt")),
                json: false,
            }))
        );
        assert_eq!(
            parse_smt_check_args(&s(&["--query", "q.json", "--backend", "alt-ergo"])),
            Ok(ParseOutcome::Parsed(SmtCheckArgs {
                query_path: String::from("q.json"),
                backend: SolverBackend::AltErgo,
                response_path: None,
                json: false,
            }))
        );
        assert!(parse_smt_check_args(&s(&[])).is_err());
        assert!(parse_smt_check_args(&s(&["--query", "q.json", "--backend", "yices"])).is_err());
        assert!(parse_smt_check_args(&s(&["--query"])).is_err());
        assert!(parse_smt_check_args(&s(&["--query", "q.json", "--response"])).is_err());
        assert_eq!(cmd_smt_check(&s(&[])), 2);
        assert_eq!(
            cmd_smt_check(&s(&["--query", "q.json", "--backend", "invalid"])),
            2
        );
    }

    #[test]
    fn missing_files_return_exit_code_one() {
        assert_eq!(
            cmd_lift_repo(&s(&["/nonexistent_gift_world_apex_repo_dir"])),
            1
        );
        assert_eq!(
            cmd_compare_repo(&s(&["/nonexistent_gift_world_apex_corpus.json"])),
            1
        );
        assert_eq!(
            cmd_remap_trace(&s(&[
                "--map",
                "/nonexistent_gift_world_apex_map.json",
                "/nonexistent_gift_world_apex_trace.txt",
            ])),
            1
        );
        assert_eq!(
            cmd_smt_check(&s(&["--query", "/nonexistent_gift_world_apex_query.json"])),
            1
        );
    }

    #[test]
    fn cmd_lift_repo_scans_and_lifts_zone_a_and_b_only() {
        let dir = fresh_temp_dir("lift_repo");
        let repo_dir = dir.join("repo");
        let out_dir = dir.join("lifted");
        fs::create_dir_all(repo_dir.join("src")).expect("create src");

        fs::write(
            repo_dir.join("src/pure.rs"),
            "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n",
        )
        .expect("write pure.rs");
        fs::write(
            repo_dir.join("src/ffi.rs"),
            "pub unsafe fn raw_ptr(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n",
        )
        .expect("write ffi.rs");

        let rc = cmd_lift_repo(&s(&[
            repo_dir.to_str().expect("repo path"),
            "--out",
            out_dir.to_str().expect("out path"),
            "--json",
        ]));
        assert_eq!(rc, 0);
        assert!(out_dir.join("src/pure.gift").exists());
        assert!(!out_dir.join("src/ffi.gift").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_compare_repo_exit_codes_match_verdict() {
        let dir = fresh_temp_dir("compare_repo");
        let pass_file = dir.join("pass.json");
        let fail_file = dir.join("fail.json");

        let pass_json = r#"{
            "project_name": "raft_core",
            "cases": [
                {
                    "case_id": "c1",
                    "domain": "raft",
                    "input_summary": "vote",
                    "legacy_output": "granted",
                    "gift_rust0_output": "granted",
                    "legacy_panicked_or_errored": false,
                    "gift_rejected_statically": false,
                    "defect_caught": null
                }
            ],
            "metrics": {
                "legacy_loc": 100,
                "gift_loc": 60,
                "legacy_tokens": 500,
                "gift_tokens": 300,
                "legacy_branches": 20,
                "gift_branches": 12
            }
        }"#;
        fs::write(&pass_file, pass_json).expect("write pass.json");

        let fail_json = r#"{
            "project_name": "raft_core",
            "cases": [
                {
                    "case_id": "c_div",
                    "domain": "raft",
                    "input_summary": "vote",
                    "legacy_output": "granted",
                    "gift_rust0_output": "denied",
                    "legacy_panicked_or_errored": false,
                    "gift_rejected_statically": false,
                    "defect_caught": null
                }
            ],
            "metrics": {
                "legacy_loc": 100,
                "gift_loc": 60,
                "legacy_tokens": 500,
                "gift_tokens": 300,
                "legacy_branches": 20,
                "gift_branches": 12
            }
        }"#;
        fs::write(&fail_file, fail_json).expect("write fail.json");

        assert_eq!(
            cmd_compare_repo(&s(&[pass_file.to_str().expect("pass path")])),
            0
        );
        assert_eq!(
            cmd_compare_repo(&s(&[pass_file.to_str().expect("pass path"), "--json"])),
            0
        );
        assert_eq!(
            cmd_compare_repo(&s(&[fail_file.to_str().expect("fail path"), "--json"])),
            1
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_remap_trace_handles_backtrace_and_flamegraph() {
        let dir = fresh_temp_dir("remap_trace");
        let map_file = dir.join("map.json");
        let trace_file = dir.join("trace.txt");
        let flame_file = dir.join("flame.folded");

        let mut smap = BidirectionalSourceMap::new();
        smap.insert(SpanMapping {
            gift_file: String::from("raft.gift"),
            gift_line: 14,
            gift_col: 3,
            gift_symbol: String::from("on_vote"),
            rust_file: String::from("src/raft.rs"),
            rust_line: 42,
            rust_symbol: String::from("gift_on_vote"),
        });
        let map_json = smap.to_canonical_json().expect("serialize sourcemap");
        fs::write(&map_file, map_json).expect("write map.json");
        fs::write(
            &trace_file,
            "thread 'main' panicked at src/raft.rs:42:5:\n  0: gift_on_vote\n     at src/raft.rs:42:5\n",
        )
        .expect("write trace.txt");
        fs::write(&flame_file, "main;gift_on_vote 120\n").expect("write flame.folded");

        assert_eq!(
            cmd_remap_trace(&s(&[
                "--map",
                map_file.to_str().expect("map path"),
                trace_file.to_str().expect("trace path"),
            ])),
            0
        );
        assert_eq!(
            cmd_remap_trace(&s(&[
                "--map",
                map_file.to_str().expect("map path"),
                "--flamegraph",
                flame_file.to_str().expect("flame path"),
            ])),
            0
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_smt_check_emits_script_and_translates_response() {
        let dir = fresh_temp_dir("smt_check");
        let query_file = dir.join("query.json");
        let response_file = dir.join("response.txt");

        let spec = SmtQuerySpec {
            query_id: String::from("raft-term-monotonic"),
            logic: SmtLogic::QfLia,
            rlimit: 500_000,
            timeout_ms: 2_000,
            declarations: vec![(String::from("term_v0"), String::from("Int"))],
            assertions: vec![String::from("(< term_v0 0)")],
            source_bindings: vec![SourceVarBinding {
                smt_name: String::from("term_v0"),
                gift_var: String::from("current_term"),
                source_file: String::from("raft.gift"),
                source_line: 12,
            }],
        };
        let spec_json = serde_json::to_string_pretty(&spec).expect("serialize spec");
        fs::write(&query_file, spec_json).expect("write query.json");
        fs::write(
            &response_file,
            "sat\n(model\n  (define-fun term_v0 () Int (- 1))\n)\n",
        )
        .expect("write response.txt");

        assert_eq!(
            cmd_smt_check(&s(&[
                "--query",
                query_file.to_str().expect("query path"),
                "--backend",
                "z3",
            ])),
            0
        );
        assert_eq!(
            cmd_smt_check(&s(&[
                "--query",
                query_file.to_str().expect("query path"),
                "--response",
                response_file.to_str().expect("response path"),
            ])),
            0
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cmd_lift_repo_disambiguates_colliding_c_and_h_extensions() {
        let dir = fresh_temp_dir("lift_repo_collision");
        let repo_dir = dir.join("repo");
        let out_dir = dir.join("lifted");
        fs::create_dir_all(repo_dir.join("src")).expect("create src");

        fs::write(
            repo_dir.join("src/foo.c"),
            "int add_c(int a, int b) {\n    return a + b;\n}\n",
        )
        .expect("write foo.c");
        fs::write(
            repo_dir.join("src/foo.h"),
            "int add_h(int a, int b) {\n    return a + b;\n}\n",
        )
        .expect("write foo.h");

        let rc = cmd_lift_repo(&s(&[
            repo_dir.to_str().expect("repo path"),
            "--out",
            out_dir.to_str().expect("out path"),
            "--json",
        ]));
        assert_eq!(rc, 0);
        assert!(out_dir.join("src/foo_c.gift").exists());
        assert!(out_dir.join("src/foo_h.gift").exists());
        assert!(!out_dir.join("src/foo.gift").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn holes_triage_and_sync_upstream_help_and_arg_validation() {
        assert_eq!(cmd_holes_triage(&s(&["-h"])), 0);
        assert_eq!(cmd_holes_triage(&s(&["--help"])), 0);
        assert_eq!(cmd_sync_upstream(&s(&["-h"])), 0);
        assert_eq!(cmd_sync_upstream(&s(&["--help"])), 0);
        assert_eq!(cmd_holes_triage(&s(&[])), 2);
        assert_eq!(cmd_holes_triage(&s(&["holes.json", "--top", "0"])), 2);
        assert_eq!(cmd_sync_upstream(&s(&[])), 2);
        assert_eq!(cmd_sync_upstream(&s(&["m.json", "--out-lock"])), 2);
        assert_eq!(
            cmd_holes_triage(&s(&["/nonexistent_gift_holes_triage.json"])),
            1
        );
        assert_eq!(
            cmd_sync_upstream(&s(&["/nonexistent_gift_sync_manifest.json"])),
            1
        );
    }

    #[test]
    fn cmd_holes_triage_and_cmd_sync_upstream_end_to_end() {
        let dir = fresh_temp_dir("holes_triage_sync");
        let holes_file = dir.join("holes.json");
        let manifest_file = dir.join("sync_manifest.json");
        let out_lock_file = dir.join("gift-lift.lock.json");

        let holes_json = r#"[
            {
                "hole_id": "H-0000000000000001",
                "rel_path": "src/auth.rs",
                "symbol": "verify",
                "risk_tier": "Tier0Critical",
                "call_graph_fan_in": 40,
                "dynamic_coverage_heat": 100,
                "summary": "critical auth check"
            },
            {
                "hole_id": "H-0000000000000002",
                "rel_path": "src/log.rs",
                "symbol": "fmt",
                "risk_tier": "Tier2Diagnostic",
                "call_graph_fan_in": 5,
                "dynamic_coverage_heat": 10,
                "summary": "diagnostic formatting"
            }
        ]"#;
        fs::write(&holes_file, holes_json).expect("write holes.json");

        assert_eq!(
            cmd_holes_triage(&s(&[
                holes_file.to_str().expect("holes path"),
                "--top",
                "1",
                "--json",
            ])),
            0
        );

        let manifest_json = r#"{
            "lockfile": {
                "schema": "gift-lift-lock-v1",
                "upstream_commit": "base001",
                "symbols": {
                    "src/core.rs::calc": {
                        "rel_path": "src/core.rs",
                        "symbol": "calc",
                        "upstream_ast_hash": "u1",
                        "base_gift_hash": "g1",
                        "resolved_holes": ["H-0000000000000001"]
                    }
                }
            },
            "upstream_commit": "head002",
            "human_symbols": {},
            "upstream_symbols": {
                "src/core.rs::calc": {
                    "rel_path": "src/core.rs",
                    "symbol": "calc",
                    "upstream_ast_hash": "u2",
                    "lifted_gift_hash": "g2"
                }
            }
        }"#;
        fs::write(&manifest_file, manifest_json).expect("write sync_manifest.json");

        assert_eq!(
            cmd_sync_upstream(&s(&[
                manifest_file.to_str().expect("manifest path"),
                "--out-lock",
                out_lock_file.to_str().expect("out lock path"),
                "--json",
            ])),
            0
        );
        assert!(out_lock_file.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
