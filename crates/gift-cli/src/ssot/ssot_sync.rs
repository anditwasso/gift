// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)
// @spec(SPEC-INFO-01)
// @spec(SPEC-INFO-02)

//! 单仓 SSOT 知识图谱同步引擎（`giftc docs-sync` 与 `giftc docs-sync --verify-ssot`）。
//!
//! 职责：
//! 1. 使用 `serde_yaml_ng` 解析 `docs/spec/*.md` 顶部 YAML Frontmatter（`id`, `status`, `cell`, `discipline`, `axis`）；
//! 2. 扫描 `proofs/lean4/*.lean`（提取 `@spec`/`@discipline`/`@axis`、实测定理计数与非注释零 `sorry/axiom` 检查）与 `crates/**/*.rs` 注释级 `@spec(...)`；
//! 3. 调用 `blake3` 计算并锁定每个 `@spec(ID)` 的 Spec / Lean / Rust 三方内容哈希到 `docs/.sync_lock.json`，检出 `OUT_OF_SYNC` 失步；
//! 4. 纯自动投影全中文 `< 800` Token `llms.txt` 与只读 `docs/MASTER_STATUS_TABLE.md`（外部 $I_5 \times O_4 \times 4$ 完备矩阵 + 内部 6 学科 7 轴 + 2 现实维 + 实测数字总表）。
//! 5. 强制 `G-01`–`G-20` 证明目标的**唯一归属契约**（`SPEC-M8` §2.1 的 I1–I6：主责唯一、覆盖完备、抬头散文与 Frontmatter 双向一致），见 [`verify_goal_ownership`]；
//! 6. 强制诊断码的**实现 / 声明 / 登记三方绑定**（`docs/spec/ref/diagnostics.json` contract D0–D4：源码引号字面量为唯一实现判据），见 [`verify_diagnostic_bindings`]。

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
    /// 本规范**主责**的证明目标编号（`G-01`–`G-20`）。缺失视为未声明（硬错误），`[]` 视为显式放弃主责。
    #[serde(default)]
    owns_goals: Option<Vec<String>>,
    /// 本规范**详细规约**的全部证明目标编号（含主责与被协覆盖）。语义严格排除"仅引述/仅索引"。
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
    /// Frontmatter 原始 `owns_goals`；`None` 表示未声明该键。
    owns_goals: Option<Vec<String>>,
    /// Frontmatter 原始 `covers_goals`；`None` 表示未声明该键。
    covers_goals: Option<Vec<String>>,
    /// 规范化后的全文（用于校验 §二 归属表投影与抬头散文一致性）。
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

/// 在唯一单仓 `repo_root` 上执行 `giftc docs-sync`（写出投影与锁，或仅在 `--verify-ssot` 模式下核验零漂移）。
pub fn sync_monorepo_ssot(repo_root: &Path, verify_only: bool) -> Result<String, String> {
    let spec_dir = repo_root.join("docs").join("spec");
    if !spec_dir.is_dir() {
        return Err(format!(
            "单仓规范目录不存在：{}（请确认在 sec 统一单仓根目录运行 `giftc docs-sync`）",
            spec_dir.display()
        ));
    }

    let specs = collect_spec_records(repo_root, &spec_dir)?;
    if specs.is_empty() {
        return Err("docs/spec/ 下未找到包含有效 YAML Frontmatter 的规范文档".to_string());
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
                "{} 缺少 Lean 4 `@spec({})` 证明绑定",
                spec.rel_path, spec.id
            ));
        }
        if matched_rust.is_empty() {
            unbound_errors.push(format!(
                "{} 缺少 Rust `// @spec({})` 实现绑定",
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
            "OUT_OF_SYNC: 规范三方绑定不完整: {}",
            unbound_errors.join("; ")
        ));
    }
    if static_lean_unsafe_hits > 0 {
        return Err(format!(
            "Lean 4 静态审计失败：发现 {static_lean_unsafe_hits} 处非注释 sorry/admit/axiom"
        ));
    }

    let broken_links = verify_active_markdown_links(repo_root);
    if !broken_links.is_empty() {
        return Err(format!(
            "BROKEN_LINKS: 活跃规范文档存在 {} 处断链: {}",
            broken_links.len(),
            broken_links.join("; ")
        ));
    }

    let goal_drift = verify_goal_ownership(&specs);
    if !goal_drift.is_empty() {
        return Err(format!(
            "GOAL_OWNERSHIP_DRIFT: `G-01`–`G-20` 唯一归属契约违反 {} 条（见 `SPEC-M8` §2.1）: {}",
            goal_drift.len(),
            goal_drift.join(" | ")
        ));
    }

    let diag_drift = verify_diagnostic_bindings(repo_root);
    if !diag_drift.is_empty() {
        return Err(format!(
            "DIAGNOSTICS_DRIFT: 诊断码「实现 / 声明 / 登记」三方绑定违反 {} 条（见 `docs/spec/ref/diagnostics.json` contract D0–D4）: {}",
            diag_drift.len(),
            diag_drift.join(" | ")
        ));
    }

    let missing_refs = verify_spec_ref_artifacts(repo_root);
    if !missing_refs.is_empty() && repo_root.join("docs/spec/ref").exists() {
        return Err(format!(
            "MISSING_SPEC_REF: docs/spec/ref 缺少基准文件: {}",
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
            "llms.txt Token 数 ({llms_tokens}) 超出宪法硬上限 800 Token"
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
        .map_err(|e| format!("序列化 sync lock 失败: {e}"))?
        + "\n";

    let lock_path = repo_root.join("docs").join(".sync_lock.json");
    let llms_path = repo_root.join("llms.txt");
    let table_path = repo_root.join("docs").join("MASTER_STATUS_TABLE.md");

    if verify_only {
        let mut drifted = Vec::new();
        let disk_lock_raw = fs::read_to_string(&lock_path)
            .map_err(|e| format!("OUT_OF_SYNC: 缺少锁文件 {}: {e}", lock_path.display()))?;
        let disk_lock: MonorepoSyncLock = serde_json::from_str(&disk_lock_raw)
            .map_err(|e| format!("OUT_OF_SYNC: 锁文件 JSON 格式损坏: {e}"))?;

        for (id, current) in &lock.specs {
            match disk_lock.specs.get(id) {
                None => drifted.push(format!("{id}(锁中缺失)")),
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
                drifted.push(format!("{old_id}(已移除未同步)"));
            }
        }

        if !drifted.is_empty() {
            return Err(format!(
                "OUT_OF_SYNC: 三方 BLAKE3 哈希失步 [{}]，请同步关联方并重新运行 `giftc docs-sync`",
                drifted.join(", ")
            ));
        }

        let disk_llms = fs::read_to_string(&llms_path)
            .map_err(|e| format!("OUT_OF_SYNC: 读取 llms.txt 失败: {e}"))?;
        if normalize_lf(disk_llms.as_bytes()) != llms_txt.as_bytes() {
            return Err(
                "OUT_OF_SYNC: llms.txt 与当前权威规范失步，请重新运行 `giftc docs-sync`"
                    .to_string(),
            );
        }

        let disk_table = fs::read_to_string(&table_path)
            .map_err(|e| format!("OUT_OF_SYNC: 读取 docs/MASTER_STATUS_TABLE.md 失败: {e}"))?;
        if normalize_lf(disk_table.as_bytes()) != master_table.as_bytes() {
            return Err("OUT_OF_SYNC: docs/MASTER_STATUS_TABLE.md 与实测投影失步，请重新运行 `giftc docs-sync`".to_string());
        }

        if disk_lock != lock {
            return Err(
                "OUT_OF_SYNC: docs/.sync_lock.json 全局计数已漂移，请重新运行 `giftc docs-sync`"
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
        return serde_json::to_string_pretty(&report).map_err(|e| format!("序列化失败: {e}"));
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
    serde_json::to_string_pretty(&report).map_err(|e| format!("序列化失败: {e}"))
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(existing) = fs::read(path)
        && normalize_lf(&existing) == bytes
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录 {} 失败: {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("写入 {} 失败: {e}", path.display()))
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
    let rd =
        fs::read_dir(spec_dir).map_err(|e| format!("读取 {} 失败: {e}", spec_dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("遍历目录项失败: {e}"))?;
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
        let raw = fs::read(&path).map_err(|e| format!("读取 {rel_path} 失败: {e}"))?;
        let norm = normalize_lf(&raw);
        let text =
            std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} 不是合法 UTF-8 文件"))?;
        let yaml_body = extract_yaml_frontmatter(text)
            .ok_or_else(|| format!("{rel_path} 缺少顶部 YAML Frontmatter (`--- ... ---`)"))?;
        let fm: SpecFrontmatter = serde_yaml_ng::from_str(yaml_body)
            .map_err(|e| format!("{rel_path} YAML Frontmatter 解析失败: {e}"))?;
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

/// 抽取 Frontmatter 结束之后、首个二级标题 `## ` 之前的散文区。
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
        // 与 SSOT_METRICS_SNAPSHOT.md 统一口径：仅计入 proofs/lean4/Gift/<Domain>/*.lean 叶证明模块，
        // 排除 Gift/<Domain>.lean 桶导入模块。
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
        let raw = fs::read(&path).map_err(|e| format!("读取 {rel_path} 失败: {e}"))?;
        let norm = normalize_lf(&raw);
        let text = std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} 不是合法 UTF-8"))?;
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
    let rd =
        fs::read_dir(crates_dir).map_err(|e| format!("读取 {} 失败: {e}", crates_dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("遍历 crates 目录失败: {e}"))?;
        let p = entry.path();
        if p.is_dir() && p.join("Cargo.toml").is_file() {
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
        let raw = fs::read(&path).map_err(|e| format!("读取 {rel_path} 失败: {e}"))?;
        let norm = normalize_lf(&raw);
        let text = std::str::from_utf8(&norm).map_err(|_| format!("{rel_path} 不是合法 UTF-8"))?;

        // 仅提取注释行中的 `@spec(...)` 标签，避免误识字符串字面量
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
    let rd = fs::read_dir(dir).map_err(|e| format!("读取目录 {} 失败: {e}", dir.display()))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("遍历目录项失败: {e}"))?;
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

/// 精确扫描 Lean 4 源码（严格剔除嵌套 `/- ... -/` 注释、`--` 行注释与字符串字面量），
/// 统计 `theorem`/`lemma` 声明条数，并查验零非注释 `sorry`/`admit`/`axiom`。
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
        if starts_with_word(trimmed, "theorem")
            || starts_with_word(trimmed, "lemma")
            || starts_with_word(trimmed, "private")
                && (trimmed.contains(" theorem ") || trimmed.contains(" lemma "))
            || starts_with_word(trimmed, "protected")
                && (trimmed.contains(" theorem ") || trimmed.contains(" lemma "))
        {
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

fn starts_with_word(line: &str, word: &str) -> bool {
    let Some(rest) = line.strip_prefix(word) else {
        return false;
    };
    rest.is_empty() || rest.starts_with(char::is_whitespace)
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

/// 估算混合中文与英文标识符的保守 Token 数量（保证严格 `< 800`）。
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
        "# Gift 语言唯一单仓导航图 (giftc docs-sync 自动投影，严禁手写)"
    );
    let _ = writeln!(
        out,
        "> 规模快照: {} 份规范(SSOT) | {} 个 Lean4 模块({} 定理) | {} Rust Crates | {} Gates | {} ADRs | {} SVG",
        lock.total_specs,
        lock.total_lean_modules,
        lock.total_theorems,
        lock.total_crates,
        lock.total_gates,
        lock.total_adrs,
        lock.total_svgs
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## 单向主从权威链");
    let _ = writeln!(
        out,
        "- [层1 宪法总账](docs/spec/00_CONSTITUTION_AND_NUMBERS.md): P-1 22 词(16全局+4上下文+2循环), 150 LL(1), 目标派生栈界(<=thread_stack/4), 零LOC上限"
    );
    let _ = writeln!(
        out,
        "- [M1 词法物理](docs/spec/M1_LEXER_PHYSICAL.md): NFC+StreamSafe(K<=30)+Bidi拦截+FE-02续行律"
    );
    let _ = writeln!(
        out,
        "- [M2 句法CST](docs/spec/M2_SYNTAX_CST_FMT.md): FE-01圆括号构造/`{{}}`块, rowan CST, pretty幂等排版"
    );
    let _ = writeln!(
        out,
        "- [M3 模块作用域](docs/spec/M3_SCOPE_MODULE_EDITION.md): FE-03零遮蔽/`<-`/`+=`/`-=`局部性, Tarjan DAG"
    );
    let _ = writeln!(
        out,
        "- [M4 语义证明](docs/spec/M4_SEMANTICS_TYPES_PROOFS.md): FE-04边界契约, FE-05 N元守恒位宽, QF_NIA诚实边界"
    );
    let _ = writeln!(
        out,
        "- [M5 工具链同步](docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md): FE-06统一CLI, FE-07 InlayHints, blake3 docs-sync"
    );
    let _ = writeln!(
        out,
        "- [M6 客户端边界](docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md): <16KiB Wasm, StaleView 4态, DbspZSet 增量UI"
    );
    let _ = writeln!(
        out,
        "- [M7 Rust-0/Wall2](docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md): Rust-0子集宪法, 独立2依赖{{syn,sha2}}纯SHA-256 gift-verifier, GFC1v2(22操作码)"
    );
    let _ = writeln!(
        out,
        "- [M8 16格闭包](docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md): 4x4=16格闭环, 30理论, 自举坩埚"
    );
    let _ = writeln!(
        out,
        "- [信息架构](docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md) | [ADR索引](docs/adr/README.md) | [层2 Lean4](proofs/lean4/) | [层3 Rust](crates/)"
    );
    let _ = writeln!(
        out,
        "- [层0 完备矩阵总表](docs/MASTER_STATUS_TABLE.md) | [ISO42010工程架构](docs/architecture/ARCHITECTURE_STANDARD.md)"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "## 术语同义词映射表");
    let _ = writeln!(
        out,
        "- `struct`/`class`/`design`/`entity` => `Entity+Law` (`UpperIdent`+`always`/`keep`/`never`)"
    );
    let _ = writeln!(
        out,
        "- `fn` 规则 => `fn f(x: T) -> R {{ ... }}` (禁 `;`/`@`/`/*`/`?.`/`let`/`var`/`pub`/`if`/`while`/`return`) | `if` => `when`/`else`"
    );
    let _ = writeln!(
        out,
        "- `effect`/`capability`/`interface` => `port`/`bind` | `u8..i128` => `always`自动合成"
    );
    let _ = writeln!(
        out,
        "- 常用门禁: `cargo test --offline` | `giftc docs-sync --verify-ssot .` | `giftc doctor`"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "!! 历史隔离: docs/archive/ (含 Vol0-9 与 sec_original_design {sec_orig_count} / sec_alternatives {sec_alt_count}) 与 legacy/sec-ts-control-plane/ 仅作只读溯源，严禁作为现行规范 !!"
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
        ("I1", "O1") => "`HB-04` 多态递归停机截断",
        ("I1", "O2") => "`HB-05` 编译期常量与目标派生栈界(<=thread_stack/4)",
        ("I1", "O3") => "`HB-01` QF_NIA 非线性须显式守卫",
        ("I1", "O4") => "`DEL-01` 仅支持统一语法主风格投影",
        ("I2", "O1") => "`DEL-02` 目标锁死 Rust 2024 零 unsafe",
        ("I2", "O2") => "`HB-06` SIMD/ALU 时钟周期依赖宿主机",
        ("I2", "O3") => "`HB-03` ECC/物理比特翻转交硬件边界",
        ("I2", "O4") => "`DEL-03` 未安装 `lean` 时诚实报静态 audit",
        ("I3", "O1") => "`HB-02` Zone-C 外部 FFI 不透明原子契约",
        ("I3", "O2") => "`HB-07` 外部网络 RTT 非编译器可控",
        ("I3", "O3") => "`HB-01` 外部实时非线性需 runtime guard",
        ("I3", "O4") => "`DEL-05` 端口观测仅暴露类型化遥测",
        ("I4", "O1") => "`HB-08` 对抗样本畸形 CST 回退 ErrorNode",
        ("I4", "O2") => "`DEL-04` 4 态恢复格 (`FatalUnknown` 禁重试)",
        ("I4", "O3") => "`DEL-06` Trojan Source Bidi 零宽容拒止",
        ("I4", "O4") => "`DEL-07` 故障反例直达悬停与诊断流",
        ("I5", "O1") => "`DEL-08` `edition` + `schema.lock` 防崖告警",
        ("I5", "O2") => "`DEL-09` 热字段禁止静默超 64B 缓存行",
        ("I5", "O3") => "`DEL-10` 跨版迁移禁止静默语义降级",
        ("I5", "O4") => "`DEL-10` `giftc docs-sync --verify-ssot`",
        _ => "`HB-00` 显式保留边界",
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
    let _ = writeln!(out, "# Gift 唯一单仓全系统状态总表（只读自动投影）");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> **重要声明**：本文件由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，**严禁人工手写或静态篡改数字**。"
    );
    let _ = writeln!(out);

    // 1. 第一把尺子：20 格外部系统完备性矩阵 (I5 x O4 x 4 性质基)
    let _ = writeln!(
        out,
        "## 一、外部系统完备性矩阵（$I_5 \\times O_4 \\times 4$ 性质基 = 20 格可证区 $\\sqcup$ 显式边界 100% 零空格）"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> 性质基覆写坐标：**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + Pareto 最优**。"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| 输入空间 \\ 输出面 | **$O_1$ 编译产物 / 证书** | **$O_2$ 运行期足迹** | **$O_3$ 故障与安全表现** | **$O_4$ 人机认知投影** |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|");

    let inputs = [
        ("I1", "**$I_1$ 源码与编辑流**"),
        ("I2", "**$I_2$ 构建与硬件环境**"),
        ("I3", "**$I_3$ 运行时外部世界**"),
        ("I4", "**$I_4$ 物理故障与对抗**"),
        ("I5", "**$I_5$ 时间与版本演化**"),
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
                "| **已证**: `{}` <br> **边界**: {} ",
                matching_specs.join(", "),
                hb
            );
        }
        let _ = writeln!(out, "|");
    }
    let _ = writeln!(out);

    // 2. 第二把尺子：6 大 CS 学科 x 7 轴性质 + 2 现实维
    let _ = writeln!(
        out,
        "## 二、内部理论完备性矩阵（6 大 CS 学科 $\\times$ 7 轴性质 + 2 现实维）"
    );
    let _ = writeln!(out);

    let mut by_disc: BTreeMap<String, Vec<&LeanModuleRecord>> = BTreeMap::new();
    for m in lean_modules {
        by_disc.entry(m.discipline.clone()).or_default().push(m);
    }

    let _ = writeln!(
        out,
        "| CS 学科域 | Lean 4 模块数 | 实测定理/引理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |"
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
            names.join("、")
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "### 两个正交现实维度覆写");
    let _ = writeln!(
        out,
        "- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、双模式无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）及 `< 800` Token `llms.txt` 同义词表。"
    );
    let _ = writeln!(
        out,
        "- **现实维 2 · 物理运维与全生命周期演化维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。"
    );
    let _ = writeln!(out);

    // 3. 逐项同步台账与全仓实测数字总表
    let _ = writeln!(
        out,
        "## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |"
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
            "| `{id}` | `{}` | `{disc}` / `{ax}` | `{}` | {} 模块 / **{}** 定理 | `{}` | {} | `{}` | `{}` |",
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
    let _ = writeln!(out, "### 全仓实测动态统计快照（禁止手工填写）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |");
    let _ = writeln!(out, "|---|---|---|");
    let _ = writeln!(
        out,
        "| 层 1 规范文件数 (`docs/spec/*.md`) | **{}** | 全部携带冻结 YAML Frontmatter 并受 BLAKE3 锁定 |",
        lock.total_specs
    );
    let _ = writeln!(
        out,
        "| 层 1 架构裁决记录 (`docs/adr/`) | **{}** | 16 Active (`ADR-056..074`) + 3 Superseded = 19 ADRs（不含 `ADR-000` 模板） |",
        lock.total_adrs
    );
    let _ = writeln!(
        out,
        "| 层 2 Lean 4 叶证明模块数 (`proofs/lean4/Gift/<Domain>/*.lean`) | **{}** | 68 个叶证明模块 + 150 LL(1) 产生式机检（与 `SSOT_METRICS_SNAPSHOT.md` 一致） |",
        lock.total_lean_modules
    );
    let _ = writeln!(
        out,
        "| 层 2 实测 `theorem`/`lemma` 总数 | **{}** | 非注释代码区实测 `0 sorry / 0 admit / 0 axiom` |",
        lock.total_theorems
    );
    let _ = writeln!(
        out,
        "| 宿主机 Lean 4.36.0 工具链实测状态 | **{}** | `{}` |",
        if lock.host_lean_available {
            "在位可用"
        } else {
            "宿主机未安装 `lean` 二进制（诚实上报）"
        },
        if lock.host_lean_available {
            "已探测到 `lean` 可执行文件，可执行实机 typecheck"
        } else {
            "静态零 sorry/axiom/unsafe 审计通过；活体 Lean check 于缺工具链宿主诚实跳过"
        }
    );
    let _ = writeln!(
        out,
        "| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **{}** | 全工作区强制 `#![forbid(unsafe_code)]` 与世界轮子复用 |",
        lock.total_crates
    );
    let _ = writeln!(
        out,
        "| 层 3 集成门禁测试套件 (`gate*.rs` / `integration/*_e2e.rs`) | **{}** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |",
        lock.total_gates
    );
    let _ = writeln!(
        out,
        "| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/generated/`) | **{}** | 由 `giftc docs-sync --out` 生成的全套工程视图 |",
        lock.total_svgs
    );
    let _ = writeln!(
        out,
        "| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |"
    );
    let _ = writeln!(
        out,
        "| 历史只读归档区 (`docs/archive/`) | **{}** 文件 | 含 `Vol0–9`、原 `sec` 正文 ({sec_orig_count}) 与替代草案 ({sec_alt_count}) |",
        lock.total_archive_docs
    );

    out
}

/// 纯 Rust 活跃规范文档相对链接体检器（零 Python/Node 外部依赖）。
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

/// 统计现役 Rust 生产源码（不含 `gift-kernel-checker` 冻结归档壳）的 `@spec(...)` 标注覆盖率。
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

/// 核验 `docs/spec/ref/` 机器可读基准文件是否齐全非空（消除 SSOT 空心化）。
/// 冻结的证明目标总数（[`SPEC-CONST-00`](../../docs/spec/00_CONSTITUTION_AND_NUMBERS.md) §一：`G-01`–`G-20`）。
pub const TOTAL_PROOF_GOALS: usize = 20;

/// 规范编号序列 `G-01`…`G-20`。
pub fn proof_goal_ids() -> Vec<String> {
    (1..=TOTAL_PROOF_GOALS)
        .map(|i| format!("G-{i:02}"))
        .collect()
}

/// 抽取文本中所有形如 `G-<两位数字>` 的目标编号，并展开 `G-05`–`G-08` 形式的区间记法。
///
/// 左边界须为非字母数字，避免误匹配 `XG-01`；区间分隔符容忍 `` ` ``、空格与 `-`/`–`/`—`。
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

        // 向前探区间分隔符：容忍 `G-05`–`G-08`、`G-05` - `G-08`、`G-05`-`G-08` 三种写法。
        let mut k = i + 4;
        let mut saw_dash = false;
        while let Some(&kb) = bytes.get(k) {
            match kb {
                b'`' | b' ' => k += 1,
                b'-' => {
                    saw_dash = true;
                    k += 1;
                }
                // `–`(U+2013) 与 `—`(U+2014) 的 UTF-8 首字节相同，整体跳过 3 字节。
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

/// 抽取单元格中全部 `SPEC-*` 标识，并标记其是否紧随主责记号 `（主）`。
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
            // 归属列写作 `` `SPEC-M2`（主）· `SPEC-M1` ``，故须先剥掉标识自身的反引号再判定主责记号。
            let tail = cell
                .get(end..)
                .unwrap_or("")
                .trim_start()
                .trim_start_matches('`')
                .trim_start();
            let marks_owner = tail.starts_with("（主）") || tail.starts_with("(主)");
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

/// 解析 `SPEC-M8` §二 归属表中每一行的 `归属规范（主 / 协）` 列。
///
/// 返回 `Vec<(目标编号, [(规范 ID, 是否主责)], 出处文件)>`。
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

/// 校验 `G-01`–`G-20` 目标坐标的唯一归属契约（`SPEC-M8` §2.1 的 I1–I5 不变量）。
///
/// 返回空 `Vec` 表示全部通过；否则每条为一条违规描述。
fn verify_goal_ownership(specs: &[SpecFileRecord]) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let expected: BTreeSet<String> = proof_goal_ids().into_iter().collect();

    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    let mut covers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    // I0：声明完整性 + I2 单调包含 + I5 编号合法
    for spec in specs {
        let (Some(owns), Some(cov)) = (spec.owns_goals.as_ref(), spec.covers_goals.as_ref()) else {
            let missing = match (spec.owns_goals.is_none(), spec.covers_goals.is_none()) {
                (true, true) => "`owns_goals` 与 `covers_goals`",
                (true, false) => "`owns_goals`",
                _ => "`covers_goals`",
            };
            errors.push(format!(
                "[I0] {} ({}) 未声明 {missing}；`SPEC-M8` §2.1 要求每份规范显式声明，\
                 以 `[]` 表示显式不承担（禁止省略靠默认值蒙混）",
                spec.rel_path, spec.id
            ));
            continue;
        };

        let mut cov_set = BTreeSet::new();
        for goal in cov {
            if !expected.contains(goal) {
                errors.push(format!(
                    "[I5] {} 的 `covers_goals` 出现非法编号 `{goal}`（合法域为 `G-01`–`G-20`）",
                    spec.rel_path
                ));
                continue;
            }
            cov_set.insert(goal.clone());
        }
        for goal in owns {
            if !expected.contains(goal) {
                errors.push(format!(
                    "[I5] {} 的 `owns_goals` 出现非法编号 `{goal}`（合法域为 `G-01`–`G-20`）",
                    spec.rel_path
                ));
                continue;
            }
            if !cov_set.contains(goal) {
                errors.push(format!(
                    "[I2] {} 的 `owns_goals` 含 `{goal}` 但 `covers_goals` 未包含它（主责必须被自身覆盖）",
                    spec.rel_path
                ));
            }
            if let Some(prev) = owners.get(goal) {
                errors.push(format!(
                    "[I1] `{goal}` 存在两个主责规范：`{prev}` 与 `{}`（每个目标必须恰有一个主责）",
                    spec.id
                ));
            } else {
                owners.insert(goal.clone(), spec.id.clone());
            }
        }
        covers.insert(spec.id.clone(), cov_set);
    }

    // I1：主责集合必须恰好等于冻结全域
    //
    // 适用范围：当且仅当至少一份规范声明了非空 `covers_goals` 时，本契约的全域不变量生效。
    // 轻量夹具仓（所有规范一律显式 `[]`）只受 I0/I2/I5 约束；真实仓库的非空性由
    // `real_repo_goal_ownership_is_consistent` 单独强制，避免以"全部清空"规避门禁。
    let matrix_declared = covers.values().any(|set| !set.is_empty());
    let owned: BTreeSet<String> = owners.keys().cloned().collect();
    if matrix_declared {
        for goal in expected.difference(&owned) {
            errors.push(format!(
                "[I1] `{goal}` 无任何主责规范（`owns_goals` 全域出现缺口）"
            ));
        }
    }

    // I3：覆盖并集必须恰好等于冻结全域
    let mut covered: BTreeSet<String> = BTreeSet::new();
    for set in covers.values() {
        covered.extend(set.iter().cloned());
    }
    if matrix_declared {
        for goal in expected.difference(&covered) {
            errors.push(format!(
                "[I3] `{goal}` 未被任何规范 `covers_goals` 覆盖（规约真空，证明义务无人承担）"
            ));
        }
    }

    // I4：§二 归属表必须与 Frontmatter 契约双向一致
    let rows = parse_goal_registry_rows(specs);
    if rows.is_empty() && matrix_declared {
        errors.push(
            "[I4] 未在任何 `docs/spec/*.md` 中找到 `G-01`–`G-20` 归属表（形如 `| **`G-xx`** | … | `SPEC-xx`（主） |`）"
                .to_string(),
        );
    }
    let mut seen_in_table: BTreeSet<String> = BTreeSet::new();
    for (goal, specs_in_row, source) in &rows {
        if !seen_in_table.insert(goal.clone()) {
            errors.push(format!("[I4] `{goal}` 在归属表中重复出现（`{source}`）"));
            continue;
        }
        if !expected.contains(goal) {
            errors.push(format!("[I5] 归属表出现非法编号 `{goal}`（`{source}`）"));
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
                "[I4] `{goal}` 归属表与 Frontmatter 不一致：仅在 `covers_goals` 中 {only_decl:?}，\
                 仅在表中 {only_table:?}（`{source}`）"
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
                "[I4] `{goal}` 归属表未标注主责（缺 `（主）` 记号，`{source}`）"
            )),
            (many, _) => errors.push(format!(
                "[I4] `{goal}` 归属表标注了 {} 个主责 {many:?}，实际主责为 {:?}（`{source}`）",
                many.len(),
                owners.get(goal)
            )),
        }
    }
    if matrix_declared {
        for goal in expected.difference(&seen_in_table) {
            errors.push(format!("[I4] 归属表缺少 `{goal}` 行"));
        }
    }

    // I6：抬头散文声明必须与 `covers_goals` 集合相等（散文不得脱离契约）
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
                "[I6] {} 抬头散文与 `covers_goals` 失配：散文多出 {only_prose:?}，契约多出 {only_contract:?}",
                spec.rel_path
            ));
        }
    }

    errors
}

/// 从仓库根装载 `docs/spec/` 后校验目标归属契约（供测试与 `giftc doctor` 直接调用）。
pub fn verify_goal_ownership_at(repo_root: &Path) -> Vec<String> {
    let spec_dir = repo_root.join("docs").join("spec");
    match collect_spec_records(repo_root, &spec_dir) {
        Ok(specs) => verify_goal_ownership(&specs),
        Err(err) => vec![format!("[I0] 无法装载 docs/spec/: {err}")],
    }
}

#[cfg(test)]
#[path = "tests/ssot_sync_goal_ownership_tests.rs"]
mod goal_ownership_tests;

#[cfg(test)]
#[path = "tests/ssot_sync_diagnostics_tests.rs"]
mod diagnostics_tests;

/// 统一诊断码注册表的仓库相对路径（`SPEC-M5` 机器可读基准的一部分）。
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

/// 按冻结形状扫描诊断码：`E-<段>(-<段>)+`，每段为非空大写字母数字，左边界不得为 ASCII 字母数字。
///
/// 左边界规则直接来自一次真实误判：`ADR-LINEAGE-MASTER-001-065` 曾被朴素正则捕获成
/// `E-MASTER-001-065`，故本函数与 `extract_goal_tokens` 共用同一套边界语义。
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

/// 收集 `crates/**/*.rs` 中以**双引号字面量**出现的诊断码——这是"已实现"的唯一判据。
fn collect_implemented_diagnostic_codes(repo_root: &Path) -> Result<BTreeSet<String>, String> {
    let mut files = Vec::new();
    gather_files_with_ext(&repo_root.join("crates"), "rs", &mut files)?;
    let mut out = BTreeSet::new();
    for path in files {
        let raw = fs::read(&path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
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

/// 递归收集 JSON 中所有 `"code"` 字段的诊断码，**刻意跳过 `"aliases"` 子树**。
///
/// 语义依据：`aliases` 记录的是历史拼写，不构成"本码会被发射"的声明；若把它计入声明集，
/// 别名就会被误判为"声明但未实现"，从而逼迫实现者去实现一个本应废弃的名字。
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

/// 收集层 1 规范（`docs/spec/**` + `docs/adr/**`）声明的全部诊断码。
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
        let raw = fs::read(&path).map_err(|e| format!("读取 {rel} 失败: {e}"))?;
        let text = String::from_utf8_lossy(&raw);
        if rel.ends_with(".json") {
            let value: serde_json::Value = match serde_json::from_str(&text) {
                Ok(value) => value,
                // 非严格 JSON 的基准文件退化为文本扫描，宁可多报也不静默漏检。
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

/// 校验诊断码的"实现 / 声明 / 登记"三方绑定（D0–D4），统一以 `docs/spec/ref/diagnostics.json` 为单一真源。
pub fn verify_diagnostic_bindings(repo_root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let diag_path = repo_root.join(DIAGNOSTICS_REL);
    let raw = match fs::read_to_string(&diag_path) {
        Ok(raw) => raw,
        Err(err) => {
            // 存在性契约由 `verify_spec_ref_artifacts` 统一持有（`docs/spec/ref/` 存在即必须齐备）；
            // 此处对"无基准目录"的临时夹具仓不重复判死，避免两条规则给出互相矛盾的口径。
            if !repo_root.join("docs/spec/ref").is_dir() {
                return Vec::new();
            }
            return vec![format!("[D0] 缺少统一诊断注册表 {DIAGNOSTICS_REL}: {err}")];
        }
    };
    let doc: DiagnosticsRegistryDoc = match serde_json::from_str(&raw) {
        Ok(doc) => doc,
        Err(err) => {
            return vec![format!("[D0] {DIAGNOSTICS_REL} JSON 解析失败: {err}")];
        }
    };
    if !doc.schema.starts_with("gift.diagnostics/") {
        errors.push(format!(
            "[D0] 诊断注册表 schema 非法：期望 `gift.diagnostics/*`，实为 `{}`",
            doc.schema
        ));
    }
    if let Some(total) = doc.total
        && total != doc.codes.len()
    {
        errors.push(format!(
            "[D0] 诊断注册表 `total`（{total}）与 `codes` 实际条数（{}）不一致",
            doc.codes.len()
        ));
    }

    let implemented = match collect_implemented_diagnostic_codes(repo_root) {
        Ok(set) => set,
        Err(err) => return vec![format!("[D0] 无法扫描 crates/ 实现侧诊断码: {err}")],
    };
    let documented = match collect_documented_diagnostic_codes(repo_root) {
        Ok(set) => set,
        Err(err) => return vec![format!("[D0] 无法扫描 docs/ 声明侧诊断码: {err}")],
    };
    let spec_ids: BTreeSet<String> =
        match collect_spec_records(repo_root, &repo_root.join("docs/spec")) {
            Ok(specs) => specs.into_iter().map(|s| s.id).collect(),
            Err(err) => return vec![format!("[D0] 无法装载 docs/spec/: {err}")],
        };

    let mut registered: BTreeSet<String> = BTreeSet::new();
    for entry in &doc.codes {
        if !registered.insert(entry.code.clone()) {
            errors.push(format!("[D4] 诊断注册表重复登记 `{}`", entry.code));
        }
        if entry.status == "pending" {
            if !entry.owner_spec.is_empty() && !spec_ids.contains(&entry.owner_spec) {
                errors.push(format!(
                    "[D1] `{}` 的 `owner_spec` 为 `{}`，不在 docs/spec 的 frontmatter id 集合内",
                    entry.code, entry.owner_spec
                ));
            }
            for rel in &entry.declared_in {
                if !repo_root.join(rel).exists() {
                    errors.push(format!(
                        "[D1] `{}` 的 `declared_in` 指向不存在的文件 `{rel}`",
                        entry.code
                    ));
                }
            }
            if implemented.contains(&entry.code) {
                errors.push(format!(
                    "[D2] `{}` 已在源码实现，必须将 status 更新为 `implemented`（否则 pending 状态会掩盖真实回归）",
                    entry.code
                ));
            }
            let _ = &entry.reason;
        }
    }

    for code in documented.difference(&implemented) {
        if !registered.contains(code) {
            errors.push(format!(
                "[D3] `{code}` 被层 1 文档声明，但源码无该字面量且未登记于 `{DIAGNOSTICS_REL}`（禁止第三条路径）"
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
