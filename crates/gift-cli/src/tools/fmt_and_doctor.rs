// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! Gift canonical formatter (`giftc fmt`) and unified health diagnostics (`giftc doctor`)

#![forbid(unsafe_code)]

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::{Deserialize, Serialize};

use crate::migrate::{CstToken, TokenKind, TriviaKind, tokenize_lossless};
use crate::sync_extended::{SsotSyncConfig, SyncMode, run_ssot_sync};

/// Default formatting parameters (overridable via [`FmtConfig`], preserving legacy defaults)
pub const FMT_MAX_WIDTH: usize = 100;
pub const FMT_INDENT_SPACES: usize = 2;

/// Default target-derived stack frame bound in bytes (16 KiB compatibility default).
pub const DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES: usize = 16_384;

/// Maximum single file size (16 MiB) permitted during bounded reads to prevent OOM.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Configurable formatting and bounded-read parameters (defaults match prior behavior).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmtConfig {
    pub max_width: usize,
    pub indent_spaces: usize,
    pub max_file_bytes: u64,
    /// Target-derived stack frame bound in bytes (defaults to `DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES`).
    pub target_derived_stack_bound_bytes: usize,
}

impl Default for FmtConfig {
    fn default() -> Self {
        Self {
            max_width: FMT_MAX_WIDTH,
            indent_spaces: FMT_INDENT_SPACES,
            max_file_bytes: MAX_FILE_BYTES as u64,
            target_derived_stack_bound_bytes: DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES,
        }
    }
}

fn read_bounded_utf8_with_limit(path: &Path, max_bytes: u64) -> io::Result<String> {
    crate::read_file_to_string_bounded(path, max_bytes).map_err(|err| {
        let kind = if err.starts_with("E-IO-OPEN:") {
            io::ErrorKind::NotFound
        } else {
            io::ErrorKind::InvalidData
        };
        io::Error::new(kind, err)
    })
}

fn reject_symlink_target(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing to overwrite symlink `{}`", path.display()),
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

// ============================================================================
// Part A: `giftc fmt` — Deterministic single-format output + sidecar TriviaMap
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentKind {
    DocOuter,
    DocInner,
    Line,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentEntry {
    pub kind: CommentKind,
    pub text: String,
    pub blank_lines_before: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TriviaSlot {
    pub leading: Vec<CommentEntry>,
    pub trailing: Option<CommentEntry>,
    pub blank_lines_before: usize,
}

/// Sidecar comment table keyed by semantic token index (`usize::MAX` marks trailing EOF comments)
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TriviaMap {
    pub slots: BTreeMap<usize, TriviaSlot>,
}

#[derive(Debug, Clone)]
pub struct FmtResult {
    pub formatted: String,
    pub changed: bool,
    pub preserved_comments: usize,
}

/// Extracts the semantic token stream and sidecar `TriviaMap` from source
pub fn extract_tokens_and_trivia(src: &str) -> (Vec<CstToken>, TriviaMap) {
    let raw = tokenize_lossless(&src.replace("\r\n", "\n"));
    let mut semantic = Vec::with_capacity(raw.len());
    let mut trivia_map = TriviaMap::default();

    for tok in raw {
        let idx = if tok.kind == TokenKind::Eof {
            usize::MAX
        } else {
            semantic.len()
        };

        let mut newlines_since_last = 0usize;
        let mut slot = TriviaSlot::default();
        let mut attached_to_prev_trailing = false;

        for tr in &tok.leading_trivia {
            match tr.kind {
                TriviaKind::Newline => {
                    newlines_since_last += 1;
                }
                TriviaKind::Whitespace => {}
                TriviaKind::LineComment | TriviaKind::BlockComment => {
                    let kind = if tr.text.starts_with("///") {
                        CommentKind::DocOuter
                    } else if tr.text.starts_with("//!") {
                        CommentKind::DocInner
                    } else if tr.kind == TriviaKind::BlockComment {
                        CommentKind::Block
                    } else {
                        CommentKind::Line
                    };
                    let entry = CommentEntry {
                        kind,
                        text: tr.text.trim_end().to_string(),
                        blank_lines_before: newlines_since_last.saturating_sub(1).min(1),
                    };
                    // If before the first newline and a prior semantic token exists, attach as its trailing inline comment
                    if newlines_since_last == 0
                        && !semantic.is_empty()
                        && !attached_to_prev_trailing
                    {
                        trivia_map
                            .slots
                            .entry(semantic.len() - 1)
                            .or_default()
                            .trailing = Some(entry);
                        attached_to_prev_trailing = true;
                    } else {
                        slot.leading.push(entry);
                    }
                    newlines_since_last = 0;
                }
            }
        }

        slot.blank_lines_before = newlines_since_last.saturating_sub(1).min(1);
        if !slot.leading.is_empty() || slot.blank_lines_before > 0 {
            trivia_map.slots.insert(idx, slot);
        }

        if tok.kind != TokenKind::Eof {
            semantic.push(CstToken {
                kind: tok.kind,
                text: tok.text,
                leading_trivia: Vec::new(),
            });
        }
    }

    (semantic, trivia_map)
}

/// Performs deterministic canonical formatting using default [`FmtConfig`] (100-column limit, 2-space indent, preserving sidecar `TriviaMap` comments)
pub fn format_gift_source(src: &str) -> FmtResult {
    format_gift_source_with_config(src, FmtConfig::default())
}

/// Performs deterministic formatting with an explicit [`FmtConfig`] (allowing custom line width and indentation)
pub fn format_gift_source_with_config(src: &str, cfg: FmtConfig) -> FmtResult {
    let normalized = src.replace("\r\n", "\n");
    let (tokens, trivia_map) = extract_tokens_and_trivia(&normalized);
    let preserved_comments: usize = trivia_map
        .slots
        .values()
        .map(|s| s.leading.len() + usize::from(s.trailing.is_some()))
        .sum();

    let mut out = String::with_capacity(normalized.len() + 64);
    let mut indent: usize = 0;
    let mut col: usize = 0;
    let mut line_start = true;

    let indent_spaces = cfg.indent_spaces;
    let max_width = cfg.max_width;
    let push_indent = |buf: &mut String, lvl: usize, c: &mut usize| {
        let spaces = lvl * indent_spaces;
        for _ in 0..spaces {
            buf.push(' ');
        }
        *c = spaces;
    };

    for (i, tok) in tokens.iter().enumerate() {
        let is_rbrace = tok.kind == TokenKind::Punct && tok.text == "}";
        if is_rbrace {
            indent = indent.saturating_sub(1);
            if !line_start {
                out.push('\n');
                line_start = true;
                col = 0;
            }
        }

        // Re-attach leading blank lines and sidecar comments
        if let Some(slot) = trivia_map.slots.get(&i) {
            if slot.blank_lines_before > 0 && !out.is_empty() && !out.ends_with("\n\n") {
                if !line_start {
                    out.push('\n');
                    line_start = true;
                    col = 0;
                }
                out.push('\n');
            }
            for cmt in &slot.leading {
                if !line_start {
                    out.push('\n');
                    col = 0;
                }
                if cmt.blank_lines_before > 0 && !out.is_empty() && !out.ends_with("\n\n") {
                    out.push('\n');
                }
                push_indent(&mut out, indent, &mut col);
                out.push_str(&cmt.text);
                out.push('\n');
                line_start = true;
                col = 0;
            }
        }

        // Insert newline before statement keywords appearing mid-line
        let is_stmt_kw = tok.kind == TokenKind::Ident
            && matches!(
                tok.text.as_str(),
                "fn" | "let"
                    | "return"
                    | "if"
                    | "for"
                    | "while"
                    | "design"
                    | "state"
                    | "transition"
            );
        let prev_tok = i.checked_sub(1).and_then(|p| tokens.get(p));
        if is_stmt_kw
            && !line_start
            && let Some(prev) = prev_tok
            && prev.text != "else"
            && prev.text != "export"
            && prev.text != "="
            && prev.text != "=>"
        {
            out.push('\n');
            line_start = true;
            col = 0;
        }

        if line_start {
            push_indent(&mut out, indent, &mut col);
            line_start = false;
        } else if let Some(prev) = prev_tok
            && needs_space_between(prev, tok)
        {
            // Deterministically wrap at commas or binary operators when exceeding configured line width
            let projected = col + 1 + tok.text.len();
            if projected > max_width
                && matches!(prev.text.as_str(), "," | "=>" | "<-" | "&&" | "||")
            {
                out.push('\n');
                push_indent(&mut out, indent + 1, &mut col);
            } else {
                out.push(' ');
                col += 1;
            }
        }

        out.push_str(&tok.text);
        col += tok.text.len();

        // Re-attach trailing inline comments
        if let Some(slot) = trivia_map.slots.get(&i)
            && let Some(trailing) = &slot.trailing
        {
            out.push(' ');
            out.push_str(&trailing.text);
            out.push('\n');
            line_start = true;
            col = 0;
        }

        if tok.kind == TokenKind::Punct && tok.text == "{" {
            let next_is_rbrace = tokens
                .get(i + 1)
                .is_some_and(|n| n.kind == TokenKind::Punct && n.text == "}");
            if !next_is_rbrace {
                indent += 1;
                if !line_start {
                    out.push('\n');
                    line_start = true;
                    col = 0;
                }
            }
        } else if is_rbrace {
            let followed_by_continuation = tokens
                .get(i + 1)
                .is_some_and(|n| matches!(n.text.as_str(), "else" | "," | ";" | ")" | "]"));
            if !followed_by_continuation && !line_start {
                out.push('\n');
                line_start = true;
                col = 0;
            }
        } else if tok.kind == TokenKind::Punct && tok.text == ";" && !line_start {
            out.push('\n');
            line_start = true;
            col = 0;
        }
    }

    // Re-attach trailing EOF comments
    if let Some(eof_slot) = trivia_map.slots.get(&usize::MAX) {
        if !line_start {
            out.push('\n');
        }
        for cmt in &eof_slot.leading {
            out.push_str(&cmt.text);
            out.push('\n');
        }
    }

    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }

    let changed = out != normalized;
    FmtResult {
        formatted: out,
        changed,
        preserved_comments,
    }
}

fn needs_space_between(prev: &CstToken, cur: &CstToken) -> bool {
    if matches!(prev.text.as_str(), "(" | "[" | "." | "::") {
        return false;
    }
    if matches!(cur.text.as_str(), ")" | "]" | "," | ";" | "." | "::" | ":") {
        return false;
    }
    if cur.text == "("
        && prev.kind == TokenKind::Ident
        && !matches!(
            prev.text.as_str(),
            "if" | "while" | "for" | "match" | "return"
        )
    {
        return false;
    }
    if prev.text == "{" && cur.text == "}" {
        return false;
    }
    true
}

/// Formats a file (`check_only = true` for CI check mode, using default [`FmtConfig`])
pub fn run_fmt_file(path: &Path, check_only: bool) -> io::Result<FmtResult> {
    run_fmt_file_with_config(path, check_only, FmtConfig::default())
}

/// Formats a file with an explicit [`FmtConfig`] (custom line width, indent, and bounded-read cap)
pub fn run_fmt_file_with_config(
    path: &Path,
    check_only: bool,
    cfg: FmtConfig,
) -> io::Result<FmtResult> {
    let raw = read_bounded_utf8_with_limit(path, cfg.max_file_bytes)?;
    let res = format_gift_source_with_config(&raw, cfg);
    if res.changed && !check_only {
        reject_symlink_target(path)?;
        let tmp = path.with_extension("gift.fmt");
        reject_symlink_target(&tmp)?;
        fs::write(&tmp, res.formatted.as_bytes())?;
        fs::rename(&tmp, path)?;
    }
    Ok(res)
}

// ============================================================================
// Part B: `giftc doctor` — Environment, toolchain, SSOT, and Crate DAG diagnostics
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub id: String,
    pub category: String,
    pub status: CheckStatus,
    pub summary: String,
    pub remediation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateDagReport {
    pub crate_count: usize,
    pub edge_count: usize,
    pub topological_order: Vec<String>,
    pub cycle_nodes: Vec<String>,
    pub missing_forbid_unsafe: Vec<String>,
    pub nondeterministic_map_hits: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub overall_healthy: bool,
    pub checks: Vec<DoctorCheck>,
    pub crate_dag: CrateDagReport,
}

impl DoctorReport {
    pub fn exit_code(&self) -> ExitCode {
        if self.overall_healthy {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }

    pub fn render_human(&self) -> String {
        let mut out = String::new();
        out.push_str("Gift Doctor Diagnostic Report\n");
        for chk in &self.checks {
            let badge = match chk.status {
                CheckStatus::Pass => "[PASS]",
                CheckStatus::Warn => "[WARN]",
                CheckStatus::Fail => "[FAIL]",
            };
            out.push_str(&format!("{badge} {:<24} {}\n", chk.id, chk.summary));
            if let Some(fix) = &chk.remediation {
                out.push_str(&format!("       -> Fix: {fix}\n"));
            }
        }
        out.push_str(&format!(
            "Overall: {} ({} crates, {} internal DAG edges)\n",
            if self.overall_healthy {
                "HEALTHY"
            } else {
                "UNHEALTHY"
            },
            self.crate_dag.crate_count,
            self.crate_dag.edge_count
        ));
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DoctorOptions {
    pub offline: bool,
    pub run_ssot_gate: bool,
}

/// Runs the complete `giftc doctor` diagnostic suite
pub fn run_doctor(repo_root: &Path, opts: DoctorOptions) -> io::Result<DoctorReport> {
    let mut checks = vec![
        check_repro_environment(repo_root),
        probe_binary("toolchain.rustc", "rustc", &["--version"], true),
        probe_binary("toolchain.cargo", "cargo", &["--version"], true),
        probe_binary("toolchain.lean", "lean", &["--version"], false),
        probe_smt_solver(),
    ];

    // 3. SSOT gate health
    if opts.run_ssot_gate {
        let cfg = SsotSyncConfig::default_for(repo_root, SyncMode::VerifyOnly);
        match run_ssot_sync(&cfg) {
            Ok(rep) if rep.passed => checks.push(DoctorCheck {
                id: "ssot.governance".to_string(),
                category: "ssot".to_string(),
                status: CheckStatus::Pass,
                summary: format!(
                    "All 4 SSOT gates passed (Rust @spec {:.2}%, Lean {} modules, 0 broken links, lock={})",
                    rep.metrics.coverage_pct_bps as f64 / 100.0,
                    rep.metrics.lean_module_count,
                    rep.lock_status
                ),
                remediation: None,
            }),
            Ok(rep) => checks.push(DoctorCheck {
                id: "ssot.governance".to_string(),
                category: "ssot".to_string(),
                status: CheckStatus::Fail,
                summary: format!(
                    "SSOT gate failed: {} violations (lock={})",
                    rep.violations.len(),
                    rep.lock_status
                ),
                remediation: Some(
                    "Run `giftc docs-sync --verify-ssot` to inspect and fix violations".to_string(),
                ),
            }),
            Err(e) => checks.push(DoctorCheck {
                id: "ssot.governance".to_string(),
                category: "ssot".to_string(),
                status: CheckStatus::Fail,
                summary: format!("SSOT verification error: {e}"),
                remediation: Some(
                    "Ensure workspace root contains `docs/spec/` and `proofs/lean4/`".to_string(),
                ),
            }),
        }
    }

    // 4. Crate DAG topology and determinism audit
    let crate_dag = analyze_workspace_crate_dag(repo_root)?;
    if crate_dag.cycle_nodes.is_empty() {
        checks.push(DoctorCheck {
            id: "dag.acyclic".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Pass,
            summary: format!(
                "Workspace DAG is acyclic ({} crates, {} internal edges)",
                crate_dag.crate_count, crate_dag.edge_count
            ),
            remediation: None,
        });
    } else {
        checks.push(DoctorCheck {
            id: "dag.acyclic".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Fail,
            summary: format!("Detected crate dependency cycle: {:?}", crate_dag.cycle_nodes),
            remediation: Some("Break circular dependency edges to maintain a layered acyclic compilation topology".to_string()),
        });
    }

    if crate_dag.missing_forbid_unsafe.is_empty() {
        checks.push(DoctorCheck {
            id: "dag.forbid_unsafe".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Pass,
            summary: "All crate entrypoints declare `#![forbid(unsafe_code)]`".to_string(),
            remediation: None,
        });
    } else {
        checks.push(DoctorCheck {
            id: "dag.forbid_unsafe".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Fail,
            summary: format!(
                "Crates missing `#![forbid(unsafe_code)]`: {}",
                crate_dag.missing_forbid_unsafe.join(", ")
            ),
            remediation: Some(
                "Add `#![forbid(unsafe_code)]` at the top of each crate `lib.rs`/`main.rs`"
                    .to_string(),
            ),
        });
    }

    if crate_dag.nondeterministic_map_hits.is_empty() {
        checks.push(DoctorCheck {
            id: "dag.determinism".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Pass,
            summary: "Zero `HashMap`/`HashSet` violations; reproducible build constraint satisfied"
                .to_string(),
            remediation: None,
        });
    } else {
        checks.push(DoctorCheck {
            id: "dag.determinism".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Warn,
            summary: format!(
                "Found {} `HashMap`/`HashSet` references (replace with `BTreeMap`/`BTreeSet`)",
                crate_dag.nondeterministic_map_hits.len()
            ),
            remediation: Some("Replace with `std::collections::BTreeMap` / `BTreeSet`".to_string()),
        });
    }

    // 5. Wall 2 TCB minimal-dependency audit and workspace zero-panic gate coverage
    checks.push(check_wall2_tcb(repo_root, MAX_FILE_BYTES as u64));
    checks.push(check_zero_panic_coverage(repo_root, MAX_FILE_BYTES as u64));

    if opts.offline {
        let lock_ok = repo_root.join("Cargo.lock").is_file();
        checks.push(DoctorCheck {
            id: "env.offline_ready".to_string(),
            category: "env".to_string(),
            status: if lock_ok {
                CheckStatus::Pass
            } else {
                CheckStatus::Fail
            },
            summary: if lock_ok {
                "Offline build ready: `Cargo.lock` is present and locked".to_string()
            } else {
                "Missing `Cargo.lock`; cannot guarantee `--offline --locked` builds".to_string()
            },
            remediation: (!lock_ok).then(|| "Generate and commit `Cargo.lock`".to_string()),
        });
    }

    let overall_healthy = checks.iter().all(|c| c.status != CheckStatus::Fail);
    Ok(DoctorReport {
        overall_healthy,
        checks,
        crate_dag,
    })
}

fn check_repro_environment(repo_root: &Path) -> DoctorCheck {
    let tc = repo_root.join("rust-toolchain.toml");
    if !tc.is_file() {
        return DoctorCheck {
            id: "repro.toolchain_pin".to_string(),
            category: "env".to_string(),
            status: CheckStatus::Warn,
            summary: "No pinned `rust-toolchain.toml` detected".to_string(),
            remediation: Some(
                "Add a pinned `rust-toolchain.toml` (floating `stable` is forbidden)".to_string(),
            ),
        };
    }
    let content = read_bounded_utf8_with_limit(&tc, MAX_FILE_BYTES as u64).unwrap_or_default();
    if content.contains("\"stable\"") || content.contains("\"nightly\"") {
        return DoctorCheck {
            id: "repro.toolchain_pin".to_string(),
            category: "env".to_string(),
            status: CheckStatus::Fail,
            summary: "`rust-toolchain.toml` uses a floating channel (stable/nightly)".to_string(),
            remediation: Some(
                "Pin an exact toolchain version (e.g., `channel = \"1.100.0\"`)".to_string(),
            ),
        };
    }
    DoctorCheck {
        id: "repro.toolchain_pin".to_string(),
        category: "env".to_string(),
        status: CheckStatus::Pass,
        summary: "`rust-toolchain.toml` pins an exact toolchain version".to_string(),
        remediation: None,
    }
}

fn probe_binary(id: &str, bin: &str, args: &[&str], required: bool) -> DoctorCheck {
    match Command::new(bin).args(args).output() {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("ok")
                .trim()
                .to_string();
            DoctorCheck {
                id: id.to_string(),
                category: "toolchain".to_string(),
                status: CheckStatus::Pass,
                summary: format!("{bin}: {ver}"),
                remediation: None,
            }
        }
        _ => DoctorCheck {
            id: id.to_string(),
            category: "toolchain".to_string(),
            status: if required {
                CheckStatus::Fail
            } else {
                CheckStatus::Warn
            },
            summary: format!("Executable `{bin}` not found"),
            remediation: Some(format!("Install `{bin}` and ensure it is on `PATH`")),
        },
    }
}

fn probe_smt_solver() -> DoctorCheck {
    for (bin, flag) in [("z3", "--version"), ("cvc5", "--version")] {
        if let Ok(out) = Command::new(bin).arg(flag).output()
            && out.status.success()
        {
            let ver = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("ok")
                .trim()
                .to_string();
            return DoctorCheck {
                id: "solver.tier2_smt".to_string(),
                category: "toolchain".to_string(),
                status: CheckStatus::Pass,
                summary: format!("Tier-2 SMT solver ready: {ver}"),
                remediation: None,
            };
        }
    }
    DoctorCheck {
        id: "solver.tier2_smt".to_string(),
        category: "toolchain".to_string(),
        status: CheckStatus::Warn,
        summary: "No external Z3/cvc5 detected; using built-in Tier-1 BigInt solver (full QF_LIA coverage)"
            .to_string(),
        remediation: Some(
            "For nonlinear QF_NIA proofs, install `z3 >= 4.12.0` or set `$GIFT_Z3_PATH`".to_string(),
        ),
    }
}

/// Parses `crates/*/Cargo.toml` to build the internal Crate DAG, run Kahn cycle detection, and audit code hygiene
pub fn analyze_workspace_crate_dag(repo_root: &Path) -> io::Result<CrateDagReport> {
    analyze_workspace_crate_dag_with_limit(repo_root, MAX_FILE_BYTES as u64)
}

pub fn analyze_workspace_crate_dag_with_limit(
    repo_root: &Path,
    max_file_bytes: u64,
) -> io::Result<CrateDagReport> {
    let crates_dir = repo_root.join("crates");
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    let mut raw_deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut missing_forbid_unsafe = Vec::new();
    let mut nondeterministic_map_hits = Vec::new();

    if crates_dir.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(&crates_dir)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();

        for crate_dir in entries {
            let manifest = crate_dir.join(MANIFEST_CARGO_TOML);
            if !manifest.is_file() {
                continue;
            }
            let text = read_bounded_utf8_with_limit(&manifest, max_file_bytes)?;
            let Some(pkg_name) = parse_cargo_package_name(&text) else {
                continue;
            };
            nodes.insert(pkg_name.clone());
            raw_deps.insert(pkg_name.clone(), parse_cargo_dep_names(&text));

            // Audit `#![forbid(unsafe_code)]`
            let entry_rs = [crate_dir.join("src/lib.rs"), crate_dir.join("src/main.rs")]
                .into_iter()
                .find(|p| p.is_file());
            if let Some(rs) = entry_rs {
                let src = read_bounded_utf8_with_limit(&rs, max_file_bytes)?;
                if !has_forbid_unsafe_attr(&src) {
                    missing_forbid_unsafe.push(pkg_name.clone());
                }
            }

            // Audit `HashMap` / `HashSet`
            scan_nondeterministic_collections(
                repo_root,
                &crate_dir.join("src"),
                &mut nondeterministic_map_hits,
                max_file_bytes,
            )?;
        }
    }

    // Keep workspace-internal edges only and run Kahn topological sort
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    for n in &nodes {
        adj.insert(n.clone(), BTreeSet::new());
        in_degree.insert(n.clone(), 0);
    }

    let mut edge_count = 0usize;
    for (pkg, deps) in &raw_deps {
        for dep in deps {
            if nodes.contains(dep)
                && dep != pkg
                && let Some(neighbors) = adj.get_mut(dep)
                && neighbors.insert(pkg.clone())
            {
                if let Some(deg) = in_degree.get_mut(pkg) {
                    *deg += 1;
                }
                edge_count += 1;
            }
        }
    }

    let mut queue: VecDeque<String> = in_degree
        .iter()
        .filter(|&(_, &deg)| deg == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut topological_order = Vec::new();

    while let Some(u) = queue.pop_front() {
        topological_order.push(u.clone());
        if let Some(neighbors) = adj.get(&u) {
            for v in neighbors {
                if let Some(deg) = in_degree.get_mut(v) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push_back(v.clone());
                    }
                }
            }
        }
    }

    let cycle_nodes: Vec<String> = in_degree
        .into_iter()
        .filter(|(_, deg)| *deg > 0)
        .map(|(k, _)| k)
        .collect();

    Ok(CrateDagReport {
        crate_count: nodes.len(),
        edge_count,
        topological_order,
        cycle_nodes,
        missing_forbid_unsafe,
        nondeterministic_map_hits,
    })
}

fn has_forbid_unsafe_attr(src: &str) -> bool {
    src.lines().any(|line| {
        let code = line.split("//").next().unwrap_or("").trim();
        code.contains("#![forbid(unsafe_code)]")
            || (code.contains("#![cfg_attr(") && code.contains("forbid(unsafe_code)"))
    })
}

fn check_wall2_tcb(repo_root: &Path, max_file_bytes: u64) -> DoctorCheck {
    let verifier_dir = repo_root.join("crates/gift-verifier");
    let manifest = verifier_dir.join(MANIFEST_CARGO_TOML);
    if !manifest.is_file() {
        return DoctorCheck {
            id: "wall2.tcb_minimal".to_string(),
            category: "wall2_tcb".to_string(),
            status: CheckStatus::Warn,
            summary: "`crates/gift-verifier/Cargo.toml` not found; skipping Wall 2 TCB dependency audit"
                .to_string(),
            remediation: Some(
                "Ensure the workspace includes the standalone Wall 2 TCB crate `crates/gift-verifier`".to_string(),
            ),
        };
    }

    let manifest_text = match read_bounded_utf8_with_limit(&manifest, max_file_bytes) {
        Ok(t) => t,
        Err(err) => {
            return DoctorCheck {
                id: "wall2.tcb_minimal".to_string(),
                category: "wall2_tcb".to_string(),
                status: CheckStatus::Fail,
                summary: format!("Failed to read `crates/gift-verifier/Cargo.toml`: {err}"),
                remediation: Some(
                    "Check permissions and UTF-8 encoding of `crates/gift-verifier/Cargo.toml`"
                        .to_string(),
                ),
            };
        }
    };

    let allowed: BTreeSet<&str> = BTreeSet::from(["sha2", "syn"]);
    let actual: BTreeSet<String> = parse_cargo_dep_names(&manifest_text).into_iter().collect();
    let forbidden: Vec<String> = actual
        .iter()
        .filter(|dep| !allowed.contains(dep.as_str()))
        .cloned()
        .collect();

    let lib_rs = verifier_dir.join("src/lib.rs");
    let forbid_unsafe_ok = lib_rs.is_file()
        && read_bounded_utf8_with_limit(&lib_rs, max_file_bytes)
            .map(|s| has_forbid_unsafe_attr(&s))
            .unwrap_or(false);

    if forbidden.is_empty() && forbid_unsafe_ok {
        let dep_list: Vec<&str> = actual.iter().map(String::as_str).collect();
        DoctorCheck {
            id: "wall2.tcb_minimal".to_string(),
            category: "wall2_tcb".to_string(),
            status: CheckStatus::Pass,
            summary: format!(
                "Wall 2 TCB (`gift-verifier`) minimal dependencies compliant: {{{}}}, `#![forbid(unsafe_code)]` enabled",
                dep_list.join(", ")
            ),
            remediation: None,
        }
    } else {
        let mut issues = Vec::new();
        if !forbidden.is_empty() {
            issues.push(format!(
                "Forbidden dependencies found: {}",
                forbidden.join(", ")
            ));
        }
        if !forbid_unsafe_ok {
            issues.push("Missing `#![forbid(unsafe_code)]`".to_string());
        }
        DoctorCheck {
            id: "wall2.tcb_minimal".to_string(),
            category: "wall2_tcb".to_string(),
            status: CheckStatus::Fail,
            summary: format!("Wall 2 TCB (`gift-verifier`) audit failed: {}", issues.join("; ")),
            remediation: Some(
                "Restrict `crates/gift-verifier` dependencies strictly to `{sha2, syn}` and keep `#![forbid(unsafe_code)]`"
                    .to_string(),
            ),
        }
    }
}

fn check_zero_panic_coverage(repo_root: &Path, max_file_bytes: u64) -> DoctorCheck {
    let crates_dir = repo_root.join("crates");
    if !crates_dir.is_dir() {
        return DoctorCheck {
            id: "dag.zero_panic".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Warn,
            summary: "`crates/` directory not found; skipping zero-panic gate audit".to_string(),
            remediation: None,
        };
    }

    let entries = match fs::read_dir(&crates_dir) {
        Ok(rd) => {
            let mut dirs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs
        }
        Err(err) => {
            return DoctorCheck {
                id: "dag.zero_panic".to_string(),
                category: "crate_dag".to_string(),
                status: CheckStatus::Fail,
                summary: format!("Failed to read `crates/` directory: {err}"),
                remediation: None,
            };
        }
    };

    let mut total_crates = 0usize;
    let mut core_covered = 0usize;
    let mut indexing_covered = 0usize;
    let mut missing_core = Vec::new();

    for crate_dir in entries {
        let manifest = crate_dir.join(MANIFEST_CARGO_TOML);
        if !manifest.is_file() {
            continue;
        }
        let Ok(manifest_text) = read_bounded_utf8_with_limit(&manifest, max_file_bytes) else {
            continue;
        };
        let Some(pkg_name) = parse_cargo_package_name(&manifest_text) else {
            continue;
        };
        let entry_rs = [crate_dir.join("src/lib.rs"), crate_dir.join("src/main.rs")]
            .into_iter()
            .find(|p| p.is_file());
        let Some(rs) = entry_rs else {
            continue;
        };
        total_crates += 1;
        let Ok(src) = read_bounded_utf8_with_limit(&rs, max_file_bytes) else {
            missing_core.push(pkg_name);
            continue;
        };
        let has_core = src.contains("clippy::unwrap_used")
            && src.contains("clippy::expect_used")
            && src.contains("clippy::panic");
        if has_core {
            core_covered += 1;
        } else {
            missing_core.push(pkg_name);
        }
        if src.contains("clippy::indexing_slicing") {
            indexing_covered += 1;
        }
    }

    if missing_core.is_empty() {
        DoctorCheck {
            id: "dag.zero_panic".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Pass,
            summary: format!(
                "{core_covered}/{total_crates} crates enforce zero-panic lints (unwrap_used/expect_used/panic); {indexing_covered}/{total_crates} also enforce indexing_slicing"
            ),
            remediation: None,
        }
    } else {
        DoctorCheck {
            id: "dag.zero_panic".to_string(),
            category: "crate_dag".to_string(),
            status: CheckStatus::Fail,
            summary: format!(
                "Crates missing zero-panic lints (unwrap_used/expect_used/panic): {}",
                missing_core.join(", ")
            ),
            remediation: Some(
                "Add `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]` to the crate entrypoint"
                    .to_string(),
            ),
        }
    }
}

fn parse_cargo_package_name(toml: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[package]";
            continue;
        }
        if in_pkg
            && let Some(rest) = t.strip_prefix("name")
            && let Some((_, val)) = rest.split_once('=')
        {
            return Some(val.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn parse_cargo_dep_names(toml: &str) -> Vec<String> {
    let mut deps = Vec::new();
    let mut in_deps = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') {
            in_deps = t == "[dependencies]";
            continue;
        }
        if in_deps && let Some((k, _)) = t.split_once('=') {
            let name = k.trim().trim_matches('"');
            if !name.is_empty() {
                deps.push(name.to_string());
            }
        }
    }
    deps
}

fn scan_nondeterministic_collections(
    repo_root: &Path,
    src_dir: &Path,
    hits: &mut Vec<String>,
    max_file_bytes: u64,
) -> io::Result<()> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            scan_nondeterministic_collections(repo_root, &p, hits, max_file_bytes)?;
        } else if meta.is_file() && p.extension().and_then(|s| s.to_str()) == Some("rs") {
            let text = read_bounded_utf8_with_limit(&p, max_file_bytes)?;
            for (idx, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("HashMap") || code.contains("HashSet") {
                    let rel = p.strip_prefix(repo_root).unwrap_or(&p).display();
                    hits.push(format!("{rel}:{}", idx + 1));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn fmt_preserves_sidecar_comments_and_is_strictly_idempotent() {
        let messy = r#"/// Outer doc comment
fn  step(  state:Ledger,amt:Int ){
// Leading line comment
state<-state.debit(amt) // Trailing inline comment
if amt>0{
return state
}
}
// Trailing EOF comment
"#;
        let first = format_gift_source(messy);
        assert!(first.formatted.contains("/// Outer doc comment"));
        assert!(first.formatted.contains("// Leading line comment"));
        assert!(first.formatted.contains("// Trailing inline comment"));
        assert!(first.formatted.contains("// Trailing EOF comment"));
        assert_eq!(first.preserved_comments, 4);

        // Strictly idempotent: second format pass yields zero diff
        let second = format_gift_source(&first.formatted);
        assert!(
            !second.changed,
            "fmt is not idempotent:\n{}\n---\n{}",
            first.formatted, second.formatted
        );
        assert_eq!(first.formatted, second.formatted);
    }

    #[test]
    fn doctor_detects_crate_dag_cycle_and_missing_forbid_unsafe() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("gift_doctor_dag_{nanos}"));
        fs::create_dir_all(dir.join("crates/crate-a/src")).unwrap();
        fs::create_dir_all(dir.join("crates/crate-b/src")).unwrap();

        fs::write(
            dir.join("crates/crate-a/Cargo.toml"),
            "[package]\nname = \"crate-a\"\n[dependencies]\ncrate-b = { path = \"../crate-b\" }\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/crate-a/src/lib.rs"),
            "#![forbid(unsafe_code)]\n",
        )
        .unwrap();

        fs::write(
            dir.join("crates/crate-b/Cargo.toml"),
            "[package]\nname = \"crate-b\"\n[dependencies]\ncrate-a = { path = \"../crate-a\" }\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/crate-b/src/lib.rs"),
            "pub fn no_attr() {}\n",
        )
        .unwrap();

        let dag = analyze_workspace_crate_dag(&dir).unwrap();
        assert_eq!(dag.crate_count, 2);
        assert_eq!(dag.cycle_nodes, vec!["crate-a", "crate-b"]);
        assert_eq!(dag.missing_forbid_unsafe, vec!["crate-b"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fmt_config_allows_overriding_indent_and_width() {
        let cfg = FmtConfig {
            max_width: 40,
            indent_spaces: 4,
            ..FmtConfig::default()
        };
        let src = "fn f(a: Int) {
return a
}
";
        let res = format_gift_source_with_config(src, cfg);
        assert!(
            res.formatted.contains("    return a"),
            "got:
{}",
            res.formatted
        );
    }

    #[test]
    fn doctor_checks_wall2_tcb_and_zero_panic_coverage() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("gift_doctor_wall2_zp_{nanos}"));
        fs::create_dir_all(dir.join("crates/gift-verifier/src")).unwrap();
        fs::write(
            dir.join("crates/gift-verifier/Cargo.toml"),
            "[package]\nname = \"gift-verifier\"\n[dependencies]\nsyn = \"2\"\nsha2 = \"0.11\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/gift-verifier/src/lib.rs"),
            "#![forbid(unsafe_code)]\n#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]\n",
        )
        .unwrap();

        let tcb = check_wall2_tcb(&dir, MAX_FILE_BYTES as u64);
        assert_eq!(tcb.status, CheckStatus::Pass);
        let zp = check_zero_panic_coverage(&dir, MAX_FILE_BYTES as u64);
        assert_eq!(zp.status, CheckStatus::Pass);

        let _ = fs::remove_dir_all(&dir);
    }
}
