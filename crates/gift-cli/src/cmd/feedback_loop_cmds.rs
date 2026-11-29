// SPDX-License-Identifier: MPL-2.0
//! @spec(CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
//!
//! Four-stage closed-loop engineering CLI subcommands for `giftc`:
//! - [`cmd_feedback_ingest`]: Ingest production feedback event JSON (`IncidentReplay`,
//!   `ShadowDivergence`, `ContractDrift`, `SloBreach`, `RollbackTrigger`) into a minimal
//!   reproducible `.gift` regression test, candidate `always`/`never` constraint patch,
//!   and `decide("INCIDENT-...")` human approval hole.
//! - [`cmd_spec_trace`]: Scan a `.gift` source file and emit the deterministic
//!   requirement -> declaration -> constraint -> `decide` hole traceability matrix.
//! - [`cmd_evidence_gate`]: Evaluate Zone A/B/C release evidence gates with optional
//!   `--zone-a-min <draft|guarded|dst|proven>` override and fail with exit code `1`
//!   when the gate does not pass.

#![forbid(unsafe_code)]

use gift_v1_frontend::diagnostic_catalog_ssot::{ERR_E_IO_PATH, ERR_E_IO_READ, ERR_E_IO_SYMLINK};

const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_CLI_USAGE: &str = "E-CLI-USAGE";
const ERR_E_IO_META: &str = "E-IO-META";
const ERR_E_IO_MKDIR: &str = "E-IO-MKDIR";
const ERR_E_IO_WRITE: &str = "E-IO-WRITE";

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};

use gift_cli::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use gift_v1_frontend::closed_loop_feedback::{
    ERR_FEEDBACK_INVALID_EVENT, EvidenceGatePolicy, EvidenceGateReport, EvidenceLevel,
    ExecutionZone, FeedbackEvent, FeedbackIngestReport, GateDecision, SpecTraceMatrix,
    build_spec_trace_matrix, evaluate_evidence_gate, ingest_feedback_event,
};
use serde::Serialize;

/// Maximum input file size permitted by closed-loop CLI readers (16 MiB).
const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

const USAGE_FEEDBACK_INGEST: &str =
    "Usage: giftc feedback-ingest <event.json> [--out-dir <dir>] [--json]";
const USAGE_SPEC_TRACE: &str = "Usage: giftc spec-trace <file.gift> [--json]";
const USAGE_EVIDENCE_GATE: &str = "Usage: giftc evidence-gate <file.gift> [--zone <a|b|c>] [--require-req <id>]... [--zone-a-min <draft|guarded|dst|proven>] [--proof-digest <hex>] [--verified-evidence <draft|guarded|dst|proven>] [--json]";

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParseOutcome<T> {
    Help,
    Parsed(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FeedbackIngestArgs {
    event_json_path: String,
    out_dir: Option<String>,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SpecTraceArgs {
    gift_file_path: String,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EvidenceGateArgs {
    gift_file_path: String,
    zone: ExecutionZone,
    required_reqs: BTreeSet<String>,
    zone_a_min: Option<EvidenceLevel>,
    proof_digest: Option<String>,
    verified_evidence: Option<EvidenceLevel>,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct FeedbackIngestCliOutput {
    #[serde(flatten)]
    report: FeedbackIngestReport,
    written_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct CliErrorPayload {
    input_path: Option<String>,
    error: String,
}

fn write_stdout_str(text: &str) -> Result<(), i32> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}").map_err(|_| GiftExitCode::UsageOrIo.as_i32())
}

fn write_stderr_str(text: &str) {
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "{text}");
}

/// Reads a UTF-8 file using `gift_cli::read_file_to_string_bounded` with an explicit byte limit.
fn read_bounded_utf8_with_limit(path: &Path, max_bytes: u64) -> Result<String, String> {
    gift_cli::read_file_to_string_bounded(path, max_bytes)
}

/// Rejects symbolic links using `fs::symlink_metadata` so outputs cannot escape via symlink.
fn reject_symlink_path(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{ERR_E_IO_SYMLINK}: refusing to traverse or overwrite symlink `{}`",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "{ERR_E_IO_META}: failed to inspect metadata for `{}`: {err}",
            path.display()
        )),
    }
}

/// Validates an output base directory against `..` traversal and symlinks along existing components.
fn validate_safe_out_dir(raw_dir: &str) -> Result<PathBuf, String> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "{ERR_E_IO_PATH}: `--out-dir` path must not be empty"
        ));
    }
    if trimmed.contains('\0') {
        return Err(format!("{ERR_E_IO_PATH}: `--out-dir` contains NUL byte"));
    }
    let dir_path = Path::new(trimmed);
    let mut cur = PathBuf::new();
    for comp in dir_path.components() {
        match comp {
            Component::ParentDir => {
                return Err(format!(
                    "{ERR_E_IO_PATH}: path traversal `..` in `--out-dir` (`{trimmed}`) is forbidden"
                ));
            }
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::Normal(_) => {
                cur.push(comp);
                reject_symlink_path(&cur)?;
            }
        }
    }
    Ok(dir_path.to_path_buf())
}

/// Validates a relative filename inside `base_dir` (rejects empty, `/`, `\`, `..`, and non-normal segments).
fn validate_safe_rel_filename(rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() {
        return Err(format!(
            "{ERR_E_IO_PATH}: empty relative output filename is not permitted"
        ));
    }
    if rel.contains('\\') || rel.starts_with('/') || rel.contains('\0') {
        return Err(format!(
            "{ERR_E_IO_PATH}: invalid relative output filename `{rel}`"
        ));
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(format!(
            "{ERR_E_IO_PATH}: absolute relative output filename `{rel}` is not permitted"
        ));
    }
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) if !seg.is_empty() => has_normal = true,
            _ => {
                return Err(format!(
                    "{ERR_E_IO_PATH}: path traversal or non-normal segment in `{rel}` is forbidden"
                ));
            }
        }
    }
    if !has_normal {
        return Err(format!(
            "{ERR_E_IO_PATH}: invalid relative output filename `{rel}`"
        ));
    }
    Ok(path.to_path_buf())
}

/// Writes `content` to a validated relative path inside `base_dir`, refusing path traversal and symlinks.
fn write_safe_artifact(
    base_dir: &Path,
    rel_filename: &str,
    content: &str,
) -> Result<PathBuf, String> {
    let rel = validate_safe_rel_filename(rel_filename)?;
    reject_symlink_path(base_dir)?;
    let mut cur = base_dir.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        reject_symlink_path(&cur)?;
    }
    if let Some(parent) = cur.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "{ERR_E_IO_MKDIR}: failed to create output directory `{}`: {err}",
                parent.display()
            )
        })?;
        reject_symlink_path(parent)?;
    }
    reject_symlink_path(&cur)?;
    fs::write(&cur, content.as_bytes()).map_err(|err| {
        format!(
            "{ERR_E_IO_WRITE}: failed to write `{}`: {err}",
            cur.display()
        )
    })?;
    Ok(cur)
}

/// Converts an event identifier into a strictly safe ASCII filename stem.
fn sanitize_filename_stem(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "event".to_string()
    } else {
        trimmed.to_string()
    }
}

fn emit_json_envelope<T: Serialize>(
    command: &str,
    ok: bool,
    data: &T,
    diagnostics: Vec<CliDiagnosticEntry>,
    exit_code: GiftExitCode,
) -> i32 {
    let envelope = if ok {
        GiftCliJsonEnvelope::ok_json(command, data)
    } else {
        GiftCliJsonEnvelope::err_json(command, data, diagnostics)
    };
    match envelope.to_pretty_json() {
        Ok(rendered) => match write_stdout_str(&rendered) {
            Ok(()) => exit_code.as_i32(),
            Err(io_code) => io_code,
        },
        Err(err) => {
            write_stderr_str(&format!(
                "{ERR_E_CLI_JSON}: failed to serialize `{command}` envelope: {err}"
            ));
            GiftExitCode::UsageOrIo.as_i32()
        }
    }
}

fn args_request_json(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--json")
}

fn extract_diag_code(err: &str, fallback: &str) -> String {
    if let Some((prefix, _)) = err.split_once(':') {
        let trimmed = prefix.trim();
        if trimmed.starts_with("E-")
            && trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return trimmed.to_string();
        }
    }
    fallback.to_string()
}

fn emit_cli_error(
    command: &str,
    json: bool,
    input_path: Option<String>,
    default_code: &str,
    err: String,
    exit_code: GiftExitCode,
) -> i32 {
    if json {
        let code = extract_diag_code(&err, default_code);
        let payload = CliErrorPayload {
            input_path,
            error: err.clone(),
        };
        emit_json_envelope(
            command,
            false,
            &payload,
            vec![CliDiagnosticEntry::new(code, "error", err)],
            exit_code,
        )
    } else {
        write_stderr_str(&err);
        exit_code.as_i32()
    }
}

fn parse_feedback_ingest_args(args: &[String]) -> Result<ParseOutcome<FeedbackIngestArgs>, String> {
    if args.is_empty() {
        return Err(format!(
            "missing <event.json> argument\n{USAGE_FEEDBACK_INGEST}"
        ));
    }
    let mut event_json_path: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut json = false;
    let mut idx = 0usize;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--json" => {
                json = true;
                idx = idx.saturating_add(1);
            }
            "--out-dir" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!(
                        "missing value for `--out-dir`\n{USAGE_FEEDBACK_INGEST}"
                    ));
                };
                out_dir = Some(val.clone());
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--out-dir=") => {
                let val = other.trim_start_matches("--out-dir=");
                if val.is_empty() {
                    return Err(format!(
                        "missing value for `--out-dir`\n{USAGE_FEEDBACK_INGEST}"
                    ));
                }
                out_dir = Some(val.to_string());
                idx = idx.saturating_add(1);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`\n{USAGE_FEEDBACK_INGEST}"));
            }
            positional => {
                if event_json_path.is_some() {
                    return Err(format!(
                        "unexpected extra positional argument `{positional}`\n{USAGE_FEEDBACK_INGEST}"
                    ));
                }
                event_json_path = Some(positional.to_string());
                idx = idx.saturating_add(1);
            }
        }
    }

    let Some(path) = event_json_path else {
        return Err(format!(
            "missing <event.json> argument\n{USAGE_FEEDBACK_INGEST}"
        ));
    };

    Ok(ParseOutcome::Parsed(FeedbackIngestArgs {
        event_json_path: path,
        out_dir,
        json,
    }))
}

fn parse_spec_trace_args(args: &[String]) -> Result<ParseOutcome<SpecTraceArgs>, String> {
    if args.is_empty() {
        return Err(format!("missing <file.gift> argument\n{USAGE_SPEC_TRACE}"));
    }
    let mut gift_file_path: Option<String> = None;
    let mut json = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--json" => json = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`\n{USAGE_SPEC_TRACE}"));
            }
            positional => {
                if gift_file_path.is_some() {
                    return Err(format!(
                        "unexpected extra positional argument `{positional}`\n{USAGE_SPEC_TRACE}"
                    ));
                }
                gift_file_path = Some(positional.to_string());
            }
        }
    }

    let Some(path) = gift_file_path else {
        return Err(format!("missing <file.gift> argument\n{USAGE_SPEC_TRACE}"));
    };

    Ok(ParseOutcome::Parsed(SpecTraceArgs {
        gift_file_path: path,
        json,
    }))
}

fn parse_evidence_gate_args(args: &[String]) -> Result<ParseOutcome<EvidenceGateArgs>, String> {
    if args.is_empty() {
        return Err(format!(
            "missing <file.gift> argument\n{USAGE_EVIDENCE_GATE}"
        ));
    }
    let mut gift_file_path: Option<String> = None;
    let mut zone = ExecutionZone::ZoneA;
    let mut required_reqs: BTreeSet<String> = BTreeSet::new();
    let mut zone_a_min: Option<EvidenceLevel> = None;
    let mut proof_digest: Option<String> = None;
    let mut verified_evidence: Option<EvidenceLevel> = None;
    let mut json = false;
    let mut idx = 0usize;

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--json" => {
                json = true;
                idx = idx.saturating_add(1);
            }
            "--zone" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!("missing value for `--zone`\n{USAGE_EVIDENCE_GATE}"));
                };
                zone = ExecutionZone::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--zone=") => {
                let val = other.trim_start_matches("--zone=");
                zone = ExecutionZone::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                idx = idx.saturating_add(1);
            }
            "--require-req" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!(
                        "missing value for `--require-req`\n{USAGE_EVIDENCE_GATE}"
                    ));
                };
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "empty requirement ID for `--require-req`\n{USAGE_EVIDENCE_GATE}"
                    ));
                }
                required_reqs.insert(trimmed.to_string());
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--require-req=") => {
                let val = other.trim_start_matches("--require-req=").trim();
                if val.is_empty() {
                    return Err(format!(
                        "empty requirement ID for `--require-req`\n{USAGE_EVIDENCE_GATE}"
                    ));
                }
                required_reqs.insert(val.to_string());
                idx = idx.saturating_add(1);
            }
            "--zone-a-min" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!(
                        "missing value for `--zone-a-min`\n{USAGE_EVIDENCE_GATE}"
                    ));
                };
                let parsed = EvidenceLevel::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                zone_a_min = Some(parsed);
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--zone-a-min=") => {
                let val = other.trim_start_matches("--zone-a-min=");
                let parsed = EvidenceLevel::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                zone_a_min = Some(parsed);
                idx = idx.saturating_add(1);
            }
            "--proof-digest" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!(
                        "missing value for `--proof-digest`\n{USAGE_EVIDENCE_GATE}"
                    ));
                };
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "empty value for `--proof-digest`\n{USAGE_EVIDENCE_GATE}"
                    ));
                }
                proof_digest = Some(trimmed.to_string());
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--proof-digest=") => {
                let val = other.trim_start_matches("--proof-digest=").trim();
                if val.is_empty() {
                    return Err(format!(
                        "empty value for `--proof-digest`\n{USAGE_EVIDENCE_GATE}"
                    ));
                }
                proof_digest = Some(val.to_string());
                idx = idx.saturating_add(1);
            }
            "--verified-evidence" => {
                let Some(val) = args.get(idx.saturating_add(1)) else {
                    return Err(format!(
                        "missing value for `--verified-evidence`\n{USAGE_EVIDENCE_GATE}"
                    ));
                };
                let parsed = EvidenceLevel::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                verified_evidence = Some(parsed);
                idx = idx.saturating_add(2);
            }
            other if other.starts_with("--verified-evidence=") => {
                let val = other.trim_start_matches("--verified-evidence=");
                let parsed = EvidenceLevel::parse(val)
                    .map_err(|err| format!("{err}\n{USAGE_EVIDENCE_GATE}"))?;
                verified_evidence = Some(parsed);
                idx = idx.saturating_add(1);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`\n{USAGE_EVIDENCE_GATE}"));
            }
            positional => {
                if gift_file_path.is_some() {
                    return Err(format!(
                        "unexpected extra positional argument `{positional}`\n{USAGE_EVIDENCE_GATE}"
                    ));
                }
                gift_file_path = Some(positional.to_string());
                idx = idx.saturating_add(1);
            }
        }
    }

    let Some(path) = gift_file_path else {
        return Err(format!(
            "missing <file.gift> argument\n{USAGE_EVIDENCE_GATE}"
        ));
    };

    Ok(ParseOutcome::Parsed(EvidenceGateArgs {
        gift_file_path: path,
        zone,
        required_reqs,
        zone_a_min,
        proof_digest,
        verified_evidence,
        json,
    }))
}

fn format_feedback_ingest_text(output: &FeedbackIngestCliOutput) -> String {
    let report = &output.report;
    let mut lines = Vec::new();
    lines.push(format!(
        "feedback-ingest: event_id={} kind={} code={} required_evidence={}",
        report.event_id, report.kind, report.diagnostic_code, report.required_evidence_level
    ));
    lines.push(format!("approval_hole: {}", report.approval_hole));
    lines.push(format!("sha256: {}", report.sha256_fingerprint));
    if !output.written_files.is_empty() {
        lines.push(format!(
            "written_files: {}",
            output.written_files.join(", ")
        ));
    }
    lines.push("--- constraint_patch ---".to_string());
    lines.push(report.constraint_patch_gift.clone());
    lines.push("--- regression_test ---".to_string());
    lines.push(report.regression_test_gift.clone());
    lines.join("\n")
}

fn format_spec_trace_text(matrix: &SpecTraceMatrix) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "spec-trace: source={} achieved_evidence={} coverage={}bps ({}/{}) decls={} constraints={} open_holes={}",
        matrix.source_name,
        matrix.achieved_evidence,
        matrix.coverage.constraint_coverage_bps,
        matrix.coverage.covered_requirements,
        matrix.coverage.total_requirements,
        matrix.coverage.total_decls,
        matrix.coverage.total_constraints,
        matrix.coverage.total_open_holes
    ));
    for row in &matrix.rows {
        let decls: Vec<&str> = row.decl_names.iter().map(String::as_str).collect();
        let clines: Vec<String> = row.constraint_lines.iter().map(usize::to_string).collect();
        lines.push(format!(
            "  req={} covered={} evidence={} decls=[{}] constraint_lines=[{}] open_holes={}",
            row.requirement_id,
            row.covered,
            row.evidence_level,
            decls.join(","),
            clines.join(","),
            row.open_holes.len()
        ));
    }
    lines.push(format!("sha256: {}", matrix.matrix_sha256));
    lines.join("\n")
}

fn format_gate_decision(decision: GateDecision) -> &'static str {
    match decision {
        GateDecision::Allow => "allow",
        GateDecision::Block => "block",
        GateDecision::RollbackRecommended => "rollback_recommended",
    }
}

fn format_evidence_gate_text(report: &EvidenceGateReport) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "evidence-gate: source={} zone={} decision={} passed={} achieved={} required={} coverage={}bps open_holes={} incident_holes={}",
        report.source_name,
        report.zone,
        format_gate_decision(report.decision),
        report.passed,
        report.achieved_evidence,
        report.required_evidence,
        report.coverage_bps,
        report.open_hole_count,
        report.incident_hole_count
    ));
    for violation in &report.violations {
        lines.push(format!("  [{}] {}", violation.code, violation.message));
    }
    if report.rollback_advice.should_rollback {
        lines.push(format!(
            "rollback_advice: action={} reason={}",
            report.rollback_advice.target_action, report.rollback_advice.reason
        ));
    }
    lines.join("\n")
}

/// CLI handler for `giftc feedback-ingest <event.json> [--out-dir <dir>] [--json]`.
pub fn cmd_feedback_ingest(args: &[String]) -> i32 {
    let want_json = args_request_json(args);
    let parsed = match parse_feedback_ingest_args(args) {
        Ok(ParseOutcome::Help) => {
            return match write_stdout_str(USAGE_FEEDBACK_INGEST) {
                Ok(()) => GiftExitCode::Ok.as_i32(),
                Err(code) => code,
            };
        }
        Ok(ParseOutcome::Parsed(v)) => v,
        Err(err) => {
            return emit_cli_error(
                "feedback-ingest",
                want_json,
                None,
                ERR_E_CLI_USAGE,
                format!("error: {err}"),
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let raw_json = match read_bounded_utf8_with_limit(
        Path::new(&parsed.event_json_path),
        MAX_INPUT_BYTES as u64,
    ) {
        Ok(content) => content,
        Err(err) => {
            return emit_cli_error(
                "feedback-ingest",
                parsed.json,
                Some(parsed.event_json_path),
                ERR_E_IO_READ,
                err,
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let event = match FeedbackEvent::from_json(&raw_json) {
        Ok(ev) => ev,
        Err(err) => {
            return emit_cli_error(
                "feedback-ingest",
                parsed.json,
                Some(parsed.event_json_path),
                ERR_FEEDBACK_INVALID_EVENT,
                err,
                GiftExitCode::Failure,
            );
        }
    };

    let report = match ingest_feedback_event(&event) {
        Ok(rep) => rep,
        Err(err) => {
            return emit_cli_error(
                "feedback-ingest",
                parsed.json,
                Some(parsed.event_json_path),
                ERR_FEEDBACK_INVALID_EVENT,
                err,
                GiftExitCode::Failure,
            );
        }
    };

    let mut written_files = Vec::new();
    if let Some(ref out_dir_raw) = parsed.out_dir {
        let base_dir = match validate_safe_out_dir(out_dir_raw) {
            Ok(dir) => dir,
            Err(err) => {
                return emit_cli_error(
                    "feedback-ingest",
                    parsed.json,
                    Some(out_dir_raw.clone()),
                    ERR_E_IO_PATH,
                    err,
                    GiftExitCode::UsageOrIo,
                );
            }
        };
        let stem = sanitize_filename_stem(&report.event_id);
        let regression_rel = format!("{stem}_regression.gift");
        let patch_rel = format!("{stem}_constraint.patch.gift");

        match write_safe_artifact(&base_dir, &regression_rel, &report.regression_test_gift) {
            Ok(path) => written_files.push(path.display().to_string()),
            Err(err) => {
                return emit_cli_error(
                    "feedback-ingest",
                    parsed.json,
                    Some(out_dir_raw.clone()),
                    ERR_E_IO_WRITE,
                    err,
                    GiftExitCode::UsageOrIo,
                );
            }
        }
        match write_safe_artifact(&base_dir, &patch_rel, &report.constraint_patch_gift) {
            Ok(path) => written_files.push(path.display().to_string()),
            Err(err) => {
                return emit_cli_error(
                    "feedback-ingest",
                    parsed.json,
                    Some(out_dir_raw.clone()),
                    ERR_E_IO_WRITE,
                    err,
                    GiftExitCode::UsageOrIo,
                );
            }
        }
    }

    let output = FeedbackIngestCliOutput {
        report,
        written_files,
    };

    if parsed.json {
        emit_json_envelope(
            "feedback-ingest",
            true,
            &output,
            Vec::new(),
            GiftExitCode::Ok,
        )
    } else {
        let text = format_feedback_ingest_text(&output);
        match write_stdout_str(&text) {
            Ok(()) => GiftExitCode::Ok.as_i32(),
            Err(code) => code,
        }
    }
}

/// CLI handler for `giftc spec-trace <file.gift> [--json]`.
pub fn cmd_spec_trace(args: &[String]) -> i32 {
    let want_json = args_request_json(args);
    let parsed = match parse_spec_trace_args(args) {
        Ok(ParseOutcome::Help) => {
            return match write_stdout_str(USAGE_SPEC_TRACE) {
                Ok(()) => GiftExitCode::Ok.as_i32(),
                Err(code) => code,
            };
        }
        Ok(ParseOutcome::Parsed(v)) => v,
        Err(err) => {
            return emit_cli_error(
                "spec-trace",
                want_json,
                None,
                ERR_E_CLI_USAGE,
                format!("error: {err}"),
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let source = match read_bounded_utf8_with_limit(
        Path::new(&parsed.gift_file_path),
        MAX_INPUT_BYTES as u64,
    ) {
        Ok(content) => content,
        Err(err) => {
            return emit_cli_error(
                "spec-trace",
                parsed.json,
                Some(parsed.gift_file_path),
                ERR_E_IO_READ,
                err,
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let matrix = build_spec_trace_matrix(&parsed.gift_file_path, &source);

    if parsed.json {
        emit_json_envelope("spec-trace", true, &matrix, Vec::new(), GiftExitCode::Ok)
    } else {
        let text = format_spec_trace_text(&matrix);
        match write_stdout_str(&text) {
            Ok(()) => GiftExitCode::Ok.as_i32(),
            Err(code) => code,
        }
    }
}

/// CLI handler for `giftc evidence-gate <file.gift> [--zone <a|b|c>] [--require-req <id>]... [--zone-a-min <draft|guarded|dst|proven>] [--proof-digest <hex>] [--json]`.
pub fn cmd_evidence_gate(args: &[String]) -> i32 {
    let want_json = args_request_json(args);
    let parsed = match parse_evidence_gate_args(args) {
        Ok(ParseOutcome::Help) => {
            return match write_stdout_str(USAGE_EVIDENCE_GATE) {
                Ok(()) => GiftExitCode::Ok.as_i32(),
                Err(code) => code,
            };
        }
        Ok(ParseOutcome::Parsed(v)) => v,
        Err(err) => {
            return emit_cli_error(
                "evidence-gate",
                want_json,
                None,
                ERR_E_CLI_USAGE,
                format!("error: {err}"),
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let source = match read_bounded_utf8_with_limit(
        Path::new(&parsed.gift_file_path),
        MAX_INPUT_BYTES as u64,
    ) {
        Ok(content) => content,
        Err(err) => {
            return emit_cli_error(
                "evidence-gate",
                parsed.json,
                Some(parsed.gift_file_path),
                ERR_E_IO_READ,
                err,
                GiftExitCode::UsageOrIo,
            );
        }
    };

    let matrix = build_spec_trace_matrix(&parsed.gift_file_path, &source);
    let mut policy = EvidenceGatePolicy::for_zone(parsed.zone);
    if let Some(level) = parsed.zone_a_min {
        policy.min_evidence = level;
    }
    for req_id in parsed.required_reqs {
        policy.required_requirement_ids.insert(req_id);
    }
    policy.proof_certificate_digest = parsed.proof_digest;
    policy.verified_evidence = parsed.verified_evidence;

    let report = evaluate_evidence_gate(&matrix, &policy);
    let exit_code = if report.passed {
        GiftExitCode::Ok
    } else {
        GiftExitCode::Failure
    };

    if parsed.json {
        let diagnostics: Vec<CliDiagnosticEntry> = report
            .violations
            .iter()
            .map(|v| CliDiagnosticEntry::new(v.code.clone(), "error", v.message.clone()))
            .collect();
        emit_json_envelope(
            "evidence-gate",
            report.passed,
            &report,
            diagnostics,
            exit_code,
        )
    } else {
        let text = format_evidence_gate_text(&report);
        match write_stdout_str(&text) {
            Ok(()) => exit_code.as_i32(),
            Err(code) => code,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> String {
        text.to_string()
    }

    #[test]
    fn parse_feedback_ingest_flags_and_help() {
        let help = parse_feedback_ingest_args(&[s("--help")]);
        assert_eq!(help, Ok(ParseOutcome::Help));

        let parsed = parse_feedback_ingest_args(&[
            s("event.json"),
            s("--out-dir"),
            s("out_loop"),
            s("--json"),
        ]);
        assert_eq!(
            parsed,
            Ok(ParseOutcome::Parsed(FeedbackIngestArgs {
                event_json_path: s("event.json"),
                out_dir: Some(s("out_loop")),
                json: true,
            }))
        );
    }

    #[test]
    fn parse_evidence_gate_zone_require_req_and_min_levels() {
        let parsed = parse_evidence_gate_args(&[
            s("ledger.gift"),
            s("--zone"),
            s("b"),
            s("--require-req"),
            s("REQ-01"),
            s("--require-req=REQ-02"),
            s("--zone-a-min"),
            s("dst"),
            s("--proof-digest"),
            s("gfc1:0123456789abcdef"),
            s("--json"),
        ]);
        let mut expected_reqs = BTreeSet::new();
        expected_reqs.insert(s("REQ-01"));
        expected_reqs.insert(s("REQ-02"));
        assert_eq!(
            parsed,
            Ok(ParseOutcome::Parsed(EvidenceGateArgs {
                gift_file_path: s("ledger.gift"),
                zone: ExecutionZone::ZoneB,
                required_reqs: expected_reqs,
                zone_a_min: Some(EvidenceLevel::Dst),
                proof_digest: Some(s("gfc1:0123456789abcdef")),
                verified_evidence: None,
                json: true,
            }))
        );

        let invalid_tier =
            parse_evidence_gate_args(&[s("ledger.gift"), s("--zone-a-min"), s("unknown_tier")]);
        assert!(invalid_tier.is_err());

        let invalid_zone = parse_evidence_gate_args(&[s("ledger.gift"), s("--zone"), s("z")]);
        assert!(invalid_zone.is_err());
    }

    #[test]
    fn reject_path_traversal_in_out_dir_and_rel_filename() {
        assert!(validate_safe_out_dir("../escape").is_err());
        assert!(validate_safe_out_dir("safe/../escape").is_err());
        assert!(validate_safe_rel_filename("../bad.gift").is_err());
        assert!(validate_safe_rel_filename("/abs/bad.gift").is_err());
        assert!(validate_safe_rel_filename("bad\\name.gift").is_err());
        assert!(validate_safe_rel_filename("inc_001_regression.gift").is_ok());
    }

    #[test]
    fn sanitize_filename_stem_produces_safe_ascii() {
        assert_eq!(sanitize_filename_stem("2026-0042"), "2026-0042");
        assert_eq!(sanitize_filename_stem("../INC/01"), "inc_01");
        assert_eq!(sanitize_filename_stem("///"), "event");
    }
}
