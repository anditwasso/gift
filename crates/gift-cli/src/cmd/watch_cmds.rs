// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M7)
//!
//! Incremental Salsa-backed `giftc watch` file watcher and check loop.
//!
//! Scans `gift.toml`, `src/**/*.gift`, and `tests/**/*.gift` deterministically
//! using BLAKE3 content digests (skipping `target/`, `.gift-build/`, and `.git/`),
//! feeds changed sources into [`gift_v1_frontend::salsa_incremental_engine::IncrementalDb`]
//! for `GFI1` 4-hash early-cutoff tracking, and runs unified P-1 Spine checks
//! on modified `.gift` modules.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use gift_v1_frontend::salsa_incremental_engine::IncrementalDb;
use gift_v1_frontend::spine_driver::spine_p1_check_source;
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
        if manifest_path.is_file() {
            let digest = hash_file_bounded(&manifest_path)?;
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
}

/// Executes a single incremental watch cycle comparing `previous` against `current`,
/// updating `salsa_db` for `GFI1` early-cutoff tracking, and running P-1 Spine checks
/// on all changed `.gift` files (plus `gift.toml` manifest validation when modified).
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

    for removed in &removed_paths {
        if is_gift_file(removed) {
            let key = to_posix_rel(removed);
            let _ = salsa_db.remove_file(&key);
        }
    }

    let mut changed_files: Vec<String> = Vec::with_capacity(changed_paths.len());
    let mut diagnostics: Vec<String> = Vec::new();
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
                                diagnostics.push(format!(
                                    "[{ERR_WATCH_MANIFEST}] {rel_posix}: {violation}"
                                ));
                            }
                        }
                    }
                    Err(err) => {
                        diagnostics.push(format!("[{ERR_WATCH_MANIFEST}] {rel_posix}: {err}"));
                    }
                },
                Err(err) => {
                    diagnostics.push(format!(
                        "[{ERR_WATCH_IO}] failed to read `{rel_posix}`: {err}"
                    ));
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
                diagnostics.push(format!(
                    "[{ERR_WATCH_IO}] failed to read `{rel_posix}`: {err}"
                ));
                continue;
            }
        };

        let stats = salsa_db.set_file(&rel_posix, &source);
        early_cutoff_count = early_cutoff_count.saturating_add(stats.early_cutoffs);

        let module_name = sanitize_watch_module_name(rel_path);
        checked_files = checked_files.saturating_add(1);
        if let Err(errs) = spine_p1_check_source(&module_name, &source) {
            for err in errs {
                diagnostics.push(format!("{rel_posix}: {err}"));
            }
        }
    }

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let error_count = diagnostics.len();

    WatchCycleReport {
        revision,
        changed_files,
        checked_files,
        error_count,
        elapsed_ms,
        early_cutoff_count,
        diagnostics,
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

    let read_dir = fs::read_dir(current_dir).map_err(|err| {
        format!(
            "failed to read directory `{}`: {err}",
            current_dir.display()
        )
    })?;

    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_res in read_dir {
        let entry = entry_res.map_err(|err| {
            format!(
                "failed to inspect entry in `{}`: {err}",
                current_dir.display()
            )
        })?;
        entries.push(entry.path());
    }
    entries.sort();

    for path in entries {
        let meta = fs::symlink_metadata(&path)
            .map_err(|err| format!("failed to stat `{}`: {err}", path.display()))?;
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
            let digest = hash_file_bounded(&path)?;
            out.insert(rel, digest);
        }
    }

    Ok(())
}

fn hash_file_bounded(path: &Path) -> Result<[u8; 32], String> {
    let meta =
        fs::metadata(path).map_err(|err| format!("failed to stat `{}`: {err}", path.display()))?;
    if meta.len() > MAX_WATCH_FILE_BYTES {
        return Err(format!(
            "file `{}` exceeds {MAX_WATCH_FILE_BYTES}-byte watch limit",
            path.display()
        ));
    }
    let bytes =
        fs::read(path).map_err(|err| format!("failed to read `{}`: {err}", path.display()))?;
    Ok(*blake3::hash(&bytes).as_bytes())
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

        let args = vec![dir.to_string_lossy().to_string(), "--once".to_string()];
        assert_eq!(cmd_watch(&args), ExitCode::FAILURE);

        let _ = fs::remove_dir_all(&dir);
    }
}
