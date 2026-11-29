// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// @spec(SSOT-SYNC-001)
//! Gift SSOT hard-gate synchronization and projection engine (`giftc docs-sync`)
//!
//! Responsibilities:
//! 1. Enforce 4 fail-closed gates (100% Rust @spec coverage, 0 broken doc links, 56+ Lean modules with 0 sorry/admit/axiom, 4 docs/spec/ref artifacts)
//! 2. Compute and verify/update the BLAKE3 lock file `.sync_lock.json`
//! 3. Auto-project `docs/MASTER_STATUS_TABLE.md` and token-budgeted `llms.txt`

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_SSOT_LEAN_001, ERR_E_SSOT_LEAN_002, ERR_E_SSOT_LINK_001, ERR_E_SSOT_LLMS_001,
    ERR_E_SSOT_LOCK_001, ERR_E_SSOT_REF_001, ERR_E_SSOT_REF_002, ERR_E_SSOT_SPEC_001,
    ERR_E_SSOT_SPEC_002,
};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

#[cfg(test)]
const ERR_E_SYN_001: &str = "E-SYN-001";

/// Default minimum Lean module count gate threshold
pub const MIN_LEAN_MODULES: usize = 56;
/// Hard upper bound on `llms.txt` token budget
pub const LLMS_TXT_MAX_TOKENS: usize = 800;
/// Required 4 reference artifacts under `docs/spec/ref/`
pub const REF_KIT_FILES: [&str; 4] = [
    "grammar.ebnf",
    "tokens.json",
    "ast.schema.json",
    "diagnostics.json",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    /// Read-only verification mode: returns exit code 1 on any gate failure or `.sync_lock.json` drift
    VerifyOnly,
    /// Write-sync mode: atomically updates `.sync_lock.json`, `MASTER_STATUS_TABLE.md`, and `llms.txt` after all gates pass
    WriteProjections,
}

#[derive(Debug, Clone)]
pub struct SsotSyncConfig {
    pub repo_root: PathBuf,
    pub mode: SyncMode,
    pub min_lean_modules: usize,
    pub llms_token_budget: usize,
    /// Frozen compatibility crate directory names exempt from the `@spec` gate (e.g., `gift-kernel-checker`)
    pub frozen_crates: BTreeSet<String>,
}

impl SsotSyncConfig {
    pub fn default_for(repo_root: impl Into<PathBuf>, mode: SyncMode) -> Self {
        Self {
            repo_root: repo_root.into(),
            mode,
            min_lean_modules: MIN_LEAN_MODULES,
            llms_token_budget: LLMS_TXT_MAX_TOKENS,
            frozen_crates: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GateViolation {
    pub code: String,
    pub gate: String,
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncLockFile {
    pub schema_version: u32,
    pub spec_layer_blake3: String,
    pub lean_layer_blake3: String,
    pub rust_layer_blake3: String,
    pub ref_kit_blake3: String,
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecCoverageMetrics {
    pub active_rust_files: usize,
    pub covered_rust_files: usize,
    pub coverage_pct_bps: u32, // 10000 = 100.00%
    pub lean_module_count: usize,
    pub lean_theorem_count: usize,
    pub lean_forbidden_hits: usize,
    pub active_doc_files: usize,
    pub broken_doc_links: usize,
    pub ref_kit_valid_count: usize,
    pub llms_txt_estimated_tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsotSyncReport {
    pub passed: bool,
    pub lock_status: String, // "SYNCED" | "UPDATED" | "OUT_OF_SYNC"
    pub metrics: SpecCoverageMetrics,
    pub violations: Vec<GateViolation>,
    pub spec_to_lean: BTreeMap<String, Vec<String>>,
    pub spec_to_rust: BTreeMap<String, Vec<String>>,
    pub lock: SyncLockFile,
}

impl SsotSyncReport {
    pub fn exit_code(&self) -> ExitCode {
        if self.passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }
}

/// Runs full SSOT hard-gate verification and optional projection sync
pub fn run_ssot_sync(cfg: &SsotSyncConfig) -> io::Result<SsotSyncReport> {
    let root = &cfg.repo_root;
    let mut violations = Vec::new();

    // 1. Collect the docs/spec registry (`id:` fields from YAML frontmatter)
    let spec_dir = root.join("docs/spec");
    let spec_files = collect_files_with_ext(&spec_dir, "md", &["archive"])?;
    let mut known_spec_ids: BTreeSet<String> = BTreeSet::new();
    let mut spec_titles: BTreeMap<String, (String, String)> = BTreeMap::new(); // id -> (rel_path, status)

    for path in &spec_files {
        let rel = rel_posix(root, path);
        let text = read_normalized_lf(path)?;
        let (id_opt, status) = parse_frontmatter_id_and_status(&text);
        if let Some(id) = id_opt {
            known_spec_ids.insert(id.clone());
            spec_titles.insert(id, (rel, status));
        }
    }

    // 2. Gate A: active Rust source `@spec` coverage must be 100%
    let crates_dir = root.join("crates");
    let mut active_rust_files = Vec::new();
    collect_active_rust_files(&crates_dir, &cfg.frozen_crates, &mut active_rust_files)?;
    active_rust_files.sort();

    let mut covered_rust_files = 0usize;
    let mut spec_to_rust: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for rs_path in &active_rust_files {
        let rel = rel_posix(root, rs_path);
        let text = read_normalized_lf(rs_path)?;
        let tags = extract_spec_tags(&text);
        if tags.is_empty() {
            violations.push(GateViolation {
                code: ERR_E_SSOT_SPEC_001.to_string(),
                gate: "rust_spec_coverage".to_string(),
                path: rel,
                detail: "active Rust source file is missing `@spec(<ID>)` traceability tag"
                    .to_string(),
            });
        } else {
            let mut valid_tag_found = false;
            for tag in tags {
                if !known_spec_ids.is_empty() && !known_spec_ids.contains(&tag) {
                    violations.push(GateViolation {
                        code: ERR_E_SSOT_SPEC_002.to_string(),
                        gate: "rust_spec_coverage".to_string(),
                        path: rel.clone(),
                        detail: format!(
                            "`@spec({tag})` references a spec ID not registered in `docs/spec/`"
                        ),
                    });
                } else {
                    valid_tag_found = true;
                    spec_to_rust.entry(tag).or_default().push(rel.clone());
                }
            }
            if valid_tag_found {
                covered_rust_files += 1;
            }
        }
    }

    let coverage_pct_bps = if active_rust_files.is_empty() {
        10_000
    } else {
        ((covered_rust_files as u64 * 10_000) / active_rust_files.len() as u64) as u32
    };

    // 3. Gate B: active docs must have 0 broken links (strictly excluding docs/archive)
    let mut active_docs = Vec::new();
    active_docs.extend(spec_files.iter().cloned());
    active_docs.extend(collect_files_with_ext(
        &root.join("docs/adr"),
        "md",
        &["archive"],
    )?);
    let readme = root.join("README.md");
    if readme.is_file() {
        active_docs.push(readme);
    }
    active_docs.sort();
    active_docs.dedup();

    // Prebuild heading-anchor and filename indices (for Obsidian [[wikilink]] resolution)
    let mut heading_index: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    let mut stem_index: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for doc in &active_docs {
        let text = read_normalized_lf(doc)?;
        heading_index.insert(doc.clone(), extract_markdown_anchors(&text));
        if let Some(stem) = doc.file_stem().and_then(|s| s.to_str()) {
            stem_index
                .entry(stem.to_string())
                .or_default()
                .push(doc.clone());
        }
    }

    let mut broken_doc_links = 0usize;
    for doc in &active_docs {
        let rel = rel_posix(root, doc);
        let text = read_normalized_lf(doc)?;
        let links = extract_doc_links(&text);
        for link in links {
            if let Some(reason) = validate_doc_link(root, doc, &link, &heading_index, &stem_index) {
                broken_doc_links += 1;
                violations.push(GateViolation {
                    code: ERR_E_SSOT_LINK_001.to_string(),
                    gate: "doc_zero_dead_links".to_string(),
                    path: rel.clone(),
                    detail: format!("broken link `{link}`: {reason}"),
                });
            }
        }
    }

    // 4. Gate C: 56+ Lean modules with 0 sorry/admit/axiom
    let lean_dir = root.join("proofs/lean4");
    let lean_files = collect_files_with_ext(&lean_dir, "lean", &["archive", ".lake"])?;
    let mut lean_theorem_count = 0usize;
    let mut lean_forbidden_hits = 0usize;
    let mut spec_to_lean: BTreeMap<String, Vec<String>> = BTreeMap::new();

    if lean_files.len() < cfg.min_lean_modules {
        violations.push(GateViolation {
            code: ERR_E_SSOT_LEAN_001.to_string(),
            gate: "lean_module_floor".to_string(),
            path: "proofs/lean4".to_string(),
            detail: format!(
                "insufficient Lean modules: found {}, gate requires >= {}",
                lean_files.len(),
                cfg.min_lean_modules
            ),
        });
    }

    for lean_path in &lean_files {
        let rel = rel_posix(root, lean_path);
        let text = read_normalized_lf(lean_path)?;
        for tag in extract_spec_tags(&text) {
            spec_to_lean.entry(tag).or_default().push(rel.clone());
        }
        let stripped = strip_lean_comments_and_strings(&text);
        lean_theorem_count += count_lean_theorems(&stripped);

        for (line_no, kw) in find_forbidden_lean_keywords(&stripped) {
            lean_forbidden_hits += 1;
            violations.push(GateViolation {
                code: ERR_E_SSOT_LEAN_002.to_string(),
                gate: "lean_zero_sorry_axiom".to_string(),
                path: format!("{rel}:{line_no}"),
                detail: format!("forbidden `{kw}` token in Lean proof"),
            });
        }
    }

    // 5. Gate D: docs/spec/ref/ 4-artifact JSON/EBNF validation
    let ref_dir = root.join("docs/spec/ref");
    let mut ref_kit_valid_count = 0usize;
    let mut ref_kit_files_for_hash = Vec::new();
    for file_name in REF_KIT_FILES {
        let p = ref_dir.join(file_name);
        let rel = format!("docs/spec/ref/{file_name}");
        if !p.is_file() {
            violations.push(GateViolation {
                code: ERR_E_SSOT_REF_001.to_string(),
                gate: "ref_kit_validation".to_string(),
                path: rel,
                detail: "missing required `docs/spec/ref/` reference artifact".to_string(),
            });
            continue;
        }
        ref_kit_files_for_hash.push(p.clone());
        let text = read_normalized_lf(&p)?;
        let res = if file_name.ends_with(".ebnf") {
            validate_ebnf(&text)
        } else {
            validate_ref_json(file_name, &text)
        };
        match res {
            Ok(()) => ref_kit_valid_count += 1,
            Err(err) => violations.push(GateViolation {
                code: ERR_E_SSOT_REF_002.to_string(),
                gate: "ref_kit_validation".to_string(),
                path: rel,
                detail: err,
            }),
        }
    }

    // 6. Compute layered BLAKE3 hash lock
    let lock = compute_sync_lock(
        root,
        &spec_files,
        &ref_kit_files_for_hash,
        &lean_files,
        &active_rust_files,
    )?;

    // 7. Render projections and verify llms.txt token budget
    let llms_txt = render_llms_txt(&spec_titles, &lock, cfg.llms_token_budget);
    let llms_tokens = estimate_tokens(&llms_txt);
    if llms_tokens > cfg.llms_token_budget {
        violations.push(GateViolation {
            code: ERR_E_SSOT_LLMS_001.to_string(),
            gate: "llms_token_budget".to_string(),
            path: "llms.txt".to_string(),
            detail: format!(
                "`llms.txt` estimated at {} tokens, exceeding limit of {} tokens",
                llms_tokens, cfg.llms_token_budget
            ),
        });
    }

    let lock_path = root.join(".sync_lock.json");
    let existing_lock: Option<SyncLockFile> = if lock_path.is_file() {
        let raw = fs::read_to_string(&lock_path)?;
        serde_json::from_str(&raw).ok()
    } else {
        None
    };

    let lock_matches = existing_lock.as_ref() == Some(&lock);
    let lock_status = match cfg.mode {
        SyncMode::VerifyOnly => {
            if !lock_matches {
                violations.push(GateViolation {
                    code: ERR_E_SSOT_LOCK_001.to_string(),
                    gate: "blake3_sync_lock".to_string(),
                    path: ".sync_lock.json".to_string(),
                    detail: "`.sync_lock.json` is missing or out of sync with workspace BLAKE3 hashes; run `giftc docs-sync --write`".to_string(),
                });
                "OUT_OF_SYNC".to_string()
            } else {
                "SYNCED".to_string()
            }
        }
        SyncMode::WriteProjections => {
            if lock_matches {
                "SYNCED".to_string()
            } else {
                "UPDATED".to_string()
            }
        }
    };

    let metrics = SpecCoverageMetrics {
        active_rust_files: active_rust_files.len(),
        covered_rust_files,
        coverage_pct_bps,
        lean_module_count: lean_files.len(),
        lean_theorem_count,
        lean_forbidden_hits,
        active_doc_files: active_docs.len(),
        broken_doc_links,
        ref_kit_valid_count,
        llms_txt_estimated_tokens: llms_tokens,
    };

    let passed = violations.is_empty();

    // Atomically update lock and projection files only when all gates pass in write mode
    if passed && cfg.mode == SyncMode::WriteProjections {
        let lock_json = serde_json::to_string_pretty(&lock)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write(&lock_path, &(lock_json + "\n"))?;

        let status_table =
            render_master_status_table(&metrics, &lock, &spec_titles, &spec_to_lean, &spec_to_rust);
        atomic_write(&root.join("docs/MASTER_STATUS_TABLE.md"), &status_table)?;
        atomic_write(&root.join("llms.txt"), &llms_txt)?;
    }

    Ok(SsotSyncReport {
        passed,
        lock_status,
        metrics,
        violations,
        spec_to_lean,
        spec_to_rust,
        lock,
    })
}

fn compute_sync_lock(
    root: &Path,
    spec_files: &[PathBuf],
    ref_files: &[PathBuf],
    lean_files: &[PathBuf],
    rust_files: &[PathBuf],
) -> io::Result<SyncLockFile> {
    let mut files = BTreeMap::new();

    let spec_layer_blake3 = hash_layer(root, spec_files, &mut files)?;
    let ref_kit_blake3 = hash_layer(root, ref_files, &mut files)?;
    let lean_layer_blake3 = hash_layer(root, lean_files, &mut files)?;
    let rust_layer_blake3 = hash_layer(root, rust_files, &mut files)?;

    Ok(SyncLockFile {
        schema_version: 1,
        spec_layer_blake3,
        lean_layer_blake3,
        rust_layer_blake3,
        ref_kit_blake3,
        files,
    })
}

fn hash_layer(
    root: &Path,
    paths: &[PathBuf],
    out_files: &mut BTreeMap<String, String>,
) -> io::Result<String> {
    let mut sorted = paths.to_vec();
    sorted.sort();
    sorted.dedup();

    let mut layer_hasher = blake3::Hasher::new();
    for p in sorted {
        let rel = rel_posix(root, &p);
        let content = read_normalized_lf(&p)?;
        let file_hash = blake3::hash(content.as_bytes()).to_hex().to_string();
        layer_hasher.update(rel.as_bytes());
        layer_hasher.update(b"\0");
        layer_hasher.update(file_hash.as_bytes());
        layer_hasher.update(b"\n");
        out_files.insert(rel, file_hash);
    }
    Ok(layer_hasher.finalize().to_hex().to_string())
}

fn render_master_status_table(
    m: &SpecCoverageMetrics,
    lock: &SyncLockFile,
    spec_titles: &BTreeMap<String, (String, String)>,
    spec_to_lean: &BTreeMap<String, Vec<String>>,
    spec_to_rust: &BTreeMap<String, Vec<String>>,
) -> String {
    let mut out = String::new();
    out.push_str("# Gift Monorepo Master Status Table (Auto-Generated)\n\n");
    out.push_str(
        "> DO NOT EDIT MANUALLY. Projected deterministically by `giftc docs-sync --write`.\n\n",
    );
    out.push_str("## 1. Hard Gate Telemetry\n\n");
    out.push_str("| Gate | Measured | Threshold | Status |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    out.push_str(&format!(
        "| Rust `@spec` Coverage | {}/{} ({:.2}%) | 100.00% | {} |\n",
        m.covered_rust_files,
        m.active_rust_files,
        m.coverage_pct_bps as f64 / 100.0,
        if m.coverage_pct_bps == 10_000 {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    out.push_str(&format!(
        "| Active Doc Broken Links | {} | 0 | {} |\n",
        m.broken_doc_links,
        if m.broken_doc_links == 0 {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    out.push_str(&format!(
        "| Lean 4 Modules / Theorems | {} mods / {} thms ({} forbidden) | >= {} mods & 0 forbidden | {} |\n",
        m.lean_module_count,
        m.lean_theorem_count,
        m.lean_forbidden_hits,
        MIN_LEAN_MODULES,
        if m.lean_forbidden_hits == 0 { "PASS" } else { "FAIL" }
    ));
    out.push_str(&format!(
        "| `docs/spec/ref/` 4-Piece Kit | {}/4 | 4/4 | {} |\n",
        m.ref_kit_valid_count,
        if m.ref_kit_valid_count == 4 {
            "PASS"
        } else {
            "FAIL"
        }
    ));
    out.push_str(&format!(
        "| `llms.txt` Token Budget | {} tokens | <= {} tokens | PASS |\n\n",
        m.llms_txt_estimated_tokens, LLMS_TXT_MAX_TOKENS
    ));

    out.push_str("## 2. Layer BLAKE3 Digests\n\n");
    out.push_str("| Layer | BLAKE3 Prefix |\n");
    out.push_str("| --- | --- |\n");
    out.push_str(&format!(
        "| Layer 1 (`docs/spec/`) | `{}` |\n",
        &lock.spec_layer_blake3[..16]
    ));
    out.push_str(&format!(
        "| Layer 1 Ref Kit (`docs/spec/ref/`) | `{}` |\n",
        &lock.ref_kit_blake3[..16]
    ));
    out.push_str(&format!(
        "| Layer 2 (`proofs/lean4/`) | `{}` |\n",
        &lock.lean_layer_blake3[..16]
    ));
    out.push_str(&format!(
        "| Layer 3 (`crates/`) | `{}` |\n\n",
        &lock.rust_layer_blake3[..16]
    ));

    out.push_str("## 3. Spec ↔ Lean ↔ Rust Traceability Matrix\n\n");
    out.push_str("| Spec ID | Status | Spec File | Lean Modules | Rust Files |\n");
    out.push_str("| --- | --- | --- | --- | --- |\n");
    for (spec_id, (rel, status)) in spec_titles {
        let lean_cnt = spec_to_lean.get(spec_id).map(|v| v.len()).unwrap_or(0);
        let rust_cnt = spec_to_rust.get(spec_id).map(|v| v.len()).unwrap_or(0);
        out.push_str(&format!(
            "| `{spec_id}` | `{status}` | `{rel}` | {lean_cnt} | {rust_cnt} |\n"
        ));
    }
    out
}

fn render_llms_txt(
    spec_titles: &BTreeMap<String, (String, String)>,
    lock: &SyncLockFile,
    token_budget: usize,
) -> String {
    let mut out = String::new();
    out.push_str("# Gift Unified Monorepo — AI Navigation Map (Auto-Generated)\n");
    out.push_str("> Read-only projection. `docs/archive/` is strictly excluded.\n\n");
    out.push_str("## SSOT Layers\n");
    out.push_str(&format!(
        "- Spec (`docs/spec/`): blake3:{}\n",
        &lock.spec_layer_blake3[..12]
    ));
    out.push_str(&format!(
        "- Ref Kit (`docs/spec/ref/`): grammar.ebnf, tokens.json, ast.schema.json, diagnostics.json (blake3:{})\n",
        &lock.ref_kit_blake3[..12]
    ));
    out.push_str(&format!(
        "- Proofs (`proofs/lean4/`): blake3:{}\n",
        &lock.lean_layer_blake3[..12]
    ));
    out.push_str(&format!(
        "- Compiler (`crates/`): blake3:{}\n",
        &lock.rust_layer_blake3[..12]
    ));
    out.push_str("- Status Ledger: `docs/MASTER_STATUS_TABLE.md`\n\n");
    out.push_str("## Active Specs\n");

    let mut omitted = 0usize;
    for (spec_id, (rel, status)) in spec_titles {
        let line = format!("- [{spec_id}] ({status}): `{rel}`\n");
        let candidate_tokens = estimate_tokens(&out) + estimate_tokens(&line) + 16;
        if candidate_tokens <= token_budget {
            out.push_str(&line);
        } else {
            omitted += 1;
        }
    }
    if omitted > 0 {
        out.push_str(&format!(
            "- ... ({omitted} additional specs listed in `docs/MASTER_STATUS_TABLE.md`)\n"
        ));
    }
    out
}

/// Deterministic conservative token estimate (handles CJK, English, and code symbols: max of chars/3.5 or token count)
pub fn estimate_tokens(text: &str) -> usize {
    let char_est = text.chars().count().div_ceil(3);
    let word_est = text
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ':' | '/' | '`'))
        .filter(|s| !s.is_empty())
        .count();
    char_est.max(word_est)
}

fn validate_ebnf(text: &str) -> Result<(), String> {
    let mut rule_count = 0usize;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;

    for (idx, raw_line) in text.lines().enumerate() {
        let line = strip_ebnf_line_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once("::=").or_else(|| line.split_once(":=")) {
            let lhs = lhs.trim();
            if lhs.is_empty()
                || !lhs
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Err(format!(
                    "EBNF line {}: invalid non-terminal `{lhs}`",
                    idx + 1
                ));
            }
            if rhs.trim().is_empty() {
                return Err(format!("EBNF line {}: empty production RHS", idx + 1));
            }
            rule_count += 1;
        }

        let mut in_single = false;
        let mut in_double = false;
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            if (in_single || in_double) && ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '\'' && !in_double {
                in_single = !in_single;
                continue;
            }
            if ch == '"' && !in_single {
                in_double = !in_double;
                continue;
            }
            if in_single || in_double {
                continue;
            }
            match ch {
                '(' => paren += 1,
                ')' => paren -= 1,
                '[' => bracket += 1,
                ']' => bracket -= 1,
                '{' => brace += 1,
                '}' => brace -= 1,
                _ => {}
            }
            if paren < 0 || bracket < 0 || brace < 0 {
                return Err(format!(
                    "EBNF line {}: mismatched brackets/parentheses",
                    idx + 1
                ));
            }
        }
        if in_single || in_double {
            return Err(format!("EBNF line {}: unclosed quote", idx + 1));
        }
    }

    if rule_count == 0 {
        return Err("EBNF contains no production rules".to_string());
    }
    if paren != 0 || bracket != 0 || brace != 0 {
        return Err("EBNF file has unclosed brackets/parentheses".to_string());
    }
    Ok(())
}

fn strip_ebnf_line_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'/' if !in_single && !in_double && bytes.get(i + 1) == Some(&b'/') => {
                return line.get(..i).unwrap_or(line);
            }
            b'#' if !in_single && !in_double => return line.get(..i).unwrap_or(line),
            _ => {}
        }
        i += 1;
    }
    line
}

fn validate_ref_json(file_name: &str, text: &str) -> Result<(), String> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| format!("JSON parse failed: {e}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "top-level value must be a JSON object".to_string())?;
    if !obj.contains_key("version") {
        return Err("missing required top-level field `version`".to_string());
    }
    let required_key = match file_name {
        "tokens.json" => "tokens",
        "ast.schema.json" => "nodes",
        "diagnostics.json" => "codes",
        _ => return Ok(()),
    };
    match obj.get(required_key) {
        Some(JsonValue::Array(arr)) if !arr.is_empty() => Ok(()),
        Some(JsonValue::Object(map)) if !map.is_empty() => Ok(()),
        _ => Err(format!("missing non-empty required field `{required_key}`")),
    }
}

/// Strips Lean 4 line comments (`--`), nested block comments (`/- ... -/`), and string literals while preserving line numbers
pub fn strip_lean_comments_and_strings(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut block_depth = 0usize;
    let mut in_line_comment = false;
    let mut in_string = false;

    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();

        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
                out.push('\n');
            } else {
                out.push(' ');
            }
            i += 1;
            continue;
        }

        if block_depth > 0 {
            if c == '/' && next == Some('-') {
                block_depth += 1;
                out.push_str("  ");
                i += 2;
            } else if c == '-' && next == Some('/') {
                block_depth -= 1;
                out.push_str("  ");
                i += 2;
            } else {
                out.push(if c == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            continue;
        }

        if in_string {
            if c == '\\' && next.is_some() {
                out.push_str("  ");
                i += 2;
            } else if c == '"' {
                in_string = false;
                out.push(' ');
                i += 1;
            } else {
                out.push(if c == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            continue;
        }

        if c == '-' && next == Some('-') {
            in_line_comment = true;
            out.push_str("  ");
            i += 2;
        } else if c == '/' && next == Some('-') {
            block_depth = 1;
            out.push_str("  ");
            i += 2;
        } else if c == '"' {
            in_string = true;
            out.push(' ');
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn find_forbidden_lean_keywords(stripped: &str) -> Vec<(usize, &'static str)> {
    const FORBIDDEN: [&str; 3] = ["sorry", "admit", "axiom"];
    let mut hits = Vec::new();
    for (idx, line) in stripped.lines().enumerate() {
        for word in split_ident_words(line) {
            for kw in FORBIDDEN {
                if word == kw {
                    hits.push((idx + 1, kw));
                }
            }
        }
    }
    hits
}

fn count_lean_theorems(stripped: &str) -> usize {
    stripped
        .lines()
        .flat_map(split_ident_words)
        .filter(|w| *w == "theorem" || *w == "lemma")
        .count()
}

fn split_ident_words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '\''))
        .filter(|s| !s.is_empty())
}

fn extract_spec_tags(src: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find("@spec(") {
        let after = &rest[pos + 6..];
        if let Some(end) = after.find(')') {
            let candidate = after[..end].trim();
            if !candidate.is_empty()
                && candidate
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                tags.push(candidate.to_string());
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    tags
}

fn parse_frontmatter_id_and_status(text: &str) -> (Option<String>, String) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, "unknown".to_string());
    }
    let mut id = None;
    let mut status = "draft".to_string();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if let Some(v) = trimmed.strip_prefix("id:") {
            id = Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
        } else if let Some(v) = trimmed.strip_prefix("status:") {
            status = v.trim().trim_matches('"').trim_matches('\'').to_string();
        }
    }
    (id, status)
}

fn extract_markdown_anchors(text: &str) -> BTreeSet<String> {
    let mut anchors = BTreeSet::new();
    let mut in_fence = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || !t.starts_with('#') {
            continue;
        }
        let heading = t.trim_start_matches('#').trim();
        let slug: String = heading
            .to_lowercase()
            .chars()
            .filter_map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    Some(c)
                } else if c.is_whitespace() {
                    Some('-')
                } else {
                    None
                }
            })
            .collect();
        if !slug.is_empty() {
            anchors.insert(slug);
        }
    }
    anchors
}

fn extract_doc_links(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        // Markdown links: [label](target)
        let bytes = line.as_bytes();
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            if b == b']'
                && bytes.get(i + 1) == Some(&b'(')
                && let Some(close) = line.get(i + 2..).and_then(|s| s.find(')'))
            {
                let target = line.get(i + 2..i + 2 + close).unwrap_or("").trim();
                let target = target.split_whitespace().next().unwrap_or("");
                if !target.is_empty() {
                    links.push(target.to_string());
                }
                i = i + 2 + close + 1;
                continue;
            }
            // Obsidian wikilinks: [[target]] or [[target|alias]]
            if b == b'['
                && bytes.get(i + 1) == Some(&b'[')
                && let Some(close) = line.get(i + 2..).and_then(|s| s.find("]]"))
            {
                let inner = line.get(i + 2..i + 2 + close).unwrap_or("");
                let target = inner.split('|').next().unwrap_or("").trim();
                if !target.is_empty() {
                    links.push(format!("wikilink:{target}"));
                }
                i = i + 2 + close + 2;
                continue;
            }
            i += 1;
        }
    }
    links
}

fn validate_doc_link(
    root: &Path,
    source_doc: &Path,
    link: &str,
    heading_index: &BTreeMap<PathBuf, BTreeSet<String>>,
    stem_index: &BTreeMap<String, Vec<PathBuf>>,
) -> Option<String> {
    if link.starts_with("http://") || link.starts_with("https://") || link.starts_with("mailto:") {
        return None;
    }
    if let Some(wiki) = link.strip_prefix("wikilink:") {
        let (target, anchor) = wiki
            .split_once('#')
            .map_or((wiki, None), |(t, a)| (t, Some(a)));
        let Some(candidates) = stem_index.get(target) else {
            return Some("matching Obsidian target document not found".to_string());
        };
        if let Some(a) = anchor {
            let slug = a.to_lowercase().replace(' ', "-");
            let has_anchor = candidates
                .iter()
                .any(|p| heading_index.get(p).is_some_and(|s| s.contains(&slug)));
            if !has_anchor {
                return Some(format!("target document missing anchor `#{a}`"));
            }
        }
        return None;
    }

    if let Some(anchor) = link.strip_prefix('#') {
        let ok = heading_index
            .get(source_doc)
            .is_some_and(|s| s.contains(&anchor.to_lowercase()));
        return if ok {
            None
        } else {
            Some(format!("current document missing anchor `#{anchor}`"))
        };
    }

    let (path_part, anchor) = link
        .split_once('#')
        .map_or((link, None), |(p, a)| (p, Some(a)));
    let base_dir = source_doc.parent().unwrap_or(root);
    let resolved = normalize_path(&base_dir.join(path_part));
    if !resolved.exists() {
        return Some(format!(
            "target path `{}` does not exist",
            rel_posix(root, &resolved)
        ));
    }
    if let Some(a) = anchor
        && let Some(anchors) = heading_index.get(&resolved)
        && !anchors.contains(&a.to_lowercase())
    {
        return Some(format!("target file missing anchor `#{a}`"));
    }
    None
}

fn collect_active_rust_files(
    crates_dir: &Path,
    frozen_crates: &BTreeSet<String>,
    out: &mut Vec<PathBuf>,
) -> io::Result<()> {
    if !crates_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(crates_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let crate_name = entry.file_name().to_string_lossy().to_string();
        if frozen_crates.contains(&crate_name) {
            continue;
        }
        let src_dir = path.join("src");
        if src_dir.is_dir() {
            out.extend(collect_files_with_ext(&src_dir, "rs", &["target"])?);
        }
    }
    Ok(())
}

fn collect_files_with_ext(
    dir: &Path,
    ext: &str,
    exclude_dirs: &[&str],
) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for entry in fs::read_dir(&cur)? {
            let entry = entry?;
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if !exclude_dirs.iter().any(|ex| *ex == name) {
                    stack.push(p);
                }
            } else if p.extension().and_then(|s| s.to_str()) == Some(ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn read_normalized_lf(path: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}

fn atomic_write(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp.sync");
    fs::write(&tmp, content.as_bytes())?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn rel_posix(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_repo(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("gift_ssot_test_{tag}_{nanos}"));
        fs::create_dir_all(dir.join("docs/spec/ref")).unwrap();
        fs::create_dir_all(dir.join("docs/adr")).unwrap();
        fs::create_dir_all(dir.join("proofs/lean4")).unwrap();
        fs::create_dir_all(dir.join("crates/gift-demo/src")).unwrap();

        fs::write(
            dir.join("docs/spec/01_core.md"),
            "---\nid: CORE-001\nstatus: frozen\n---\n# Core Spec\nSee [Ref](ref/grammar.ebnf).\n",
        )
        .unwrap();
        fs::write(
            dir.join("docs/spec/ref/grammar.ebnf"),
            "Program ::= Stmt*\nStmt ::= 'let' Ident '=' Expr\n",
        )
        .unwrap();
        fs::write(
            dir.join("docs/spec/ref/tokens.json"),
            r#"{"version":"2.4","tokens":["let","fn","<-"]}"#,
        )
        .unwrap();
        fs::write(
            dir.join("docs/spec/ref/ast.schema.json"),
            r#"{"version":"2.4","nodes":["FnDecl","Transition"]}"#,
        )
        .unwrap();
        fs::write(
            dir.join("docs/spec/ref/diagnostics.json"),
            format!(r#"{{"version":"2.4","codes":["{ERR_E_SYN_001}","{ERR_E_SSOT_SPEC_001}"]}}"#),
        )
        .unwrap();
        fs::write(
            dir.join("crates/gift-demo/src/lib.rs"),
            "// @spec(CORE-001)\npub fn ok() -> u32 { 42 }\n",
        )
        .unwrap();
        for i in 1..=56 {
            fs::write(
                dir.join(format!("proofs/lean4/Gift{i:02}.lean")),
                format!("-- @spec(CORE-001) sorry in comment is ignored\ntheorem t_{i} : True := by trivial\n"),
            )
            .unwrap();
        }
        dir
    }

    #[test]
    fn full_ssot_sync_write_then_verify_passes() {
        let dir = make_temp_repo("pass");
        let cfg_w = SsotSyncConfig::default_for(&dir, SyncMode::WriteProjections);
        let rep_w = run_ssot_sync(&cfg_w).unwrap();
        assert!(rep_w.passed, "violations: {:?}", rep_w.violations);
        assert_eq!(rep_w.metrics.lean_module_count, 56);
        assert!(dir.join(".sync_lock.json").is_file());
        assert!(dir.join("docs/MASTER_STATUS_TABLE.md").is_file());
        assert!(dir.join("llms.txt").is_file());

        let cfg_v = SsotSyncConfig::default_for(&dir, SyncMode::VerifyOnly);
        let rep_v = run_ssot_sync(&cfg_v).unwrap();
        assert!(rep_v.passed, "verify failed: {:?}", rep_v.violations);
        assert_eq!(rep_v.lock_status, "SYNCED");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hard_fails_on_missing_spec_dead_link_and_lean_sorry() {
        let dir = make_temp_repo("fail");
        fs::write(
            dir.join("crates/gift-demo/src/untagged.rs"),
            "pub fn bad() {}\n",
        )
        .unwrap();
        fs::write(
            dir.join("docs/spec/02_broken.md"),
            "---\nid: CORE-002\nstatus: draft\n---\nSee [Missing](nonexistent.md).\n",
        )
        .unwrap();
        fs::write(
            dir.join("proofs/lean4/Gift01.lean"),
            "theorem broken : True := by sorry\n",
        )
        .unwrap();

        let cfg = SsotSyncConfig::default_for(&dir, SyncMode::VerifyOnly);
        let rep = run_ssot_sync(&cfg).unwrap();
        assert!(!rep.passed);
        assert_eq!(rep.exit_code(), ExitCode::from(1));
        assert!(rep.violations.iter().any(|v| v.code == ERR_E_SSOT_SPEC_001));
        assert!(rep.violations.iter().any(|v| v.code == ERR_E_SSOT_LINK_001));
        assert!(rep.violations.iter().any(|v| v.code == ERR_E_SSOT_LEAN_002));
        let _ = fs::remove_dir_all(&dir);
    }
}
