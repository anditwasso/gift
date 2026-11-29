// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-OVERVIEW-EN)
// @spec(SPEC-INDEX-00)
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
// @spec(SPEC-M5)

//! `gift-cli`: Unified `giftc` compiler, VM runner, Rust-0 builder, Wall 2 `GFC1`
//! proof verifier, and 11-crate workspace `doctor` self-verification library (0.1.0).

extern crate self as gift_cli;

use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_IO_PATH, ERR_E_IO_READ, ERR_E_IO_SYMLINK, ERR_E_VER_WALL2_REJECTED,
};

const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_FMT_DIFF: &str = "E-FMT-DIFF";
const ERR_E_GFC1_PARSE: &str = "E-GFC1-PARSE";
const ERR_E_GFC1_VERIFY: &str = "E-GFC1-VERIFY";
const ERR_E_IO_LIMIT: &str = "E-IO-LIMIT";
const ERR_E_IO_META: &str = "E-IO-META";
const ERR_E_IO_MKDIR: &str = "E-IO-MKDIR";
const ERR_E_IO_OPEN: &str = "E-IO-OPEN";
const ERR_E_IO_UTF8: &str = "E-IO-UTF8";
const ERR_E_IO_WRITE: &str = "E-IO-WRITE";
const ERR_E_MIG_LEGACY_SURFACE_REMOVED: &str = "E-MIG-LEGACY-SURFACE-REMOVED";
const ERR_E_TOML_SYNTAX: &str = "E-TOML-SYNTAX";
const ERR_E_VER_INVARIANT_BROKEN: &str = "E-VER-INVARIANT-BROKEN";
const ERR_E_VM_FUEL: &str = "E-VM-FUEL";
const ERR_E_VM_NON_INT: &str = "E-VM-NON-INT";
const ERR_E_VM_OUTCOME_FAIL: &str = "E-VM-OUTCOME-FAIL";

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
const MANIFEST_GIFT_TOML: &str = "gift.toml";

// Retained for Check 29 (`unused_ws_deps=0`): `gift-cli` is the sole workspace consumer.

/// Validates TOML document syntax using `toml::Value`.
pub fn validate_toml_syntax(src: &str) -> Result<(), String> {
    toml::from_str::<toml::Value>(src)
        .map(|_| ())
        .map_err(|e| format!("{ERR_E_TOML_SYNTAX}: {e}"))
}

#[path = "tools/llm_compact_diag.rs"]
pub mod llm_compact_diag;
#[path = "lsp/server/mod.rs"]
pub mod server;
pub use server as lsp_v1_server;
#[path = "docs/docs_publisher.rs"]
pub mod docs_publisher;
#[path = "cmd/ecosystem_ops_cmds.rs"]
pub mod ecosystem_ops_cmds;
#[path = "cmd/interop_lifter_cmds.rs"]
pub mod interop_lifter_cmds;
#[path = "tools/ops_repro.rs"]
pub mod ops_repro;
#[path = "ssot/ssot_sync.rs"]
pub mod ssot_sync;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use gift_codec::{
    CodecLimits, WireSchema, WireVal, decode_gfcbor1, encode_gfcbor1, validate_evolution,
};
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
pub const GIFTC_VERSION: &str = "giftc 0.1.0";

/// Default weighted fuel budget for `giftc run`.
pub const DEFAULT_FUEL: u64 = 100_000;

/// Maximum single file size (16 MiB) permitted during bounded reads to prevent OOM.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Maximum input source or certificate size (alias for `MAX_FILE_BYTES`).
pub const MAX_INPUT_BYTES: usize = MAX_FILE_BYTES;

pub use cli_envelope::DiagnosticSpan;

/// Single diagnostic entry emitted by `cmd_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckDiagnostic {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<DiagnosticSpan>,
}

/// Converts a frontend [`gift_v1_frontend::Span`] into a CLI [`DiagnosticSpan`],
/// guaranteeing exact byte offsets and 1-based `(line, col)` coordinates in `src`.
fn diagnostic_span_from_frontend(
    file_label: &str,
    src: &str,
    span: gift_v1_frontend::Span,
) -> DiagnosticSpan {
    if span.end > span.start {
        return DiagnosticSpan::from_byte_range(file_label, src, span.start, span.end);
    }
    if span.line > 0 && span.col > 0 {
        let mut line_start_byte: usize = 0;
        for (idx, raw_line) in src.split_inclusive('\n').enumerate() {
            if idx + 1 == span.line {
                let trimmed = raw_line.trim_end_matches(['\r', '\n']);
                let mut rel_start = trimmed.len();
                let mut seen_chars: usize = 0;
                for (byte_pos, _) in trimmed.char_indices() {
                    seen_chars += 1;
                    if seen_chars == span.col {
                        rel_start = byte_pos;
                        break;
                    }
                }
                let rel_end = trimmed.trim_end().len().max(rel_start);
                return DiagnosticSpan::new(
                    file_label,
                    line_start_byte + rel_start,
                    line_start_byte + rel_end,
                    span.line,
                    span.col,
                );
            }
            line_start_byte += raw_line.len();
        }
        return DiagnosticSpan::new(file_label, 0, 0, span.line, span.col);
    }
    DiagnosticSpan::from_byte_range(file_label, src, 0, 0)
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

/// Aggregated 11-crate workspace self-verification report emitted by `cmd_doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub version: String,
    pub overall_healthy: bool,
    pub passed_count: usize,
    pub total_count: usize,
    pub checks: Vec<DoctorCheck>,
}

/// Reads raw bytes from `path` with a strict `max_bytes` upper bound.
///
/// Uses `File::open` followed by `file.metadata().len()` pre-check on the open descriptor
/// and `.take(max_bytes.saturating_add(1))` to prevent both path-based TOCTOU races and
/// oversized-file OOM bombs.
pub fn read_file_bytes_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|err| {
        format!(
            "{ERR_E_IO_OPEN}: failed to open `{}`: {err}",
            path.display()
        )
    })?;
    let meta = file.metadata().map_err(|err| {
        format!(
            "{ERR_E_IO_META}: failed to inspect metadata for `{}`: {err}",
            path.display()
        )
    })?;
    if meta.len() > max_bytes {
        return Err(format!(
            "{ERR_E_IO_LIMIT}: `{}` exceeds maximum allowed size of {} bytes (reported {} bytes)",
            path.display(),
            max_bytes,
            meta.len()
        ));
    }
    let initial_cap = usize::try_from(meta.len()).unwrap_or(0).min(64 * 1024);
    let mut bytes = Vec::with_capacity(initial_cap);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|err| {
            format!(
                "{ERR_E_IO_READ}: failed to read `{}`: {err}",
                path.display()
            )
        })?;
    if (bytes.len() as u64) > max_bytes {
        return Err(format!(
            "{ERR_E_IO_LIMIT}: `{}` exceeds maximum allowed size of {} bytes",
            path.display(),
            max_bytes
        ));
    }
    Ok(bytes)
}

/// Reads a UTF-8 file from `path` with a strict `max_bytes` upper bound.
pub fn read_file_to_string_bounded(path: &Path, max_bytes: u64) -> Result<String, String> {
    let bytes = read_file_bytes_bounded(path, max_bytes)?;
    String::from_utf8(bytes).map_err(|err| {
        format!(
            "{ERR_E_IO_UTF8}: `{}` is not valid UTF-8: {err}",
            path.display()
        )
    })
}

/// Reads a UTF-8 file with a strict `MAX_FILE_BYTES` bound.
fn read_bounded_utf8(path: &Path) -> Result<String, String> {
    read_file_to_string_bounded(path, MAX_FILE_BYTES as u64)
}

/// Validates a dynamic relative output path (rejects empty paths, `..`, absolute paths, and backslashes).
fn validate_safe_rel_output_path(rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() {
        return Err(format!(
            "{ERR_E_IO_PATH}: empty relative output path is not permitted"
        ));
    }
    if rel.contains('\\') || rel.starts_with('/') {
        return Err(format!(
            "{ERR_E_IO_PATH}: absolute or backslash output path `{rel}` is not permitted"
        ));
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(format!(
            "{ERR_E_IO_PATH}: absolute output path `{rel}` is not permitted"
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
            "{ERR_E_IO_PATH}: invalid relative output path `{rel}`"
        ));
    }
    Ok(path.to_path_buf())
}

/// Rejects overwriting or traversing a symbolic link using `fs::symlink_metadata`.
fn reject_symlink_target(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{ERR_E_IO_SYMLINK}: refusing to overwrite symlink `{}`",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "{ERR_E_IO_META}: failed to inspect metadata for `{}`: {err}",
            path.display()
        )),
    }
}

/// Writes `content` to a validated relative path inside `base_dir`, refusing path traversal and symlinks.
fn write_safe_output_file(
    base_dir: &Path,
    rel_path: &str,
    content: impl AsRef<[u8]>,
) -> Result<PathBuf, String> {
    let rel = validate_safe_rel_output_path(rel_path)?;
    reject_symlink_target(base_dir)?;
    let mut cur = base_dir.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        reject_symlink_target(&cur)?;
    }
    if let Some(parent) = cur.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "{ERR_E_IO_MKDIR}: failed to create output directory `{}`: {err}",
                parent.display()
            )
        })?;
    }
    fs::write(&cur, content).map_err(|err| {
        format!(
            "{ERR_E_IO_WRITE}: failed to write `{}`: {err}",
            cur.display()
        )
    })?;
    Ok(cur)
}

/// Writes `content` to `path` after verifying `path` is not a symbolic link.
fn write_non_symlink_file(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    reject_symlink_target(path)?;
    fs::write(path, content).map_err(|err| {
        format!(
            "{ERR_E_IO_WRITE}: failed to write `{}`: {err}",
            path.display()
        )
    })
}

/// Formats a `CheckReport` as either pretty JSON or concise human-readable text.
fn format_check_report(report: &CheckReport, json: bool) -> Result<String, String> {
    if json {
        serde_json::to_string_pretty(report)
            .map_err(|err| format!("{ERR_E_CLI_JSON}: failed to serialize check report: {err}"))
    } else if report.ok {
        Ok(format!("OK: {} (0 diagnostics)", report.file))
    } else {
        let mut lines = Vec::with_capacity(report.diagnostics.len() + 1);
        lines.push(format!(
            "ERROR: {} ({} diagnostic(s))",
            report.file, report.diagnostic_count
        ));
        for diag in &report.diagnostics {
            if let Some(span) = &diag.span {
                lines.push(format!(
                    "  [{}] {} ({}:{}:{})",
                    diag.code, diag.message, span.file_id, span.line, span.col
                ));
            } else {
                lines.push(format!("  [{}] {}", diag.code, diag.message));
            }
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
    if out.is_empty() || out.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        out.insert_str(0, "gift_");
    }
    out
}

/// Surface syntax dialect of a Gift source file.
///
/// Classification is **single-token, zero-backtracking**: inspect only the first decisive top-level keyword.
/// `bind` / `always` / `keep` / `never` are shared across active pipelines and are not decisive;
/// `spec` / `design` / `effect` also appear on both sides, so skip them and keep scanning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// Compatible decision surface (`decide` / invariants).
    V24,
    /// P-1 canonical 22-keyword surface (`fn` / `type` / `port` / `unit` / `Entity` / `rule` / `record` / `enum`).
    Unified,
    /// Removed legacy surface (`module` / `let` / `use` / `var` / `handle` / `+?` / `-?` / `*?`).
    Legacy,
}

/// Classifies the source file surface. See [`Surface`] for rules; defaults to the compatible decision surface if undecidable.
pub fn detect_surface(src: &str) -> Surface {
    // Critical: operator classification must inspect **code** only. Mentioning `+?` in comments must not classify the file as legacy
    // (repository examples explicitly document this historical syntax in comments).
    let code_only: String = src
        .lines()
        .map(code_skeleton)
        .collect::<Vec<_>>()
        .join("\n");
    if code_only.contains("+?") || code_only.contains("-?") || code_only.contains("*?") {
        return Surface::Legacy;
    }
    for raw in src.lines() {
        let t = raw.trim_start();
        if t.is_empty() || t.starts_with("//") || t.starts_with('#') {
            continue;
        }
        let rest = t.strip_prefix("pub ").unwrap_or(t);
        let head: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        // Unified top-level record declarations are written `Name { field = ... }` / `Name = { ... }`:
        // the first decisive token is an **uppercase identifier** followed immediately by `{` or `=`. Top-level items in the compatible decision surface only start with
        // `unit`/`port`/`decide`/invariants/`bind`, so this rule has zero false positives.
        let after_head = rest.get(head.len()..).unwrap_or("").trim_start();
        if head.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && (after_head.starts_with('{') || after_head.starts_with('='))
        {
            return Surface::Unified;
        }
        match head.as_str() {
            "Entity" | "rule" | "record" | "enum" | "fn" | "type" | "port" | "unit" => {
                return Surface::Unified;
            }
            "decide" => return Surface::V24,
            "module" | "let" | "use" | "var" | "handle" => {
                return Surface::Legacy;
            }
            _ => {}
        }
    }
    Surface::V24
}

/// **Single** rejection point for the removed legacy surface.
///
/// Emits `E-MIG-LEGACY-SURFACE-REMOVED` rather than a generic syntax error so migrators get a deterministic diagnosis:
/// this is not a typo; legacy surface keywords/operators (`module` / `let` / `use` / `var` / `handle` / `+?` / `-?` / `*?`) have been removed.
fn legacy_surface_removed(file_label: &str, src: &str, json: bool) -> Result<String, String> {
    let report = CheckReport {
        ok: false,
        file: file_label.to_string(),
        diagnostic_count: 1,
        diagnostics: vec![CheckDiagnostic {
            code: ERR_E_MIG_LEGACY_SURFACE_REMOVED.to_string(),
            message: "legacy surface keywords/operators (module / let / use / var / handle / +? / -? / *?) were removed per ADR-068; migrate to the P-1 canonical 22-keyword surface (fn / type / port / unit / bind)"
                .to_string(),
            span: Some(DiagnosticSpan::from_byte_range(file_label, src, 0, 0)),
        }],
    };
    Err(format_check_report(&report, json)?)
}

fn compile_v24_structured(
    file_label: &str,
    src: &str,
) -> Result<gift_v1_frontend::unified_direct_lower::HirModule, Vec<CheckDiagnostic>> {
    let mut found: Vec<CheckDiagnostic> = Vec::new();
    let lex_out = gift_v1_frontend::unified_lexer::lex(src);
    for d in &lex_out.diagnostics {
        found.push(CheckDiagnostic {
            code: d.code.to_string(),
            message: d.message.clone(),
            span: Some(DiagnosticSpan::from_byte_range(
                file_label,
                src,
                d.span.start as usize,
                d.span.end as usize,
            )),
        });
    }
    let mut module = None;
    if found.is_empty() {
        let cst = gift_v1_frontend::unified_cst::parse(&lex_out.tokens);
        for d in &cst.diagnostics {
            found.push(CheckDiagnostic {
                code: d.code.to_string(),
                message: d.message.clone(),
                span: Some(DiagnosticSpan::from_byte_range(
                    file_label,
                    src,
                    d.span.start as usize,
                    d.span.end as usize,
                )),
            });
        }
        if found.is_empty() {
            let hir = gift_v1_frontend::unified_direct_lower::lower_program(&cst);
            for d in &hir.diagnostics {
                found.push(CheckDiagnostic {
                    code: d.code.to_string(),
                    message: d.message.clone(),
                    span: Some(DiagnosticSpan::from_byte_range(
                        file_label,
                        src,
                        d.span.start as usize,
                        d.span.end as usize,
                    )),
                });
            }
            if found.is_empty() {
                module = Some(hir);
            }
        }
    }
    match module {
        Some(m) => Ok(m),
        None => Err(found),
    }
}

/// Compiles source on the native pipeline (lex -> parse -> lower), returning rendered errors on any diagnostic.
///
/// Shared front-end for `check`, `build`, and `run`, ensuring all three emit **identical** diagnostics for the same file.
pub fn compile_v24(
    file_label: &str,
    src: &str,
) -> Result<gift_v1_frontend::unified_direct_lower::HirModule, String> {
    compile_v24_structured(file_label, src).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Checks source on the native pipeline: `v27_unified_lexer` -> `v27_unified_cst` -> `v27_unified_direct_lower`.
pub fn cmd_check_v24(path: &Path, json: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    check_v24_source(path, &src, json)
}

fn check_v24_source(path: &Path, src: &str, json: bool) -> Result<String, String> {
    let file_label = path.display().to_string();
    match compile_v24_structured(&file_label, src) {
        Ok(_) => {
            let report = CheckReport {
                ok: true,
                file: file_label,
                diagnostic_count: 0,
                diagnostics: Vec::new(),
            };
            format_check_report(&report, json)
        }
        Err(diagnostics) => {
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

/// Check entrypoint: dispatches to the active pipeline via [`detect_surface`]; legacy surface emits the single rejection code.
pub fn cmd_check(path: &Path, json: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    match detect_surface(&src) {
        Surface::Legacy => legacy_surface_removed(&path.display().to_string(), &src, json),
        Surface::Unified => check_unified_source(path, &src, json),
        Surface::V24 => check_v24_source(path, &src, json),
    }
}

/// Enforces unbypassable Wall 2 Rust-0 AST and static stack-frame verification before writing build artifacts.
fn verify_emitted_rust0_wall2(lib_rs: &str) -> Result<(), String> {
    gift_verifier::rust0_ast_verifier::verify_rust0_source(
        lib_rs,
        gift_verifier::rust0_ast_verifier::Rust0Config::default(),
    )
    .map(|_| ())
    .map_err(|violations| {
        let details = violations
            .into_iter()
            .map(|v| format!("[{}] ({}) {}", v.code, v.context, v.detail))
            .collect::<Vec<_>>()
            .join("; ");
        format!("{ERR_E_VER_WALL2_REJECTED}: emitted Rust-0 failed Wall 2 verification: {details}")
    })
}

/// Verifies the complete generated Rust crate/workspace source tree before it is written.
fn verify_emitted_rust0_tree(files: &BTreeMap<String, String>) -> Result<(), String> {
    let roots = files
        .keys()
        .filter(|path| {
            path.as_str() == "src/lib.rs"
                || path.as_str() == "src/main.rs"
                || path.ends_with("/src/lib.rs")
                || path.ends_with("/src/main.rs")
        })
        .cloned()
        .collect::<Vec<_>>();
    gift_verifier::rust0_ast_verifier::verify_rust0_crate_tree(
        files,
        &roots,
        gift_verifier::rust0_ast_verifier::Rust0Config::default(),
    )
    .map(|_| ())
    .map_err(|violations| {
        let details = violations
            .into_iter()
            .map(|violation| {
                format!(
                    "[{}] ({}) {}",
                    violation.code, violation.context, violation.detail
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        format!(
            "{ERR_E_VER_WALL2_REJECTED}: emitted Rust-0 source tree failed Wall 2 verification: {details}"
        )
    })
}

/// Native pipeline build: emits HIR into a standalone `cargo build`-ready Rust crate.
///
/// Output layout matches the v1.0 contract (`Cargo.toml` + `src/lib.rs` + `src/main.rs`),
/// so the "emitted artifact must compile cleanly under rustc" invariant holds for the new surface too.
pub fn cmd_build_v24(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    let file_label = path.display().to_string();
    let module = compile_v24(&file_label, &src)?;
    let rust_body = gift_v1_frontend::unified_direct_lower::emit_rust0(&module);
    let pkg_name = sanitize_crate_name(path);

    let lib_rs = if rust_body
        .trim_start()
        .starts_with("#![forbid(unsafe_code)]")
    {
        rust_body
    } else {
        format!("#![forbid(unsafe_code)]\n\n{rust_body}\n")
    };
    verify_emitted_rust0_wall2(&lib_rs)?;

    let cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\npath = \"src/lib.rs\"\n\n[[bin]]\nname = \"{pkg_name}\"\npath = \"src/main.rs\"\n"
    );
    // Entrypoint convention: `decide main` is the program entrypoint; if absent, degrade to a compilable library with no executable entry.
    let has_entry = module.items.iter().any(|item| {
        matches!(
            item,
            gift_v1_frontend::unified_direct_lower::HirItem::Decide(d) if d.name == "main"
        )
    });
    let main_rs = if has_entry {
        format!(
            "#![forbid(unsafe_code)]\n\nfn main() {{\n    let result = {pkg_name}::main();\n    println!(\"{{result}}\");\n}}\n"
        )
    } else {
        "#![forbid(unsafe_code)]\n\nfn main() {\n    eprintln!(\"gift: program does not declare `decide main`; no executable entrypoint\");\n    std::process::exit(3);\n}\n".to_string()
    };

    let cargo_toml_path = write_safe_output_file(out_dir, MANIFEST_CARGO_TOML, cargo_toml)?;
    let lib_rs_path = write_safe_output_file(out_dir, "src/lib.rs", lib_rs)?;
    let main_rs_path = write_safe_output_file(out_dir, "src/main.rs", main_rs)?;

    Ok(vec![
        cargo_toml_path.display().to_string(),
        lib_rs_path.display().to_string(),
        main_rs_path.display().to_string(),
    ])
}

/// Native pipeline execution: validates invariants, then runs `decide main` on the reference interpreter and returns its integer result.
///
/// Why not execute the compiled binary directly: the `run` contract enforces a **fuel budget** (decidable termination), which an external process
/// cannot meter from the Rust side. The interpreter and `emit_rust0` cross-check each other; any divergence is a bug.
pub fn cmd_run_v24(path: &Path, fuel: u64) -> Result<i128, String> {
    let src = read_bounded_utf8(path)?;
    run_v24_source(path, &src, fuel)
}

fn run_v24_source(path: &Path, src: &str, fuel: u64) -> Result<i128, String> {
    let file_label = path.display().to_string();
    let module = compile_v24(&file_label, src)?;

    if fuel == 0 {
        return Err(format!(
            "{ERR_E_VM_FUEL}: fuel budget is 0; execution refused"
        ));
    }

    gift_v1_frontend::interp::check_invariants(&module, fuel)
        .map_err(|t| format!("{ERR_E_VER_INVARIANT_BROKEN} [{}]: {}", t.code, t.message))?;

    match gift_v1_frontend::interp::run_entry(&module, "main", &[], fuel) {
        Ok(gift_v1_frontend::interp::Value::Int(n)) => Ok(n as i128),
        Ok(other) => Err(format!(
            "{ERR_E_VM_NON_INT}: `decide main` returned non-integer value `{other:?}`"
        )),
        Err(t) => Err(format!("[{}] {}", t.code, t.message)),
    }
}

/// Compatible decision-surface formatter: normalizes indentation and whitespace while **preserving comments and literals verbatim**.
///
/// Why not reuse CST re-layout: the compatible decision-surface lexer drops comment tokens, so token-based reflow would strip comments.
/// Therefore this pass performs surface-agnostic whitespace normalization driven by `{`/`}` nesting depth, keeping all other content verbatim.
/// This operation is idempotent and applies identically to both active surfaces.
pub fn cmd_fmt_v24(path: &Path, check_only: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    let formatted = format_source(&src);
    if check_only {
        if formatted == src {
            Ok(format!("{}: already canonical", path.display()))
        } else {
            Err(format!(
                "{ERR_E_FMT_DIFF}: `{}` differs from canonical whitespace (run `giftc fmt <file>` to fix)",
                path.display()
            ))
        }
    } else {
        write_non_symlink_file(path, &formatted)?;
        Ok(format!("{}: formatted", path.display()))
    }
}

/// Code skeleton with inline comments and string literal bodies stripped, for safe brace counting.
fn code_skeleton(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
                out.push('"');
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                out.push('"');
            }
            '/' if chars.peek() == Some(&'/') => break,
            other => out.push(other),
        }
    }
    out
}

/// Whitespace normalization: normalize newlines to `\n`, re-indent by brace depth, trim trailing spaces, collapse blank runs, and ensure a trailing newline.
pub fn format_source(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len() + 16);
    let mut depth: usize = 0;
    let mut blank_run = 0usize;
    for raw in normalized.lines() {
        let trimmed_end = raw.trim_end();
        if trimmed_end.trim().is_empty() {
            blank_run += 1;
            // Keep at most two consecutive blank lines: preserves visual separation between top-level items without swallowing structure.
            if blank_run <= 2 {
                out.push('\n');
            }
            continue;
        }
        blank_run = 0;
        let skeleton = code_skeleton(trimmed_end);
        let body = trimmed_end.trim_start();
        // Depth must track all delimiter pairs: counting `{}` alone would drop multiline parameter lists, lists, and map continuations
        // back to statement indentation and hurt readability.
        let leading_closes = skeleton
            .chars()
            .take_while(|c| c.is_whitespace() || matches!(c, ')' | ']' | '}'))
            .filter(|c| matches!(c, ')' | ']' | '}'))
            .count();
        let line_depth = depth.saturating_sub(leading_closes);
        for _ in 0..line_depth {
            out.push_str("    ");
        }
        out.push_str(body);
        out.push('\n');
        let opens = skeleton
            .chars()
            .filter(|c| matches!(c, '{' | '(' | '['))
            .count();
        let closes = skeleton
            .chars()
            .filter(|c| matches!(c, '}' | ')' | ']'))
            .count();
        depth = depth.saturating_add(opens).saturating_sub(closes);
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Build entrypoint: dispatches by detected surface.
pub fn cmd_build(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    match detect_surface(&src) {
        Surface::Legacy => Err(format!(
            "[{ERR_E_MIG_LEGACY_SURFACE_REMOVED}] 30-keyword surface was removed per ADR-068; migrate to the P-1/v2.4 surface"
        )),
        Surface::Unified => cmd_build_unified(path, out_dir),
        Surface::V24 => cmd_build_v24(path, out_dir),
    }
}

fn contains_std_module_ref(code: &str, module_path: &str) -> bool {
    let mut rest = code;
    while let Some(pos) = rest.find(module_path) {
        let before_ok = rest
            .get(..pos)
            .and_then(|prefix| prefix.chars().next_back())
            .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'));
        let after_start = pos.saturating_add(module_path.len());
        let after_ok = rest
            .get(after_start..)
            .and_then(|suffix| suffix.chars().next())
            .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || ch == '_'));
        if before_ok && after_ok {
            return true;
        }
        match rest.get(after_start..) {
            Some(next) => rest = next,
            None => break,
        }
    }
    false
}

/// Inspects comment-stripped Gift source for Zone C host module imports/references
/// and enforces the Deno-style [`gift_security::capability_policy::HostCapabilityPolicy`]
/// fail-closed before VM execution.
fn enforce_host_capability_policy(
    src: &str,
    policy: &gift_security::capability_policy::HostCapabilityPolicy,
) -> Result<(), String> {
    let mut needs_fs = false;
    let mut needs_fs_write = false;
    let mut needs_net = false;
    let mut needs_env = false;
    let mut needs_db = false;
    let mut needs_run = false;
    let mut needs_clock = false;
    let mut needs_entropy = false;

    for raw_line in src.lines() {
        let code = code_skeleton(raw_line);
        if contains_std_module_ref(&code, "std.fs") {
            needs_fs = true;
        }
        if code.contains("write_file")
            || code.contains("write_text")
            || code.contains("create_dir")
            || code.contains("remove_file")
        {
            needs_fs_write = true;
        }
        if contains_std_module_ref(&code, "std.net") || contains_std_module_ref(&code, "std.http") {
            needs_net = true;
        }
        if contains_std_module_ref(&code, "std.env") {
            needs_env = true;
        }
        if contains_std_module_ref(&code, "std.db") {
            needs_db = true;
        }
        if contains_std_module_ref(&code, "std.process") {
            needs_run = true;
        }
        if contains_std_module_ref(&code, "std.time") || contains_std_module_ref(&code, "std.cron")
        {
            needs_clock = true;
        }
        if contains_std_module_ref(&code, "std.rand") {
            needs_entropy = true;
        }
    }

    if needs_fs {
        if needs_fs_write && policy.write.is_denied() {
            policy.check_write("std.fs").map_err(|e| e.to_string())?;
        }
        if policy.read.is_denied() && policy.write.is_denied() {
            policy.check_read("std.fs").map_err(|e| e.to_string())?;
        }
    }
    if needs_net && policy.net.is_denied() {
        policy.check_net("std.net").map_err(|e| e.to_string())?;
    }
    if needs_env && policy.env.is_denied() {
        policy.check_env("std.env").map_err(|e| e.to_string())?;
    }
    if needs_db && policy.db.is_denied() {
        policy.check_db("std.db").map_err(|e| e.to_string())?;
    }
    if needs_run && policy.run.is_denied() {
        policy.check_run("std.process").map_err(|e| e.to_string())?;
    }
    if needs_clock {
        policy.check_clock().map_err(|e| e.to_string())?;
    }
    if needs_entropy {
        policy.check_entropy().map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Run entrypoint enforcing an explicit Deno-style [`gift_security::capability_policy::HostCapabilityPolicy`]
/// before dispatching execution to the VM.
pub fn cmd_run_with_policy(
    path: &Path,
    fuel: u64,
    policy: &gift_security::capability_policy::HostCapabilityPolicy,
) -> Result<i128, String> {
    let src = read_bounded_utf8(path)?;
    match detect_surface(&src) {
        Surface::Legacy => Err(format!(
            "[{ERR_E_MIG_LEGACY_SURFACE_REMOVED}] 30-keyword surface was removed per ADR-068; migrate to the P-1/v2.4 surface"
        )),
        Surface::Unified => {
            enforce_host_capability_policy(&src, policy)?;
            run_unified_source(path, &src, fuel)
        }
        Surface::V24 => {
            enforce_host_capability_policy(&src, policy)?;
            run_v24_source(path, &src, fuel)
        }
    }
}

/// Run entrypoint: dispatches by detected surface under default fail-closed `deny_all()` policy.
pub fn cmd_run(path: &Path, fuel: u64) -> Result<i128, String> {
    cmd_run_with_policy(
        path,
        fuel,
        &gift_security::capability_policy::HostCapabilityPolicy::deny_all(),
    )
}

/// Format entrypoint: dispatches to the surface-specific formatter.
pub fn cmd_fmt(path: &Path, check_only: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    match detect_surface(&src) {
        Surface::Legacy => Err(format!(
            "[{ERR_E_MIG_LEGACY_SURFACE_REMOVED}] 30-keyword surface was removed per ADR-068; formatting is unsupported"
        )),
        Surface::Unified => cmd_fmt_unified(path, check_only),
        Surface::V24 => cmd_fmt_v24(path, check_only),
    }
}

/// Checks a Gift source file via the canonical P-1 frontend (`p1_canonical` -> Single-Spine Stages 1–5).
pub fn cmd_check_unified(path: &Path, json: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    check_unified_source(path, &src, json)
}

fn check_unified_source(path: &Path, src: &str, json: bool) -> Result<String, String> {
    let file_label = path.display().to_string();
    match gift_v1_frontend::spine_driver::SpineP1CheckedProgram::check_source_structured(
        &file_label,
        src,
    ) {
        Ok(_) => {
            let report = CheckReport {
                ok: true,
                file: file_label,
                diagnostic_count: 0,
                diagnostics: Vec::new(),
            };
            format_check_report(&report, json)
        }
        Err(diags) => {
            let diagnostics: Vec<CheckDiagnostic> = diags
                .into_iter()
                .map(|d| CheckDiagnostic {
                    code: d.code,
                    message: d.message,
                    span: Some(diagnostic_span_from_frontend(&file_label, src, d.span)),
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

/// Unified P-1 execution via Single-Spine Stages 1–5 verification and `gift-vm` under `fuel`.
pub fn cmd_run_unified(path: &Path, fuel: u64) -> Result<i128, String> {
    let src = read_bounded_utf8(path)?;
    run_unified_source(path, &src, fuel)
}

fn run_unified_source(path: &Path, src: &str, fuel: u64) -> Result<i128, String> {
    let module_name = sanitize_crate_name(path);
    let checked = gift_v1_frontend::spine_driver::spine_p1_compile_source(&module_name, src)
        .map_err(|errs| errs.join("\n"))?;
    let vm_run = gift_v1_frontend::spine_stage6_vm::run_program_on_vm(
        checked.program(),
        "main",
        Some(fuel),
    )?;
    if vm_run.fuel_used > fuel {
        return Err(format!(
            "{ERR_E_VM_FUEL}: execution exhausted fuel budget ({fuel}) after {} step(s)",
            vm_run.fuel_used
        ));
    }
    match vm_run.value {
        gift_v1_frontend::vm_full_compiler::VmVal::Int(v) => Ok(v),
        gift_v1_frontend::vm_full_compiler::VmVal::Record(ref map) => {
            if let Some(err_val) = map.get("__err") {
                return Err(format!(
                    "{ERR_E_VM_OUTCOME_FAIL}: `main` returned error `{err_val}`"
                ));
            }
            match map.get("__ok") {
                Some(gift_v1_frontend::vm_full_compiler::VmVal::Int(v)) => Ok(*v),
                Some(other) => Err(format!(
                    "{ERR_E_VM_NON_INT}: `main` returned non-integer `Ok` payload `{other}`"
                )),
                None => Err(format!(
                    "{ERR_E_VM_NON_INT}: `main` returned non-integer record `{}`",
                    vm_run.value
                )),
            }
        }
        other => Err(format!(
            "{ERR_E_VM_NON_INT}: `main` returned non-integer value `{other}`"
        )),
    }
}

/// Lowers unified P-1 source through Stage 6A and emits a modular Rust-0 crate into `out_dir`.
pub fn cmd_build_unified(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    cmd_build_unified_with_profile(
        path,
        out_dir,
        gift_v1_frontend::three_zone_rust0::ProjectionTopology::SingleCrateMultiMod,
        gift_v1_frontend::three_zone_rust0::TargetProfile::Native,
    )
}

/// Projects unified P-1 source under an explicit topology and target profile.
pub fn cmd_build_unified_with_profile(
    path: &Path,
    out_dir: &Path,
    topology: gift_v1_frontend::three_zone_rust0::ProjectionTopology,
    profile: gift_v1_frontend::three_zone_rust0::TargetProfile,
) -> Result<Vec<String>, String> {
    cmd_build_unified_with_options(path, out_dir, topology, profile, None)
}

/// Ejects a unified P-1 program as a standalone three-zone Cargo workspace.
pub fn cmd_eject_unified_workspace(
    path: &Path,
    out_dir: &Path,
    profile: gift_v1_frontend::three_zone_rust0::TargetProfile,
) -> Result<Vec<String>, String> {
    cmd_build_unified_with_profile(
        path,
        out_dir,
        gift_v1_frontend::three_zone_rust0::ProjectionTopology::ThreeZoneWorkspace,
        profile,
    )
}

/// Builds a unified P-1 program with an explicit topology, target, and optional entrypoint policy.
pub fn cmd_build_unified_with_options(
    path: &Path,
    out_dir: &Path,
    topology: gift_v1_frontend::three_zone_rust0::ProjectionTopology,
    profile: gift_v1_frontend::three_zone_rust0::TargetProfile,
    entrypoint_override: Option<gift_v1_frontend::three_zone_rust0::EntrypointDescriptor>,
) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    let pkg_name = sanitize_crate_name(path);
    let checked = gift_v1_frontend::spine_driver::spine_p1_compile_source(&pkg_name, &src)
        .map_err(|errs| errs.join("\n"))?;
    let projection = gift_v1_frontend::three_zone_rust0::project_program_with_entrypoint(
        &pkg_name,
        checked.program(),
        topology,
        profile,
        entrypoint_override,
    )?;
    if profile != gift_v1_frontend::three_zone_rust0::TargetProfile::Native {
        let lib_rs = projection
            .artifacts
            .files
            .get("src/lib.rs")
            .or_else(|| {
                projection
                    .artifacts
                    .files
                    .get("crates/host_runtime/src/lib.rs")
            })
            .ok_or_else(|| {
                format!("{ERR_E_VER_WALL2_REJECTED}: no_std projection is missing its library root")
            })?;
        if !lib_rs.starts_with("#![no_std]") {
            return Err(format!(
                "{ERR_E_VER_WALL2_REJECTED}: non-native projection library root must begin with #![no_std]"
            ));
        }
        for (rel_path, content) in &projection.artifacts.files {
            if contains_std_module_ref(content, "std::") {
                return Err(format!(
                    "{ERR_E_VER_WALL2_REJECTED}: non-native projection contains std:: in {rel_path}"
                ));
            }
        }
    }
    verify_emitted_rust0_tree(&projection.artifacts.files)?;
    let paths = gift_v1_frontend::three_zone_rust0::topology_projector::write_projected_artifacts(
        out_dir,
        &projection.artifacts,
    )?;
    Ok(paths
        .into_iter()
        .map(|path| path.display().to_string())
        .collect())
}

/// Reads a `GfcProofDag` JSON certificate from `path` and verifies it using the
/// independent Wall 2 `gift-kernel-checker` TCB.
pub fn cmd_verify_gfc1(path: &Path) -> Result<String, String> {
    let raw = read_bounded_utf8(path)?;
    let dag: GfcProofDag = serde_json::from_str(&raw).map_err(|err| {
        format!(
            "{ERR_E_GFC1_PARSE}: failed to parse GFC1 proof JSON `{}`: {err}",
            path.display()
        )
    })?;

    let receipt = verify_gfc1_proof(&dag)
        .map_err(|err| format!("{ERR_E_GFC1_VERIFY}: Wall 2 proof verification failed: {err}"))?;

    serde_json::to_string_pretty(&receipt)
        .map_err(|err| format!("{ERR_E_CLI_JSON}: failed to serialize verification receipt: {err}"))
}

/// Runs live self-verification checks across the 11-crate workspace core checks:
/// 1. `gift-kernel-checker` (Wall 2 `GFC1 v2` soundness + `TrustHole` ban)
/// 2. `gift-vm` (expression compilation + weighted fuel metering + `OutOfFuel` guard)
/// 3. `gift-codec` (`GFCBOR1` canonical roundtrip + tombstone non-reuse)
/// 4. `gift-security` (Mode 3 IFC/TINI leak rejection + multi-tenant RLS isolation)
/// 5. `gift-numerics` (`Decimal<2>` exact double-entry conservation)
/// 6. `gift-runtime-ledger` (Belnap `UnknownDisconnect(⊥)` auto-void/CTD bans + conservation)
/// 7. `gift-v1-frontend` (canonical P-1 frontend end-to-end parse + check)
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
        .map_err(|err| format!("{ERR_E_CLI_JSON}: failed to serialize doctor report: {err}"))?;

    if overall_healthy { Ok(json) } else { Err(json) }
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
    let mut code = match compile_expr(&expr, 0) {
        Ok(c) => c,
        Err(err) => {
            return DoctorCheck {
                crate_name: "gift-vm".to_string(),
                check: "bytecode_eval_and_fuel_metering".to_string(),
                passed: false,
                detail: format!("compile_expr failed: {err}"),
            };
        }
    };
    code.push(gift_vm::Instr::Ret { reg: 0 });
    let budget = match wcf_upper(&expr) {
        Ok(wcf) => wcf.saturating_add(1),
        Err(err) => {
            return DoctorCheck {
                crate_name: "gift-vm".to_string(),
                check: "bytecode_eval_and_fuel_metering".to_string(),
                passed: false,
                detail: format!("wcf_upper failed: {err}"),
            };
        }
    };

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
    let rls_isolated = matches!(rows.as_slice(), [row] if row.tenant_id == 1 && row.payload == 100);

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
            let passed =
                after == Ok(before) && new_from.mantissa() == 6_975 && new_to.mantissa() == 5_575;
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
            detail:
                "UnknownDisconnect(⊥) blocked auto-void & CTD; probe converged & budget conserved"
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
    let sample = "fn main() -> Int { 42 }\n";
    let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
    match frontend.check_p1_end_to_end("doctor_p1_sample", sample) {
        Ok(_) => DoctorCheck {
            crate_name: "gift-v1-frontend".to_string(),
            check: "author_frontend_parse_and_check".to_string(),
            passed: true,
            detail: "canonical P-1 frontend parsed and verified `fn main() -> Int { 42 }`"
                .to_string(),
        },
        Err(errs) => DoctorCheck {
            crate_name: "gift-v1-frontend".to_string(),
            check: "author_frontend_parse_and_check".to_string(),
            passed: false,
            detail: format!(
                "canonical P-1 frontend self-check failed: {}",
                errs.join("; ")
            ),
        },
    }
}

/// Validates and canonically formats source using the single P-1 canonical frontend (`p1_canonical` / `v27_unified_cst`).
pub fn cmd_fmt_unified(path: &Path, check_only: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
    let _ = frontend
        .parse_p1_cst(&src)
        .map_err(|errs| errs.join("\n"))?;
    let formatted = format_source(&src);
    if check_only {
        if formatted != src {
            return Err(format!("`{}` is not canonically formatted", path.display()));
        }
        return Ok(format!("ok: `{}` is canonically formatted", path.display()));
    }
    if formatted != src {
        write_non_symlink_file(path, &formatted)?;
    }
    Ok(formatted)
}

/// Generate deterministic Markdown and HTML API documentation (`giftc doc <file.gift> [--out <dir>]`).
pub fn cmd_doc(path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let src = read_bounded_utf8(path)?;
    let doc = gift_v1_frontend::doc_generator::extract_docs(&src);
    let md = gift_v1_frontend::doc_generator::render_markdown(&doc);
    let html = gift_v1_frontend::doc_generator::render_html(&doc);
    let md_rel = format!("{}.md", doc.module_name);
    let html_rel = format!("{}.html", doc.module_name);
    let md_path = write_safe_output_file(out_dir, &md_rel, md)?;
    let html_path = write_safe_output_file(out_dir, &html_rel, html)?;
    Ok(vec![
        md_path.display().to_string(),
        html_path.display().to_string(),
    ])
}

/// Run deterministic simulation tests (`giftc test <file.gift> [--seeds <N>]`).
/// Run deterministic simulation testing (DST) over a Unified Gift source file (`giftc test`).
pub fn cmd_test_dst(path: &Path, num_seeds: usize) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    if detect_surface(&src) == Surface::Legacy {
        return Err(format!(
            "[{ERR_E_MIG_LEGACY_SURFACE_REMOVED}] 30-keyword surface was removed per ADR-068; `giftc test` supports active surfaces only"
        ));
    }
    let file_label = path.display().to_string();
    let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
    let program = frontend
        .lower_p1_program(&src)
        .map_err(|errs| errs.join("\n"))?;
    let check_report = gift_v1_frontend::spine_driver::spine_check_program(&file_label, &program)
        .map_err(|errs| {
        errs.into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let dst = gift_v1_frontend::spine_design_dst_verifier::simulate_program_dst_with_seed(
        &file_label,
        check_report,
        &program,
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

/// Validate a `gift.toml` multi-package workspace and compute deterministic lockfile digest (`giftc workspace <gift.toml>`).
pub fn cmd_workspace(manifest_path: &Path) -> Result<String, String> {
    let toml_src = read_bounded_utf8(manifest_path)?;
    let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(&toml_src)
        .map_err(|e| format!("manifest error: {e:?}"))?;
    let mut files = BTreeMap::new();
    files.insert(MANIFEST_GIFT_TOML.to_string(), toml_src);
    if let Some(parent) = manifest_path.parent() {
        let src_dir = parent.join("src");
        if let Ok(dir_meta) = fs::symlink_metadata(&src_dir)
            && dir_meta.is_dir()
            && !dir_meta.file_type().is_symlink()
            && let Ok(entries) = fs::read_dir(&src_dir)
        {
            for entry in entries.flatten() {
                let p = entry.path();
                let Ok(meta) = fs::symlink_metadata(&p) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.is_file() {
                    continue;
                }
                if p.extension().and_then(|s| s.to_str()) == Some("gift")
                    && let Ok(content) = read_bounded_utf8(&p)
                {
                    let key = format!(
                        "src/{}",
                        p.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file.gift")
                    );
                    files.insert(key, content);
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
        manifest
            .package
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("workspace"),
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
        let content = read_bounded_utf8(target)?;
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
            if k == MANIFEST_GIFT_TOML {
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

    let mmd_path = write_safe_output_file(out_dir, "engineering_graphs.mmd", &proj.mermaid_bundle)?;
    let dot_path = write_safe_output_file(out_dir, "engineering_graphs.dot", &proj.dot_bundle)?;
    let json_path = write_safe_output_file(out_dir, "engineering_graphs.json", &proj.json_summary)?;
    let html_path = write_safe_output_file(out_dir, "engineering_graphs.html", &proj.html_atlas)?;

    let mut written = vec![
        mmd_path.display().to_string(),
        dot_path.display().to_string(),
        json_path.display().to_string(),
        html_path.display().to_string(),
    ];
    for (fname, body) in &proj.extra_files {
        let ep = write_safe_output_file(out_dir, fname, body)?;
        written.push(ep.display().to_string());
    }
    Ok(written)
}

/// Directory names that never contain shippable Gift sources: build outputs, VCS metadata,
/// dependency trees and agent state. Feeding these to codegen also breaks determinism,
/// because their contents change on every build.
const SOURCE_SCAN_SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".workbuddy",
    "dist",
    "build",
];

/// Relative path prefixes holding sources that are *deliberately* invalid — the negative UI
/// fixtures. They exist to be rejected by the frontend, so they can never produce
/// multi-target artifacts; including them makes `docs-sync` fail on its own test corpus.
const SOURCE_SCAN_SKIP_PREFIXES: &[&str] = &["tests/ui/fail"];

/// True when a repo-relative path lives under a negative-fixture prefix.
fn is_negative_fixture(rel: &str) -> bool {
    let rel = rel.trim_end_matches('/');
    SOURCE_SCAN_SKIP_PREFIXES
        .iter()
        .any(|p| rel == *p || rel.starts_with(&format!("{p}/")))
}

fn collect_gift_and_toml_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("failed to read dir `{}`: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if SOURCE_SCAN_SKIP_DIRS.contains(&name) {
                continue;
            }
            let rel_dir = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if is_negative_fixture(&rel_dir) {
                continue;
            }
            collect_gift_and_toml_files(root, &p, out)?;
        } else if meta.is_file() {
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname == MANIFEST_GIFT_TOML || fname.ends_with(".gift") {
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                if is_negative_fixture(&rel) {
                    continue;
                }
                let content = read_bounded_utf8(&p)?;
                out.insert(rel, content);
            }
        }
    }
    Ok(())
}

/// Run the full unified deep-check pipeline (`giftc check <file.gift> --deep [--sarif]`).
pub fn cmd_check_deep(path: &Path, sarif: bool) -> Result<String, String> {
    let src = read_bounded_utf8(path)?;
    let report = gift_v1_frontend::unified_check_pipeline::run_full_deep_check(
        &path.display().to_string(),
        &src,
    );
    let out = if sarif {
        report.sarif_json
    } else {
        report.human_report
    };
    if report.passed { Ok(out) } else { Err(out) }
}

/// Build a full multi-file Gift workspace into a compilable Rust-0 Cargo crate (`giftc build --workspace <gift.toml> --out <dir>`).
pub fn cmd_build_workspace(manifest_path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    let res =
        gift_v1_frontend::workspace_builder::build_multi_file_workspace(manifest_path, out_dir)?;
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
        let content = read_bounded_utf8(target)?;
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
    let outputs = [
        ("openapi_3_1.json", bundle.openapi_3_1_json),
        ("service.proto", bundle.protobuf_v3),
        ("client.d.ts", bundle.typescript_dts),
        ("client.py", bundle.python_typed_py),
    ];
    let mut written = Vec::new();
    for (fname, body) in outputs {
        let p = write_safe_output_file(out_dir, fname, body)?;
        written.push(p.display().to_string());
    }
    Ok(written)
}

/// Runs monorepo `docs-sync` (reads YAML/Lean/Rust `@spec`, performs `blake3` three-way drift checks, and projects `llms.txt` / `MASTER_STATUS_TABLE.md`).
pub fn cmd_docs_sync_monorepo(repo_root: &Path, verify_only: bool) -> Result<String, String> {
    docs_publisher::sync_monorepo_ssot(repo_root, verify_only)
}

/// Publish all 24 standalone SVGs, international standards, polyglot contracts, Wasm WIT,
/// `#![no_std]` target, bidirectional traceability, and perf parity directly into `docs/generated/`.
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
        if k == MANIFEST_GIFT_TOML {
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
    fn legacy_stage0_surface_is_rejected_by_every_entry_point() {
        let (dir, file_path) = write_temp_gift("legacy_reject", ERGONOMIC_SURFACE_PROGRAM);

        // Both text and JSON outputs must report the same single migration error code.
        let text_err =
            cmd_check(&file_path, false).expect_err("legacy surface must not pass `check`");
        assert!(
            text_err.contains(ERR_E_MIG_LEGACY_SURFACE_REMOVED),
            "text diagnostic missing canonical migration code: {text_err}"
        );
        let json_err =
            cmd_check(&file_path, true).expect_err("legacy surface must not pass `check --json`");
        let report: CheckReport = serde_json::from_str(&json_err)
            .unwrap_or_else(|_| panic!("JSON diagnostic failed to parse: {json_err}"));
        assert!(!report.ok);
        assert_eq!(report.diagnostics[0].code, ERR_E_MIG_LEGACY_SURFACE_REMOVED);

        // run / build / fmt must also reject legacy surface.
        assert!(cmd_run(&file_path, DEFAULT_FUEL).is_err());
        assert!(cmd_build(&file_path, &dir.join("out")).is_err());
        assert!(cmd_fmt(&file_path, true).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v24_run_and_build_are_end_to_end() {
        let source = "\
unit Point(
    x: Int,
    y: Int,
)

decide main() -> Int {
    bind p = Point(x: 10, y: 20)
    p.y
}
";
        let (dir, file_path) = write_temp_gift("v24_e2e", source);

        let checked = cmd_check(&file_path, false).expect("v2.4 program must pass check");
        assert!(
            checked.contains("OK:"),
            "unexpected check output: {checked}"
        );

        let value = cmd_run(&file_path, DEFAULT_FUEL).expect("v2.4 program must execute");
        assert_eq!(value, 20, "p.y must equal 20");

        let out_dir = dir.join("out_crate");
        cmd_build(&file_path, &out_dir).expect("v2.4 build must emit crate");
        let lib_rs =
            read_file_to_string_bounded(&out_dir.join("src").join("lib.rs"), MAX_FILE_BYTES as u64)
                .expect("read emitted src/lib.rs");
        assert!(lib_rs.contains("#![forbid(unsafe_code)]"));
        let types = read_file_to_string_bounded(
            &out_dir.join("src/domain/types.rs"),
            MAX_FILE_BYTES as u64,
        )
        .expect("read projected domain types");
        assert!(types.contains("pub struct Point"));
        let launcher =
            read_file_to_string_bounded(&out_dir.join("src/main.rs"), MAX_FILE_BYTES as u64)
                .expect("read executable wrapper");
        assert!(
            launcher.contains("fn main()") && launcher.contains("::main()"),
            "entrypoint must invoke the emitted Gift main:\n{launcher}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unified_default_cmd_check_run_build_fmt_and_dst_work_without_legacy_flags() {
        let unified = "\
unit Escrow3 {
    buyer: Int,
    seller: Int,
    fee: Int,
}

fn main() -> Int {
    42
}
";
        let (dir, fp) = write_temp_gift("unified", unified);
        let chk = cmd_check_unified(&fp, true).expect("canonical P-1 check");
        assert!(chk.contains("\"ok\": true"), "json: {chk}");
        assert_eq!(cmd_run(&fp, DEFAULT_FUEL).expect("canonical P-1 run"), 42);
        let out_dir = dir.join("unified_out");
        cmd_build(&fp, &out_dir).expect("canonical P-1 build");
        assert!(out_dir.join("Cargo.toml").is_file());
        assert!(out_dir.join("src/lib.rs").is_file());
        assert!(out_dir.join("src/main.rs").is_file());
        assert!(out_dir.join("src/logic/mod.rs").is_file());
        let fmt_out = cmd_fmt_unified(&fp, false).expect("canonical P-1 fmt");
        assert!(fmt_out.contains("unit Escrow3 {"));
        let dst_out = cmd_test_dst(&fp, 8).expect("canonical P-1 dst");
        assert!(dst_out.contains("\"ok\":true"), "dst: {dst_out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unified_check_exposes_the_registered_return_type_diagnostic() {
        let (dir, path) = write_temp_gift(
            "unified_type_mismatch",
            "fn wrong(flag: Bool) -> Int {\n    flag\n}\n",
        );
        let json = cmd_check_unified(&path, true).expect_err("Bool cannot be returned as Int");
        let report: CheckReport = serde_json::from_str(&json).expect("structured check report");
        assert!(!report.ok);
        assert_eq!(
            report.diagnostics[0].code,
            gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_TYP_RET_MISMATCH
        );
        let span = report.diagnostics[0]
            .span
            .as_ref()
            .expect("structured diagnostic must carry a source span");
        assert_eq!(span.line, 2);
        assert_eq!(span.col, 5);
        assert!(span.byte_end > span.byte_start);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wall2_build_gate_rejects_forbidden_rust0_with_e_ver_wall2_rejected() {
        let valid_rust0 = "#![forbid(unsafe_code)]\npub fn main() -> i128 { 42 }\n";
        assert!(verify_emitted_rust0_wall2(valid_rust0).is_ok());

        for bad in [
            "pub fn f() { unsafe { let _x = 1; } }",
            "pub fn f() { panic!(\"boom\"); }",
            "pub fn f(x: Option<u64>) -> u64 { x.expect(\"no\") }",
            "pub fn f(x: UnknownExternalType) -> u64 { 0 }",
        ] {
            let err = verify_emitted_rust0_wall2(bad)
                .expect_err("Wall 2 gate must reject forbidden Rust-0");
            assert!(
                err.starts_with(&format!("{ERR_E_VER_WALL2_REJECTED}:")),
                "expected {ERR_E_VER_WALL2_REJECTED} prefix, got: {err}"
            );
        }
    }

    #[test]
    fn read_file_bounded_accepts_exact_limit_and_rejects_oversize() {
        let (dir, file_path) = write_temp_gift("bounded_exact", "0123456789");
        let bytes = read_file_bytes_bounded(&file_path, 10).expect("exact limit bytes must pass");
        assert_eq!(bytes, b"0123456789");
        let text = read_file_to_string_bounded(&file_path, 10).expect("exact limit utf8 must pass");
        assert_eq!(text, "0123456789");

        let err_bytes =
            read_file_bytes_bounded(&file_path, 9).expect_err("oversize bytes must be rejected");
        assert!(
            err_bytes.starts_with(&format!("{ERR_E_IO_LIMIT}:")),
            "got: {err_bytes}"
        );

        let err_text =
            read_file_to_string_bounded(&file_path, 9).expect_err("oversize utf8 must be rejected");
        assert!(
            err_text.starts_with(&format!("{ERR_E_IO_LIMIT}:")),
            "got: {err_text}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_bounded_handles_binary_bytes_and_rejects_invalid_utf8() {
        let (dir, _) = write_temp_gift("bounded_bin", "");
        let bin_path = dir.join("raw.bin");
        fs::write(&bin_path, [0xff_u8, 0xfe_u8, 0x00_u8, 0x01_u8]).expect("write raw bin");

        let bytes = read_file_bytes_bounded(&bin_path, 4).expect("binary read must pass");
        assert_eq!(bytes, vec![0xff, 0xfe, 0x00, 0x01]);

        let err =
            read_file_to_string_bounded(&bin_path, 4).expect_err("invalid UTF-8 must be rejected");
        assert!(err.starts_with(&format!("{ERR_E_IO_UTF8}:")), "got: {err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_bounded_handles_zero_limit_and_missing_file() {
        let (dir, empty_path) = write_temp_gift("bounded_zero", "");
        assert_eq!(
            read_file_to_string_bounded(&empty_path, 0).expect("empty file at 0 limit"),
            ""
        );

        let one_byte = dir.join("one.txt");
        fs::write(&one_byte, b"a").expect("write one byte");
        let err_zero =
            read_file_bytes_bounded(&one_byte, 0).expect_err("1-byte file at 0 limit must fail");
        assert!(
            err_zero.starts_with(&format!("{ERR_E_IO_LIMIT}:")),
            "got: {err_zero}"
        );

        let missing = dir.join("does_not_exist.gift");
        let err_missing =
            read_file_to_string_bounded(&missing, 1024).expect_err("missing file must fail");
        assert!(
            err_missing.starts_with(&format!("{ERR_E_IO_OPEN}:")),
            "got: {err_missing}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_toml_syntax_accepts_valid_and_rejects_malformed_toml() {
        assert!(validate_toml_syntax("[package]\nname = \"demo\"\n").is_ok());
        let err = validate_toml_syntax("[package\nname = ")
            .expect_err("malformed TOML must fail syntax validation");
        assert!(
            err.starts_with(&format!("{ERR_E_TOML_SYNTAX}:")),
            "got: {err}"
        );
    }
}

#[path = "tools/migrate.rs"]
pub mod migrate;
pub use migrate as migrate_v24;

#[path = "tools/fmt_and_doctor.rs"]
pub mod fmt_and_doctor;

#[path = "ssot/sync_extended.rs"]
pub mod sync_extended;
pub use sync_extended as ssot_sync_v27;
#[path = "tools/cli_dispatch.rs"]
pub mod cli_dispatch;
pub use cli_dispatch as v27_cli_dispatch;
#[path = "tools/cli_envelope.rs"]
pub mod cli_envelope;
pub mod debug;
pub mod repl;

#[path = "cmd/projection_replay_cmds.rs"]
pub mod projection_replay_cmds;
#[path = "cmd/scaffold_cmds.rs"]
pub mod scaffold_cmds;
#[path = "cmd/verify_pkg_cmds.rs"]
pub mod verify_pkg_cmds;
#[path = "cmd/watch_cmds.rs"]
pub mod watch_cmds;
pub mod cmd {
    pub use crate::projection_replay_cmds;
    pub use crate::scaffold_cmds;
    pub use crate::verify_pkg_cmds;
    pub use crate::watch_cmds;
}

#[cfg(test)]
mod capability_policy_enforcement_tests {
    use super::{DEFAULT_FUEL, cmd_run_with_policy};
    use std::fs;

    #[test]
    fn cmd_run_with_policy_enforces_host_capabilities_fail_closed() {
        use gift_security::capability_policy::{ERR_E_SEC_CAPABILITY_DENIED, HostCapabilityPolicy};

        let tmp =
            std::env::temp_dir().join(format!("gift_cli_cap_policy_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create temp test dir");

        // 1. Pure program runs cleanly under default deny_all().
        let pure_path = tmp.join("pure.gift");
        fs::write(
            &pure_path,
            "fn main() -> Int {
  42
}
",
        )
        .expect("write pure.gift");
        let pure_val =
            cmd_run_with_policy(&pure_path, DEFAULT_FUEL, &HostCapabilityPolicy::deny_all())
                .expect("pure program must run under deny_all()");
        assert_eq!(pure_val, 42);

        // 2. std.fs program is rejected under deny_all() and allowed with --allow-read or --allow-all.
        let fs_path = tmp.join("uses_fs.gift");
        fs::write(
            &fs_path,
            "bind std.fs
fn main() -> Int {
  7
}
",
        )
        .expect("write uses_fs.gift");
        let fs_denied =
            cmd_run_with_policy(&fs_path, DEFAULT_FUEL, &HostCapabilityPolicy::deny_all())
                .expect_err("std.fs must be denied under deny_all()");
        assert!(
            fs_denied.contains(ERR_E_SEC_CAPABILITY_DENIED),
            "got: {fs_denied}"
        );
        let allow_read = HostCapabilityPolicy::from_cli_flags(&["--allow-read".to_string()])
            .expect("parse --allow-read");
        assert_eq!(
            cmd_run_with_policy(&fs_path, DEFAULT_FUEL, &allow_read).expect("allow-read must pass"),
            7
        );

        // 3. std.net program is rejected under deny_all() and allowed with --allow-net.
        let net_path = tmp.join("uses_net.gift");
        fs::write(
            &net_path,
            "bind std.net
fn main() -> Int {
  11
}
",
        )
        .expect("write uses_net.gift");
        let net_denied =
            cmd_run_with_policy(&net_path, DEFAULT_FUEL, &HostCapabilityPolicy::deny_all())
                .expect_err("std.net must be denied under deny_all()");
        assert!(
            net_denied.contains(ERR_E_SEC_CAPABILITY_DENIED),
            "got: {net_denied}"
        );
        let allow_net = HostCapabilityPolicy::from_cli_flags(&["--allow-net".to_string()])
            .expect("parse --allow-net");
        assert_eq!(
            cmd_run_with_policy(&net_path, DEFAULT_FUEL, &allow_net).expect("allow-net must pass"),
            11
        );

        // 4. std.env program is rejected under deny_all() and allowed with --allow-env / --allow-all.
        let env_path = tmp.join("uses_env.gift");
        fs::write(
            &env_path,
            "bind std.env
fn main() -> Int {
  19
}
",
        )
        .expect("write uses_env.gift");
        let env_denied =
            cmd_run_with_policy(&env_path, DEFAULT_FUEL, &HostCapabilityPolicy::deny_all())
                .expect_err("std.env must be denied under deny_all()");
        assert!(
            env_denied.contains(ERR_E_SEC_CAPABILITY_DENIED),
            "got: {env_denied}"
        );
        let allow_env = HostCapabilityPolicy::from_cli_flags(&["--allow-env".to_string()])
            .expect("parse --allow-env");
        assert_eq!(
            cmd_run_with_policy(&env_path, DEFAULT_FUEL, &allow_env).expect("allow-env must pass"),
            19
        );
        assert_eq!(
            cmd_run_with_policy(&env_path, DEFAULT_FUEL, &HostCapabilityPolicy::allow_all())
                .expect("allow-all must pass"),
            19
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
