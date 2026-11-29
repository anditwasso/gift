// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)

//! Multi-language external repository scanner and 3-Zone (Zone A / Zone B / Zone C)
//! automatic partitioner for Gift v1 (`gift-v1-frontend`).
//!
//! Supports deterministic static scanning of Rust, Go, TypeScript, Python, and C/C++
//! source trees without executing foreign toolchains:
//!
//!   **Zone A (`ZoneAPureCore`)**: pure computational logic free of I/O and FFI/unsafe
//!   boundaries; highest readiness for direct lifting into Gift `core_m0`.
//!
//!   **Zone B (`ZoneBIoPort`)**: modules performing network, filesystem, clock,
//!   environment, database, HTTP, socket, or async-runtime I/O; lifted as typed Gift
//!   `port` contracts.
//!
//!   **Zone C (`ZoneCFfiFirewall`)**: modules containing `unsafe`, `extern "C"`,
//!   raw pointers, inline assembly, manual heap allocation, `cgo`, or `ctypes`;
//!   isolated behind the Zone C FFI panic firewall.
//!
//! All data structures use `BTreeMap` and `BTreeSet` with integer-only basis-point
//! scoring (`0..=10000` bps) for bit-for-bit reproducibility across platforms.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Directories skipped during both in-memory tree scans and on-disk directory walks.
const IGNORED_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    "vendor",
    "__pycache__",
    "dist",
    "build",
];

/// Maximum directory nesting depth scanned on disk.
pub const MAX_SCAN_DEPTH: usize = 32;
/// Maximum size in bytes of a single scanned source file (2 MiB).
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum cumulative bytes read across all files in a single disk scan (128 MiB).
pub const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum number of source files collected during a single disk scan.
pub const MAX_FILES: usize = 10_000;
/// Number of leading bytes inspected for NUL bytes to skip binary files (8 KiB).
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Supported foreign source languages for external repository lifting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ForeignLang {
    Rust,
    Go,
    TypeScript,
    Python,
    Cpp,
}

impl ForeignLang {
    /// Returns the canonical display name for reporting and language counters.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::TypeScript => "TypeScript",
            Self::Python => "Python",
            Self::Cpp => "C/C++",
        }
    }

    fn readiness_delta_bps(self) -> i32 {
        match self {
            Self::Rust => 500,
            Self::Go => 250,
            Self::TypeScript => 200,
            Self::Python => -300,
            Self::Cpp => -500,
        }
    }
}

/// Target Gift 3-Zone partition for a scanned foreign source unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LiftZone {
    ZoneAPureCore,
    ZoneBIoPort,
    ZoneCFfiFirewall,
}

impl LiftZone {
    /// Returns the human-readable zone label for Markdown reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZoneAPureCore => "Zone A (Pure Core)",
            Self::ZoneBIoPort => "Zone B (I/O Port)",
            Self::ZoneCFfiFirewall => "Zone C (FFI Firewall)",
        }
    }

    fn base_readiness_bps(self) -> i32 {
        match self {
            Self::ZoneAPureCore => 9_500,
            Self::ZoneBIoPort => 6_500,
            Self::ZoneCFfiFirewall => 2_500,
        }
    }
}

/// Per-file scan result with extracted dependencies, signals, zone, and readiness score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedUnit {
    pub rel_path: String,
    pub lang: ForeignLang,
    pub zone: LiftZone,
    pub loc: usize,
    pub fn_count: usize,
    pub io_signals: Vec<String>,
    pub unsafe_or_ffi_signals: Vec<String>,
    pub imports: Vec<String>,
    pub readiness_score_bps: u16, // 0..=10000
}

/// Aggregated repository scan report and bottom-up topological migration plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoScanReport {
    pub root_label: String,
    pub total_files: usize,
    pub total_loc: usize,
    pub zone_a_files: usize,
    pub zone_b_files: usize,
    pub zone_c_files: usize,
    pub lang_counts: BTreeMap<String, usize>,
    pub units: Vec<ScannedUnit>,
    pub migration_order: Vec<String>,
}

/// Scans an in-memory map of relative paths to source contents and produces a
/// deterministic 3-Zone partition report and bottom-up migration order.
pub fn scan_source_tree(root_label: &str, files: &BTreeMap<String, String>) -> RepoScanReport {
    let mut normalized_files: BTreeMap<String, &str> = BTreeMap::new();
    for (raw_path, content) in files {
        let rel_path = normalize_rel_path(raw_path);
        if rel_path.is_empty() || should_skip_path(&rel_path) {
            continue;
        }
        if detect_language(&rel_path).is_some() {
            normalized_files.insert(rel_path, content.as_str());
        }
    }

    let mut units: Vec<ScannedUnit> = Vec::with_capacity(normalized_files.len());
    let mut total_loc: usize = 0;
    let mut zone_a_files: usize = 0;
    let mut zone_b_files: usize = 0;
    let mut zone_c_files: usize = 0;
    let mut lang_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (rel_path, content) in &normalized_files {
        if let Some(lang) = detect_language(rel_path) {
            let unit = scan_single_unit(rel_path, lang, content);
            total_loc = total_loc.saturating_add(unit.loc);
            match unit.zone {
                LiftZone::ZoneAPureCore => zone_a_files += 1,
                LiftZone::ZoneBIoPort => zone_b_files += 1,
                LiftZone::ZoneCFfiFirewall => zone_c_files += 1,
            }
            let lang_key = lang.as_str().to_owned();
            let entry = lang_counts.entry(lang_key).or_insert(0);
            *entry += 1;
            units.push(unit);
        }
    }

    let migration_order = compute_migration_order(&units);

    RepoScanReport {
        root_label: root_label.to_owned(),
        total_files: units.len(),
        total_loc,
        zone_a_files,
        zone_b_files,
        zone_c_files,
        lang_counts,
        units,
        migration_order,
    }
}

/// Recursively scans a directory on disk, skipping build/vendor/VCS folders, and
/// returns a deterministic `RepoScanReport`.
pub fn scan_directory_on_disk(dir: &Path) -> Result<RepoScanReport, String> {
    let root_meta = fs::symlink_metadata(dir).map_err(|err| {
        format!(
            "scan root does not exist or cannot be inspected: {}: {err}",
            dir.display()
        )
    })?;
    if root_meta.file_type().is_symlink() {
        return Err(format!(
            "scan root must not be a symlink: {}",
            dir.display()
        ));
    }
    if !root_meta.file_type().is_dir() {
        return Err(format!("scan root is not a directory: {}", dir.display()));
    }

    let mut files: BTreeMap<String, String> = BTreeMap::new();
    collect_disk_files(dir, &mut files)?;

    let root_label = dir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("repository");

    Ok(scan_source_tree(root_label, &files))
}

/// Renders a `RepoScanReport` into a concise, deterministic Markdown summary with
/// zone distribution, language breakdown, per-unit inventory, and migration order.
pub fn render_scan_markdown(report: &RepoScanReport) -> String {
    let mut out = String::new();

    let _ = writeln!(
        out,
        "# Gift 3-Zone Repo Scan Report: `{}`",
        report.root_label
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## Summary");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Metric | Value |");
    let _ = writeln!(out, "| --- | ---: |");
    let _ = writeln!(out, "| Total Supported Files | {} |", report.total_files);
    let _ = writeln!(out, "| Total Code LOC | {} |", report.total_loc);
    let _ = writeln!(out, "| Zone A (Pure Core) | {} |", report.zone_a_files);
    let _ = writeln!(out, "| Zone B (I/O Port) | {} |", report.zone_b_files);
    let _ = writeln!(out, "| Zone C (FFI Firewall) | {} |", report.zone_c_files);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Language Breakdown");
    let _ = writeln!(out);
    if report.lang_counts.is_empty() {
        let _ = writeln!(out, "_No supported source files detected._");
    } else {
        let _ = writeln!(out, "| Language | Files |");
        let _ = writeln!(out, "| --- | ---: |");
        for (lang, count) in &report.lang_counts {
            let _ = writeln!(out, "| {} | {} |", lang, count);
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Scanned Units");
    let _ = writeln!(out);
    if report.units.is_empty() {
        let _ = writeln!(out, "_No units scanned._");
    } else {
        let _ = writeln!(
            out,
            "| File | Language | Zone | LOC | Fns | Readiness | Signals |"
        );
        let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | ---: | --- |");
        for unit in &report.units {
            let mut combined_signals: Vec<&str> =
                Vec::with_capacity(unit.io_signals.len() + unit.unsafe_or_ffi_signals.len());
            for sig in &unit.io_signals {
                combined_signals.push(sig.as_str());
            }
            for sig in &unit.unsafe_or_ffi_signals {
                combined_signals.push(sig.as_str());
            }
            let sig_cell = if combined_signals.is_empty() {
                String::from("none")
            } else {
                combined_signals.join(", ")
            };
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {}.{:02}% | {} |",
                unit.rel_path,
                unit.lang.as_str(),
                unit.zone.as_str(),
                unit.loc,
                unit.fn_count,
                unit.readiness_score_bps / 100,
                unit.readiness_score_bps % 100,
                sig_cell
            );
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Bottom-Up Migration Order");
    let _ = writeln!(out);
    if report.migration_order.is_empty() {
        let _ = writeln!(out, "_No migration steps generated._");
    } else {
        let mut by_path: BTreeMap<&str, &ScannedUnit> = BTreeMap::new();
        for unit in &report.units {
            by_path.insert(unit.rel_path.as_str(), unit);
        }
        for (idx, path) in report.migration_order.iter().enumerate() {
            if let Some(unit) = by_path.get(path.as_str()) {
                let _ = writeln!(
                    out,
                    "{}. `{}` — {} ({}.{:02}% readiness)",
                    idx + 1,
                    unit.rel_path,
                    unit.zone.as_str(),
                    unit.readiness_score_bps / 100,
                    unit.readiness_score_bps % 100
                );
            } else {
                let _ = writeln!(out, "{}. `{}`", idx + 1, path);
            }
        }
    }

    out
}

fn collect_disk_files(root: &Path, out: &mut BTreeMap<String, String>) -> Result<(), String> {
    let root_meta = fs::symlink_metadata(root)
        .map_err(|err| format!("failed to stat root {}: {err}", root.display()))?;
    if root_meta.file_type().is_symlink() {
        return Err(format!(
            "scan root must not be a symlink: {}",
            root.display()
        ));
    }
    if !root_meta.file_type().is_dir() {
        return Err(format!("scan root is not a directory: {}", root.display()));
    }

    let mut worklist: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut total_bytes: u64 = 0;
    let mut collected_files: usize = 0;

    while let Some((current, depth)) = worklist.pop() {
        if depth > MAX_SCAN_DEPTH || collected_files >= MAX_FILES {
            continue;
        }

        let entries = fs::read_dir(&current)
            .map_err(|err| format!("failed to read directory {}: {err}", current.display()))?;

        let mut sorted_paths: BTreeSet<PathBuf> = BTreeSet::new();
        for entry_res in entries {
            let entry = entry_res
                .map_err(|err| format!("failed to read entry in {}: {err}", current.display()))?;
            sorted_paths.insert(entry.path());
        }

        let mut child_dirs: Vec<PathBuf> = Vec::new();

        for path in sorted_paths {
            let meta = fs::symlink_metadata(&path)
                .map_err(|err| format!("failed to stat {}: {err}", path.display()))?;
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                if depth >= MAX_SCAN_DEPTH {
                    continue;
                }
                let dir_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if is_ignored_dir_name(dir_name) {
                    continue;
                }
                child_dirs.push(path);
            } else if file_type.is_file() {
                if collected_files >= MAX_FILES {
                    break;
                }
                let rel = path.strip_prefix(root).map_err(|err| {
                    format!(
                        "failed to compute relative path for {}: {err}",
                        path.display()
                    )
                })?;
                let rel_str = normalize_rel_path(&rel.to_string_lossy());
                if rel_str.is_empty() || should_skip_path(&rel_str) {
                    continue;
                }
                if detect_language(&rel_str).is_some() {
                    if meta.len() > MAX_FILE_BYTES {
                        continue;
                    }
                    if total_bytes.saturating_add(meta.len()) > MAX_TOTAL_BYTES {
                        continue;
                    }
                    let file = fs::File::open(&path)
                        .map_err(|err| format!("failed to open file {}: {err}", path.display()))?;
                    let mut limited = file.take(MAX_FILE_BYTES + 1);
                    let mut bytes: Vec<u8> = Vec::new();
                    limited
                        .read_to_end(&mut bytes)
                        .map_err(|err| format!("failed to read file {}: {err}", path.display()))?;
                    if bytes.len() as u64 > MAX_FILE_BYTES {
                        continue;
                    }
                    if total_bytes.saturating_add(bytes.len() as u64) > MAX_TOTAL_BYTES {
                        continue;
                    }
                    let sniff_len = bytes.len().min(BINARY_SNIFF_BYTES);
                    if bytes[..sniff_len].contains(&0) {
                        continue;
                    }
                    total_bytes = total_bytes.saturating_add(bytes.len() as u64);
                    collected_files += 1;
                    let content = String::from_utf8_lossy(&bytes).into_owned();
                    out.insert(rel_str, content);
                }
            }
        }

        if collected_files >= MAX_FILES {
            break;
        }
        for dir_path in child_dirs.into_iter().rev() {
            worklist.push((dir_path, depth + 1));
        }
    }

    Ok(())
}

/// Validates that `rel` is a safe relative path free of CWE-22 traversal
/// (`..`), leading `/` or `\`, Windows drive prefixes, and NUL bytes.
#[must_use]
pub fn is_safe_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.as_bytes().contains(&0) {
        return false;
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return false;
    }
    let raw_bytes = rel.as_bytes();
    if raw_bytes.len() >= 2 && raw_bytes[0].is_ascii_alphabetic() && raw_bytes[1] == b':' {
        return false;
    }
    let mut has_real_segment = false;
    for seg in rel.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return false;
        }
        let seg_bytes = seg.as_bytes();
        if seg_bytes.len() >= 2 && seg_bytes[0].is_ascii_alphabetic() && seg_bytes[1] == b':' {
            return false;
        }
        has_real_segment = true;
    }
    has_real_segment
}

fn normalize_rel_path(raw: &str) -> String {
    if !is_safe_rel_path(raw) {
        return String::new();
    }
    let replaced = raw.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        parts.push(seg);
    }
    parts.join("/")
}

fn is_ignored_dir_name(name: &str) -> bool {
    for ignored in IGNORED_DIRS {
        if name == *ignored {
            return true;
        }
    }
    false
}

fn should_skip_path(rel_path: &str) -> bool {
    for seg in rel_path.split('/') {
        if is_ignored_dir_name(seg) {
            return true;
        }
    }
    false
}

fn detect_language(rel_path: &str) -> Option<ForeignLang> {
    let file_name = match rel_path.rsplit('/').next() {
        Some(name) => name,
        None => rel_path,
    };
    let dot_pos = file_name.rfind('.')?;
    let ext = file_name[dot_pos + 1..].to_ascii_lowercase();
    match ext.as_str() {
        "rs" => Some(ForeignLang::Rust),
        "go" => Some(ForeignLang::Go),
        "ts" | "tsx" => Some(ForeignLang::TypeScript),
        "py" => Some(ForeignLang::Python),
        "c" | "h" | "cc" | "cpp" | "hpp" => Some(ForeignLang::Cpp),
        _ => None,
    }
}

fn scan_single_unit(rel_path: &str, lang: ForeignLang, content: &str) -> ScannedUnit {
    let stripped_lines = strip_comments(lang, content);
    let mut loc: usize = 0;
    for line in &stripped_lines {
        if !line.trim().is_empty() {
            loc += 1;
        }
    }

    let imports = extract_imports(lang, &stripped_lines);
    let fn_count = count_functions(lang, &stripped_lines);
    let io_signals = detect_io_signals(lang, &stripped_lines, &imports);
    let unsafe_or_ffi_signals =
        detect_unsafe_or_ffi_signals(lang, content, &stripped_lines, &imports);

    let zone = if !unsafe_or_ffi_signals.is_empty() {
        LiftZone::ZoneCFfiFirewall
    } else if !io_signals.is_empty() {
        LiftZone::ZoneBIoPort
    } else {
        LiftZone::ZoneAPureCore
    };

    let readiness_score_bps = compute_readiness_bps(
        lang,
        zone,
        loc,
        io_signals.len(),
        unsafe_or_ffi_signals.len(),
    );

    ScannedUnit {
        rel_path: rel_path.to_owned(),
        lang,
        zone,
        loc,
        fn_count,
        io_signals,
        unsafe_or_ffi_signals,
        imports,
        readiness_score_bps,
    }
}

fn compute_readiness_bps(
    lang: ForeignLang,
    zone: LiftZone,
    loc: usize,
    io_count: usize,
    ffi_count: usize,
) -> u16 {
    let mut score: i32 = zone.base_readiness_bps() + lang.readiness_delta_bps();

    let io_penalty = (io_count as i32).saturating_mul(300).min(1_800);
    let ffi_penalty = (ffi_count as i32).saturating_mul(500).min(2_000);
    let size_penalty = if loc > 1_000 {
        600
    } else if loc > 500 {
        300
    } else if loc > 250 {
        100
    } else {
        0
    };

    score -= io_penalty;
    score -= ffi_penalty;
    score -= size_penalty;

    if score < 0 {
        0
    } else if score > 10_000 {
        10_000
    } else {
        score as u16
    }
}

fn strip_comments(lang: ForeignLang, src: &str) -> Vec<String> {
    match lang {
        ForeignLang::Python => strip_python_comments(src),
        ForeignLang::Rust | ForeignLang::Go | ForeignLang::TypeScript | ForeignLang::Cpp => {
            strip_c_style_comments(src)
        }
    }
}

fn strip_c_style_comments(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_block_comment = false;

    for raw_line in src.lines() {
        let bytes = raw_line.as_bytes();
        let len = bytes.len();
        let mut idx = 0;
        let mut in_string = false;
        let mut escaped = false;
        let mut clean = String::with_capacity(len);

        while idx < len {
            if in_block_comment {
                if idx + 1 < len && bytes[idx] == b'*' && bytes[idx + 1] == b'/' {
                    in_block_comment = false;
                    idx += 2;
                    clean.push(' ');
                } else {
                    idx += 1;
                }
                continue;
            }

            if in_string {
                let ch = raw_line[idx..].chars().next().unwrap_or(' ');
                clean.push(ch);
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                idx += ch.len_utf8();
                continue;
            }

            if idx + 1 < len && bytes[idx] == b'/' && bytes[idx + 1] == b'/' {
                break;
            }
            if idx + 1 < len && bytes[idx] == b'/' && bytes[idx + 1] == b'*' {
                in_block_comment = true;
                idx += 2;
                clean.push(' ');
                continue;
            }

            let ch = raw_line[idx..].chars().next().unwrap_or(' ');
            if ch == '"' {
                in_string = true;
            }
            clean.push(ch);
            idx += ch.len_utf8();
        }

        out.push(clean);
    }

    out
}

fn strip_python_comments(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_triple_quote: Option<u8> = None;

    for raw_line in src.lines() {
        let bytes = raw_line.as_bytes();
        let len = bytes.len();
        let mut idx = 0;
        let mut in_quote: Option<u8> = None;
        let mut escaped = false;
        let mut clean = String::with_capacity(len);

        while idx < len {
            if let Some(tq) = in_triple_quote {
                if idx + 2 < len && bytes[idx] == tq && bytes[idx + 1] == tq && bytes[idx + 2] == tq
                {
                    in_triple_quote = None;
                    idx += 3;
                    clean.push(' ');
                } else {
                    idx += 1;
                }
                continue;
            }

            if let Some(q) = in_quote {
                let ch = raw_line[idx..].chars().next().unwrap_or(' ');
                clean.push(ch);
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch as u32 == u32::from(q) {
                    in_quote = None;
                }
                idx += ch.len_utf8();
                continue;
            }

            if idx + 2 < len
                && ((bytes[idx] == b'"' && bytes[idx + 1] == b'"' && bytes[idx + 2] == b'"')
                    || (bytes[idx] == b'\'' && bytes[idx + 1] == b'\'' && bytes[idx + 2] == b'\''))
            {
                in_triple_quote = Some(bytes[idx]);
                idx += 3;
                clean.push(' ');
                continue;
            }

            if bytes[idx] == b'#' {
                break;
            }

            let ch = raw_line[idx..].chars().next().unwrap_or(' ');
            if ch == '"' || ch == '\'' {
                in_quote = Some(ch as u8);
            }
            clean.push(ch);
            idx += ch.len_utf8();
        }

        out.push(clean);
    }

    out
}

fn extract_imports(lang: ForeignLang, lines: &[String]) -> Vec<String> {
    let mut imports: BTreeSet<String> = BTreeSet::new();
    match lang {
        ForeignLang::Rust => extract_rust_imports(lines, &mut imports),
        ForeignLang::Go => extract_go_imports(lines, &mut imports),
        ForeignLang::TypeScript => extract_ts_imports(lines, &mut imports),
        ForeignLang::Python => extract_python_imports(lines, &mut imports),
        ForeignLang::Cpp => extract_cpp_imports(lines, &mut imports),
    }
    imports.into_iter().collect()
}

fn extract_rust_imports(lines: &[String], out: &mut BTreeSet<String>) {
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rest = strip_rust_visibility(trimmed);
        if let Some(after_use) = rest.strip_prefix("use ") {
            let body = after_use.trim().trim_end_matches(';').trim();
            if body.is_empty() {
                continue;
            }
            let normalized = if let Some(brace_pos) = body.find('{') {
                body[..brace_pos].trim().trim_end_matches("::")
            } else if let Some(as_pos) = body.find(" as ") {
                body[..as_pos].trim()
            } else {
                body
            };
            if !normalized.is_empty() {
                out.insert(normalized.to_owned());
            }
        } else if let Some(after_mod) = rest.strip_prefix("mod ") {
            let body = after_mod.trim();
            if let Some(mod_name) = body.strip_suffix(';') {
                let clean = mod_name.trim();
                if is_ident_like(clean) {
                    out.insert(format!("mod::{clean}"));
                }
            }
        } else if let Some(after_ext) = rest.strip_prefix("extern crate ") {
            let body = after_ext.trim().trim_end_matches(';').trim();
            let crate_name = body.split_whitespace().next().unwrap_or("");
            if is_ident_like(crate_name) {
                out.insert(crate_name.to_owned());
            }
        }
    }
}

fn strip_rust_visibility(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix("pub(")
        && let Some(close_idx) = rest.find(')')
    {
        return rest[close_idx + 1..].trim_start();
    }
    if let Some(rest) = s.strip_prefix("pub ") {
        return rest.trim_start();
    }
    s
}

fn extract_go_imports(lines: &[String], out: &mut BTreeSet<String>) {
    let mut in_block = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if in_block {
            if trimmed.starts_with(')') {
                in_block = false;
                continue;
            }
            if let Some(pkg) = extract_first_quoted(trimmed, '"') {
                out.insert(pkg);
            }
            if trimmed.contains(')') {
                in_block = false;
            }
            continue;
        }
        if let Some(after_import) = trimmed.strip_prefix("import") {
            let rest = after_import.trim();
            if rest.starts_with('(') {
                in_block = !rest.contains(')');
                if let Some(pkg) = extract_first_quoted(rest, '"') {
                    out.insert(pkg);
                }
            } else if (after_import.starts_with(' ') || after_import.starts_with('\t'))
                && let Some(pkg) = extract_first_quoted(rest, '"')
            {
                out.insert(pkg);
            }
        }
    }
}

fn extract_ts_imports(lines: &[String], out: &mut BTreeSet<String>) {
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("import ") || trimmed.starts_with("export ") {
            if let Some(after) = trimmed
                .strip_prefix("import ")
                .and_then(|rest| rest.find(" from ").map(|idx| &rest[idx + 6..]))
            {
                if let Some(spec) = extract_js_string(after) {
                    out.insert(spec);
                }
            } else if let Some(after) = trimmed.strip_prefix("import ") {
                let after = after.trim();
                if (after.starts_with('"') || after.starts_with('\''))
                    && let Some(spec) = extract_js_string(after)
                {
                    out.insert(spec);
                }
            }
        }
        if let Some(req_idx) = trimmed.find("require(") {
            let after = &trimmed[req_idx + 8..];
            if let Some(spec) = extract_js_string(after) {
                out.insert(spec);
            }
        }
    }
}

fn extract_python_imports(lines: &[String], out: &mut BTreeSet<String>) {
    for line in lines {
        let trimmed = line.trim();
        if let Some(after_import) = trimmed.strip_prefix("import ") {
            for part in after_import.split(',') {
                let mod_name = part.split_whitespace().next().unwrap_or("");
                if !mod_name.is_empty() {
                    out.insert(mod_name.to_owned());
                }
            }
        } else if let Some(after_from) = trimmed.strip_prefix("from ")
            && let Some(imp_idx) = after_from.find(" import ")
        {
            let mod_name = after_from[..imp_idx].trim();
            if !mod_name.is_empty() {
                out.insert(mod_name.to_owned());
            }
        }
    }
}

fn extract_cpp_imports(lines: &[String], out: &mut BTreeSet<String>) {
    for line in lines {
        let trimmed = line.trim();
        if let Some(after_hash) = trimmed.strip_prefix('#') {
            let rest = after_hash.trim_start();
            if let Some(after_inc) = rest.strip_prefix("include") {
                let arg = after_inc.trim();
                if let Some(inner) = arg.strip_prefix('<') {
                    if let Some(end) = inner.find('>') {
                        let header = inner[..end].trim();
                        if !header.is_empty() {
                            out.insert(header.to_owned());
                        }
                    }
                } else if let Some(header) = extract_first_quoted(arg, '"') {
                    out.insert(header);
                }
            }
        }
    }
}

fn extract_first_quoted(s: &str, quote: char) -> Option<String> {
    let start = s.find(quote)?;
    let rest = &s[start + 1..];
    let end = rest.find(quote)?;
    let val = rest[..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_owned())
    }
}

fn extract_js_string(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    if trimmed.starts_with('"') {
        extract_first_quoted(trimmed, '"')
    } else if trimmed.starts_with('\'') {
        extract_first_quoted(trimmed, '\'')
    } else {
        None
    }
}

fn count_functions(lang: ForeignLang, lines: &[String]) -> usize {
    let mut count: usize = 0;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_fn = match lang {
            ForeignLang::Rust => is_rust_fn_line(trimmed),
            ForeignLang::Go => trimmed.starts_with("func "),
            ForeignLang::TypeScript => is_ts_fn_line(trimmed),
            ForeignLang::Python => trimmed.starts_with("def ") || trimmed.starts_with("async def "),
            ForeignLang::Cpp => is_cpp_fn_line(trimmed),
        };
        if is_fn {
            count += 1;
        }
    }
    count
}

fn is_rust_fn_line(trimmed: &str) -> bool {
    let rest = strip_rust_visibility(trimmed);
    let mut cursor = rest;
    loop {
        if let Some(next) = cursor.strip_prefix("default ") {
            cursor = next.trim_start();
        } else if let Some(next) = cursor.strip_prefix("const ") {
            cursor = next.trim_start();
        } else if let Some(next) = cursor.strip_prefix("async ") {
            cursor = next.trim_start();
        } else if let Some(next) = cursor.strip_prefix("unsafe ") {
            cursor = next.trim_start();
        } else if let Some(next) = cursor.strip_prefix("extern ") {
            let after_ext = next.trim_start();
            if let Some(after_q) = after_ext.strip_prefix('"')
                && let Some(end_q) = after_q.find('"')
            {
                cursor = after_q[end_q + 1..].trim_start();
                continue;
            }
            cursor = after_ext;
        } else {
            break;
        }
    }
    if let Some(after_fn) = cursor.strip_prefix("fn ") {
        let name = after_fn.trim_start();
        return name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_');
    }
    false
}

fn is_ts_fn_line(trimmed: &str) -> bool {
    let mut cursor = trimmed;
    if let Some(next) = cursor.strip_prefix("export ") {
        cursor = next.trim_start();
    }
    if let Some(next) = cursor.strip_prefix("default ") {
        cursor = next.trim_start();
    }
    if let Some(next) = cursor.strip_prefix("async ") {
        cursor = next.trim_start();
    }
    if cursor.starts_with("function ") || cursor.starts_with("function(") {
        return true;
    }
    if (cursor.starts_with("const ") || cursor.starts_with("let "))
        && cursor.contains("=>")
        && cursor.contains('(')
    {
        return true;
    }
    let is_method_prefix = !trimmed.starts_with("if ")
        && !trimmed.starts_with("if(")
        && !trimmed.starts_with("for ")
        && !trimmed.starts_with("for(")
        && !trimmed.starts_with("while ")
        && !trimmed.starts_with("while(")
        && !trimmed.starts_with("switch ")
        && !trimmed.starts_with("switch(")
        && !trimmed.starts_with("catch ")
        && !trimmed.starts_with("catch(")
        && !trimmed.starts_with("return ")
        && !trimmed.starts_with("else")
        && !trimmed.starts_with("class ")
        && !trimmed.starts_with("interface ")
        && !trimmed.starts_with("type ");
    if is_method_prefix
        && trimmed.contains('(')
        && trimmed.contains(')')
        && trimmed.ends_with('{')
        && !trimmed.contains('=')
        && !trimmed.contains('.')
    {
        let prefix = trimmed.split('(').next().unwrap_or("").trim();
        let last_tok = prefix.split_whitespace().last().unwrap_or("");
        return is_ident_like(last_tok);
    }
    false
}

fn is_cpp_fn_line(trimmed: &str) -> bool {
    if trimmed.starts_with('#')
        || trimmed.starts_with("if ")
        || trimmed.starts_with("if(")
        || trimmed.starts_with("for ")
        || trimmed.starts_with("for(")
        || trimmed.starts_with("while ")
        || trimmed.starts_with("while(")
        || trimmed.starts_with("switch ")
        || trimmed.starts_with("switch(")
        || trimmed.starts_with("catch ")
        || trimmed.starts_with("catch(")
        || trimmed.starts_with("else")
        || trimmed.starts_with("return ")
        || trimmed.starts_with("typedef ")
        || trimmed.starts_with("struct ")
        || trimmed.starts_with("class ")
        || trimmed.starts_with("enum ")
        || trimmed.starts_with("union ")
        || trimmed.starts_with("namespace ")
        || trimmed.starts_with("using ")
        || trimmed.starts_with("case ")
        || trimmed.starts_with("default:")
    {
        return false;
    }
    if !trimmed.ends_with('{') {
        return false;
    }
    let Some(open_paren) = trimmed.find('(') else {
        return false;
    };
    if !trimmed[open_paren..].contains(')') {
        return false;
    }
    let before_paren = trimmed[..open_paren].trim();
    if before_paren.contains('=') || before_paren.contains(';') {
        return false;
    }
    before_paren.split_whitespace().count() >= 2
}

fn detect_io_signals(lang: ForeignLang, lines: &[String], imports: &[String]) -> Vec<String> {
    let mut signals: BTreeSet<String> = BTreeSet::new();

    for imp in imports {
        let lower = imp.to_ascii_lowercase();
        if lower.contains("std::net")
            || lower == "net"
            || lower.starts_with("net/")
            || lower == "socket"
            || lower == "sys/socket.h"
            || lower == "arpa/inet.h"
            || lower == "netdb.h"
            || lower == "dgram"
        {
            signals.insert("io:network".to_owned());
        }
        if lower.contains("http")
            || lower.contains("reqwest")
            || lower.contains("hyper")
            || lower.contains("axum")
            || lower.contains("actix")
            || lower == "requests"
            || lower == "urllib"
            || lower.starts_with("urllib.")
            || lower == "aiohttp"
            || lower == "httpx"
            || lower == "axios"
            || lower == "express"
            || lower.contains("curl/")
        {
            signals.insert("io:http".to_owned());
        }
        if lower.contains("std::fs")
            || lower == "fs"
            || lower == "node:fs"
            || lower == "fs/promises"
            || lower == "pathlib"
            || lower == "fstream"
            || lower == "io/ioutil"
        {
            signals.insert("io:fs".to_owned());
        }
        if lower.contains("std::env")
            || lower.contains("std::process")
            || lower == "os/exec"
            || lower == "child_process"
            || lower == "node:child_process"
            || lower == "subprocess"
        {
            signals.insert("io:env".to_owned());
        }
        if lower.contains("sqlx")
            || lower.contains("rusqlite")
            || lower.contains("diesel")
            || lower.contains("database/sql")
            || lower.contains("gorm")
            || lower.contains("pgx")
            || lower.contains("sqlite")
            || lower.contains("psycopg")
            || lower.contains("sqlalchemy")
            || lower.contains("prisma")
            || lower.contains("typeorm")
            || lower.contains("mongoose")
            || lower.contains("libpq")
        {
            signals.insert("io:db".to_owned());
        }
        if lower.starts_with("tokio") || lower.starts_with("async_std") {
            signals.insert("io:tokio".to_owned());
        }
        if lower == "time" || lower == "datetime" || lower == "chrono" {
            signals.insert("io:clock".to_owned());
        }
    }

    for line in lines {
        if contains_any(
            line,
            &[
                "TcpStream",
                "TcpListener",
                "UdpSocket",
                "net.Dial",
                "net.Listen",
                "socket(",
                "connect(",
                "bind(",
                "listen(",
                "accept(",
            ],
        ) {
            signals.insert("io:socket".to_owned());
            signals.insert("io:network".to_owned());
        }

        if contains_any(
            line,
            &[
                "http.Get(",
                "http.Post(",
                "http.ListenAndServe",
                "reqwest::",
                "requests.get(",
                "requests.post(",
                "requests.put(",
                "requests.delete(",
                "requests.Session",
                "axios.",
            ],
        ) || contains_word_call(line, "fetch")
        {
            signals.insert("io:http".to_owned());
        }

        if contains_any(
            line,
            &[
                "std::fs::",
                "fs::read",
                "fs::write",
                "fs::File",
                "File::open",
                "File::create",
                "OpenOptions",
                "os.Open(",
                "os.Create(",
                "os.ReadFile(",
                "os.WriteFile(",
                "os.Remove(",
                "fs.readFile",
                "fs.writeFile",
                "fopen(",
                "fread(",
                "fwrite(",
                "std::ifstream",
                "std::ofstream",
                "std::fstream",
            ],
        ) || ((lang == ForeignLang::Python || lang == ForeignLang::Cpp)
            && contains_word_call(line, "open"))
        {
            signals.insert("io:fs".to_owned());
        }

        if contains_any(
            line,
            &[
                "SystemTime::now",
                "Instant::now",
                "time.Now(",
                "time.Sleep(",
                "time.time(",
                "datetime.now(",
                "Date.now(",
                "new Date(",
                "clock_gettime(",
                "gettimeofday(",
                "system_clock::now",
                "steady_clock::now",
            ],
        ) {
            signals.insert("io:clock".to_owned());
        }

        if contains_any(
            line,
            &[
                "std::env::",
                "env::var",
                "os.Getenv(",
                "os.LookupEnv(",
                "os.Environ(",
                "process.env",
                "os.environ",
                "os.getenv(",
                "getenv(",
                "Command::new(",
                "exec.Command(",
                "subprocess.",
            ],
        ) {
            signals.insert("io:env".to_owned());
        }

        if contains_any(
            line,
            &[
                "sqlx::",
                "sql.Open(",
                "sqlite3.connect(",
                "sqlite3_open(",
                "psycopg2.connect(",
                "create_engine(",
            ],
        ) {
            signals.insert("io:db".to_owned());
        }

        if contains_any(line, &["tokio::", "#[tokio::main]", "#[tokio::test]"]) {
            signals.insert("io:tokio".to_owned());
        }
    }

    signals.into_iter().collect()
}

fn detect_unsafe_or_ffi_signals(
    lang: ForeignLang,
    raw_content: &str,
    lines: &[String],
    imports: &[String],
) -> Vec<String> {
    let mut signals: BTreeSet<String> = BTreeSet::new();

    if lang == ForeignLang::Go {
        for raw_line in raw_content.lines() {
            if raw_line.contains("#cgo") {
                signals.insert("ffi:cgo".to_owned());
            }
        }
    }

    for imp in imports {
        if imp == "C" && lang == ForeignLang::Go {
            signals.insert("ffi:cgo".to_owned());
        }
        if imp == "unsafe" && lang == ForeignLang::Go {
            signals.insert("ffi:unsafe".to_owned());
        }
        if imp == "ctypes" || imp.starts_with("ctypes.") || imp == "cffi" {
            signals.insert("ffi:ctypes".to_owned());
        }
        if imp == "ffi-napi" || imp == "koffi" || imp.starts_with("pyo3") || imp.starts_with("jni")
        {
            signals.insert("ffi:bridge".to_owned());
        }
        if imp == "core::arch" || imp.starts_with("core::arch::") || imp.starts_with("std::arch::")
        {
            signals.insert("ffi:asm".to_owned());
        }
        if imp == "dlfcn.h" || imp == "sys/mman.h" {
            signals.insert("ffi:manual_alloc".to_owned());
        }
    }

    for line in lines {
        if contains_any(
            line,
            &[
                "unsafe {",
                "unsafe fn ",
                "unsafe impl",
                "unsafe trait",
                "unsafe extern",
                "unsafe.Pointer",
            ],
        ) {
            signals.insert("ffi:unsafe".to_owned());
        }

        if contains_any(
            line,
            &[
                "extern \"C\"",
                "extern \"system\"",
                "extern \"stdcall\"",
                "#[no_mangle]",
                "#[export_name",
                "#[link(",
            ],
        ) {
            signals.insert("ffi:extern_c".to_owned());
        }

        if contains_any(line, &["ctypes.", "cdll.LoadLibrary", "CDLL("]) {
            signals.insert("ffi:ctypes".to_owned());
        }

        if lang == ForeignLang::Go
            && contains_any(line, &["C.CString(", "C.GoString(", "C.malloc(", "C.free("])
        {
            signals.insert("ffi:cgo".to_owned());
        }

        if contains_any(
            line,
            &[
                "asm!(",
                "global_asm!(",
                "__asm__",
                "asm volatile",
                "core::arch::",
                "std::arch::",
            ],
        ) {
            signals.insert("ffi:asm".to_owned());
        }

        if contains_any(
            line,
            &[
                "*const ",
                "*mut ",
                "std::ptr::",
                "core::ptr::",
                "mem::transmute",
                "void *",
                "void*",
                "reinterpret_cast<",
                "const_cast<",
            ],
        ) {
            signals.insert("ffi:raw_ptr".to_owned());
        }

        if contains_any(
            line,
            &[
                "malloc(",
                "calloc(",
                "realloc(",
                "free(",
                "mmap(",
                "munmap(",
                "memcpy(",
                "memmove(",
                "memset(",
                "dlopen(",
                "dlsym(",
                "alloc::alloc(",
                "alloc::dealloc(",
            ],
        ) {
            signals.insert("ffi:manual_alloc".to_owned());
        }
    }

    signals.into_iter().collect()
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    for needle in needles {
        if haystack.contains(needle) {
            return true;
        }
    }
    false
}

fn contains_word_call(line: &str, name: &str) -> bool {
    let pattern = format!("{name}(");
    let mut start = 0;
    while let Some(offset) = line[start..].find(&pattern) {
        let abs = start + offset;
        let valid_before = if abs == 0 {
            true
        } else {
            let prev = line[..abs].chars().next_back().unwrap_or(' ');
            !prev.is_ascii_alphanumeric() && prev != '_' && prev != '.' && prev != ':'
        };
        if valid_before {
            return true;
        }
        start = abs + pattern.len();
    }
    false
}

fn is_ident_like(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let first_ok = chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_');
    if !first_ok {
        return false;
    }
    for ch in chars {
        if !ch.is_ascii_alphanumeric() && ch != '_' {
            return false;
        }
    }
    true
}

fn compute_migration_order(units: &[ScannedUnit]) -> Vec<String> {
    let mut by_path: BTreeMap<&str, &ScannedUnit> = BTreeMap::new();
    let mut key_to_paths: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for unit in units {
        by_path.insert(unit.rel_path.as_str(), unit);
        for alias in unit_lookup_aliases(&unit.rel_path) {
            key_to_paths
                .entry(alias)
                .or_default()
                .insert(unit.rel_path.clone());
        }
    }

    // Build dependency map: unit -> set of local units it depends on.
    let mut deps_by_unit: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for unit in units {
        let mut deps: BTreeSet<String> = BTreeSet::new();
        for imp in &unit.imports {
            for candidate_key in import_lookup_keys(&unit.rel_path, imp) {
                if let Some(targets) = key_to_paths.get(&candidate_key) {
                    for target in targets {
                        if target != &unit.rel_path {
                            deps.insert(target.clone());
                        }
                    }
                }
            }
        }
        deps_by_unit.insert(unit.rel_path.clone(), deps);
    }

    let zones = [
        LiftZone::ZoneAPureCore,
        LiftZone::ZoneBIoPort,
        LiftZone::ZoneCFfiFirewall,
    ];
    let mut order: Vec<String> = Vec::with_capacity(units.len());

    for zone in zones {
        let mut zone_members: BTreeSet<String> = BTreeSet::new();
        for unit in units {
            if unit.zone == zone {
                zone_members.insert(unit.rel_path.clone());
            }
        }
        if zone_members.is_empty() {
            continue;
        }

        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for member in &zone_members {
            in_degree.insert(member.clone(), 0);
            dependents.insert(member.clone(), BTreeSet::new());
        }

        for member in &zone_members {
            if let Some(deps) = deps_by_unit.get(member) {
                for dep in deps {
                    if zone_members.contains(dep) {
                        if let Some(deg) = in_degree.get_mut(member) {
                            *deg += 1;
                        }
                        if let Some(rev) = dependents.get_mut(dep) {
                            rev.insert(member.clone());
                        }
                    }
                }
            }
        }

        // Priority key: (10_000 - readiness_score_bps, rel_path) so higher readiness comes first.
        let mut ready: BTreeSet<(u16, String)> = BTreeSet::new();
        for (member, deg) in &in_degree {
            if *deg == 0 {
                let inv_score = inv_readiness(&by_path, member.as_str());
                ready.insert((inv_score, member.clone()));
            }
        }

        let mut emitted: BTreeSet<String> = BTreeSet::new();
        while let Some((_, current)) = ready.pop_first() {
            emitted.insert(current.clone());
            order.push(current.clone());
            if let Some(rev_set) = dependents.get(&current) {
                for next in rev_set {
                    if let Some(deg) = in_degree.get_mut(next)
                        && *deg > 0
                    {
                        *deg -= 1;
                        if *deg == 0 {
                            let inv_score = inv_readiness(&by_path, next.as_str());
                            ready.insert((inv_score, next.clone()));
                        }
                    }
                }
            }
        }

        // Deterministic cycle-breaking fallback for any strongly connected intra-zone components.
        if emitted.len() < zone_members.len() {
            let mut remaining: BTreeSet<(usize, u16, String)> = BTreeSet::new();
            for member in &zone_members {
                if !emitted.contains(member) {
                    let deg = in_degree.get(member).copied().unwrap_or(0);
                    let inv_score = inv_readiness(&by_path, member.as_str());
                    remaining.insert((deg, inv_score, member.clone()));
                }
            }
            for (_, _, member) in remaining {
                order.push(member);
            }
        }
    }

    order
}

fn inv_readiness(by_path: &BTreeMap<&str, &ScannedUnit>, rel_path: &str) -> u16 {
    match by_path.get(rel_path) {
        Some(unit) => 10_000u16.saturating_sub(unit.readiness_score_bps),
        None => 10_000,
    }
}

fn unit_lookup_aliases(rel_path: &str) -> Vec<String> {
    let mut aliases: BTreeSet<String> = BTreeSet::new();
    aliases.insert(rel_path.to_owned());

    let no_ext = strip_extension(rel_path);
    aliases.insert(no_ext.clone());

    if let Some(after_src) = no_ext.strip_prefix("src/") {
        aliases.insert(after_src.to_owned());
        aliases.insert(after_src.replace('/', "::"));
        aliases.insert(after_src.replace('/', "."));
    }
    aliases.insert(no_ext.replace('/', "::"));
    aliases.insert(no_ext.replace('/', "."));

    if let Some(file_name) = rel_path.rsplit('/').next() {
        aliases.insert(file_name.to_owned());
        let stem = strip_extension(file_name);
        if !stem.is_empty() && stem != "mod" && stem != "index" && stem != "__init__" {
            aliases.insert(stem);
        }
    }

    aliases.into_iter().collect()
}

fn import_lookup_keys(importer_rel_path: &str, imp: &str) -> Vec<String> {
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let trimmed = imp.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    keys.insert(trimmed.to_owned());

    if let Some(rest) = trimmed.strip_prefix("crate::") {
        keys.insert(rest.to_owned());
        keys.insert(rest.replace("::", "/"));
        if let Some((prefix, _)) = rest.rsplit_once("::") {
            keys.insert(prefix.to_owned());
            keys.insert(prefix.replace("::", "/"));
        }
    } else if let Some(rest) = trimmed.strip_prefix("super::") {
        keys.insert(rest.to_owned());
        if let Some(first) = rest.split("::").next() {
            keys.insert(first.to_owned());
        }
    } else if let Some(rest) = trimmed.strip_prefix("mod::") {
        keys.insert(rest.to_owned());
        if let Some((parent, _)) = importer_rel_path.rsplit_once('/') {
            keys.insert(format!("{parent}/{rest}"));
        }
    }

    if trimmed.starts_with("./") || trimmed.starts_with("../") {
        let resolved = resolve_relative_import(importer_rel_path, trimmed);
        if !resolved.is_empty() {
            keys.insert(resolved.clone());
            keys.insert(strip_extension(&resolved));
        }
    }

    if trimmed.contains('.') && !trimmed.contains('/') {
        let dotted = trimmed.trim_start_matches('.');
        if !dotted.is_empty() {
            keys.insert(dotted.to_owned());
            keys.insert(dotted.replace('.', "/"));
        }
    }

    if trimmed.contains('/') {
        keys.insert(strip_extension(trimmed));
        if let Some(last) = trimmed.rsplit('/').next() {
            keys.insert(last.to_owned());
            keys.insert(strip_extension(last));
        }
    }

    keys.into_iter().collect()
}

fn resolve_relative_import(importer_rel_path: &str, rel_imp: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    if let Some((parent, _)) = importer_rel_path.rsplit_once('/') {
        for seg in parent.split('/') {
            if !seg.is_empty() {
                stack.push(seg);
            }
        }
    }
    for seg in rel_imp.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    stack.join("/")
}

fn strip_extension(path: &str) -> String {
    let slash_pos = path.rfind('/');
    let dot_pos = path.rfind('.');
    match (slash_pos, dot_pos) {
        (Some(s), Some(d)) if d > s => path[..d].to_owned(),
        (None, Some(d)) => path[..d].to_owned(),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_raft_consensus_rust_multi_zone_and_topo_order() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "src/raft/log.rs".to_owned(),
            r#"
pub struct LogEntry {
    pub term: u64,
    pub index: u64,
}

pub fn append_entry(entries: &mut Vec<LogEntry>, term: u64) -> u64 {
    let next_index = (entries.len() as u64) + 1;
    entries.push(LogEntry { term, index: next_index });
    next_index
}
"#
            .to_owned(),
        );
        files.insert(
            "src/raft/node.rs".to_owned(),
            r#"
use crate::raft::log::LogEntry;

pub fn quorum_size(cluster_len: usize) -> usize {
    (cluster_len / 2) + 1
}

pub fn can_grant_vote(candidate_term: u64, current_term: u64, _last: &LogEntry) -> bool {
    candidate_term >= current_term
}
"#
            .to_owned(),
        );
        files.insert(
            "src/raft/rpc.rs".to_owned(),
            r#"
use crate::raft::node::quorum_size;
use tokio::net::TcpStream;

pub async fn broadcast_append_entries(addr: &str, cluster_len: usize) -> usize {
    let _stream = TcpStream::connect(addr).await;
    quorum_size(cluster_len)
}
"#
            .to_owned(),
        );

        let report = scan_source_tree("raft-consensus", &files);
        assert_eq!(report.total_files, 3);
        assert_eq!(report.zone_a_files, 2);
        assert_eq!(report.zone_b_files, 1);
        assert_eq!(report.zone_c_files, 0);
        assert_eq!(report.lang_counts.get("Rust"), Some(&3));

        // Bottom-up order: Zone A leaf (log.rs) -> Zone A caller (node.rs) -> Zone B port (rpc.rs).
        assert_eq!(
            report.migration_order,
            vec![
                "src/raft/log.rs".to_owned(),
                "src/raft/node.rs".to_owned(),
                "src/raft/rpc.rs".to_owned(),
            ]
        );
    }

    #[test]
    fn test_http_parser_typescript_pure_vs_fetch_port() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "src/http/parser.ts".to_owned(),
            r#"
// Pure HTTP/1.1 parser — never performs fetch() or socket calls.
export interface ParsedRequest {
    method: string;
    path: string;
}

export function parseRequestLine(line: string): ParsedRequest {
    const parts = line.split(" ");
    return { method: parts[0] || "GET", path: parts[1] || "/" };
}

export const normalizeHeader = (name: string): string => {
    return name.trim().toLowerCase();
};
"#
            .to_owned(),
        );
        files.insert(
            "src/http/client.ts".to_owned(),
            r#"
import { parseRequestLine } from "./parser";

export async function forwardRequest(url: string, rawLine: string): Promise<number> {
    const req = parseRequestLine(rawLine);
    const resp = await fetch(url + req.path);
    return resp.status;
}
"#
            .to_owned(),
        );

        let report = scan_source_tree("http-parser-ts", &files);
        assert_eq!(report.total_files, 2);
        assert_eq!(report.zone_a_files, 1);
        assert_eq!(report.zone_b_files, 1);
        assert_eq!(report.zone_c_files, 0);
        assert_eq!(report.lang_counts.get("TypeScript"), Some(&2));

        let mut parser_unit: Option<&ScannedUnit> = None;
        let mut client_unit: Option<&ScannedUnit> = None;
        for u in &report.units {
            if u.rel_path == "src/http/parser.ts" {
                parser_unit = Some(u);
            } else if u.rel_path == "src/http/client.ts" {
                client_unit = Some(u);
            }
        }
        let parser = parser_unit.expect("parser.ts present");
        let client = client_unit.expect("client.ts present");
        assert_eq!(parser.zone, LiftZone::ZoneAPureCore);
        assert_eq!(parser.fn_count, 2);
        assert!(parser.io_signals.is_empty());

        assert_eq!(client.zone, LiftZone::ZoneBIoPort);
        assert!(client.io_signals.contains(&"io:http".to_owned()));
        assert_eq!(
            report.migration_order,
            vec![
                "src/http/parser.ts".to_owned(),
                "src/http/client.ts".to_owned(),
            ]
        );
    }

    #[test]
    fn test_drone_pid_controller_python_and_go() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "control/pid.py".to_owned(),
            r#"
"""
Pure Drone PID flight controller.
Note: unsafe pointer access and requests.get() are intentionally absent here.
"""
# fetch() is handled in the Go telemetry uplink, not here.
def compute_thrust(error: int, integral: int, derivative: int) -> int:
    kp = 12
    ki = 3
    kd = 5
    return kp * error + ki * integral + kd * derivative

async def clamp_motor_pwm(value: int) -> int:
    if value < 1000:
        return 1000
    if value > 2000:
        return 2000
    return value
"#
            .to_owned(),
        );
        files.insert(
            "telemetry/uplink.go".to_owned(),
            r#"
package telemetry

import (
    "net/http"
    "time"
)

func SendHeartbeat(endpoint string) error {
    _ = time.Now()
    _, err := http.Get(endpoint)
    return err
}
"#
            .to_owned(),
        );

        let report = scan_source_tree("drone-flight-stack", &files);
        assert_eq!(report.total_files, 2);
        assert_eq!(report.zone_a_files, 1);
        assert_eq!(report.zone_b_files, 1);
        assert_eq!(report.zone_c_files, 0);
        assert_eq!(report.lang_counts.get("Python"), Some(&1));
        assert_eq!(report.lang_counts.get("Go"), Some(&1));

        let mut pid_unit: Option<&ScannedUnit> = None;
        let mut uplink_unit: Option<&ScannedUnit> = None;
        for u in &report.units {
            if u.rel_path == "control/pid.py" {
                pid_unit = Some(u);
            } else if u.rel_path == "telemetry/uplink.go" {
                uplink_unit = Some(u);
            }
        }
        let pid = pid_unit.expect("pid.py present");
        let uplink = uplink_unit.expect("uplink.go present");
        assert_eq!(pid.zone, LiftZone::ZoneAPureCore);
        assert_eq!(pid.fn_count, 2);
        assert!(pid.io_signals.is_empty());
        assert!(pid.unsafe_or_ffi_signals.is_empty());

        assert_eq!(uplink.zone, LiftZone::ZoneBIoPort);
        assert_eq!(uplink.fn_count, 1);
        assert!(uplink.io_signals.contains(&"io:http".to_owned()));
        assert!(uplink.io_signals.contains(&"io:clock".to_owned()));
        assert_eq!(
            report.migration_order,
            vec![
                "control/pid.py".to_owned(),
                "telemetry/uplink.go".to_owned(),
            ]
        );
    }

    #[test]
    fn test_lsm_storage_engine_all_three_zones() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "storage/memtable.rs".to_owned(),
            r#"
use std::collections::BTreeMap;

pub fn insert_kv(table: &mut BTreeMap<String, Vec<u8>>, k: String, v: Vec<u8>) {
    table.insert(k, v);
}
"#
            .to_owned(),
        );
        files.insert(
            "storage/wal.rs".to_owned(),
            r#"
use std::fs::OpenOptions;
use std::io::Write;

pub fn append_wal(path: &str, payload: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(payload)
}
"#
            .to_owned(),
        );
        files.insert(
            "storage/mmap_index.cpp".to_owned(),
            r#"
#include <sys/mman.h>
#include <cstddef>

void* map_sstable_index(int fd, std::size_t length) {
    return mmap(nullptr, length, PROT_READ, MAP_PRIVATE, fd, 0);
}
"#
            .to_owned(),
        );

        let report = scan_source_tree("lsm-storage", &files);
        assert_eq!(report.total_files, 3);
        assert_eq!(report.zone_a_files, 1);
        assert_eq!(report.zone_b_files, 1);
        assert_eq!(report.zone_c_files, 1);
        assert_eq!(report.lang_counts.get("Rust"), Some(&2));
        assert_eq!(report.lang_counts.get("C/C++"), Some(&1));

        assert_eq!(
            report.migration_order,
            vec![
                "storage/memtable.rs".to_owned(),
                "storage/wal.rs".to_owned(),
                "storage/mmap_index.cpp".to_owned(),
            ]
        );
    }

    #[test]
    fn test_c_ffi_driver_cgo_and_ctypes_firewall() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "drivers/sensor_dma.c".to_owned(),
            r#"
#include <stdlib.h>

void* alloc_dma_ring(size_t bytes) {
    void* buf = malloc(bytes);
    asm volatile("" ::: "memory");
    return buf;
}

void free_dma_ring(void* buf) {
    free(buf);
}
"#
            .to_owned(),
        );
        files.insert(
            "drivers/bridge.go".to_owned(),
            r#"
package drivers

// #cgo LDFLAGS: -lsensor_dma
import "C"
import "unsafe"

func RawPtr(p unsafe.Pointer) uintptr {
    return uintptr(p)
}
"#
            .to_owned(),
        );
        files.insert(
            "drivers/wrapper.py".to_owned(),
            r#"
import ctypes

def load_driver(path: str):
    return ctypes.CDLL(path)
"#
            .to_owned(),
        );

        let report = scan_source_tree("sensor-ffi-drivers", &files);
        assert_eq!(report.total_files, 3);
        assert_eq!(report.zone_a_files, 0);
        assert_eq!(report.zone_b_files, 0);
        assert_eq!(report.zone_c_files, 3);

        for unit in &report.units {
            assert_eq!(unit.zone, LiftZone::ZoneCFfiFirewall);
            assert!(!unit.unsafe_or_ffi_signals.is_empty());
            assert!(unit.readiness_score_bps <= 3_000);
        }
    }

    #[test]
    fn test_skip_ignored_directories_and_unsupported_files() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "target/debug/generated.rs".to_owned(),
            "pub fn a() {}".to_owned(),
        );
        files.insert(
            "node_modules/pkg/index.ts".to_owned(),
            "export function b() {}".to_owned(),
        );
        files.insert(".git/hooks/check.py".to_owned(), "def c(): pass".to_owned());
        files.insert(
            "vendor/thirdparty/net.go".to_owned(),
            "func d() {}".to_owned(),
        );
        files.insert(
            "__pycache__/cached.py".to_owned(),
            "def e(): pass".to_owned(),
        );
        files.insert(
            "dist/bundle.ts".to_owned(),
            "export const f = () => 1;".to_owned(),
        );
        files.insert(
            "build/out.cpp".to_owned(),
            "int g() { return 0; }".to_owned(),
        );
        files.insert("README.md".to_owned(), "# Not a source file".to_owned());
        files.insert(
            "src/core.rs".to_owned(),
            "pub fn add(a: i64, b: i64) -> i64 { a + b }".to_owned(),
        );

        let report = scan_source_tree("filtered-repo", &files);
        assert_eq!(report.total_files, 1);
        assert_eq!(report.zone_a_files, 1);
        assert_eq!(report.units[0].rel_path, "src/core.rs");
    }

    #[test]
    fn test_scan_directory_on_disk_and_render_markdown() {
        let tmp_root =
            std::env::temp_dir().join(format!("gift_lifter_scanner_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_root);
        fs::create_dir_all(tmp_root.join("src")).expect("create src dir");
        fs::create_dir_all(tmp_root.join("target")).expect("create target dir");
        fs::create_dir_all(tmp_root.join("drivers")).expect("create drivers dir");

        fs::write(
            tmp_root.join("src/pid.py"),
            "def step_pid(err: int) -> int:\n    return err * 4\n",
        )
        .expect("write pid.py");
        fs::write(tmp_root.join("target/ignored.rs"), "pub fn ignored() {}\n")
            .expect("write ignored.rs");
        fs::write(
            tmp_root.join("drivers/hw.c"),
            "#include <stdlib.h>\nvoid* alloc_hw(size_t n) { return malloc(n); }\n",
        )
        .expect("write hw.c");

        let report = scan_directory_on_disk(&tmp_root).expect("scan disk dir");
        let _ = fs::remove_dir_all(&tmp_root);

        assert_eq!(report.total_files, 2);
        assert_eq!(report.zone_a_files, 1);
        assert_eq!(report.zone_c_files, 1);

        let md = render_scan_markdown(&report);
        assert!(md.contains("# Gift 3-Zone Repo Scan Report:"));
        assert!(md.contains("| Zone A (Pure Core) | 1 |"));
        assert!(md.contains("| Zone C (FFI Firewall) | 1 |"));
        assert!(md.contains("`src/pid.py`"));
        assert!(md.contains("`drivers/hw.c`"));
        assert!(md.contains("## Bottom-Up Migration Order"));
    }

    #[test]
    fn test_cyclic_intra_zone_imports_terminate_deterministically() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "src/alpha.rs".to_owned(),
            "use crate::beta::step_b;\npub fn step_a(x: i32) -> i32 { step_b(x + 1) }\n".to_owned(),
        );
        files.insert(
            "src/beta.rs".to_owned(),
            "use crate::alpha::step_a;\npub fn step_b(x: i32) -> i32 { step_a(x - 1) }\n"
                .to_owned(),
        );

        let r1 = scan_source_tree("cyclic-core", &files);
        let r2 = scan_source_tree("cyclic-core", &files);
        assert_eq!(r1, r2);
        assert_eq!(r1.migration_order.len(), 2);
        assert_eq!(
            r1.migration_order,
            vec!["src/alpha.rs".to_owned(), "src/beta.rs".to_owned()]
        );
    }

    #[test]
    fn test_cwe22_path_traversal_rejected() {
        assert!(!is_safe_rel_path("../../../pwn.rs"));
        assert!(!is_safe_rel_path("..\\..\\..\\pwn.rs"));
        assert!(normalize_rel_path("../../../pwn.rs").is_empty());
        assert!(normalize_rel_path("..\\..\\..\\pwn.rs").is_empty());

        assert!(!is_safe_rel_path("/etc/passwd"));
        assert!(!is_safe_rel_path("\\windows\\system32\\pwn.rs"));
        assert!(!is_safe_rel_path(&format!("{}:\\pwn.rs", 'C')));
        assert!(!is_safe_rel_path(&format!("{}:/pwn.rs", 'C')));
        assert!(!is_safe_rel_path("src/../../pwn.rs"));
        assert!(!is_safe_rel_path("src/foo\0.rs"));
        assert!(!is_safe_rel_path(""));
        assert!(!is_safe_rel_path("."));

        assert!(is_safe_rel_path("src/lib.rs"));
        assert!(is_safe_rel_path("./src/lib.rs"));
        assert_eq!(normalize_rel_path("./src\\mod\\a.rs"), "src/mod/a.rs");

        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert("../../../pwn.rs".to_owned(), "pub fn pwn() {}".to_owned());
        files.insert(
            "..\\..\\..\\pwn.rs".to_owned(),
            "pub fn pwn2() {}".to_owned(),
        );
        files.insert(
            "src/safe.rs".to_owned(),
            "pub fn ok(x: i32) -> i32 { x }".to_owned(),
        );
        let report = scan_source_tree("traversal-test", &files);
        assert_eq!(report.total_files, 1);
        assert_eq!(report.units[0].rel_path, "src/safe.rs");
    }

    #[test]
    fn test_disk_scan_skips_binary_nul_files() {
        let tmp_root = std::env::temp_dir().join(format!(
            "gift_lifter_scanner_bin_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);
        fs::create_dir_all(tmp_root.join("src")).expect("create src dir");
        fs::write(
            tmp_root.join("src/good.rs"),
            "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
        )
        .expect("write good.rs");
        fs::write(tmp_root.join("src/binary.rs"), b"pub fn bad() {}\0\x01\x02")
            .expect("write binary.rs");

        let report = scan_directory_on_disk(&tmp_root).expect("scan disk dir");
        let _ = fs::remove_dir_all(&tmp_root);

        assert_eq!(report.total_files, 1);
        assert_eq!(report.units[0].rel_path, "src/good.rs");
    }
}
