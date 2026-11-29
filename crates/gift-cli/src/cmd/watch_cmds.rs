// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M7)
//!
//! Incremental Salsa-backed `giftc watch` file watcher and check loop.
//!
//! Scans `gift.toml`, `src/**/*.gift`, and `tests/**/*.gift` deterministically
//! using BLAKE3 content digests (skipping `target/`, `.gift-build/`, and `.git/`),
//! feeds changed sources into [`gift_v1_frontend::salsa_incremental_engine::IncrementalDb`]
//! for `GFI1` 4-hash early-cutoff tracking, runs unified P-1 Spine structured checks
//! preserving [`DiagnosticSpan`] coordinates, and exposes canonical `GFTSPAN2`
//! (`target/gift_spans.bin`) source-map queries with crash-free recovery.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use gift_cli::cli_envelope::{CliDiagnosticEntry, DiagnosticSpan};
use gift_v1_frontend::Span as FrontendSpan;
use gift_v1_frontend::salsa_incremental_engine::IncrementalDb;
use gift_v1_frontend::spine_driver::SpineP1CheckedProgram;
use gift_v1_frontend::wire_contracts::{
    GftSpanTable, SpanWireDiagnostic, SpanWireFormat, WireError, decode_gftspan,
};
use gift_v1_frontend::workspace_manifest::parse_gift_toml;
use serde::{Deserialize, Serialize};

const ERR_WATCH_USAGE: &str = "E-WATCH-USAGE";
const ERR_WATCH_IO: &str = "E-WATCH-IO";
const ERR_WATCH_MANIFEST: &str = "E-WATCH-MANIFEST";
const ERR_WATCH_JSON: &str = "E-WATCH-JSON";

const MANIFEST_GIFT_TOML: &str = "gift.toml";
const DEFAULT_DEBOUNCE_MS: u64 = 150;
const MAX_SCAN_DEPTH: usize = 32;
const MAX_WATCH_FILE_BYTES: u64 = 16 * 1024 * 1024;

const WATCH_HELP_TEXT: &str = "\
giftc watch — Incremental Salsa-backed watch loop (SPEC-M7)

USAGE:
    giftc watch [dir] [OPTIONS]

OPTIONS:
    --test                  Include test-suite verification summary for tests/**/*.gift
    --json                  Emit machine-readable JSON cycle reports (one per cycle)
    --debounce-ms <N>       Polling debounce interval in milliseconds (default: 150)
    --once                  Run exactly one incremental cycle and exit (deterministic CI mode)
    -h, --help              Show this help message";

/// Configuration options for the incremental `giftc watch` loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOptions {
    pub root_dir: PathBuf,
    pub run_tests: bool,
    pub json: bool,
    pub debounce_ms: u64,
    pub max_cycles: Option<usize>,
}

impl Default for WatchOptions {
    fn default() -> Self {
        Self {
            root_dir: PathBuf::from("."),
            run_tests: false,
            json: false,
            debounce_ms: DEFAULT_DEBOUNCE_MS,
            max_cycles: None,
        }
    }
}

/// Shared `GFTSPAN2` source-map query index consumed by `giftc watch`.
///
/// Decodes `target/gift_spans.bin` via canonical `GFTSPAN2` (with explicit legacy
/// `GFTSPAN1` inbound compatibility diagnostics) and safely degrades when absent
/// or corrupted on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchSpanMap {
    span_table: Option<GftSpanTable>,
    wire_format: Option<SpanWireFormat>,
    wire_diagnostics: Vec<SpanWireDiagnostic>,
}

impl WatchSpanMap {
    /// Decodes a `GFTSPAN2` (primary) or legacy `GFTSPAN1` (compatibility) binary payload.
    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, WireError> {
        let decoded = decode_gftspan(bytes)?;
        Ok(Self {
            span_table: decoded.gftspan2,
            wire_format: Some(decoded.format),
            wire_diagnostics: decoded.diagnostics,
        })
    }

    /// Attempts to load `workspace_root/target/gift_spans.bin` (`GFTSPAN2`).
    ///
    /// Returns `None` without panicking if the artifact is missing, unreadable,
    /// truncated, or fails Domain 18 SHA-256 verification.
    #[must_use]
    pub fn try_load_workspace(workspace_root: &Path) -> Option<Self> {
        let candidate = workspace_root.join("target").join("gift_spans.bin");
        let meta = fs::metadata(&candidate).ok()?;
        if !meta.is_file() || meta.len() > MAX_WATCH_FILE_BYTES {
            return None;
        }
        let bytes = fs::read(&candidate).ok()?;
        Self::from_wire_bytes(&bytes).ok()
    }

    /// Returns the decoded canonical `GFTSPAN2` table when available.
    #[must_use]
    pub fn span_table(&self) -> Option<&GftSpanTable> {
        self.span_table.as_ref()
    }

    /// Returns the wire format decoded from `gift_spans.bin`, if loaded.
    #[must_use]
    pub const fn wire_format(&self) -> Option<SpanWireFormat> {
        self.wire_format
    }

    /// Returns any deprecation diagnostics emitted when decoding legacy `GFTSPAN1`.
    #[must_use]
    pub fn wire_diagnostics(&self) -> &[SpanWireDiagnostic] {
        &self.wire_diagnostics
    }

    /// Returns a canonical format label (`"GFTSPAN2"` or `"GFTSPAN1-LEGACY"`).
    #[must_use]
    pub const fn format_label(&self) -> Option<&'static str> {
        match self.wire_format {
            Some(SpanWireFormat::GftSpan2) => Some("GFTSPAN2"),
            Some(SpanWireFormat::LegacyGftSpan1) => Some("GFTSPAN1-LEGACY"),
            None => None,
        }
    }

    /// Queries the canonical `GFTSPAN2` table for a symbol definition (exact or `::symbol` suffix),
    /// returning a unified [`DiagnosticSpan`].
    #[must_use]
    pub fn query_symbol(&self, symbol: &str) -> Option<DiagnosticSpan> {
        let table = self.span_table.as_ref()?;
        let suffix = format!("::{symbol}");
        let sym_id = table
            .def_syms
            .iter()
            .position(|s| s == symbol || s.ends_with(&suffix))
            .and_then(|idx| u32::try_from(idx).ok())?;

        let entry = table
            .entries
            .iter()
            .find(|e| e.kind == 1 && e.def_sym_id == sym_id)
            .or_else(|| table.entries.iter().find(|e| e.def_sym_id == sym_id))?;

        let file = table
            .files
            .binary_search_by_key(&entry.file_id, |f| f.file_id)
            .ok()
            .and_then(|idx| table.files.get(idx))
            .or_else(|| table.files.iter().find(|f| f.file_id == entry.file_id))?;

        let byte_start = usize::try_from(entry.byte_start).unwrap_or(0);
        let byte_end = usize::try_from(entry.byte_end).unwrap_or(byte_start);
        let line = usize::try_from(entry.sugar_origin.max(1)).unwrap_or(1);
        let col = if entry.kind == 0 {
            usize::try_from(entry.pass_origin.max(1)).unwrap_or(1)
        } else {
            1
        };

        Some(DiagnosticSpan::new(
            file.path.clone(),
            byte_start,
            byte_end,
            line,
            col,
        ))
    }

    /// Queries the canonical `GFTSPAN2` table for a matching `(file_path, line)` coordinate,
    /// returning a unified [`DiagnosticSpan`].
    #[must_use]
    pub fn query_file_line(&self, file_path: &str, line: u32) -> Option<DiagnosticSpan> {
        let table = self.span_table.as_ref()?;
        let normalized = file_path.replace('\\', "/");
        let file = table
            .files
            .iter()
            .find(|f| f.kind == 0 && (f.path == normalized || f.path.ends_with(&normalized)))?;

        let target_line = line.max(1);
        let entry = table
            .entries
            .iter()
            .find(|e| e.file_id == file.file_id && e.kind == 1 && e.sugar_origin == target_line)
            .or_else(|| {
                table
                    .entries
                    .iter()
                    .find(|e| e.file_id == file.file_id && e.sugar_origin == target_line)
            })?;

        let byte_start = usize::try_from(entry.byte_start).unwrap_or(0);
        let byte_end = usize::try_from(entry.byte_end).unwrap_or(byte_start);
        let col = if entry.kind == 0 {
            usize::try_from(entry.pass_origin.max(1)).unwrap_or(1)
        } else {
            1
        };

        Some(DiagnosticSpan::new(
            file.path.clone(),
            byte_start,
            byte_end,
            usize::try_from(target_line).unwrap_or(1),
            col,
        ))
    }
}

/// Deterministic content-hash snapshot of watched workspace files.
///
/// Keys are workspace-relative paths sorted lexicographically via [`BTreeMap`];
/// values are 32-byte BLAKE3 content digests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileSnapshot {
    pub files: BTreeMap<PathBuf, [u8; 32]>,
}

impl FileSnapshot {
    /// Returns an empty snapshot (used as the baseline before revision 1).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            files: BTreeMap::new(),
        }
    }

    /// Scans `gift.toml`, `src/**/*.gift`, and `tests/**/*.gift` under `root_dir`,
    /// skipping `target/`, `.gift-build/`, and `.git/`.
    pub fn scan(root_dir: &Path) -> Result<Self, String> {
        let mut files: BTreeMap<PathBuf, [u8; 32]> = BTreeMap::new();

        let manifest_path = root_dir.join(MANIFEST_GIFT_TOML);
        if manifest_path.is_file()
            && let Some(digest) = hash_file_bounded(&manifest_path)?
        {
            files.insert(PathBuf::from(MANIFEST_GIFT_TOML), digest);
        }

        for subdir in ["src", "tests"] {
            let sub_root = root_dir.join(subdir);
            if sub_root.is_dir() {
                scan_gift_dir(root_dir, &sub_root, 0, &mut files)?;
            }
        }

        Ok(Self { files })
    }

    /// Returns deterministically sorted relative paths that were added or whose
    /// BLAKE3 digest changed compared to `previous`.
    #[must_use]
    pub fn diff_changed(&self, previous: &Self) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        for (path, digest) in &self.files {
            if previous.files.get(path) != Some(digest) {
                changed.push(path.clone());
            }
        }
        changed
    }

    /// Returns deterministically sorted relative paths that existed in `previous`
    /// but are absent in `self`.
    #[must_use]
    pub fn diff_removed(&self, previous: &Self) -> Vec<PathBuf> {
        let mut removed = Vec::new();
        for path in previous.files.keys() {
            if !self.files.contains_key(path) {
                removed.push(path.clone());
            }
        }
        removed
    }
}

/// Machine-readable report emitted for each incremental watch cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchCycleReport {
    pub revision: u64,
    pub changed_files: Vec<String>,
    pub checked_files: usize,
    pub error_count: usize,
    pub elapsed_ms: u64,
    pub early_cutoff_count: usize,
    pub diagnostics: Vec<String>,
    /// Unified structured diagnostics carrying exact [`DiagnosticSpan`] coordinates.
    #[serde(default)]
    pub structured_diagnostics: Vec<CliDiagnosticEntry>,
    /// Active `GFTSPAN2` (or legacy `GFTSPAN1`) source-map format when loaded from `target/gift_spans.bin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_map_format: Option<String>,
}

/// Converts a frontend [`FrontendSpan`] into a unified CLI [`DiagnosticSpan`],
/// guaranteeing exact byte offsets and 1-based `(line, col)` coordinates in `src`.
fn diagnostic_span_from_frontend(
    file_label: &str,
    src: &str,
    span: FrontendSpan,
) -> DiagnosticSpan {
    if span.end > span.start {
        return DiagnosticSpan::from_byte_range(file_label, src, span.start, span.end);
    }
    if span.line > 0 && span.col > 0 {
        let mut line_start_byte: usize = 0;
        for (idx, raw_line) in src.split_inclusive('\n').enumerate() {
            if idx.saturating_add(1) == span.line {
                let trimmed = raw_line.trim_end_matches(['\r', '\n']);
                let mut rel_start = trimmed.len();
                let mut seen_chars: usize = 0;
                for (byte_pos, _) in trimmed.char_indices() {
                    seen_chars = seen_chars.saturating_add(1);
                    if seen_chars == span.col {
                        rel_start = byte_pos;
                        break;
                    }
                }
                let rel_end = trimmed.trim_end().len().max(rel_start);
                return DiagnosticSpan::new(
                    file_label,
                    line_start_byte.saturating_add(rel_start),
                    line_start_byte.saturating_add(rel_end),
                    span.line,
                    span.col,
                );
            }
            line_start_byte = line_start_byte.saturating_add(raw_line.len());
        }
        return DiagnosticSpan::new(file_label, 0, 0, span.line, span.col);
    }
    DiagnosticSpan::from_byte_range(file_label, src, 0, 0)
}

/// Executes a single incremental watch cycle comparing `previous` against `current`,
/// updating `salsa_db` for `GFI1` early-cutoff tracking, running structured P-1 Spine checks
/// on all changed `.gift` files (plus `gift.toml` manifest validation when modified),
/// and probing `target/gift_spans.bin` (`GFTSPAN2`) when available.
pub fn run_watch_cycle(
    options: &WatchOptions,
    revision: u64,
    previous: &FileSnapshot,
    current: &FileSnapshot,
    salsa_db: &mut IncrementalDb,
) -> WatchCycleReport {
    let started = Instant::now();
    let changed_paths = current.diff_changed(previous);
    let removed_paths = current.diff_removed(previous);
    let span_map = WatchSpanMap::try_load_workspace(&options.root_dir);
    let span_map_format = span_map
        .as_ref()
        .and_then(WatchSpanMap::format_label)
        .map(str::to_owned);

    for removed in &removed_paths {
        if is_gift_file(removed) {
            let key = to_posix_rel(removed);
            let _ = salsa_db.remove_file(&key);
        }
    }

    let mut changed_files: Vec<String> = Vec::with_capacity(changed_paths.len());
    let mut diagnostics: Vec<String> = Vec::new();
    let mut structured_diagnostics: Vec<CliDiagnosticEntry> = Vec::new();
    let mut checked_files: usize = 0;
    let mut early_cutoff_count: usize = 0;

    for rel_path in &changed_paths {
        let rel_posix = to_posix_rel(rel_path);
        changed_files.push(rel_posix.clone());

        let abs_path = options.root_dir.join(rel_path);
        if rel_posix == MANIFEST_GIFT_TOML {
            match fs::read_to_string(&abs_path) {
                Ok(raw) => match parse_gift_toml(&raw) {
                    Ok(manifest) => {
                        if let Err(violations) = manifest.limits.validate_class1_laws() {
                            for violation in violations {
                                let msg = format!("{rel_posix}: {violation}");
                                diagnostics.push(format!("[{ERR_WATCH_MANIFEST}] {msg}"));
                                structured_diagnostics.push(
                                    CliDiagnosticEntry::new(ERR_WATCH_MANIFEST, "error", msg)
                                        .with_span(DiagnosticSpan::from_byte_range(
                                            &rel_posix, &raw, 0, 0,
                                        )),
                                );
                            }
                        }
                    }
                    Err(err) => {
                        let msg = format!("{rel_posix}: {err}");
                        diagnostics.push(format!("[{ERR_WATCH_MANIFEST}] {msg}"));
                        structured_diagnostics.push(
                            CliDiagnosticEntry::new(ERR_WATCH_MANIFEST, "error", msg).with_span(
                                DiagnosticSpan::from_byte_range(&rel_posix, &raw, 0, 0),
                            ),
                        );
                    }
                },
                Err(err) => {
                    let msg = format!("failed to read `{rel_posix}`: {err}");
                    diagnostics.push(format!("[{ERR_WATCH_IO}] {msg}"));
                    structured_diagnostics.push(
                        CliDiagnosticEntry::new(ERR_WATCH_IO, "error", msg)
                            .with_span(DiagnosticSpan::new(&rel_posix, 0, 0, 1, 1)),
                    );
                }
            }
            continue;
        }

        if !is_gift_file(rel_path) {
            continue;
        }

        if is_under_tests_dir(rel_path) && !options.run_tests {
            continue;
        }

        let source = match fs::read_to_string(&abs_path) {
            Ok(text) => text,
            Err(err) => {
                let msg = format!("failed to read `{rel_posix}`: {err}");
                diagnostics.push(format!("[{ERR_WATCH_IO}] {msg}"));
                structured_diagnostics.push(
                    CliDiagnosticEntry::new(ERR_WATCH_IO, "error", msg)
                        .with_span(DiagnosticSpan::new(&rel_posix, 0, 0, 1, 1)),
                );
                continue;
            }
        };

        let stats = salsa_db.set_file(&rel_posix, &source);
        early_cutoff_count = early_cutoff_count.saturating_add(stats.early_cutoffs);

        let module_name = sanitize_watch_module_name(rel_path);
        checked_files = checked_files.saturating_add(1);
        if let Err(errs) = SpineP1CheckedProgram::check_source_structured(&module_name, &source) {
            for err in errs {
                let mut span = diagnostic_span_from_frontend(&rel_posix, &source, err.span);
                if span.byte_start == 0
                    && span.byte_end == 0
                    && let Some(mapped) = span_map.as_ref().and_then(|m| {
                        u32::try_from(span.line)
                            .ok()
                            .and_then(|line| m.query_file_line(&rel_posix, line))
                    })
                {
                    span = mapped;
                }
                diagnostics.push(format!(
                    "{rel_posix}:{}:{}: [{}] {}",
                    span.line, span.col, err.code, err.message
                ));
                structured_diagnostics.push(
                    CliDiagnosticEntry::new(err.code, "error", err.message).with_span(span),
                );
            }
        }
    }

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let error_count = structured_diagnostics.len();

    WatchCycleReport {
        revision,
        changed_files,
        checked_files,
        error_count,
        elapsed_ms,
        early_cutoff_count,
        diagnostics,
        structured_diagnostics,
        span_map_format,
    }
}

/// CLI entry point for `giftc watch [dir] [--test] [--json] [--debounce-ms <N>] [--once]`.
pub fn cmd_watch(args: &[String]) -> ExitCode {
    let options = match parse_watch_args(args) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            println!("{WATCH_HELP_TEXT}");
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            eprintln!("[{ERR_WATCH_USAGE}] {msg}");
            return ExitCode::from(2);
        }
    };

    if !options.root_dir.is_dir() {
        eprintln!(
            "[{ERR_WATCH_IO}] watch root `{}` is not an existing directory",
            options.root_dir.display()
        );
        return ExitCode::from(2);
    }

    let mut salsa_db = IncrementalDb::new();
    let mut previous = FileSnapshot::empty();
    let mut revision: u64 = 0;
    let mut cycles_completed: usize = 0;
    let mut last_error_count: usize = 0;

    loop {
        if let Some(limit) = options.max_cycles
            && cycles_completed >= limit
        {
            break;
        }

        let current = match FileSnapshot::scan(&options.root_dir) {
            Ok(snap) => snap,
            Err(err) => {
                eprintln!("[{ERR_WATCH_IO}] {err}");
                return ExitCode::from(2);
            }
        };

        let is_initial = cycles_completed == 0;
        let has_changes = !current.diff_changed(&previous).is_empty()
            || !current.diff_removed(&previous).is_empty();

        if is_initial || has_changes {
            revision = revision.saturating_add(1);
            let report = run_watch_cycle(&options, revision, &previous, &current, &mut salsa_db);
            last_error_count = report.error_count;
            if let Err(err) = emit_watch_report(&report, &options) {
                eprintln!("[{ERR_WATCH_JSON}] {err}");
                return ExitCode::from(2);
            }
            previous = current;
            cycles_completed = cycles_completed.saturating_add(1);
        } else if options.max_cycles.is_some() {
            cycles_completed = cycles_completed.saturating_add(1);
        }

        if let Some(limit) = options.max_cycles
            && cycles_completed >= limit
        {
            break;
        }

        thread::sleep(Duration::from_millis(options.debounce_ms));
    }

    if last_error_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Parses CLI arguments for `giftc watch`. Returns `Ok(None)` when `-h` or `--help` is requested.
pub fn parse_watch_args(args: &[String]) -> Result<Option<WatchOptions>, String> {
    let mut opts = WatchOptions::default();
    let mut dir_seen = false;
    let mut iter = args.iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--test" => opts.run_tests = true,
            "--json" => opts.json = true,
            "--once" => opts.max_cycles = Some(1),
            "--debounce-ms" => {
                let Some(val) = iter.next() else {
                    return Err("missing value after `--debounce-ms`".to_string());
                };
                let parsed = val
                    .parse::<u64>()
                    .map_err(|_| format!("invalid `--debounce-ms` value `{val}`"))?;
                opts.debounce_ms = parsed;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown flag `{other}` for `giftc watch`"));
            }
            dir_arg => {
                if dir_seen {
                    return Err(format!(
                        "unexpected extra positional argument `{dir_arg}` (only one directory allowed)"
                    ));
                }
                opts.root_dir = PathBuf::from(dir_arg);
                dir_seen = true;
            }
        }
    }

    Ok(Some(opts))
}

fn emit_watch_report(report: &WatchCycleReport, options: &WatchOptions) -> Result<(), String> {
    if options.json {
        let encoded = serde_json::to_string(report)
            .map_err(|err| format!("failed to serialize watch report: {err}"))?;
        println!("{encoded}");
    } else {
        let status = if report.error_count == 0 {
            "ok"
        } else {
            "error"
        };
        println!(
            "watch rev={} status={} changed={} checked={} early_cutoff={} errors={} elapsed_ms={}",
            report.revision,
            status,
            report.changed_files.len(),
            report.checked_files,
            report.early_cutoff_count,
            report.error_count,
            report.elapsed_ms
        );
        for diag in &report.diagnostics {
            eprintln!("  {diag}");
        }
    }
    Ok(())
}

fn should_skip_dir(name: &str) -> bool {
    matches!(name, "target" | ".gift-build" | ".git")
}

fn scan_gift_dir(
    root_dir: &Path,
    current_dir: &Path,
    depth: usize,
    out: &mut BTreeMap<PathBuf, [u8; 32]>,
) -> Result<(), String> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(());
    }

    let read_dir = match fs::read_dir(current_dir) {
        Ok(rd) => rd,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(format!(
                "failed to read directory `{}`: {err}",
                current_dir.display()
            ));
        }
    };

    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_res in read_dir {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(format!(
                    "failed to inspect entry in `{}`: {err}",
                    current_dir.display()
                ));
            }
        };
        entries.push(entry.path());
    }
    entries.sort();

    for path in entries {
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("failed to stat `{}`: {err}", path.display())),
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if should_skip_dir(dir_name) {
                continue;
            }
            scan_gift_dir(root_dir, &path, depth.saturating_add(1), out)?;
        } else if meta.is_file() && is_gift_file(&path) {
            let rel = path
                .strip_prefix(root_dir)
                .map_or_else(|_| path.clone(), Path::to_path_buf);
            if let Some(digest) = hash_file_bounded(&path)? {
                out.insert(rel, digest);
            }
        }
    }

    Ok(())
}

fn hash_file_bounded(path: &Path) -> Result<Option<[u8; 32]>, String> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("failed to stat `{}`: {err}", path.display())),
    };
    if meta.len() > MAX_WATCH_FILE_BYTES {
        return Err(format!(
            "file `{}` exceeds {MAX_WATCH_FILE_BYTES}-byte watch limit",
            path.display()
        ));
    }
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("failed to read `{}`: {err}", path.display())),
    };
    Ok(Some(*blake3::hash(&bytes).as_bytes()))
}

fn is_gift_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()) == Some("gift")
}

fn is_under_tests_dir(rel_path: &Path) -> bool {
    rel_path
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        == Some("tests")
}

fn to_posix_rel(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn sanitize_watch_module_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("watch_mod");
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        out.insert_str(0, "gift_");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::wire_contracts::{
        GFTSPAN2_FLAG_HAS_DEFSYM, SpanFileEntry, SpanWireEntry, encode_gftspan2_table,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn make_temp_workspace(label: &str) -> PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_watch_test_{label}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).expect("create src dir");
        fs::create_dir_all(dir.join("tests")).expect("create tests dir");
        fs::create_dir_all(dir.join("target")).expect("create target dir");
        dir
    }

    const VALID_P1_MAIN: &str = "fn main() -> Int {\n  42\n}\n";
    const VALID_P1_MAIN_EDITED: &str = "fn main() -> Int {\n  99\n}\n";
    const INVALID_P1_SOURCE: &str = "fn broken( -> Int {\n  let x = 1;\n}\n";

    #[test]
    fn watch_once_on_valid_temp_workspace_succeeds_with_zero_errors() {
        let dir = make_temp_workspace("valid_once");
        fs::write(dir.join("src/main.gift"), VALID_P1_MAIN).expect("write valid gift file");
        fs::write(dir.join("target/ignored.gift"), INVALID_P1_SOURCE)
            .expect("write ignored target file");

        let args = vec![
            dir.to_string_lossy().to_string(),
            "--once".to_string(),
            "--json".to_string(),
        ];
        let exit = cmd_watch(&args);
        assert_eq!(exit, ExitCode::SUCCESS);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_change_detection_diffing_and_early_cutoff_cycle() {
        let dir = make_temp_workspace("diff_cycle");
        let main_path = dir.join("src/main.gift");
        fs::write(&main_path, VALID_P1_MAIN).expect("write initial main.gift");

        let opts = WatchOptions {
            root_dir: dir.clone(),
            run_tests: false,
            json: false,
            debounce_ms: 10,
            max_cycles: Some(1),
        };
        let mut db = IncrementalDb::new();

        let snap1 = FileSnapshot::scan(&dir).expect("scan snap1");
        let rep1 = run_watch_cycle(&opts, 1, &FileSnapshot::empty(), &snap1, &mut db);
        assert_eq!(rep1.revision, 1);
        assert_eq!(rep1.checked_files, 1);
        assert_eq!(rep1.error_count, 0);
        assert_eq!(rep1.changed_files, vec!["src/main.gift".to_string()]);
        assert!(rep1.structured_diagnostics.is_empty());

        // No-op cycle detects zero changed files.
        let snap2 = FileSnapshot::scan(&dir).expect("scan snap2");
        assert!(snap2.diff_changed(&snap1).is_empty());

        // Body-only edit triggers change detection and re-check with zero errors.
        fs::write(&main_path, VALID_P1_MAIN_EDITED).expect("write edited main.gift");
        let snap3 = FileSnapshot::scan(&dir).expect("scan snap3");
        let diff = snap3.diff_changed(&snap2);
        assert_eq!(diff, vec![PathBuf::from("src/main.gift")]);

        let rep2 = run_watch_cycle(&opts, 2, &snap2, &snap3, &mut db);
        assert_eq!(rep2.revision, 2);
        assert_eq!(rep2.checked_files, 1);
        assert_eq!(rep2.error_count, 0);
        assert!(rep2.structured_diagnostics.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn watch_reports_diagnostics_on_invalid_gift_file() {
        let dir = make_temp_workspace("invalid_diag");
        fs::write(dir.join("src/bad.gift"), INVALID_P1_SOURCE).expect("write invalid gift file");

        let opts = WatchOptions {
            root_dir: dir.clone(),
            run_tests: false,
            json: false,
            debounce_ms: 10,
            max_cycles: Some(1),
        };
        let mut db = IncrementalDb::new();
        let snap = FileSnapshot::scan(&dir).expect("scan invalid workspace");
        let report = run_watch_cycle(&opts, 1, &FileSnapshot::empty(), &snap, &mut db);

        assert_eq!(report.checked_files, 1);
        assert!(report.error_count > 0);
        assert!(!report.diagnostics.is_empty());
        assert_eq!(report.structured_diagnostics.len(), report.error_count);
        for diag in &report.structured_diagnostics {
            let span = diag
                .span
                .as_ref()
                .expect("watch diagnostic must carry structured DiagnosticSpan");
            assert_eq!(span.file_id, "src/bad.gift");
            assert!(span.line >= 1);
            assert!(span.col >= 1);
            assert!(span.byte_end >= span.byte_start);
        }

        let args = vec![dir.to_string_lossy().to_string(), "--once".to_string()];
        assert_eq!(cmd_watch(&args), ExitCode::FAILURE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn watch_recovers_incrementally_after_broken_source_and_corrupt_utf8_edits() {
        let dir = make_temp_workspace("broken_recovery");
        let main_path = dir.join("src/main.gift");
        fs::write(&main_path, VALID_P1_MAIN).expect("write initial valid source");

        let opts = WatchOptions {
            root_dir: dir.clone(),
            run_tests: false,
            json: true,
            debounce_ms: 10,
            max_cycles: Some(1),
        };
        let mut db = IncrementalDb::new();

        let snap1 = FileSnapshot::scan(&dir).expect("scan rev 1");
        let rep1 = run_watch_cycle(&opts, 1, &FileSnapshot::empty(), &snap1, &mut db);
        assert_eq!(rep1.error_count, 0);

        // Rev 2: introduce broken syntax while editing.
        fs::write(&main_path, INVALID_P1_SOURCE).expect("write broken source");
        let snap2 = FileSnapshot::scan(&dir).expect("scan rev 2");
        let rep2 = run_watch_cycle(&opts, 2, &snap1, &snap2, &mut db);
        assert!(rep2.error_count > 0);
        assert!(!rep2.structured_diagnostics.is_empty());

        // Rev 3: write invalid UTF-8 bytes — must report structured E-WATCH-IO without panicking.
        fs::write(&main_path, [0xFFu8, 0xFE, 0x00, 0x80]).expect("write invalid utf8");
        let snap3 = FileSnapshot::scan(&dir).expect("scan rev 3");
        let rep3 = run_watch_cycle(&opts, 3, &snap2, &snap3, &mut db);
        assert_eq!(rep3.error_count, 1);
        assert_eq!(rep3.structured_diagnostics[0].code, ERR_WATCH_IO);
        assert!(rep3.structured_diagnostics[0].span.is_some());

        // Rev 4: repair source back to valid Gift — must recover cleanly to zero errors.
        fs::write(&main_path, VALID_P1_MAIN_EDITED).expect("write repaired source");
        let snap4 = FileSnapshot::scan(&dir).expect("scan rev 4");
        let rep4 = run_watch_cycle(&opts, 4, &snap3, &snap4, &mut db);
        assert_eq!(rep4.error_count, 0);
        assert!(rep4.diagnostics.is_empty());
        assert!(rep4.structured_diagnostics.is_empty());
        assert_eq!(rep4.checked_files, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn watch_loads_and_queries_gftspan2_source_map_and_handles_corrupt_artifact() {
        let dir = make_temp_workspace("gftspan2_query");
        fs::write(dir.join("src/main.gift"), VALID_P1_MAIN).expect("write main.gift");

        let table = GftSpanTable {
            flags: GFTSPAN2_FLAG_HAS_DEFSYM,
            build_hash: [0xAB; 32],
            files: vec![
                SpanFileEntry {
                    file_id: 0,
                    kind: 0,
                    path: "src/main.gift".to_string(),
                },
                SpanFileEntry {
                    file_id: 1,
                    kind: 2,
                    path: "src/main.rs".to_string(),
                },
            ],
            entries: vec![SpanWireEntry {
                ir_node_id: 1,
                file_id: 0,
                byte_start: 0,
                byte_end: 18,
                sugar_origin: 1,
                pass_origin: 5,
                zone: 0,
                kind: 1,
                reserved: 0,
                def_sym_id: 0,
            }],
            def_syms: vec!["main::main".to_string()],
        };
        let wire_bytes = encode_gftspan2_table(&table).expect("encode GFTSPAN2");
        fs::write(dir.join("target/gift_spans.bin"), &wire_bytes).expect("write gift_spans.bin");

        let loaded = WatchSpanMap::try_load_workspace(&dir).expect("load GFTSPAN2 map");
        assert_eq!(loaded.wire_format(), Some(SpanWireFormat::GftSpan2));
        assert_eq!(loaded.format_label(), Some("GFTSPAN2"));
        assert!(loaded.wire_diagnostics().is_empty());

        let sym_span = loaded
            .query_symbol("main")
            .expect("query symbol in GFTSPAN2");
        assert_eq!(sym_span.file_id, "src/main.gift");
        assert_eq!(sym_span.line, 1);
        assert_eq!(sym_span.byte_start, 0);
        assert_eq!(sym_span.byte_end, 18);

        let line_span = loaded
            .query_file_line("src/main.gift", 1)
            .expect("query file line in GFTSPAN2");
        assert_eq!(line_span.file_id, "src/main.gift");
        assert_eq!(line_span.line, 1);

        let opts = WatchOptions {
            root_dir: dir.clone(),
            run_tests: false,
            json: false,
            debounce_ms: 10,
            max_cycles: Some(1),
        };
        let mut db = IncrementalDb::new();
        let snap = FileSnapshot::scan(&dir).expect("scan workspace");
        let report = run_watch_cycle(&opts, 1, &FileSnapshot::empty(), &snap, &mut db);
        assert_eq!(report.span_map_format.as_deref(), Some("GFTSPAN2"));

        // Corrupt target/gift_spans.bin must fail closed cleanly without crashing watch.
        fs::write(dir.join("target/gift_spans.bin"), b"GFTSPAN2corrupt")
            .expect("write corrupt spans");
        assert!(WatchSpanMap::try_load_workspace(&dir).is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
