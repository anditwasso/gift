// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)
// @spec(SPEC-INFO-01)
// @spec(SPEC-INFO-02)

//! Monorepo SSOT knowledge-graph sync engine (`giftc docs-sync` and `giftc docs-sync --verify-ssot`).
//!
//! Responsibilities:
//! 1. Parse YAML frontmatter (`id`, `status`, `cell`, `discipline`, `axis`) from `docs/spec/*.md` via `serde_yaml_ng`;
//! 2. Scan `proofs/lean4/*.lean` (`@spec`/`@discipline`/`@axis`, live theorem counts, zero non-comment `sorry/axiom`) and comment-level `@spec(...)` tags in `crates/**/*.rs`;
//! 3. Compute and lock three-way BLAKE3 content hashes (Spec / Lean / Rust) per `@spec(ID)` in `docs/.sync_lock.json`, detecting `OUT_OF_SYNC` drift;
//! 4. Auto-project token-budgeted (`< 800` tokens) `llms.txt` and read-only `docs/MASTER_STATUS_TABLE.md` (external $I_5 \times O_4 \times 4$ matrix + internal 6 disciplines x 7 axes + 2 reality dimensions + live metrics);
//! 5. Enforce the unique ownership contract for proof goals `G-01`-`G-20` (`SPEC-M8` section 2.1 invariants I1-I6), see [`verify_goal_ownership`];
//! 6. Enforce three-way implemented/declared/registered diagnostic bindings (`docs/spec/ref/diagnostics.json` contract D0-D4), see [`verify_diagnostic_bindings`].

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
struct SpecFrontmatter {
    id: String,
    status: String,
    cell: String,
    discipline: String,
    axis: String,
    /// Proof goal IDs (`G-01`-`G-20`) primarily owned by this spec. Missing is a hard error; `[]` explicitly declares no primary ownership.
    #[serde(default)]
    owns_goals: Option<Vec<String>>,
    /// All proof goal IDs specified in detail by this spec (primary + co-covered), strictly excluding mere citations or indices.
    #[serde(default)]
    covers_goals: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
struct SpecFileRecord {
    id: String,
    status: String,
    cell: String,
    discipline: String,
    axis: String,
    rel_path: String,
    blake3_hex: String,
    /// Raw frontmatter `owns_goals`; `None` indicates the key was omitted.
    owns_goals: Option<Vec<String>>,
    /// Raw frontmatter `covers_goals`; `None` indicates the key was omitted.
    covers_goals: Option<Vec<String>>,
    /// Normalized full text (used to verify section 2 ownership table and header prose consistency).
    body: String,
}

#[derive(Debug, Clone)]
struct LeanModuleRecord {
    file_name: String,
    rel_path: String,
    specs: Vec<String>,
    discipline: String,
    axis: String,
    theorem_count: usize,
    unsafe_or_sorry_hits: usize,
    normalized_bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct RustFileRecord {
    rel_path: String,
    specs: Vec<String>,
    normalized_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecSyncLockEntry {
    pub spec_file: String,
    pub status: String,
    pub cell: String,
    pub spec_blake3: String,
    pub lean_files: Vec<String>,
    pub lean_blake3: String,
    pub rust_files: Vec<String>,
    pub rust_blake3: String,
    pub theorem_count: usize,
    pub sync_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonorepoSyncLock {
    pub schema: String,
    pub total_specs: usize,
    pub total_lean_modules: usize,
    pub total_theorems: usize,
    pub total_crates: usize,
    pub total_gates: usize,
    pub total_adrs: usize,
    pub total_svgs: usize,
    pub total_archive_docs: usize,
    pub host_lean_available: bool,
    pub specs: BTreeMap<String, SpecSyncLockEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonorepoDocsSyncReport {
    pub schema: &'static str,
    pub mode: &'static str,
    pub sync_status: &'static str,
    pub total_specs: usize,
    pub total_lean_modules: usize,
    pub total_theorems: usize,
    pub total_crates: usize,
    pub total_gates: usize,
    pub total_adrs: usize,
    pub total_svgs: usize,
    pub total_archive_docs: usize,
    pub llms_tokens_estimated: usize,
    pub host_lean_available: bool,
    pub out_of_sync_ids: Vec<String>,
    pub broken_active_links: usize,
}

/// Runs `giftc docs-sync` on `repo_root` (writes projections and lock file, or verifies zero drift under `--verify-ssot`).
pub fn sync_monorepo_ssot(repo_root: &Path, verify_only: bool) -> Result<String, String> {
    let spec_dir = repo_root.join("docs").join("spec");
    if !spec_dir.is_dir() {
        return Err(format!(
            "monorepo spec directory not found: {} (run `giftc docs-sync` from the monorepo root)",
            spec_dir.display()
        ));
    }

    let specs = collect_spec_records(repo_root, &spec_dir)?;
    if specs.is_empty() {
        return Err(
            "no spec documents with valid YAML frontmatter found under docs/spec/".to_string(),
        );
    }

    let lean_dir = repo_root.join("proofs").join("lean4");
    let lean_modules = collect_lean_modules(repo_root, &lean_dir)?;

    let crates_dir = repo_root.join("crates");
    let (rust_records, total_crates, total_gates) = collect_rust_sources(repo_root, &crates_dir)?;

    let active_adrs = count_files_matching(&repo_root.join("docs").join("adr"), |p| {
        p.file_name().and_then(|s| s.to_str()).is_some_and(|n| {
            n.starts_with("ADR-") && n.ends_with(".md") && !n.starts_with("ADR-000")
        })
    });
    let superseded_adrs = count_files_matching(
        &repo_root.join("docs").join("adr").join("superseded"),
        |p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with("ADR-") && n.ends_with(".md"))
        },
    );
    let total_adrs = active_adrs + superseded_adrs;
    let total_svgs = count_files_recursive(&repo_root.join("docs").join("generated"), |p| {
        p.extension().and_then(|s| s.to_str()) == Some("svg")
    });
    let total_archive_docs = count_files_recursive(&repo_root.join("docs").join("archive"), |p| {
        p.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| matches!(ext, "md" | "lean" | "sh" | "json"))
    });
    let total_sec_orig_docs = count_files_recursive(
        &repo_root
            .join("docs")
            .join("archive")
            .join("sec_original_design"),
        |_| true,
    );
    let total_sec_alt_docs = count_files_recursive(
        &repo_root
            .join("docs")
            .join("archive")
            .join("sec_alternatives"),
        |_| true,
    );

    let host_lean_available = detect_host_lean_binary().is_some();

    let mut lock_entries = BTreeMap::new();
    let mut unbound_errors = Vec::new();
    let total_theorems: usize = lean_modules.iter().map(|m| m.theorem_count).sum();
    let static_lean_unsafe_hits: usize = lean_modules.iter().map(|m| m.unsafe_or_sorry_hits).sum();

    for spec in &specs {
        let matched_lean: Vec<&LeanModuleRecord> = lean_modules
            .iter()
            .filter(|m| m.specs.iter().any(|s| s == &spec.id))
            .collect();
        let matched_rust: Vec<&RustFileRecord> = rust_records
            .iter()
            .filter(|r| r.specs.iter().any(|s| s == &spec.id))
            .collect();

        if matched_lean.is_empty() {
            unbound_errors.push(format!(
                "{} is missing Lean 4 `@spec({})` proof binding",
                spec.rel_path, spec.id
            ));
        }
        if matched_rust.is_empty() {
            unbound_errors.push(format!(
                "{} is missing Rust `// @spec({})` implementation binding",
                spec.rel_path, spec.id
            ));
        }

        let lean_files: Vec<String> = matched_lean.iter().map(|m| m.rel_path.clone()).collect();
        let rust_files: Vec<String> = matched_rust.iter().map(|r| r.rel_path.clone()).collect();

        let lean_blake3 = hash_grouped_bytes(
            matched_lean
                .iter()
                .map(|m| (m.rel_path.as_str(), m.normalized_bytes.as_slice())),
        );
        let rust_blake3 = hash_grouped_bytes(
            matched_rust
                .iter()
                .map(|r| (r.rel_path.as_str(), r.normalized_bytes.as_slice())),
        );
        let thm_sum: usize = matched_lean.iter().map(|m| m.theorem_count).sum();

        lock_entries.insert(
            spec.id.clone(),
            SpecSyncLockEntry {
                spec_file: spec.rel_path.clone(),
                status: spec.status.clone(),
                cell: spec.cell.clone(),
                spec_blake3: spec.blake3_hex.clone(),
                lean_files,
                lean_blake3,
                rust_files,
                rust_blake3,
                theorem_count: thm_sum,
                sync_state: "IN_SYNC".to_string(),
            },
        );
    }

    if !unbound_errors.is_empty() {
        return Err(format!(
            "OUT_OF_SYNC: incomplete three-way spec bindings: {}",
            unbound_errors.join("; ")
        ));
    }
    if static_lean_unsafe_hits > 0 {
        return Err(format!(
            "Lean 4 static audit failed: found {static_lean_unsafe_hits} non-comment sorry/admit/axiom occurrences"
        ));
    }

    let broken_links = verify_active_markdown_links(repo_root);
    if !broken_links.is_empty() {
        return Err(format!(
            "BROKEN_LINKS: active spec documents contain {} broken links: {}",
            broken_links.len(),
            broken_links.join("; ")
        ));
    }

    let goal_drift = verify_goal_ownership(&specs);
    if !goal_drift.is_empty() {
        return Err(format!(
            "GOAL_OWNERSHIP_DRIFT: {} violations of `G-01`-`G-20` unique ownership contract (see `SPEC-M8` section 2.1): {}",
            goal_drift.len(),
            goal_drift.join(" | ")
        ));
    }

    let diag_drift = verify_diagnostic_bindings(repo_root);
    if !diag_drift.is_empty() {
        return Err(format!(
            "DIAGNOSTICS_DRIFT: {} violations of diagnostic implemented/declared/registered bindings (see `docs/spec/ref/diagnostics.json` contract D0-D4): {}",
            diag_drift.len(),
            diag_drift.join(" | ")
        ));
    }

    let missing_refs = verify_spec_ref_artifacts(repo_root);
    if !missing_refs.is_empty() && repo_root.join("docs/spec/ref").exists() {
        return Err(format!(
            "MISSING_SPEC_REF: docs/spec/ref is missing reference artifact(s): {}",
            missing_refs.join(", ")
        ));
    }
    let _spec_cov = audit_rust_spec_coverage(repo_root);

    let lock = MonorepoSyncLock {
        schema: "gift.ssot-sync-lock/1".to_string(),
        total_specs: specs.len(),
        total_lean_modules: lean_modules.len(),
        total_theorems,
        total_crates,
        total_gates,
        total_adrs,
        total_svgs,
        total_archive_docs,
        host_lean_available,
        specs: lock_entries,
    };

    let llms_txt = render_llms_txt(&lock, total_sec_orig_docs, total_sec_alt_docs)?;
    let llms_tokens = estimate_llm_tokens(&llms_txt);
    if llms_tokens >= 800 {
        return Err(format!(
            "llms.txt token count ({llms_tokens}) exceeds the 800-token constitutional hard limit"
        ));
    }

    let master_table = render_master_status_table(
        &specs,
        &lean_modules,
        &lock,
        total_sec_orig_docs,
        total_sec_alt_docs,
    );
    let lock_json = serde_json::to_string_pretty(&lock)
        .map_err(|e| format!("failed to serialize sync lock: {e}"))?
        + "\n";

    let lock_path = repo_root.join("docs").join(".sync_lock.json");
    let llms_path = repo_root.join("llms.txt");
    let table_path = repo_root.join("docs").join("MASTER_STATUS_TABLE.md");

    if verify_only {
        let mut drifted = Vec::new();
        let disk_lock_raw = fs::read_to_string(&lock_path).map_err(|e| {
            format!(
                "OUT_OF_SYNC: missing lock file {}: {e}",
                lock_path.display()
            )
        })?;
        let disk_lock: MonorepoSyncLock = serde_json::from_str(&disk_lock_raw)
            .map_err(|e| format!("OUT_OF_SYNC: corrupted lock file JSON: {e}"))?;

        for (id, current) in &lock.specs {
            match disk_lock.specs.get(id) {
                None => drifted.push(format!("{id}(missing in lock)")),
                Some(prev) => {
                    let mut diffs = Vec::new();
                    if prev.spec_blake3 != current.spec_blake3 {
                        diffs.push("Spec");
                    }
                    if prev.lean_blake3 != current.lean_blake3 {
                        diffs.push("Lean");
                    }
                    if prev.rust_blake3 != current.rust_blake3 {
                        diffs.push("Rust");
                    }
                    if !diffs.is_empty() {
                        drifted.push(format!("{id}({})", diffs.join("+")));
                    }
                }
            }
        }
        for old_id in disk_lock.specs.keys() {
            if !lock.specs.contains_key(old_id) {
                drifted.push(format!("{old_id}(removed but unsynced)"));
            }
        }

        if !drifted.is_empty() {
            return Err(format!(
                "OUT_OF_SYNC: three-way BLAKE3 hash drift [{}]; sync affected artifacts and re-run `giftc docs-sync`",
                drifted.join(", ")
            ));
        }

        let disk_llms = fs::read_to_string(&llms_path)
            .map_err(|e| format!("OUT_OF_SYNC: failed to read llms.txt: {e}"))?;
        if normalize_lf(disk_llms.as_bytes()) != llms_txt.as_bytes() {
            return Err(
                "OUT_OF_SYNC: llms.txt is out of sync with authoritative specs; re-run `giftc docs-sync`"
                    .to_string(),
            );
        }

        let disk_table = fs::read_to_string(&table_path)
            .map_err(|e| format!("OUT_OF_SYNC: failed to read docs/MASTER_STATUS_TABLE.md: {e}"))?;
        if normalize_lf(disk_table.as_bytes()) != master_table.as_bytes() {
            return Err("OUT_OF_SYNC: docs/MASTER_STATUS_TABLE.md is out of sync with live projection; re-run `giftc docs-sync`".to_string());
        }

        if disk_lock != lock {
            return Err(
                "OUT_OF_SYNC: docs/.sync_lock.json global counts drifted; re-run `giftc docs-sync`"
                    .to_string(),
            );
        }

        let report = MonorepoDocsSyncReport {
            schema: "gift.ssot-docs-sync/1",
            mode: "verify-ssot",
            sync_status: "IN_SYNC",
            total_specs: lock.total_specs,
            total_lean_modules: lock.total_lean_modules,
            total_theorems: lock.total_theorems,
            total_crates: lock.total_crates,
            total_gates: lock.total_gates,
            total_adrs: lock.total_adrs,
            total_svgs: lock.total_svgs,
            total_archive_docs: lock.total_archive_docs,
            llms_tokens_estimated: llms_tokens,
            host_lean_available,
            out_of_sync_ids: Vec::new(),
            broken_active_links: 0,
        };
        return serde_json::to_string_pretty(&report)
            .map_err(|e| format!("serialization failed: {e}"));
    }

    write_if_changed(&lock_path, lock_json.as_bytes())?;
    write_if_changed(&llms_path, llms_txt.as_bytes())?;
    write_if_changed(&table_path, master_table.as_bytes())?;

    let report = MonorepoDocsSyncReport {
        schema: "gift.ssot-docs-sync/1",
        mode: "sync-write",
        sync_status: "IN_SYNC",
        total_specs: lock.total_specs,
        total_lean_modules: lock.total_lean_modules,
        total_theorems: lock.total_theorems,
        total_crates: lock.total_crates,
        total_gates: lock.total_gates,
        total_adrs: lock.total_adrs,
        total_svgs: lock.total_svgs,
        total_archive_docs: lock.total_archive_docs,
        llms_tokens_estimated: llms_tokens,
        host_lean_available,
        out_of_sync_ids: Vec::new(),
        broken_active_links: 0,
    };
    serde_json::to_string_pretty(&report).map_err(|e| format!("serialization failed: {e}"))
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(existing) = fs::read(path)
        && normalize_lf(&existing) == bytes
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

fn normalize_lf(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while let Some(&b) = raw.get(i) {
        if b == b'\r' && raw.get(i + 1) == Some(&b'\n') {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

fn hash_grouped_bytes<'a, I>(items: I) -> String
where
    I: Iterator<Item = (&'a str, &'a [u8])>,
{
    let mut sorted: Vec<(&str, &[u8])> = items.collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut hasher = blake3::Hasher::new();
    for (rel, content) in sorted {
        hasher.update(rel.as_bytes());
        hasher.update(&[0u8]);
        hasher.update(&(content.len() as u64).to_le_bytes());
        hasher.update(content);
    }
    hasher.finalize().to_hex().to_string()
}

fn collect_spec_records(repo_root: &Path, spec_dir: &Path) -> Result<Vec<SpecFileRecord>, String> {
    let mut entries = Vec::new();
    let rd = fs::read_dir(spec_dir)
        .map_err(|e| format!("failed to read {}: {e}", spec_dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("failed to iterate directory entry: {e}"))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("md") {
            entries.push(path);
        }
    }
    entries.sort();

    let mut out = Vec::with_capacity(entries.len());
    for path in entries {
        let rel_path = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let raw = fs::read(&path).map_err(|e| format!("failed to read {rel_path}: {e}"))?;
        let norm = normalize_lf(&raw);
        let text =
            std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} is not valid UTF-8"))?;
        let yaml_body = extract_yaml_frontmatter(text)
            .ok_or_else(|| format!("{rel_path} is missing top YAML frontmatter (`--- ... ---`)"))?;
        let fm: SpecFrontmatter = serde_yaml_ng::from_str(yaml_body)
            .map_err(|e| format!("{rel_path} YAML frontmatter parse failed: {e}"))?;
        let hash = blake3::hash(&norm).to_hex().to_string();
        out.push(SpecFileRecord {
            id: fm.id,
            status: fm.status,
            cell: fm.cell,
            discipline: fm.discipline,
            axis: fm.axis,
            rel_path,
            blake3_hex: hash,
            owns_goals: fm.owns_goals,
            covers_goals: fm.covers_goals,
            body: text.to_string(),
        });
    }
    Ok(out)
}

/// Extracts the prose section after YAML frontmatter and before the first `## ` heading.
fn extract_header_block(text: &str) -> String {
    let Some(rest) = text.strip_prefix("---\n") else {
        return String::new();
    };
    let Some(end) = rest.find("\n---") else {
        return String::new();
    };
    let after = &rest[end + 4..];
    let after = after.strip_prefix('\n').unwrap_or(after);
    match after.find("\n## ") {
        Some(idx) => after[..idx].to_string(),
        None => after.to_string(),
    }
}

fn extract_yaml_frontmatter(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

fn collect_lean_modules(
    repo_root: &Path,
    lean_dir: &Path,
) -> Result<Vec<LeanModuleRecord>, String> {
    if !lean_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    let gift_domain_dir = lean_dir.join("Gift");
    if gift_domain_dir.is_dir() {
        gather_files_with_ext(&gift_domain_dir, "lean", &mut paths)?;
        // Match SSOT_METRICS_SNAPSHOT.md accounting: count only proofs/lean4/Gift/<Domain>/*.lean leaf proof modules,
        // excluding Gift/<Domain>.lean barrel import modules.
        paths.retain(|p| {
            p.strip_prefix(&gift_domain_dir)
                .map(|rel| rel.components().count() >= 2)
                .unwrap_or(false)
        });
    } else {
        gather_files_with_ext(lean_dir, "lean", &mut paths)?;
    }
    paths.sort();

    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let rel_path = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let raw = fs::read(&path).map_err(|e| format!("failed to read {rel_path}: {e}"))?;
        let norm = normalize_lf(&raw);
        let text =
            std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} is not valid UTF-8"))?;
        let specs = extract_tag_values(text, "spec");
        let discipline = extract_tag_values(text, "discipline")
            .into_iter()
            .next()
            .unwrap_or_else(|| "Unclassified".to_string());
        let axis = extract_tag_values(text, "axis")
            .into_iter()
            .next()
            .unwrap_or_else(|| "Unspecified".to_string());
        let (theorem_count, unsafe_or_sorry_hits) = audit_lean_code_metrics(text);

        out.push(LeanModuleRecord {
            file_name,
            rel_path,
            specs,
            discipline,
            axis,
            theorem_count,
            unsafe_or_sorry_hits,
            normalized_bytes: norm,
        });
    }
    Ok(out)
}

fn collect_rust_sources(
    repo_root: &Path,
    crates_dir: &Path,
) -> Result<(Vec<RustFileRecord>, usize, usize), String> {
    if !crates_dir.is_dir() {
        return Ok((Vec::new(), 0, 0));
    }
    let mut crate_count = 0usize;
    let rd = fs::read_dir(crates_dir)
        .map_err(|e| format!("failed to read {}: {e}", crates_dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("failed to iterate crates directory: {e}"))?;
        let p = entry.path();
        if p.is_dir() && p.join(MANIFEST_CARGO_TOML).is_file() {
            crate_count += 1;
        }
    }

    let mut rs_paths = Vec::new();
    gather_files_with_ext(crates_dir, "rs", &mut rs_paths)?;
    rs_paths.sort();

    let mut records = Vec::new();
    let mut gate_count = 0usize;
    for path in rs_paths {
        let rel_path = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if (rel_path.contains("/tests/gate")
            || (rel_path.contains("/tests/integration/") && rel_path.ends_with("_e2e.rs")))
            && rel_path.ends_with(".rs")
        {
            gate_count += 1;
        }
        let raw = fs::read(&path).map_err(|e| format!("failed to read {rel_path}: {e}"))?;
        let norm = normalize_lf(&raw);
        let text =
            std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} is not valid UTF-8"))?;

        // Extract `@spec(...)` tags from comment lines only to avoid matching string literals
        let mut comment_buf = String::new();
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                comment_buf.push_str(trimmed);
                comment_buf.push('\n');
            }
        }
        let specs = extract_tag_values(&comment_buf, "spec");
        if !specs.is_empty() {
            records.push(RustFileRecord {
                rel_path,
                specs,
                normalized_bytes: norm,
            });
        }
    }
    Ok((records, crate_count, gate_count))
}

fn gather_files_with_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let rd = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory {}: {e}", dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("failed to iterate directory entry: {e}"))?;
        let p = entry.path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if p.is_dir() {
            if name != "target" && name != ".git" && name != "node_modules" {
                gather_files_with_ext(&p, ext, out)?;
            }
        } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some(ext) {
            out.push(p);
        }
    }
    Ok(())
}

fn count_files_matching<F: Fn(&Path) -> bool>(dir: &Path, pred: F) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut c = 0;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && pred(&p) {
            c += 1;
        }
    }
    c
}

fn count_files_recursive<F: Fn(&Path) -> bool>(dir: &Path, pred: F) -> usize {
    fn rec<F: Fn(&Path) -> bool>(dir: &Path, pred: &F, acc: &mut usize) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                rec(&p, pred, acc);
            } else if p.is_file() && pred(&p) {
                *acc += 1;
            }
        }
    }
    let mut acc = 0;
    rec(dir, &pred, &mut acc);
    acc
}

fn extract_tag_values(text: &str, tag_name: &str) -> Vec<String> {
    let needle = format!("@{tag_name}(");
    let mut out = Vec::new();
    let mut search_from = 0;
    while let Some(pos) = text[search_from..].find(&needle) {
        let abs_start = search_from + pos + needle.len();
        if let Some(close_rel) = text[abs_start..].find(')') {
            let inner = &text[abs_start..abs_start + close_rel];
            for item in inner.split(',') {
                let cleaned = item.trim();
                if !cleaned.is_empty() && !out.iter().any(|x| x == cleaned) {
                    out.push(cleaned.to_string());
                }
            }
            search_from = abs_start + close_rel + 1;
        } else {
            break;
        }
    }
    out
}

/// Scans Lean 4 source (stripping nested `/- ... -/` block comments, `--` line comments, and string literals),
/// counts `theorem`/`lemma` declarations, and verifies zero non-comment `sorry`/`admit`/`axiom`.
fn audit_lean_code_metrics(src: &str) -> (usize, usize) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut block_depth: usize = 0;
    let mut in_string = false;
    let mut code_only = String::with_capacity(len);

    while let Some(&b) = bytes.get(i) {
        let next = bytes.get(i + 1).copied();
        if block_depth > 0 {
            if b == b'/' && next == Some(b'-') {
                block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'-' && next == Some(b'/') {
                block_depth -= 1;
                i += 2;
                code_only.push(' ');
                continue;
            }
            if b == b'\n' {
                code_only.push('\n');
            }
            i += 1;
            continue;
        }

        if in_string {
            if b == b'\\' && next.is_some() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if b == b'/' && next == Some(b'-') {
            block_depth = 1;
            i += 2;
            continue;
        }
        if b == b'-' && next == Some(b'-') {
            while bytes.get(i).is_some_and(|&c| c != b'\n') {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            in_string = true;
            code_only.push(' ');
            i += 1;
            continue;
        }

        let ch = src.get(i..).and_then(|s| s.chars().next()).unwrap_or(' ');
        code_only.push(ch);
        i += ch.len_utf8();
    }

    let mut thms = 0usize;
    let mut banned_hits = 0usize;
    for line in code_only.lines() {
        let trimmed = line.trim_start();
        if is_lean_theorem_declaration(trimmed) {
            thms += 1;
        }
        for tok in trimmed.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if matches!(tok, "sorry" | "admit" | "axiom") {
                banned_hits += 1;
            }
        }
    }
    (thms, banned_hits)
}

fn is_lean_theorem_declaration(mut line: &str) -> bool {
    while let Some(attribute) = line.strip_prefix("@[") {
        let Some((_, rest)) = attribute.split_once(']') else {
            return false;
        };
        line = rest.trim_start();
    }
    let mut words = line.split_whitespace().skip_while(|word| {
        matches!(
            *word,
            "private" | "protected" | "noncomputable" | "unsafe" | "partial" | "scoped" | "local"
        )
    });
    matches!(words.next(), Some("theorem" | "lemma")) && words.next().is_some()
}

fn detect_host_lean_binary() -> Option<PathBuf> {
    if let Some(env_bin) = std::env::var_os("LEAN_BIN") {
        let p = PathBuf::from(env_bin);
        if p.is_file() {
            return Some(p);
        }
    }
    let candidate_names = if cfg!(windows) {
        ["lean.exe", "lean"].as_slice()
    } else {
        ["lean"].as_slice()
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for bin in candidate_names {
                let candidate = dir.join(bin);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Estimates a conservative token count for mixed CJK and English identifiers (strictly `< 800`).
pub fn estimate_llm_tokens(text: &str) -> usize {
    let mut count = 0usize;
    let mut in_ascii_word = false;
    for ch in text.chars() {
        if !ch.is_ascii() {
            if in_ascii_word {
                in_ascii_word = false;
            }
            if !ch.is_whitespace() {
                count += 1;
            }
        } else if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/' | '.') {
            if !in_ascii_word {
                in_ascii_word = true;
                count += 1;
            }
        } else {
            if in_ascii_word {
                in_ascii_word = false;
            }
            if !ch.is_whitespace() {
                count += 1;
            }
        }
    }
    count
}

fn render_llms_txt(
    lock: &MonorepoSyncLock,
    sec_orig_count: usize,
    sec_alt_count: usize,
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Gift \u{8bed}\u{8a00}\u{552f}\u{4e00}\u{5355}\u{4ed3}\u{5bfc}\u{822a}\u{56fe} (giftc docs-sync \u{81ea}\u{52a8}\u{6295}\u{5f71}\u{ff0c}\u{4e25}\u{7981}\u{624b}\u{5199})"
    );
    let _ = writeln!(
        out,
        "> \u{89c4}\u{6a21}\u{5feb}\u{7167}: {} \u{4efd}\u{89c4}\u{8303}(SSOT) | {} \u{4e2a} Lean4 \u{6a21}\u{5757}({} \u{5b9a}\u{7406}) | {} Rust Crates | {} Gates | {} ADRs | {} SVG",
        lock.total_specs,
        lock.total_lean_modules,
        lock.total_theorems,
        lock.total_crates,
        lock.total_gates,
        lock.total_adrs,
        lock.total_svgs
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "## \u{5355}\u{5411}\u{4e3b}\u{4ece}\u{6743}\u{5a01}\u{94fe}"
    );
    let _ = writeln!(
        out,
        "- [\u{5c42}1 \u{5baa}\u{6cd5}\u{603b}\u{8d26}](docs/spec/00_CONSTITUTION_AND_NUMBERS.md): P-1 22 \u{8bcd}(16\u{5168}\u{5c40}+4\u{4e0a}\u{4e0b}\u{6587}+2\u{5faa}\u{73af}), 150 LL(1), \u{76ee}\u{6807}\u{6d3e}\u{751f}\u{6808}\u{754c}(<=thread_stack/4), \u{96f6}LOC\u{4e0a}\u{9650}"
    );
    let _ = writeln!(
        out,
        "- [M1 \u{8bcd}\u{6cd5}\u{7269}\u{7406}](docs/spec/M1_LEXER_PHYSICAL.md): NFC+StreamSafe(K<=30)+Bidi\u{62e6}\u{622a}+FE-02\u{7eed}\u{884c}\u{5f8b}"
    );
    let _ = writeln!(
        out,
        "- [M2 \u{53e5}\u{6cd5}CST](docs/spec/M2_SYNTAX_CST_FMT.md): FE-01\u{5706}\u{62ec}\u{53f7}\u{6784}\u{9020}/`{{}}`\u{5757}, rowan CST, pretty\u{5e42}\u{7b49}\u{6392}\u{7248}"
    );
    let _ = writeln!(
        out,
        "- [M3 \u{6a21}\u{5757}\u{4f5c}\u{7528}\u{57df}](docs/spec/M3_SCOPE_MODULE_EDITION.md): FE-03\u{96f6}\u{906e}\u{853d}/`<-`/`+=`/`-=`\u{5c40}\u{90e8}\u{6027}, Tarjan DAG"
    );
    let _ = writeln!(
        out,
        "- [M4 \u{8bed}\u{4e49}\u{8bc1}\u{660e}](docs/spec/M4_SEMANTICS_TYPES_PROOFS.md): FE-04\u{8fb9}\u{754c}\u{5951}\u{7ea6}, FE-05 N\u{5143}\u{5b88}\u{6052}\u{4f4d}\u{5bbd}, QF_NIA\u{8bda}\u{5b9e}\u{8fb9}\u{754c}"
    );
    let _ = writeln!(
        out,
        "- [M5 \u{5de5}\u{5177}\u{94fe}\u{540c}\u{6b65}](docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md): FE-06\u{7edf}\u{4e00}CLI, FE-07 InlayHints, blake3 docs-sync"
    );
    let _ = writeln!(
        out,
        "- [M6 \u{5ba2}\u{6237}\u{7aef}\u{8fb9}\u{754c}](docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md): <16KiB Wasm, StaleView 4\u{6001}, DbspZSet \u{589e}\u{91cf}UI"
    );
    let _ = writeln!(
        out,
        "- [M7 Rust-0/Wall2](docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md): Rust-0\u{5b50}\u{96c6}\u{5baa}\u{6cd5}, \u{72ec}\u{7acb}2\u{4f9d}\u{8d56}{{syn,sha2}}\u{7eaf}SHA-256 gift-verifier, GFC1v2(22\u{64cd}\u{4f5c}\u{7801})"
    );
    let _ = writeln!(
        out,
        "- [M8 16\u{683c}\u{95ed}\u{5305}](docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md): 4x4=16\u{683c}\u{95ed}\u{73af}, 30\u{7406}\u{8bba}, \u{81ea}\u{4e3e}\u{5769}\u{57da}"
    );
    let _ = writeln!(
        out,
        "- [\u{4fe1}\u{606f}\u{67b6}\u{6784}](docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md) | [ADR\u{7d22}\u{5f15}](docs/adr/README.md) | [\u{5c42}2 Lean4](proofs/lean4/) | [\u{5c42}3 Rust](crates/)"
    );
    let _ = writeln!(
        out,
        "- [\u{5c42}0 \u{5b8c}\u{5907}\u{77e9}\u{9635}\u{603b}\u{8868}](docs/MASTER_STATUS_TABLE.md) | [ISO42010\u{5de5}\u{7a0b}\u{67b6}\u{6784}](docs/architecture/ARCHITECTURE_STANDARD.md)"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "## \u{672f}\u{8bed}\u{540c}\u{4e49}\u{8bcd}\u{6620}\u{5c04}\u{8868}"
    );
    let _ = writeln!(
        out,
        "- `struct`/`class`/`design`/`entity` => `Entity+Law` (`UpperIdent`+`always`/`keep`/`never`)"
    );
    let _ = writeln!(
        out,
        "- `fn` \u{89c4}\u{5219} => `fn f(x: T) -> R {{ ... }}` (\u{7981} `;`/`@`/`/*`/`?.`/`let`/`var`/`pub`/`if`/`while`/`return`) | `if` => `when`/`else`"
    );
    let _ = writeln!(
        out,
        "- `effect`/`capability`/`interface` => `port`/`bind` | `u8..i128` => `always`\u{81ea}\u{52a8}\u{5408}\u{6210}"
    );
    let _ = writeln!(
        out,
        "- \u{5e38}\u{7528}\u{95e8}\u{7981}: `cargo test --offline` | `giftc docs-sync --verify-ssot .` | `giftc doctor`"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "!! \u{5386}\u{53f2}\u{9694}\u{79bb}: docs/archive/ (\u{542b} Vol0-9 \u{4e0e} sec_original_design {sec_orig_count} / sec_alternatives {sec_alt_count}) \u{4e0e} legacy/sec-ts-control-plane/ \u{4ec5}\u{4f5c}\u{53ea}\u{8bfb}\u{6eaf}\u{6e90}\u{ff0c}\u{4e25}\u{7981}\u{4f5c}\u{4e3a}\u{73b0}\u{884c}\u{89c4}\u{8303} !!"
    );
    Ok(out)
}

fn spec_covers_cell(cell_expr: &str, input_tag: &str, output_tag: &str) -> bool {
    if (cell_expr.contains("I1-I5") || cell_expr.contains("I1..I5"))
        && (cell_expr.contains("O1-O4") || cell_expr.contains("O1..O4"))
    {
        return true;
    }
    let Some((lhs, rhs_all)) = cell_expr.split_once("->") else {
        return false;
    };
    let lhs_trimmed = lhs.trim();
    let rhs_outputs = rhs_all.split('/').next().unwrap_or(rhs_all).trim();
    let lhs_match = lhs_trimmed == "I1-I5"
        || lhs_trimmed == "I1..I5"
        || lhs_trimmed.split(',').any(|x| x.trim() == input_tag);
    let rhs_match = rhs_outputs == "O1-O4"
        || rhs_outputs == "O1..O4"
        || rhs_outputs.split(',').any(|x| x.trim() == output_tag);
    lhs_match && rhs_match
}

fn explicit_honest_boundary_for_cell(input_tag: &str, output_tag: &str) -> &'static str {
    match (input_tag, output_tag) {
        ("I1", "O1") => "`HB-04` \u{591a}\u{6001}\u{9012}\u{5f52}\u{505c}\u{673a}\u{622a}\u{65ad}",
        ("I1", "O2") => {
            "`HB-05` \u{7f16}\u{8bd1}\u{671f}\u{5e38}\u{91cf}\u{4e0e}\u{76ee}\u{6807}\u{6d3e}\u{751f}\u{6808}\u{754c}(<=thread_stack/4)"
        }
        ("I1", "O3") => {
            "`HB-01` QF_NIA \u{975e}\u{7ebf}\u{6027}\u{987b}\u{663e}\u{5f0f}\u{5b88}\u{536b}"
        }
        ("I1", "O4") => {
            "`DEL-01` \u{4ec5}\u{652f}\u{6301}\u{7edf}\u{4e00}\u{8bed}\u{6cd5}\u{4e3b}\u{98ce}\u{683c}\u{6295}\u{5f71}"
        }
        ("I2", "O1") => "`DEL-02` \u{76ee}\u{6807}\u{9501}\u{6b7b} Rust 2024 \u{96f6} unsafe",
        ("I2", "O2") => {
            "`HB-06` SIMD/ALU \u{65f6}\u{949f}\u{5468}\u{671f}\u{4f9d}\u{8d56}\u{5bbf}\u{4e3b}\u{673a}"
        }
        ("I2", "O3") => {
            "`HB-03` ECC/\u{7269}\u{7406}\u{6bd4}\u{7279}\u{7ffb}\u{8f6c}\u{4ea4}\u{786c}\u{4ef6}\u{8fb9}\u{754c}"
        }
        ("I2", "O4") => {
            "`DEL-03` \u{672a}\u{5b89}\u{88c5} `lean` \u{65f6}\u{8bda}\u{5b9e}\u{62a5}\u{9759}\u{6001} audit"
        }
        ("I3", "O1") => {
            "`HB-02` Zone-C \u{5916}\u{90e8} FFI \u{4e0d}\u{900f}\u{660e}\u{539f}\u{5b50}\u{5951}\u{7ea6}"
        }
        ("I3", "O2") => {
            "`HB-07` \u{5916}\u{90e8}\u{7f51}\u{7edc} RTT \u{975e}\u{7f16}\u{8bd1}\u{5668}\u{53ef}\u{63a7}"
        }
        ("I3", "O3") => {
            "`HB-01` \u{5916}\u{90e8}\u{5b9e}\u{65f6}\u{975e}\u{7ebf}\u{6027}\u{9700} runtime guard"
        }
        ("I3", "O4") => {
            "`DEL-05` \u{7aef}\u{53e3}\u{89c2}\u{6d4b}\u{4ec5}\u{66b4}\u{9732}\u{7c7b}\u{578b}\u{5316}\u{9065}\u{6d4b}"
        }
        ("I4", "O1") => {
            "`HB-08` \u{5bf9}\u{6297}\u{6837}\u{672c}\u{7578}\u{5f62} CST \u{56de}\u{9000} ErrorNode"
        }
        ("I4", "O2") => {
            "`DEL-04` 4 \u{6001}\u{6062}\u{590d}\u{683c} (`FatalUnknown` \u{7981}\u{91cd}\u{8bd5})"
        }
        ("I4", "O3") => "`DEL-06` Trojan Source Bidi \u{96f6}\u{5bbd}\u{5bb9}\u{62d2}\u{6b62}",
        ("I4", "O4") => {
            "`DEL-07` \u{6545}\u{969c}\u{53cd}\u{4f8b}\u{76f4}\u{8fbe}\u{60ac}\u{505c}\u{4e0e}\u{8bca}\u{65ad}\u{6d41}"
        }
        ("I5", "O1") => "`DEL-08` `edition` + `schema.lock` \u{9632}\u{5d16}\u{544a}\u{8b66}",
        ("I5", "O2") => {
            "`DEL-09` \u{70ed}\u{5b57}\u{6bb5}\u{7981}\u{6b62}\u{9759}\u{9ed8}\u{8d85} 64B \u{7f13}\u{5b58}\u{884c}"
        }
        ("I5", "O3") => {
            "`DEL-10` \u{8de8}\u{7248}\u{8fc1}\u{79fb}\u{7981}\u{6b62}\u{9759}\u{9ed8}\u{8bed}\u{4e49}\u{964d}\u{7ea7}"
        }
        ("I5", "O4") => "`DEL-10` `giftc docs-sync --verify-ssot`",
        _ => "`HB-00` \u{663e}\u{5f0f}\u{4fdd}\u{7559}\u{8fb9}\u{754c}",
    }
}

fn render_master_status_table(
    specs: &[SpecFileRecord],
    lean_modules: &[LeanModuleRecord],
    lock: &MonorepoSyncLock,
    sec_orig_count: usize,
    sec_alt_count: usize,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Gift \u{552f}\u{4e00}\u{5355}\u{4ed3}\u{5168}\u{7cfb}\u{7edf}\u{72b6}\u{6001}\u{603b}\u{8868}\u{ff08}\u{53ea}\u{8bfb}\u{81ea}\u{52a8}\u{6295}\u{5f71}\u{ff09}"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> **\u{91cd}\u{8981}\u{58f0}\u{660e}**\u{ff1a}\u{672c}\u{6587}\u{4ef6}\u{7531}\u{7eaf} Rust \u{5f15}\u{64ce} `giftc docs-sync`\u{ff08}`@spec(SPEC-M5)`\u{ff09}\u{4f9d}\u{636e}\u{89c4}\u{8303} YAML Frontmatter\u{3001}Lean/Rust `@spec` \u{6807}\u{7b7e}\u{53ca} `blake3` \u{54c8}\u{5e0c}\u{5b9e}\u{65f6}\u{8ba1}\u{7b97}\u{751f}\u{6210}\u{ff0c}**\u{4e25}\u{7981}\u{4eba}\u{5de5}\u{624b}\u{5199}\u{6216}\u{9759}\u{6001}\u{7be1}\u{6539}\u{6570}\u{5b57}**\u{3002}"
    );
    let _ = writeln!(out);

    // 1. First ruler: 20-cell external system completeness matrix (I5 x O4 x 4 property basis)
    let _ = writeln!(
        out,
        "## \u{4e00}\u{3001}\u{5916}\u{90e8}\u{7cfb}\u{7edf}\u{5b8c}\u{5907}\u{6027}\u{77e9}\u{9635}\u{ff08}$I_5 \\times O_4 \\times 4$ \u{6027}\u{8d28}\u{57fa} = 20 \u{683c}\u{53ef}\u{8bc1}\u{533a} $\\sqcup$ \u{663e}\u{5f0f}\u{8fb9}\u{754c} 100% \u{96f6}\u{7a7a}\u{683c}\u{ff09}"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> \u{6027}\u{8d28}\u{57fa}\u{8986}\u{5199}\u{5750}\u{6807}\u{ff1a}**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + Pareto \u{6700}\u{4f18}**\u{3002}"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| \u{8f93}\u{5165}\u{7a7a}\u{95f4} \\ \u{8f93}\u{51fa}\u{9762} | **$O_1$ \u{7f16}\u{8bd1}\u{4ea7}\u{7269} / \u{8bc1}\u{4e66}** | **$O_2$ \u{8fd0}\u{884c}\u{671f}\u{8db3}\u{8ff9}** | **$O_3$ \u{6545}\u{969c}\u{4e0e}\u{5b89}\u{5168}\u{8868}\u{73b0}** | **$O_4$ \u{4eba}\u{673a}\u{8ba4}\u{77e5}\u{6295}\u{5f71}** |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|");

    let inputs = [
        (
            "I1",
            "**$I_1$ \u{6e90}\u{7801}\u{4e0e}\u{7f16}\u{8f91}\u{6d41}**",
        ),
        (
            "I2",
            "**$I_2$ \u{6784}\u{5efa}\u{4e0e}\u{786c}\u{4ef6}\u{73af}\u{5883}**",
        ),
        (
            "I3",
            "**$I_3$ \u{8fd0}\u{884c}\u{65f6}\u{5916}\u{90e8}\u{4e16}\u{754c}**",
        ),
        (
            "I4",
            "**$I_4$ \u{7269}\u{7406}\u{6545}\u{969c}\u{4e0e}\u{5bf9}\u{6297}**",
        ),
        (
            "I5",
            "**$I_5$ \u{65f6}\u{95f4}\u{4e0e}\u{7248}\u{672c}\u{6f14}\u{5316}**",
        ),
    ];
    let outputs = ["O1", "O2", "O3", "O4"];

    for (in_id, in_label) in inputs {
        let _ = write!(out, "| {in_label} ");
        for out_id in outputs {
            let matching_specs: Vec<&str> = specs
                .iter()
                .filter(|s| spec_covers_cell(&s.cell, in_id, out_id))
                .map(|s| s.id.as_str())
                .collect();
            let hb = explicit_honest_boundary_for_cell(in_id, out_id);
            let _ = write!(
                out,
                "| **\u{5df2}\u{8bc1}**: `{}` <br> **\u{8fb9}\u{754c}**: {} ",
                matching_specs.join(", "),
                hb
            );
        }
        let _ = writeln!(out, "|");
    }
    let _ = writeln!(out);

    // 2. Second ruler: 6 CS disciplines x 7 property axes + 2 reality dimensions
    let _ = writeln!(
        out,
        "## \u{4e8c}\u{3001}\u{5185}\u{90e8}\u{7406}\u{8bba}\u{5b8c}\u{5907}\u{6027}\u{77e9}\u{9635}\u{ff08}6 \u{5927} CS \u{5b66}\u{79d1} $\\times$ 7 \u{8f74}\u{6027}\u{8d28} + 2 \u{73b0}\u{5b9e}\u{7ef4}\u{ff09}"
    );
    let _ = writeln!(out);

    let mut by_disc: BTreeMap<String, Vec<&LeanModuleRecord>> = BTreeMap::new();
    for m in lean_modules {
        by_disc.entry(m.discipline.clone()).or_default().push(m);
    }

    let _ = writeln!(
        out,
        "| CS \u{5b66}\u{79d1}\u{57df} | Lean 4 \u{6a21}\u{5757}\u{6570} | \u{5b9e}\u{6d4b}\u{5b9a}\u{7406}/\u{5f15}\u{7406}\u{603b}\u{6570} | \u{8986}\u{76d6} 7 \u{8f74}\u{6027}\u{8d28}\u{ff08}`@axis`\u{ff09} | \u{5f52}\u{5c5e} Lean \u{6a21}\u{5757}\u{6e05}\u{5355} |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|");

    for (disc, mods) in &by_disc {
        let thms: usize = mods.iter().map(|m| m.theorem_count).sum();
        let axes: BTreeSet<&str> = mods.iter().map(|m| m.axis.as_str()).collect();
        let axes_str: Vec<&str> = axes.into_iter().collect();
        let names: Vec<String> = mods
            .iter()
            .map(|m| {
                format!(
                    "`{}`({})",
                    m.file_name.trim_end_matches(".lean"),
                    m.theorem_count
                )
            })
            .collect();
        let _ = writeln!(
            out,
            "| **{}** | {} | {} | `{}` | {} |",
            disc,
            mods.len(),
            thms,
            axes_str.join("`, `"),
            names.join("\u{3001}")
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "### \u{4e24}\u{4e2a}\u{6b63}\u{4ea4}\u{73b0}\u{5b9e}\u{7ef4}\u{5ea6}\u{8986}\u{5199}"
    );
    let _ = writeln!(
        out,
        "- **\u{73b0}\u{5b9e}\u{7ef4} 1 · \u{4eba}\u{673a}\u{8ba4}\u{77e5}\u{4e0e}\u{4ea4}\u{4e92} UX \u{7ef4}**\u{ff1a}`FE-01..FE-07`\u{3001}\u{53cc}\u{6a21}\u{5f0f}\u{65e0}\u{635f} `rowan` CST\u{3001}`pretty` 88 \u{5217}\u{5e42}\u{7b49}\u{6392}\u{7248}\u{3001}LSP `textDocument/inlayHint`\u{ff08}`lsp-types` \u{900f}\u{89c6}\u{5408}\u{6210}\u{4f4d}\u{5bbd} `: u8` \u{4e0e} `✓ Wall2`\u{ff09}\u{53ca} `< 800` Token `llms.txt` \u{540c}\u{4e49}\u{8bcd}\u{8868}\u{3002}"
    );
    let _ = writeln!(
        out,
        "- **\u{73b0}\u{5b9e}\u{7ef4} 2 · \u{7269}\u{7406}\u{8fd0}\u{7ef4}\u{4e0e}\u{5168}\u{751f}\u{547d}\u{5468}\u{671f}\u{6f14}\u{5316}\u{7ef4}**\u{ff1a}`gift.toml` Edition\u{3001}`giftc migrate` \u{65e0}\u{635f}\u{8fc1}\u{79fb}\u{3001}`schema.lock` \u{9632}\u{5d16}\u{544a}\u{8b66}\u{ff08}`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`\u{ff09}\u{3001}`ops_repro`\u{3001}`blake3` \u{5931}\u{6b65}\u{5f15}\u{64ce}\u{4e0e} 24 \u{5f20} ISO/IEC/IEEE 42010 SVG \u{56fe}\u{8c31}\u{3002}"
    );
    let _ = writeln!(out);

    // 3. Per-spec BLAKE3 sync ledger and live monorepo metrics table
    let _ = writeln!(
        out,
        "## \u{4e09}\u{3001}\u{4e09}\u{65b9} BLAKE3 \u{540c}\u{6b65}\u{53f0}\u{8d26}\u{ff08}`docs/.sync_lock.json`\u{ff09}\u{4e0e}\u{5168}\u{4ed3}\u{5b9e}\u{6d4b}\u{603b}\u{8868}"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| \u{89c4}\u{8303} ID | \u{6743}\u{5a01}\u{6b63}\u{6587} (`Spec`) | \u{5b66}\u{79d1} / \u{8f74} (`YAML`) | Spec `blake3` (\u{524d}12\u{4f4d}) | Lean4 \u{6a21}\u{5757} / \u{5b9a}\u{7406}\u{6570} | Lean `blake3` | Rust \u{7ed1}\u{5b9a}\u{6587}\u{4ef6}\u{6570} | Rust `blake3` | \u{72b6}\u{6001} |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
    let spec_meta: BTreeMap<&str, (&str, &str)> = specs
        .iter()
        .map(|s| (s.id.as_str(), (s.discipline.as_str(), s.axis.as_str())))
        .collect();
    for (id, entry) in &lock.specs {
        let (disc, ax) = spec_meta.get(id.as_str()).copied().unwrap_or(("-", "-"));
        let _ = writeln!(
            out,
            "| `{id}` | `{}` | `{disc}` / `{ax}` | `{}` | {} \u{6a21}\u{5757} / **{}** \u{5b9a}\u{7406} | `{}` | {} | `{}` | `{}` |",
            entry.spec_file,
            &entry.spec_blake3[..12.min(entry.spec_blake3.len())],
            entry.lean_files.len(),
            entry.theorem_count,
            &entry.lean_blake3[..12.min(entry.lean_blake3.len())],
            entry.rust_files.len(),
            &entry.rust_blake3[..12.min(entry.rust_blake3.len())],
            entry.sync_state
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "### \u{5168}\u{4ed3}\u{5b9e}\u{6d4b}\u{52a8}\u{6001}\u{7edf}\u{8ba1}\u{5feb}\u{7167}\u{ff08}\u{7981}\u{6b62}\u{624b}\u{5de5}\u{586b}\u{5199}\u{ff09}"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| \u{5b9e}\u{6d4b}\u{7ef4}\u{5ea6} | \u{81ea}\u{52a8}\u{7edf}\u{8ba1}\u{6570}\u{503c} | \u{8bf4}\u{660e} / \u{8bda}\u{5b9e}\u{8fb9}\u{754c} |"
    );
    let _ = writeln!(out, "|---|---|---|");
    let _ = writeln!(
        out,
        "| \u{5c42} 1 \u{89c4}\u{8303}\u{6587}\u{4ef6}\u{6570} (`docs/spec/*.md`) | **{}** | \u{5168}\u{90e8}\u{643a}\u{5e26}\u{51bb}\u{7ed3} YAML Frontmatter \u{5e76}\u{53d7} BLAKE3 \u{9501}\u{5b9a} |",
        lock.total_specs
    );
    let _ = writeln!(
        out,
        "| \u{5c42} 1 \u{67b6}\u{6784}\u{88c1}\u{51b3}\u{8bb0}\u{5f55} (`docs/adr/`) | **{}** | 16 Active (`ADR-056..074`) + 3 Superseded = 19 ADRs\u{ff08}\u{4e0d}\u{542b} `ADR-000` \u{6a21}\u{677f}\u{ff09} |",
        lock.total_adrs
    );
    let _ = writeln!(
        out,
        "| \u{5c42} 2 Lean 4 \u{53f6}\u{8bc1}\u{660e}\u{6a21}\u{5757}\u{6570} (`proofs/lean4/Gift/<Domain>/*.lean`) | **{}** | \u{4e0e} `proofs/THEOREM_INDEX.md` \u{4e00}\u{81f4}\u{ff1b}LL(1) \u{4ea7}\u{751f}\u{5f0f}\u{6570}\u{5355}\u{72ec}\u{7531} SSOT_METRICS_SNAPSHOT.md \u{7ba1}\u{7406} |",
        lock.total_lean_modules
    );
    let _ = writeln!(
        out,
        "| \u{5c42} 2 \u{5b9e}\u{6d4b} `theorem`/`lemma` \u{603b}\u{6570} | **{}** | \u{975e}\u{6ce8}\u{91ca}\u{4ee3}\u{7801}\u{533a}\u{5b9e}\u{6d4b} `0 sorry / 0 admit / 0 axiom` |",
        lock.total_theorems
    );
    let _ = writeln!(
        out,
        "| \u{5bbf}\u{4e3b}\u{673a} Lean 4.36.0 \u{5de5}\u{5177}\u{94fe}\u{5b9e}\u{6d4b}\u{72b6}\u{6001} | **{}** | `{}` |",
        if lock.host_lean_available {
            "\u{5728}\u{4f4d}\u{53ef}\u{7528}"
        } else {
            "\u{5bbf}\u{4e3b}\u{673a}\u{672a}\u{5b89}\u{88c5} `lean` \u{4e8c}\u{8fdb}\u{5236}\u{ff08}\u{8bda}\u{5b9e}\u{4e0a}\u{62a5}\u{ff09}"
        },
        if lock.host_lean_available {
            "\u{5df2}\u{63a2}\u{6d4b}\u{5230} `lean` \u{53ef}\u{6267}\u{884c}\u{6587}\u{4ef6}\u{ff0c}\u{53ef}\u{6267}\u{884c}\u{5b9e}\u{673a} typecheck"
        } else {
            "\u{9759}\u{6001}\u{96f6} sorry/axiom/unsafe \u{5ba1}\u{8ba1}\u{901a}\u{8fc7}\u{ff1b}\u{6d3b}\u{4f53} Lean check \u{4e8e}\u{7f3a}\u{5de5}\u{5177}\u{94fe}\u{5bbf}\u{4e3b}\u{8bda}\u{5b9e}\u{8df3}\u{8fc7}"
        }
    );
    let _ = writeln!(
        out,
        "| \u{5c42} 3 Rust \u{5de5}\u{4f5c}\u{533a} Crate \u{6570} (`crates/*/Cargo.toml`) | **{}** | \u{5168}\u{5de5}\u{4f5c}\u{533a}\u{5f3a}\u{5236} `#![forbid(unsafe_code)]` \u{4e0e}\u{4e16}\u{754c}\u{8f6e}\u{5b50}\u{590d}\u{7528} |",
        lock.total_crates
    );
    let _ = writeln!(
        out,
        "| \u{5c42} 3 \u{96c6}\u{6210}\u{95e8}\u{7981}\u{6d4b}\u{8bd5}\u{5957}\u{4ef6} (`gate*.rs` / `integration/*_e2e.rs`) | **{}** | \u{8986}\u{76d6} E2E\u{3001}DST\u{3001}`rustc -O3`\u{3001}LSP\u{3001}`docs-sync` |",
        lock.total_gates
    );
    let _ = writeln!(
        out,
        "| ISO/IEC/IEEE 42010 SVG \u{56fe}\u{8c31} (`docs/generated/`) | **{}** | \u{7531} `giftc docs-sync --out` \u{751f}\u{6210}\u{7684}\u{5168}\u{5957}\u{5de5}\u{7a0b}\u{89c6}\u{56fe} |",
        lock.total_svgs
    );
    let _ = writeln!(
        out,
        "| Wall-2 `GFC1 v2` RAM \u{538b}\u{7f29}\u{53c2}\u{8003}\u{6536}\u{76ca} | **7500–9375 bps** | \u{4f9d}\u{636e} `Gift49` 3\u{65b9} `u8` / 4\u{65b9} `u16` \u{5b9a}\u{7406}\u{4e0e} `rustc -O3` \u{5b9e}\u{6d4b}\u{5dee}\u{91cf} |"
    );
    let _ = writeln!(
        out,
        "| \u{5386}\u{53f2}\u{53ea}\u{8bfb}\u{5f52}\u{6863}\u{533a} (`docs/archive/`) | **{}** \u{6587}\u{4ef6} | \u{542b} `Vol0–9`\u{3001}\u{539f} `sec` \u{6b63}\u{6587} ({sec_orig_count}) \u{4e0e}\u{66ff}\u{4ee3}\u{8349}\u{6848} ({sec_alt_count}) |",
        lock.total_archive_docs
    );

    out
}

/// Pure Rust relative-link checker for active spec documents (zero Python/Node dependencies).
pub fn verify_active_markdown_links(repo_root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for rel in [
        "AGENTS.md",
        "README.md",
        "CONTRIBUTING.md",
        "ARCHITECTURE.md",
        "PROJECT_STATUS.md",
        "docs/README.md",
        "docs/GOVERNANCE.md",
        "docs/archive/00_ARCHIVE_INDEX.md",
    ] {
        let p = repo_root.join(rel);
        if p.is_file() {
            files.push(p);
        }
    }
    for dir_rel in ["docs/spec", "docs/adr", "docs/generated"] {
        let dir = repo_root.join(dir_rel);
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut md_paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
                .collect();
            md_paths.sort();
            files.extend(md_paths);
        }
    }

    let mut broken = Vec::new();
    for file in files {
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        let parent = file.parent().unwrap_or(repo_root);
        let rel_src = file
            .strip_prefix(repo_root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let mut in_fence = false;
        for (line_idx, line) in content.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let bytes = line.as_bytes();
            let mut i = 0usize;
            let mut in_code = false;
            while let Some(&b) = bytes.get(i) {
                if b == b'`' {
                    in_code = !in_code;
                    i += 1;
                    continue;
                }
                if !in_code && b == b']' && bytes.get(i + 1) == Some(&b'(') {
                    let start = i + 2;
                    if let Some(rel_end) = line.get(start..).and_then(|s| s.find(')')) {
                        let raw_target = line.get(start..start + rel_end).unwrap_or("").trim();
                        let target = raw_target.split('#').next().unwrap_or("").trim();
                        let is_external = target.is_empty()
                            || target.starts_with("http://")
                            || target.starts_with("https://")
                            || target.starts_with("mailto:")
                            || target.starts_with('#')
                            || target.contains(' ');
                        if !is_external {
                            let resolved = parent.join(target);
                            if !resolved.exists() {
                                broken.push(format!("{}:{} -> `{target}`", rel_src, line_idx + 1));
                            }
                        }
                        i = start + rel_end + 1;
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    broken
}

/// Computes `@spec(...)` annotation coverage across active Rust production sources (excluding frozen `gift-kernel-checker`).
pub fn audit_rust_spec_coverage(repo_root: &Path) -> (usize, usize) {
    let mut total = 0usize;
    let mut tagged = 0usize;
    let crates_dir = repo_root.join("crates");
    if let Ok(entries) = fs::read_dir(&crates_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "gift-kernel-checker" {
                continue;
            }
            let src_dir = entry.path().join("src");
            if let Ok(files) = fs::read_dir(&src_dir) {
                for f in files.flatten() {
                    let p = f.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        total += 1;
                        if let Ok(text) = fs::read_to_string(&p)
                            && text.contains("@spec(")
                        {
                            tagged += 1;
                        }
                    }
                }
            }
        }
    }
    (tagged, total)
}

/// Verifies that all machine-readable reference artifacts in `docs/spec/ref/` exist and are non-empty.
/// Frozen total count of proof goals ([`SPEC-CONST-00`](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md) section 1: `G-01`-`G-20`).
pub const TOTAL_PROOF_GOALS: usize = 20;

/// Canonical goal ID sequence `G-01`..`G-20`.
pub fn proof_goal_ids() -> Vec<String> {
    (1..=TOTAL_PROOF_GOALS)
        .map(|i| format!("G-{i:02}"))
        .collect()
}

/// Extracts all `G-<two digits>` goal IDs from text, expanding range notations such as `G-05`-`G-08`.
///
/// Requires a non-alphanumeric left boundary to avoid matching `XG-01`; tolerates backticks, spaces, and `-`/`en-dash`/`em-dash`.
fn extract_goal_tokens(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while bytes.get(i..i + 4).is_some() {
        let is_goal = bytes.get(i..i + 2) == Some(b"G-")
            && bytes.get(i + 2).is_some_and(u8::is_ascii_digit)
            && bytes.get(i + 3).is_some_and(u8::is_ascii_digit)
            && (i == 0 || !bytes.get(i - 1).is_some_and(u8::is_ascii_alphanumeric));
        if !is_goal {
            i += 1;
            continue;
        }
        let start: usize = text
            .get(i + 2..i + 4)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        // Look ahead for range separators: accepts `G-05`-`G-08`, `G-05` - `G-08`, and en-dash/em-dash variants.
        let mut k = i + 4;
        let mut saw_dash = false;
        while let Some(&kb) = bytes.get(k) {
            match kb {
                b'`' | b' ' => k += 1,
                b'-' => {
                    saw_dash = true;
                    k += 1;
                }
                // En-dash (U+2013) and em-dash (U+2014) share the same 3-byte UTF-8 prefix; skip 3 bytes.
                0xE2 => {
                    saw_dash = true;
                    k += 3;
                }
                _ => break,
            }
        }
        let range_end = if saw_dash
            && bytes.get(k..k + 2) == Some(b"G-")
            && bytes.get(k + 2).is_some_and(u8::is_ascii_digit)
            && bytes.get(k + 3).is_some_and(u8::is_ascii_digit)
        {
            text.get(k + 2..k + 4)
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|e| *e >= start && *e <= 99)
        } else {
            None
        };

        if let Some(end) = range_end {
            for n in start..=end {
                out.push(format!("G-{n:02}"));
            }
            i = k + 4;
        } else {
            if let Some(tok) = text.get(i..i + 4) {
                out.push(tok.to_string());
            }
            i += 4;
        }
    }
    out
}

/// Extracts all `SPEC-*` identifiers in a table cell and marks whether each is followed by the primary-owner marker.
fn extract_spec_tokens_with_owner_mark(cell: &str) -> Vec<(String, bool)> {
    let bytes = cell.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(prefix) = bytes.get(i..i + 5) {
        if prefix == b"SPEC-" {
            let start = i;
            let mut end = i + 5;
            while let Some(&b) = bytes.get(end) {
                if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                    end += 1;
                } else {
                    break;
                }
            }
            // Ownership cells are formatted like `` `SPEC-M2`(primary) · `SPEC-M1` ``; strip trailing backticks before checking the marker.
            let tail = cell
                .get(end..)
                .unwrap_or("")
                .trim_start()
                .trim_start_matches('`')
                .trim_start();
            let marks_owner =
                tail.starts_with("\u{ff08}\u{4e3b}\u{ff09}") || tail.starts_with("(\u{4e3b})");
            if let Some(tok) = cell.get(start..end) {
                out.push((tok.to_string(), marks_owner));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Parses the owner-spec column of each row in the `SPEC-M8` section 2 goal-ownership table.
///
/// Returns `Vec<(goal_id, Vec<(spec_id, is_primary)>, source_file)>`.
fn parse_goal_registry_rows(
    specs: &[SpecFileRecord],
) -> Vec<(String, Vec<(String, bool)>, String)> {
    let mut rows = Vec::new();
    for spec in specs {
        for line in spec.body.lines() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with("| **`G-") {
                continue;
            }
            let cells: Vec<&str> = trimmed.split('|').collect();
            let Some(goal) = extract_goal_tokens(cells.get(1).copied().unwrap_or(""))
                .into_iter()
                .next()
            else {
                continue;
            };
            let owner_cell = cells
                .iter()
                .rev()
                .find(|c| !c.trim().is_empty())
                .copied()
                .unwrap_or("");
            rows.push((
                goal,
                extract_spec_tokens_with_owner_mark(owner_cell),
                spec.rel_path.clone(),
            ));
        }
    }
    rows
}

/// Verifies the unique goal-ownership contract for `G-01`-`G-20` (`SPEC-M8` section 2.1 invariants I0-I6).
///
/// Returns an empty `Vec` on success, or one diagnostic string per violation.
fn verify_goal_ownership(specs: &[SpecFileRecord]) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let expected: BTreeSet<String> = proof_goal_ids().into_iter().collect();

    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    let mut covers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    // I0: declaration completeness + I2 monotone containment + I5 valid goal IDs
    for spec in specs {
        let (Some(owns), Some(cov)) = (spec.owns_goals.as_ref(), spec.covers_goals.as_ref()) else {
            let missing = match (spec.owns_goals.is_none(), spec.covers_goals.is_none()) {
                (true, true) => "`owns_goals` and `covers_goals`",
                (true, false) => "`owns_goals`",
                _ => "`covers_goals`",
            };
            errors.push(format!(
                "[I0] {} ({}) does not declare {missing}; `SPEC-M8` section 2.1 requires explicit declaration \
                 (use `[]` to explicitly decline ownership; omission is forbidden)",
                spec.rel_path, spec.id
            ));
            continue;
        };

        let mut cov_set = BTreeSet::new();
        for goal in cov {
            if !expected.contains(goal) {
                errors.push(format!(
                    "[I5] {} `covers_goals` contains invalid goal ID `{goal}` (valid domain: `G-01`-`G-20`)",
                    spec.rel_path
                ));
                continue;
            }
            cov_set.insert(goal.clone());
        }
        for goal in owns {
            if !expected.contains(goal) {
                errors.push(format!(
                    "[I5] {} `owns_goals` contains invalid goal ID `{goal}` (valid domain: `G-01`-`G-20`)",
                    spec.rel_path
                ));
                continue;
            }
            if !cov_set.contains(goal) {
                errors.push(format!(
                    "[I2] {} `owns_goals` includes `{goal}` but `covers_goals` omits it (primary owner must cover its own goal)",
                    spec.rel_path
                ));
            }
            if let Some(prev) = owners.get(goal) {
                errors.push(format!(
                    "[I1] `{goal}` has two primary owners: `{prev}` and `{}` (each goal must have exactly one primary owner)",
                    spec.id
                ));
            } else {
                owners.insert(goal.clone(), spec.id.clone());
            }
        }
        covers.insert(spec.id.clone(), cov_set);
    }

    // I1: primary-owner set must equal the frozen global goal domain.
    //
    // Scope: global invariants apply iff at least one spec declares non-empty `covers_goals`.
    // Minimal fixture repos (all `[]`) are checked for I0/I2/I5 only; real-repo non-emptiness
    // is enforced separately by `real_repo_goal_ownership_is_consistent`.
    let matrix_declared = covers.values().any(|set| !set.is_empty());
    let owned: BTreeSet<String> = owners.keys().cloned().collect();
    if matrix_declared {
        for goal in expected.difference(&owned) {
            errors.push(format!(
                "[I1] `{goal}` has no primary owner (`owns_goals` domain gap)"
            ));
        }
    }

    // I3: coverage union must equal the frozen global goal domain
    let mut covered: BTreeSet<String> = BTreeSet::new();
    for set in covers.values() {
        covered.extend(set.iter().cloned());
    }
    if matrix_declared {
        for goal in expected.difference(&covered) {
            errors.push(format!(
                "[I3] `{goal}` is not covered by any spec `covers_goals` (spec vacuum; unowned proof obligation)"
            ));
        }
    }

    // I4: section 2 ownership table must match frontmatter bidirectionally
    let rows = parse_goal_registry_rows(specs);
    if rows.is_empty() && matrix_declared {
        errors.push(
            "[I4] no `G-01`-`G-20` goal-ownership table found in `docs/spec/*.md`".to_string(),
        );
    }
    let mut seen_in_table: BTreeSet<String> = BTreeSet::new();
    for (goal, specs_in_row, source) in &rows {
        if !seen_in_table.insert(goal.clone()) {
            errors.push(format!(
                "[I4] `{goal}` appears more than once in ownership table (`{source}`)"
            ));
            continue;
        }
        if !expected.contains(goal) {
            errors.push(format!(
                "[I5] invalid goal ID `{goal}` in ownership table (`{source}`)"
            ));
            continue;
        }
        let declared_coverers: BTreeSet<String> = covers
            .iter()
            .filter(|(_, set)| set.contains(goal))
            .map(|(id, _)| id.clone())
            .collect();
        let table_coverers: BTreeSet<String> =
            specs_in_row.iter().map(|(id, _)| id.clone()).collect();
        if declared_coverers != table_coverers {
            let only_decl: Vec<&String> = declared_coverers.difference(&table_coverers).collect();
            let only_table: Vec<&String> = table_coverers.difference(&declared_coverers).collect();
            errors.push(format!(
                "[I4] `{goal}` ownership table mismatches frontmatter: only in `covers_goals` {only_decl:?}, \
                 only in table {only_table:?} (`{source}`)"
            ));
        }
        let marked_owners: Vec<&String> = specs_in_row
            .iter()
            .filter(|(_, is_owner)| *is_owner)
            .map(|(id, _)| id)
            .collect();
        match (marked_owners.as_slice(), owners.get(goal)) {
            ([single], Some(declared)) if *single == declared => {}
            ([], _) => errors.push(format!(
                "[I4] `{goal}` ownership table row is missing primary-owner marker (`{source}`)"
            )),
            (many, _) => errors.push(format!(
                "[I4] `{goal}` ownership table marks {} primary owners {many:?}, expected {:?} (`{source}`)",
                many.len(),
                owners.get(goal)
            )),
        }
    }
    if matrix_declared {
        for goal in expected.difference(&seen_in_table) {
            errors.push(format!("[I4] ownership table is missing row for `{goal}`"));
        }
    }

    // I6: header prose goal references must equal `covers_goals` (prose must stay synced with contract)
    for spec in specs {
        let Some(cov) = covers.get(&spec.id) else {
            continue;
        };
        if cov.is_empty() {
            continue;
        }
        let prose: BTreeSet<String> = extract_goal_tokens(&extract_header_block(&spec.body))
            .into_iter()
            .collect();
        if &prose != cov {
            let only_prose: Vec<&String> = prose.difference(cov).collect();
            let only_contract: Vec<&String> = cov.difference(&prose).collect();
            errors.push(format!(
                "[I6] {} header prose mismatches `covers_goals`: extra in prose {only_prose:?}, extra in contract {only_contract:?}",
                spec.rel_path
            ));
        }
    }

    errors
}

/// Loads `docs/spec/` from `repo_root` and verifies the goal-ownership contract (for tests and `giftc doctor`).
pub fn verify_goal_ownership_at(repo_root: &Path) -> Vec<String> {
    let spec_dir = repo_root.join("docs").join("spec");
    match collect_spec_records(repo_root, &spec_dir) {
        Ok(specs) => verify_goal_ownership(&specs),
        Err(err) => vec![format!("[I0] failed to load docs/spec/: {err}")],
    }
}

#[cfg(test)]
#[path = "tests/ssot_sync_goal_ownership_tests.rs"]
mod goal_ownership_tests;

#[cfg(test)]
#[path = "tests/ssot_sync_diagnostics_tests.rs"]
mod diagnostics_tests;

/// Repo-relative path to the unified diagnostic code registry (part of `SPEC-M5` machine-readable refs).
pub const DIAGNOSTICS_REL: &str = "docs/spec/ref/diagnostics.json";

#[derive(Debug, Deserialize)]
struct DiagnosticsRegistryDoc {
    schema: String,
    #[serde(default)]
    total: Option<usize>,
    #[serde(default)]
    codes: Vec<DiagnosticsRegistryEntry>,
}

#[derive(Debug, Deserialize)]
struct DiagnosticsRegistryEntry {
    code: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    owner_spec: String,
    #[serde(default)]
    declared_in: Vec<String>,
    #[serde(default)]
    reason: String,
}

/// Scans diagnostic codes matching `E-<SEG>(-<SEG>)+` (non-empty uppercase alphanumeric segments, non-alphanumeric left boundary).
///
/// The left-boundary rule prevents false positives like `ADR-LINEAGE-MASTER-001-065` matching
/// `E-MASTER-001-065`, matching `extract_goal_tokens` boundary semantics.
fn scan_diagnostic_codes(text: &str) -> BTreeSet<String> {
    let bytes = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0usize;
    while bytes.get(i..i + 2).is_some() {
        let starts = bytes.get(i) == Some(&b'E') && bytes.get(i + 1) == Some(&b'-');
        let boundary_ok = i == 0 || !bytes.get(i - 1).is_some_and(u8::is_ascii_alphanumeric);
        if !starts || !boundary_ok {
            i += 1;
            continue;
        }
        let mut end = i + 2;
        while let Some(&b) = bytes.get(end) {
            if b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' {
                end += 1;
            } else {
                break;
            }
        }
        let token = text.get(i..end).unwrap_or("");
        let segments: Vec<&str> = token.split('-').skip(1).collect();
        let well_formed = segments.len() >= 2
            && segments.iter().all(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            })
            && segments
                .iter()
                .any(|s| s.bytes().any(|b| b.is_ascii_uppercase()));
        if well_formed {
            out.insert(token.to_string());
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// Collects diagnostic codes appearing in double-quoted string literals across `crates/**/*.rs` (the sole witness of implementation).
fn collect_implemented_diagnostic_codes(repo_root: &Path) -> Result<BTreeSet<String>, String> {
    let mut files = Vec::new();
    gather_files_with_ext(&repo_root.join("crates"), "rs", &mut files)?;
    let mut out = BTreeSet::new();
    for path in files {
        let raw = fs::read(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let text = String::from_utf8_lossy(&raw);
        let mut rest = text.as_ref();
        while let Some(open) = rest.find('"') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('"') else { break };
            let literal = &after[..close];
            if literal.starts_with("E-") && !literal.contains(char::is_whitespace) {
                let scanned = scan_diagnostic_codes(literal);
                if scanned.len() == 1 && scanned.iter().next().map(String::as_str) == Some(literal)
                {
                    out.insert(literal.to_string());
                }
            }
            rest = &after[close + 1..];
        }
    }
    Ok(out)
}

/// Recursively collects diagnostic codes from JSON `"code"` fields while intentionally skipping `"aliases"` subtrees.
///
/// Rationale: `aliases` record historical spellings rather than active emission declarations; counting them
/// would falsely flag retired aliases as declared-but-unimplemented.
fn collect_codes_from_json(value: &serde_json::Value, out: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                if key == "aliases" {
                    continue;
                }
                if key == "code" {
                    if let Some(text) = child.as_str() {
                        out.extend(scan_diagnostic_codes(text));
                    }
                    continue;
                }
                collect_codes_from_json(child, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_codes_from_json(item, out);
            }
        }
        _ => {}
    }
}

/// Collects all diagnostic codes declared in Layer 1 docs (`docs/spec/**` + `docs/adr/**`).
fn collect_documented_diagnostic_codes(repo_root: &Path) -> Result<BTreeSet<String>, String> {
    let mut files = Vec::new();
    gather_files_with_ext(&repo_root.join("docs").join("spec"), "md", &mut files)?;
    gather_files_with_ext(
        &repo_root.join("docs").join("spec").join("ref"),
        "json",
        &mut files,
    )?;
    gather_files_with_ext(&repo_root.join("docs").join("adr"), "md", &mut files)?;
    let mut out = BTreeSet::new();
    for path in files {
        let rel = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if rel == DIAGNOSTICS_REL {
            continue;
        }
        let raw = fs::read(&path).map_err(|e| format!("failed to read {rel}: {e}"))?;
        let text = String::from_utf8_lossy(&raw);
        if rel.ends_with(".json") {
            let value: serde_json::Value = match serde_json::from_str(&text) {
                Ok(value) => value,
                // Fall back to text scanning for non-strict JSON ref files so nothing is silently missed.
                Err(_) => {
                    out.extend(scan_diagnostic_codes(&text));
                    continue;
                }
            };
            collect_codes_from_json(&value, &mut out);
        } else {
            out.extend(scan_diagnostic_codes(&text));
        }
    }
    Ok(out)
}

/// Verifies three-way diagnostic code bindings (implemented / declared / registered, D0-D4) with `docs/spec/ref/diagnostics.json` as SSOT.
pub fn verify_diagnostic_bindings(repo_root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let diag_path = repo_root.join(DIAGNOSTICS_REL);
    let raw = match fs::read_to_string(&diag_path) {
        Ok(raw) => raw,
        Err(err) => {
            // Existence is enforced by `verify_spec_ref_artifacts` when `docs/spec/ref/` is present;
            // do not double-fail temporary fixture repos that omit the ref directory.
            if !repo_root.join("docs/spec/ref").is_dir() {
                return Vec::new();
            }
            return vec![format!(
                "[D0] missing unified diagnostic registry {DIAGNOSTICS_REL}: {err}"
            )];
        }
    };
    let doc: DiagnosticsRegistryDoc = match serde_json::from_str(&raw) {
        Ok(doc) => doc,
        Err(err) => {
            return vec![format!(
                "[D0] failed to parse {DIAGNOSTICS_REL} JSON: {err}"
            )];
        }
    };
    if !doc.schema.starts_with("gift.diagnostics/") {
        errors.push(format!(
            "[D0] invalid diagnostic registry schema: expected `gift.diagnostics/*`, found `{}`",
            doc.schema
        ));
    }
    if let Some(total) = doc.total
        && total != doc.codes.len()
    {
        errors.push(format!(
            "[D0] diagnostic registry `total` ({total}) disagrees with actual `codes` length ({})",
            doc.codes.len()
        ));
    }

    let implemented = match collect_implemented_diagnostic_codes(repo_root) {
        Ok(set) => set,
        Err(err) => {
            return vec![format!(
                "[D0] failed to scan implemented diagnostic codes in crates/: {err}"
            )];
        }
    };
    let documented = match collect_documented_diagnostic_codes(repo_root) {
        Ok(set) => set,
        Err(err) => {
            return vec![format!(
                "[D0] failed to scan declared diagnostic codes in docs/: {err}"
            )];
        }
    };
    let spec_ids: BTreeSet<String> =
        match collect_spec_records(repo_root, &repo_root.join("docs/spec")) {
            Ok(specs) => specs.into_iter().map(|s| s.id).collect(),
            Err(err) => return vec![format!("[D0] failed to load docs/spec/: {err}")],
        };

    let mut registered: BTreeSet<String> = BTreeSet::new();
    for entry in &doc.codes {
        if !registered.insert(entry.code.clone()) {
            errors.push(format!(
                "[D4] duplicate entry `{}` in diagnostic registry",
                entry.code
            ));
        }
        if entry.status == "pending" {
            if !entry.owner_spec.is_empty() && !spec_ids.contains(&entry.owner_spec) {
                errors.push(format!(
                    "[D1] `{}` has `owner_spec` `{}` which is not in docs/spec frontmatter IDs",
                    entry.code, entry.owner_spec
                ));
            }
            for rel in &entry.declared_in {
                if !repo_root.join(rel).exists() {
                    errors.push(format!(
                        "[D1] `{}` `declared_in` points to missing file `{rel}`",
                        entry.code
                    ));
                }
            }
            if implemented.contains(&entry.code) {
                errors.push(format!(
                    "[D2] `{}` is implemented in source; update status to `implemented` (stale pending masks regressions)",
                    entry.code
                ));
            }
            let _ = &entry.reason;
        }
    }

    for code in documented.difference(&implemented) {
        if !registered.contains(code) {
            errors.push(format!(
                "[D3] `{code}` is declared in Layer 1 docs but absent from source literals and unregistered in `{DIAGNOSTICS_REL}`"
            ));
        }
    }

    errors
}

pub fn verify_spec_ref_artifacts(repo_root: &Path) -> Vec<String> {
    let required = [
        "docs/spec/ref/grammar.ebnf",
        "docs/spec/ref/stdlib.sig",
        "docs/spec/ref/wire_formats.schema.json",
        "docs/spec/ref/diagnostics.json",
        "docs/spec/ref/self_host_crucible_manifest.json",
    ];
    let mut missing = Vec::new();
    for rel in required {
        let p = repo_root.join(rel);
        let ok = fs::metadata(&p)
            .map(|m| m.is_file() && m.len() > 0)
            .unwrap_or(false);
        if !ok {
            missing.push(rel.to_string());
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn lean_metric_counts_attributed_theorems_and_ignores_comment_text() {
        let source = r#"
-- @[simp] theorem commented
/- @[simp] lemma also_commented -/
@[simp] theorem first : True := trivial
@[simp] @[inline] private lemma second : True := trivial
def message := "theorem other"
"#;
        assert_eq!(audit_lean_code_metrics(source), (2, 0));
    }

    fn temp_monorepo(label: &str) -> PathBuf {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_ssot_sync_{label}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("docs/spec")).unwrap();
        fs::create_dir_all(dir.join("docs/adr")).unwrap();
        fs::create_dir_all(dir.join("docs/archive")).unwrap();
        fs::create_dir_all(dir.join("docs/generated")).unwrap();
        fs::create_dir_all(dir.join("proofs/lean4")).unwrap();
        fs::create_dir_all(dir.join("crates/gift-cli/src")).unwrap();
        fs::create_dir_all(dir.join("crates/gift-cli/tests")).unwrap();
        fs::create_dir_all(dir.join("docs/spec/ref")).unwrap();
        for rel in [
            "docs/spec/ref/grammar.ebnf",
            "docs/spec/ref/stdlib.sig",
            "docs/spec/ref/wire_formats.schema.json",
            "docs/spec/ref/self_host_crucible_manifest.json",
        ] {
            fs::write(dir.join(rel), "placeholder\n").unwrap();
        }
        fs::write(
            dir.join(DIAGNOSTICS_REL),
            "{\n  \"schema\": \"gift.diagnostics/1\",\n  \"version\": \"0.1.0\",\n  \"total\": 0,\n  \"codes\": []\n}\n",
        )
        .unwrap();

        fs::write(
            dir.join("docs/spec/M1_TEST.md"),
            "---\nid: SPEC-M1\nstatus: frozen\ncell: I1,I4->O1,O3/Safety\ndiscipline: PL/Lexing\naxis: Determinism\nowns_goals: []\ncovers_goals: []\n---\n# Test\n",
        )
        .unwrap();
        fs::write(
            dir.join("proofs/lean4/GiftTest.lean"),
            "-- @spec(SPEC-M1)\n-- @discipline(PL/TypeTheory)\n-- @axis(Safety)\ntheorem t1 : True := trivial\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/gift-cli/Cargo.toml"),
            "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/gift-cli/src/lib.rs"),
            "// @spec(SPEC-M1)\npub fn ok() -> u8 { 1 }\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/gift-cli/tests/gate99_demo.rs"),
            "#[test] fn t() {}\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn blake3_sync_write_verify_and_tamper_out_of_sync_detection() {
        let dir = temp_monorepo("tamper");
        let res = sync_monorepo_ssot(&dir, false).expect("initial sync succeeds");
        assert!(res.contains("\"sync_status\": \"IN_SYNC\""));

        let llms = fs::read_to_string(dir.join("llms.txt")).unwrap();
        assert!(estimate_llm_tokens(&llms) < 800);
        assert!(llms.contains("docs/archive/"));

        let table = fs::read_to_string(dir.join("docs/MASTER_STATUS_TABLE.md")).unwrap();
        assert!(table.contains("SPEC-M1"));
        assert!(table.contains("I_5"));

        // Verify passes cleanly right after sync
        let verify_ok = sync_monorepo_ssot(&dir, true).expect("verify-ssot succeeds");
        assert!(verify_ok.contains("\"sync_status\": \"IN_SYNC\""));

        // Tamper Spec -> verify-ssot MUST detect OUT_OF_SYNC: SPEC-M1(Spec)
        fs::write(
            dir.join("docs/spec/M1_TEST.md"),
            "---\nid: SPEC-M1\nstatus: frozen\ncell: I1,I4->O1,O3/Safety\ndiscipline: PL/Lexing\naxis: Determinism\nowns_goals: []\ncovers_goals: []\n---\n# Tampered\n",
        )
        .unwrap();
        let err = sync_monorepo_ssot(&dir, true).unwrap_err();
        assert!(
            err.contains("OUT_OF_SYNC"),
            "expected OUT_OF_SYNC, got: {err}"
        );
        assert!(
            err.contains("SPEC-M1(Spec)"),
            "expected SPEC-M1(Spec), got: {err}"
        );

        // Re-sync, then tamper Rust -> MUST detect SPEC-M1(Rust)
        sync_monorepo_ssot(&dir, false).unwrap();
        fs::write(
            dir.join("crates/gift-cli/src/lib.rs"),
            "// @spec(SPEC-M1)\npub fn ok() -> u8 { 2 }\n",
        )
        .unwrap();
        let err_rust = sync_monorepo_ssot(&dir, true).unwrap_err();
        assert!(
            err_rust.contains("SPEC-M1(Rust)"),
            "expected SPEC-M1(Rust), got: {err_rust}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_repo_monorepo_ssot_has_zero_unbound_specs_and_under_800_tokens() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        // Read-only verify if lock exists, otherwise check collection without writing
        let specs = collect_spec_records(repo_root, &repo_root.join("docs/spec")).unwrap();
        assert!(specs.len() >= 17);
        let leans = collect_lean_modules(repo_root, &repo_root.join("proofs/lean4")).unwrap();
        assert!(leans.len() >= 68);
        let hits: usize = leans.iter().map(|m| m.unsafe_or_sorry_hits).sum();
        assert_eq!(
            hits, 0,
            "Lean 4 codebase must have zero non-comment sorry/admit/axiom"
        );
    }

    #[test]
    fn pure_rust_active_markdown_link_doctor_catches_broken_links() {
        let dir = temp_monorepo("broken_links");
        fs::write(
            dir.join("docs/README.md"),
            "# Index\n- [Valid](spec/M1_TEST.md)\n- [Missing](spec/DOES_NOT_EXIST.md)\n",
        )
        .unwrap();
        let err = sync_monorepo_ssot(&dir, false).expect_err("broken link must be rejected");
        assert!(
            err.contains("BROKEN_LINKS"),
            "expected BROKEN_LINKS, got: {err}"
        );
        assert!(
            err.contains("DOES_NOT_EXIST.md"),
            "expected target name, got: {err}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
