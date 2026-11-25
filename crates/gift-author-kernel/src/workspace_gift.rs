//! Multi-File `.gift` Workspace Compiler, Cross-Module Dependency Graph,
//! Unified Architecture Graph Diff & R4 Transitive Invalidation (`src/workspace_gift.rs`).
//!
//! Strictly adheres to all Gift M0/M1 iron laws:
//! - `zero_ai_inside_compiler: true`
//! - Closed 5-primitive control spine (zero L1 `surface.rs` edits)
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`) for bit-identical determinism
//! - R4 forward dependency closure transitive invalidation
//! - R6 bounded file count, byte budget, and recursion depth halting
//! - A1 discrete exact integers only (zero floats)
//! - Rust-Only M1+ target emission & physical zero-jargon business diagnostics

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Artifact,
    MAX_SOURCE_BYTES,
    blame::{BlameSeverity, BusinessDiagnostic, BusinessLocation},
    diagram::{
        ArchitectureGraph, ArchitectureGraphDiff, GraphEdge, GraphEdgeKind, GraphNode,
        GraphNodeKind, diff_architecture_graphs, project_architecture_graph, render_mermaid,
    },
    model::{Diagnostic, fail},
    rust_target::{M0BoundaryCategory, M0BoundaryVerdict, compile_gift_request_json},
    sugar_profile::ProfileRegistry,
    surface::{ClauseKind, DlfClass, DlfProofCertificate, UnresolvedHoleRecord, parse_and_desugar},
};

/// R6 workspace file count budget.
pub const MAX_WORKSPACE_FILES: usize = 256;
/// R6 workspace total byte budget (16 MiB).
pub const MAX_WORKSPACE_BYTES: usize = 16 * 1024 * 1024;
/// R6 directory traversal depth budget.
pub const MAX_WORKSPACE_DIR_DEPTH: usize = 32;

const PROTECTED_DIRS: &[&str] = &[
    ".git",
    ".gift",
    ".sec",
    ".codex",
    ".agents",
    ".documentation",
    "node_modules",
    "target",
];

// ============================================================================
// Data Structures (100% BTreeMap / BTreeSet for Bit-Identical Serialization)
// ============================================================================

/// Canonical in-memory representation of a multi-file `.gift` workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGiftInput {
    /// Canonical workspace-relative POSIX path (`a/b.gift`) -> raw `.gift` source text.
    pub files: BTreeMap<String, String>,
}

/// A parsed top-level `import "<spec>" as <alias>;` declaration inside a `.gift` file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ImportDecl {
    pub raw_spec: String,
    pub alias: String,
    pub line: u32,
    pub col: u32,
}

/// Directed cross-file import edge (`from_file` imports `to_file` as `alias`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WorkspaceImportEdge {
    pub from_file: String,
    pub to_file: String,
    pub alias: String,
    pub raw_spec: String,
    pub line: u32,
}

/// Deterministic cycle report produced when Kahn's topological sort detects a cycle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceCycleError {
    pub cycle_path: Vec<String>,
    pub message: String,
}

/// Deterministic cross-file dependency graph and bottom-up Kahn topological order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDependencyGraph {
    pub schema: String,
    /// Deterministically sorted list of all `.gift` files in the workspace.
    pub files: Vec<String>,
    /// `file -> upstream workspace files` that `file` directly imports.
    pub dependencies: BTreeMap<String, BTreeSet<String>>,
    /// `file -> downstream workspace files` that directly import `file`.
    pub reverse_dependencies: BTreeMap<String, BTreeSet<String>>,
    /// `file -> external non-workspace import specs` (e.g. `"gift/spec/ide"`).
    pub external_imports: BTreeMap<String, BTreeSet<String>>,
    /// Deterministically sorted cross-file import edges.
    pub edges: Vec<WorkspaceImportEdge>,
    /// Bottom-up Kahn topological compilation order (dependencies precede dependents).
    pub topo_order: Vec<String>,
}

/// Aggregated CALM summary across all modules in the workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceCalmSummary {
    pub total_monotonic_count: usize,
    pub total_coordination_required_count: usize,
    pub unprotected_coordination_points: Vec<String>,
    pub all_coordination_points_authorized: bool,
}

/// Cross-module unified architecture graph over the entire `.gift` workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceArchitectureGraph {
    pub schema: String,
    pub topo_order: Vec<String>,
    pub module_graphs: BTreeMap<String, ArchitectureGraph>,
    pub dependency_graph: WorkspaceDependencyGraph,
    pub unified_nodes: Vec<GraphNode>,
    pub unified_edges: Vec<GraphEdge>,
    pub unified_mermaid: String,
    pub workspace_calm_summary: WorkspaceCalmSummary,
    pub module_revisions: BTreeMap<String, String>,
}

/// R4 forward-dependency-closure transitive invalidation plan for incremental builds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitiveInvalidationPlan {
    pub schema: String,
    /// Files directly modified (present in workspace).
    pub direct_changed: BTreeSet<String>,
    /// Downstream dependent files invalidated via transitive closure (excluding `direct_changed`).
    pub downstream_affected: BTreeSet<String>,
    /// Complete set of files requiring recompilation (`direct_changed ∪ downstream_affected`).
    pub invalidated_files: BTreeSet<String>,
    /// Unrelated/upstream files guaranteed unaffected (skipped by incremental build).
    pub unaffected_files: BTreeSet<String>,
    /// Exact bottom-up topological order restricted to `invalidated_files`.
    pub recompile_order: Vec<String>,
    /// Deterministic causal path from a changed seed file to each downstream affected file.
    pub invalidation_paths: BTreeMap<String, Vec<String>>,
    /// True when at least one workspace file is skipped instead of a full rebuild.
    pub avoided_full_rebuild: bool,
}

/// Workspace-level deterministic diff between two `WorkspaceArchitectureGraph` snapshots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGraphDiff {
    pub schema: String,
    pub added_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub unchanged_files: Vec<String>,
    pub added_import_edges: Vec<WorkspaceImportEdge>,
    pub removed_import_edges: Vec<WorkspaceImportEdge>,
    pub per_module_diffs: BTreeMap<String, ArchitectureGraphDiff>,
    pub unified_added_nodes: Vec<GraphNode>,
    pub unified_removed_nodes: Vec<GraphNode>,
    pub unified_added_edges: Vec<GraphEdge>,
    pub unified_removed_edges: Vec<GraphEdge>,
    pub transitive_invalidation: TransitiveInvalidationPlan,
    pub is_empty: bool,
}

/// Per-module compilation summary embedded inside `WorkspaceCompileReport`.
#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceModuleCompileResult {
    pub file: String,
    pub module_id: String,
    pub rust_module_ident: String,
    pub source_revision: String,
    pub verdict: M0BoundaryVerdict,
    pub dlf_class: DlfClass,
    pub dlf_certificate: DlfProofCertificate,
    pub artifacts: Vec<Artifact>,
    pub diagnostics: Vec<BusinessDiagnostic>,
    pub unresolved_holes: Vec<UnresolvedHoleRecord>,
}

/// Full deterministic multi-file `.gift` workspace compilation report (`--compile-workspace`).
#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceCompileReport {
    pub schema: String,
    pub verdict: M0BoundaryVerdict,
    pub topo_order: Vec<String>,
    pub modules: BTreeMap<String, WorkspaceModuleCompileResult>,
    pub workspace_artifacts: Vec<Artifact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle_error: Option<WorkspaceCycleError>,
    pub diagnostics: Vec<BusinessDiagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub architecture_graph: Option<WorkspaceArchitectureGraph>,
}

// ============================================================================
// Workspace Loading (Memory Map & Directory Scanner)
// ============================================================================

fn normalize_workspace_path(raw: &str) -> Result<String, Diagnostic> {
    if raw.is_empty()
        || raw.len() > 4096
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.contains(':')
    {
        return Err(fail(
            "InvalidSourcePath",
            raw,
            "工作区文件路径必须为规范的相对路径",
        ));
    }
    let parts: Vec<&str> = raw.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(fail(
            "InvalidSourcePath",
            raw,
            "工作区文件路径不允许包含空段或上级目录跳转",
        ));
    }
    if !raw.ends_with(".gift") {
        return Err(fail(
            "InvalidSourcePath",
            raw,
            "工作区源文件必须以 .gift 为扩展名",
        ));
    }
    Ok(raw.to_owned())
}

impl WorkspaceGiftInput {
    /// Constructs a validated multi-file workspace from an in-memory `BTreeMap<String, String>`.
    pub fn from_memory(files: BTreeMap<String, String>) -> Result<Self, Diagnostic> {
        if files.is_empty() {
            return Err(fail(
                "EmptyWorkspace",
                "",
                "工作区未包含任何 .gift 源文件",
            ));
        }
        if files.len() > MAX_WORKSPACE_FILES {
            return Err(fail(
                "ResourceLimit",
                "",
                format!("工作区文件数量超过上限 ({MAX_WORKSPACE_FILES})"),
            ));
        }
        let mut normalized = BTreeMap::new();
        let mut total_bytes: usize = 0;
        for (path, content) in files {
            let key = normalize_workspace_path(&path)?;
            if content.len() > MAX_SOURCE_BYTES {
                return Err(fail(
                    "ResourceLimit",
                    &key,
                    "单个 .gift 文件体积超过编译器输入预算",
                ));
            }
            total_bytes = total_bytes
                .checked_add(content.len())
                .filter(|&n| n <= MAX_WORKSPACE_BYTES)
                .ok_or_else(|| {
                    fail(
                        "ResourceLimit",
                        &key,
                        "工作区 .gift 源码总字节数超过编译器输入预算",
                    )
                })?;
            if normalized.insert(key.clone(), content).is_some() {
                return Err(fail(
                    "InputConflict",
                    &key,
                    "工作区存在重复的规范文件路径",
                ));
            }
        }
        Ok(Self { files: normalized })
    }

    /// Deterministically scans a directory on disk for all `.gift` files.
    pub fn load_from_dir(dir: &Path) -> Result<Self, Diagnostic> {
        if !dir.exists() {
            return Err(fail(
                "InputFailure",
                "",
                format!("工作区目录不存在: {}", dir.display()),
            ));
        }
        if !dir.is_dir() {
            return Err(fail(
                "InputFailure",
                "",
                format!("指定路径不是目录: {}", dir.display()),
            ));
        }
        let mut collected: BTreeMap<String, String> = BTreeMap::new();
        let mut total_bytes: usize = 0;
        scan_dir_recursive(dir, "", 0, &mut collected, &mut total_bytes)?;
        Self::from_memory(collected)
    }
}

fn scan_dir_recursive(
    dir: &Path,
    rel_prefix: &str,
    depth: usize,
    out: &mut BTreeMap<String, String>,
    total_bytes: &mut usize,
) -> Result<(), Diagnostic> {
    if depth > MAX_WORKSPACE_DIR_DEPTH {
        return Err(fail(
            "ResourceLimit",
            rel_prefix,
            "工作区目录嵌套深度超过安全上限",
        ));
    }
    let read_dir = fs::read_dir(dir).map_err(|e| {
        fail(
            "InputFailure",
            rel_prefix,
            format!("无法读取目录 {}: {e}", dir.display()),
        )
    })?;

    // Collect and sort entries deterministically before recursing.
    let mut entries: BTreeMap<String, fs::DirEntry> = BTreeMap::new();
    for entry_res in read_dir {
        let entry = entry_res.map_err(|e| {
            fail(
                "InputFailure",
                rel_prefix,
                format!("读取目录项失败: {e}"),
            )
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.insert(name, entry);
    }

    for (name, entry) in entries {
        let file_type = entry.file_type().map_err(|e| {
            fail(
                "InputFailure",
                rel_prefix,
                format!("无法获取文件类型 {name}: {e}"),
            )
        })?;
        let rel_path = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        if file_type.is_dir() {
            if PROTECTED_DIRS.contains(&name.as_str()) {
                continue;
            }
            scan_dir_recursive(&entry.path(), &rel_path, depth + 1, out, total_bytes)?;
        } else if file_type.is_file() && name.ends_with(".gift") {
            if out.len() >= MAX_WORKSPACE_FILES {
                return Err(fail(
                    "ResourceLimit",
                    &rel_path,
                    format!("工作区文件数量超过上限 ({MAX_WORKSPACE_FILES})"),
                ));
            }
            let file = File::open(entry.path()).map_err(|e| {
                fail(
                    "InputFailure",
                    &rel_path,
                    format!("无法打开源文件 {rel_path}: {e}"),
                )
            })?;
            let mut buf = Vec::new();
            file.take((MAX_SOURCE_BYTES + 1) as u64)
                .read_to_end(&mut buf)
                .map_err(|e| {
                    fail(
                        "InputFailure",
                        &rel_path,
                        format!("读取源文件失败 {rel_path}: {e}"),
                    )
                })?;
            if buf.len() > MAX_SOURCE_BYTES {
                return Err(fail(
                    "ResourceLimit",
                    &rel_path,
                    "单个 .gift 文件体积超过编译器输入预算",
                ));
            }
            *total_bytes = total_bytes
                .checked_add(buf.len())
                .filter(|&n| n <= MAX_WORKSPACE_BYTES)
                .ok_or_else(|| {
                    fail(
                        "ResourceLimit",
                        &rel_path,
                        "工作区 .gift 源码总字节数超过编译器输入预算",
                    )
                })?;
            let text = String::from_utf8(buf).map_err(|_| {
                fail(
                    "InvalidGiftSyntax",
                    &rel_path,
                    "源文件必须为有效 UTF-8 文本",
                )
            })?;
            out.insert(rel_path, text);
        }
    }
    Ok(())
}

// ============================================================================
// Pure Deterministic Top-Level `import "<spec>" as <alias>;` Extractor
// (Zero changes to `surface.rs` to preserve L1 closure lock)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
enum ScanTok {
    Ident(String),
    Str(String),
    LBrace,
    RBrace,
    Semi,
    Other,
}

#[derive(Clone, Debug)]
struct ScanItem {
    tok: ScanTok,
    line: u32,
    col: u32,
}

fn scan_import_tokens(src: &str) -> Result<Vec<ScanItem>, Diagnostic> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;
    let mut out = Vec::new();

    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }
        let sl = line;
        let sc = col;
        if b == b'{' {
            i += 1;
            col += 1;
            out.push(ScanItem { tok: ScanTok::LBrace, line: sl, col: sc });
            continue;
        }
        if b == b'}' {
            i += 1;
            col += 1;
            out.push(ScanItem { tok: ScanTok::RBrace, line: sl, col: sc });
            continue;
        }
        if b == b';' {
            i += 1;
            col += 1;
            out.push(ScanItem { tok: ScanTok::Semi, line: sl, col: sc });
            continue;
        }
        if b == b'"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < bytes.len() {
                let ch = src[i..].chars().next().unwrap();
                let len = ch.len_utf8();
                if ch == '"' {
                    i += len;
                    col += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' && i + 1 < bytes.len() {
                    i += 1;
                    col += 1;
                    let esc = src[i..].chars().next().unwrap();
                    i += esc.len_utf8();
                    col += 1;
                    match esc {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        other => s.push(other),
                    }
                    continue;
                }
                if ch == '\n' {
                    return Err(fail(
                        "InvalidGiftSyntax",
                        &format!("line:{sl}:col:{sc}"),
                        "字符串字面量未闭合",
                    ));
                }
                s.push(ch);
                i += len;
                col += 1;
            }
            if !closed {
                return Err(fail(
                    "InvalidGiftSyntax",
                    &format!("line:{sl}:col:{sc}"),
                    "字符串字面量未闭合",
                ));
            }
            out.push(ScanItem { tok: ScanTok::Str(s), line: sl, col: sc });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            out.push(ScanItem {
                tok: ScanTok::Ident(src[start..i].to_owned()),
                line: sl,
                col: sc,
            });
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        i += ch.len_utf8();
        col += 1;
        out.push(ScanItem { tok: ScanTok::Other, line: sl, col: sc });
    }
    Ok(out)
}

/// Extracts all top-level `import "<spec>" as <alias>;` declarations from `.gift` source text.
pub fn extract_imports(src: &str) -> Result<Vec<ImportDecl>, Diagnostic> {
    let tokens = scan_import_tokens(src)?;
    let mut imports = Vec::new();
    let mut brace_depth = 0usize;
    let mut i = 0usize;

    while i < tokens.len() {
        match &tokens[i].tok {
            ScanTok::LBrace => {
                brace_depth += 1;
                i += 1;
            }
            ScanTok::RBrace => {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
            }
            ScanTok::Ident(kw) if brace_depth == 0 && kw == "import" => {
                let line = tokens[i].line;
                let col = tokens[i].col;
                let raw_spec = match tokens.get(i + 1).map(|t| &t.tok) {
                    Some(ScanTok::Str(s)) => s.clone(),
                    _ => {
                        return Err(fail(
                            "InvalidGiftSyntax",
                            &format!("line:{line}:col:{col}"),
                            "import 语句后必须紧跟字符串路径",
                        ));
                    }
                };
                match tokens.get(i + 2).map(|t| &t.tok) {
                    Some(ScanTok::Ident(as_kw)) if as_kw == "as" => {}
                    _ => {
                        return Err(fail(
                            "InvalidGiftSyntax",
                            &format!("line:{line}:col:{col}"),
                            "import 语句缺少关键字 as",
                        ));
                    }
                }
                let alias = match tokens.get(i + 3).map(|t| &t.tok) {
                    Some(ScanTok::Ident(a)) => a.clone(),
                    _ => {
                        return Err(fail(
                            "InvalidGiftSyntax",
                            &format!("line:{line}:col:{col}"),
                            "import 语句缺少模块别名标识符",
                        ));
                    }
                };
                match tokens.get(i + 4).map(|t| &t.tok) {
                    Some(ScanTok::Semi) => {}
                    _ => {
                        return Err(fail(
                            "InvalidGiftSyntax",
                            &format!("line:{line}:col:{col}"),
                            "import 语句必须以分号结尾",
                        ));
                    }
                }
                imports.push(ImportDecl { raw_spec, alias, line, col });
                i += 5;
            }
            _ => {
                i += 1;
            }
        }
    }
    Ok(imports)
}

fn resolve_relative_posix(from_file: &str, raw_spec: &str) -> Result<String, Diagnostic> {
    if raw_spec.contains('\\') || raw_spec.contains('\0') {
        return Err(fail(
            "InvalidSourcePath",
            from_file,
            format!("导入路径包含非法字符: {raw_spec}"),
        ));
    }
    let mut stack: Vec<String> = Vec::new();
    if let Some((parent, _)) = from_file.rsplit_once('/') {
        for seg in parent.split('/') {
            if !seg.is_empty() {
                stack.push(seg.to_owned());
            }
        }
    }
    for seg in raw_spec.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if stack.pop().is_none() {
                    return Err(fail(
                        "InvalidSourcePath",
                        from_file,
                        format!("导入路径越界超出工作区根目录: {raw_spec}"),
                    ));
                }
            }
            other => stack.push(other.to_owned()),
        }
    }
    if stack.is_empty() {
        return Err(fail(
            "InvalidSourcePath",
            from_file,
            format!("无效的导入目标路径: {raw_spec}"),
        ));
    }
    let mut joined = stack.join("/");
    if !joined.ends_with(".gift") {
        joined.push_str(".gift");
    }
    Ok(joined)
}

enum ResolvedImport {
    WorkspaceFile(String),
    ExternalSpec(String),
}

fn resolve_import_target(
    from_file: &str,
    raw_spec: &str,
    workspace_files: &BTreeSet<String>,
) -> Result<ResolvedImport, Diagnostic> {
    let is_explicit_local =
        raw_spec.starts_with("./") || raw_spec.starts_with("../") || raw_spec.ends_with(".gift");

    if raw_spec.starts_with("./") || raw_spec.starts_with("../") {
        let candidate = resolve_relative_posix(from_file, raw_spec)?;
        if workspace_files.contains(&candidate) {
            return Ok(ResolvedImport::WorkspaceFile(candidate));
        }
        return Err(fail(
            "UnresolvedWorkspaceImport",
            from_file,
            format!("无法解析工作区本地导入 \"{raw_spec}\"（目标文件 \"{candidate}\" 不存在）"),
        ));
    }

    let direct_candidate = if raw_spec.ends_with(".gift") {
        raw_spec.to_owned()
    } else {
        format!("{raw_spec}.gift")
    };
    if workspace_files.contains(&direct_candidate) {
        return Ok(ResolvedImport::WorkspaceFile(direct_candidate));
    }

    if is_explicit_local {
        return Err(fail(
            "UnresolvedWorkspaceImport",
            from_file,
            format!("无法解析工作区本地导入 \"{raw_spec}\"（目标文件不存在）"),
        ));
    }

    // External standard spec import (e.g. `"gift/spec/ide"`).
    Ok(ResolvedImport::ExternalSpec(raw_spec.to_owned()))
}

// ============================================================================
// Cross-File Dependency Graph, Kahn's Topological Sort & Cycle Detection
// ============================================================================

/// Error returned when constructing a workspace dependency graph fails.
#[derive(Clone, Debug, Serialize)]
pub enum WorkspaceGraphBuildError {
    Cycle(WorkspaceCycleError),
    Diagnostic(Diagnostic),
}

/// Builds the cross-file dependency graph and runs Kahn's deterministic topological sort.
/// If a cycle exists, halts honestly and returns `WorkspaceGraphBuildError::Cycle` with
/// an exact deterministic Chinese cycle path (`A -> B -> ... -> A`).
pub fn build_dependency_graph(
    workspace: &WorkspaceGiftInput,
) -> Result<WorkspaceDependencyGraph, WorkspaceGraphBuildError> {
    let workspace_files: BTreeSet<String> = workspace.files.keys().cloned().collect();
    let files: Vec<String> = workspace_files.iter().cloned().collect();

    let mut dependencies: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut reverse_dependencies: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut external_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut edge_set: BTreeSet<WorkspaceImportEdge> = BTreeSet::new();

    for f in &files {
        dependencies.insert(f.clone(), BTreeSet::new());
        reverse_dependencies.insert(f.clone(), BTreeSet::new());
    }

    for (from_file, src) in &workspace.files {
        let decls = extract_imports(src).map_err(WorkspaceGraphBuildError::Diagnostic)?;
        for decl in decls {
            match resolve_import_target(from_file, &decl.raw_spec, &workspace_files)
                .map_err(WorkspaceGraphBuildError::Diagnostic)?
            {
                ResolvedImport::WorkspaceFile(to_file) => {
                    dependencies
                        .entry(from_file.clone())
                        .or_default()
                        .insert(to_file.clone());
                    reverse_dependencies
                        .entry(to_file.clone())
                        .or_default()
                        .insert(from_file.clone());
                    edge_set.insert(WorkspaceImportEdge {
                        from_file: from_file.clone(),
                        to_file,
                        alias: decl.alias,
                        raw_spec: decl.raw_spec,
                        line: decl.line,
                    });
                }
                ResolvedImport::ExternalSpec(spec) => {
                    external_imports
                        .entry(from_file.clone())
                        .or_default()
                        .insert(spec);
                }
            }
        }
    }

    // Kahn's deterministic topological sort (bottom-up: dependencies before dependents).
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut ready: BTreeSet<String> = BTreeSet::new();
    for f in &files {
        let deg = dependencies.get(f).map_or(0, BTreeSet::len);
        in_degree.insert(f.clone(), deg);
        if deg == 0 {
            ready.insert(f.clone());
        }
    }

    let mut topo_order: Vec<String> = Vec::with_capacity(files.len());
    while let Some(u) = ready.pop_first() {
        topo_order.push(u.clone());
        if let Some(dependents) = reverse_dependencies.get(&u) {
            for v in dependents {
                if let Some(deg) = in_degree.get_mut(v) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(v.clone());
                    }
                }
            }
        }
    }

    if topo_order.len() < files.len() {
        let remaining: BTreeSet<String> = in_degree
            .iter()
            .filter(|&(_, &deg)| deg > 0)
            .map(|(f, _)| f.clone())
            .collect();
        let cycle_path = find_deterministic_cycle(&remaining, &dependencies);
        let message = format!(
            "检测到跨文件循环依赖，编译器诚实停机：{}",
            cycle_path.join(" -> ")
        );
        return Err(WorkspaceGraphBuildError::Cycle(WorkspaceCycleError {
            cycle_path,
            message,
        }));
    }

    Ok(WorkspaceDependencyGraph {
        schema: "gift.workspace-dependency-graph/1".to_owned(),
        files,
        dependencies,
        reverse_dependencies,
        external_imports,
        edges: edge_set.into_iter().collect(),
        topo_order,
    })
}

fn find_deterministic_cycle(
    remaining: &BTreeSet<String>,
    dependencies: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    fn dfs(
        node: &str,
        remaining: &BTreeSet<String>,
        dependencies: &BTreeMap<String, BTreeSet<String>>,
        color: &mut BTreeMap<String, u8>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        color.insert(node.to_owned(), 1);
        stack.push(node.to_owned());
        if let Some(deps) = dependencies.get(node) {
            for next in deps {
                if !remaining.contains(next) {
                    continue;
                }
                match color.get(next).copied().unwrap_or(0) {
                    1 => {
                        if let Some(pos) = stack.iter().position(|x| x == next) {
                            let mut cycle = stack[pos..].to_vec();
                            cycle.push(next.clone());
                            return Some(cycle);
                        }
                    }
                    0 => {
                        if let Some(found) = dfs(next, remaining, dependencies, color, stack) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        color.insert(node.to_owned(), 2);
        None
    }

    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    for start in remaining {
        if color.get(start).copied().unwrap_or(0) == 0 {
            if let Some(cycle) = dfs(start, remaining, dependencies, &mut color, &mut stack) {
                return cycle;
            }
        }
    }
    remaining.iter().cloned().collect()
}

// ============================================================================
// R4 Transitive Invalidation (Forward Dependency Closure)
// ============================================================================

/// Computes the exact R4 transitive invalidation closure when one or more files change.
/// Walks `graph.reverse_dependencies` deterministically using `BTreeSet` / `VecDeque`
/// so only directly changed files and their transitive downstream dependents are scheduled
/// for recompilation, avoiding blind full-workspace rebuilds.
pub fn compute_transitive_invalidation(
    graph: &WorkspaceDependencyGraph,
    changed_files: &BTreeSet<String>,
) -> TransitiveInvalidationPlan {
    let all_files: BTreeSet<String> = graph.files.iter().cloned().collect();
    let direct_changed: BTreeSet<String> = changed_files
        .iter()
        .filter(|f| all_files.contains(*f))
        .cloned()
        .collect();

    let mut invalidated_files: BTreeSet<String> = BTreeSet::new();
    let mut invalidation_paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();

    for seed in &direct_changed {
        invalidated_files.insert(seed.clone());
        invalidation_paths.insert(seed.clone(), vec![seed.clone()]);
        queue.push_back(seed.clone());
    }

    while let Some(current) = queue.pop_front() {
        let current_path = invalidation_paths
            .get(&current)
            .cloned()
            .unwrap_or_else(|| vec![current.clone()]);
        if let Some(dependents) = graph.reverse_dependencies.get(&current) {
            for dep in dependents {
                if invalidated_files.insert(dep.clone()) {
                    let mut next_path = current_path.clone();
                    next_path.push(dep.clone());
                    invalidation_paths.insert(dep.clone(), next_path);
                    queue.push_back(dep.clone());
                }
            }
        }
    }

    let downstream_affected: BTreeSet<String> = invalidated_files
        .difference(&direct_changed)
        .cloned()
        .collect();
    let unaffected_files: BTreeSet<String> = all_files
        .difference(&invalidated_files)
        .cloned()
        .collect();
    let recompile_order: Vec<String> = graph
        .topo_order
        .iter()
        .filter(|f| invalidated_files.contains(*f))
        .cloned()
        .collect();

    // Keep causal paths strictly for downstream affected modules.
    let downstream_paths: BTreeMap<String, Vec<String>> = invalidation_paths
        .into_iter()
        .filter(|(k, _)| downstream_affected.contains(k))
        .collect();

    let avoided_full_rebuild = !unaffected_files.is_empty() && !invalidated_files.is_empty();

    TransitiveInvalidationPlan {
        schema: "gift.workspace-transitive-invalidation/1".to_owned(),
        direct_changed,
        downstream_affected,
        invalidated_files,
        unaffected_files,
        recompile_order,
        invalidation_paths: downstream_paths,
        avoided_full_rebuild,
    }
}

// ============================================================================
// Unified Workspace Architecture Graph & Deterministic Diff
// ============================================================================

/// Projects a validated multi-file `.gift` workspace into a unified `WorkspaceArchitectureGraph`.
pub fn project_workspace_architecture_graph(
    workspace: &WorkspaceGiftInput,
) -> Result<WorkspaceArchitectureGraph, WorkspaceGraphBuildError> {
    let dependency_graph = build_dependency_graph(workspace)?;
    let profiles = ProfileRegistry::new();
    let hole_bindings = BTreeMap::new();

    let mut module_graphs: BTreeMap<String, ArchitectureGraph> = BTreeMap::new();
    let mut module_revisions: BTreeMap<String, String> = BTreeMap::new();
    let mut unified_node_map: BTreeMap<String, GraphNode> = BTreeMap::new();
    let mut unified_edge_set: BTreeSet<GraphEdge> = BTreeSet::new();

    let mut total_monotonic_count = 0usize;
    let mut total_coordination_required_count = 0usize;
    let mut unprotected_points: BTreeSet<String> = BTreeSet::new();

    for file in &dependency_graph.topo_order {
        let src = workspace
            .files
            .get(file)
            .expect("topo_order file must exist in workspace");
        let rev = crate::digest(src.as_bytes());
        module_revisions.insert(file.clone(), rev);

        let (resolved_src, _) = materialize_cross_file_types(file, src, &dependency_graph, workspace);
        let desugared = parse_and_desugar(&resolved_src, file, &profiles, &hole_bindings)
            .map_err(WorkspaceGraphBuildError::Diagnostic)?;
        let graph = project_architecture_graph(&desugared, &[]);

        total_monotonic_count += graph.calm_report.monotonic_count;
        total_coordination_required_count += graph.calm_report.coordination_required_count;
        for pt in &graph.calm_report.unprotected_coordination_points {
            unprotected_points.insert(format!("{file}::{pt}"));
        }

        let mod_node_id = format!("module:{file}");
        unified_node_map.insert(
            mod_node_id.clone(),
            GraphNode {
                id: mod_node_id.clone(),
                label: format!("{file} ({})", graph.module_id),
                kind: GraphNodeKind::Design,
                origin: None,
            },
        );

        for node in &graph.nodes {
            let namespaced_id = format!("{file}::{}", node.id);
            unified_node_map.insert(
                namespaced_id.clone(),
                GraphNode {
                    id: namespaced_id.clone(),
                    label: format!("[{file}] {}", node.label),
                    kind: node.kind,
                    origin: node.origin.clone(),
                },
            );
            if node.kind == GraphNodeKind::Design {
                unified_edge_set.insert(GraphEdge {
                    from: mod_node_id.clone(),
                    to: namespaced_id,
                    kind: GraphEdgeKind::Owns,
                    label: Some("contains".to_owned()),
                });
            }
        }

        for edge in &graph.edges {
            unified_edge_set.insert(GraphEdge {
                from: format!("{file}::{}", edge.from),
                to: format!("{file}::{}", edge.to),
                kind: edge.kind,
                label: edge.label.clone(),
            });
        }

        module_graphs.insert(file.clone(), graph);
    }

    for imp in &dependency_graph.edges {
        unified_edge_set.insert(GraphEdge {
            from: format!("module:{}", imp.from_file),
            to: format!("module:{}", imp.to_file),
            kind: GraphEdgeKind::DependsOn,
            label: Some(format!("import as {}", imp.alias)),
        });
    }

    let unified_nodes: Vec<GraphNode> = unified_node_map.into_values().collect();
    let unified_edges: Vec<GraphEdge> = unified_edge_set.into_iter().collect();
    let unified_mermaid = render_mermaid(&unified_nodes, &unified_edges);
    let unprotected_coordination_points: Vec<String> = unprotected_points.into_iter().collect();
    let all_coordination_points_authorized = unprotected_coordination_points.is_empty();

    Ok(WorkspaceArchitectureGraph {
        schema: "gift.workspace-architecture-graph/1".to_owned(),
        topo_order: dependency_graph.topo_order.clone(),
        module_graphs,
        dependency_graph,
        unified_nodes,
        unified_edges,
        unified_mermaid,
        workspace_calm_summary: WorkspaceCalmSummary {
            total_monotonic_count,
            total_coordination_required_count,
            unprotected_coordination_points,
            all_coordination_points_authorized,
        },
        module_revisions,
    })
}

/// Computes a deterministic, bit-identical diff between two `WorkspaceArchitectureGraph`s,
/// including per-module architecture diffs, cross-file import edge changes, and R4
/// transitive invalidation planning.
pub fn diff_workspace_graphs(
    before: &WorkspaceArchitectureGraph,
    after: &WorkspaceArchitectureGraph,
) -> WorkspaceGraphDiff {
    let before_files: BTreeSet<String> = before.module_graphs.keys().cloned().collect();
    let after_files: BTreeSet<String> = after.module_graphs.keys().cloned().collect();

    let added_files: Vec<String> = after_files.difference(&before_files).cloned().collect();
    let removed_files: Vec<String> = before_files.difference(&after_files).cloned().collect();

    let mut modified_files = Vec::new();
    let mut unchanged_files = Vec::new();
    let mut per_module_diffs: BTreeMap<String, ArchitectureGraphDiff> = BTreeMap::new();

    for file in before_files.intersection(&after_files) {
        let before_rev = before.module_revisions.get(file);
        let after_rev = after.module_revisions.get(file);
        let b_graph = &before.module_graphs[file];
        let a_graph = &after.module_graphs[file];
        let mod_diff = diff_architecture_graphs(b_graph, a_graph);
        let rev_changed = before_rev != after_rev;
        if rev_changed || !mod_diff.is_empty() {
            modified_files.push(file.clone());
            if !mod_diff.is_empty() {
                per_module_diffs.insert(file.clone(), mod_diff);
            }
        } else {
            unchanged_files.push(file.clone());
        }
    }

    let before_imp: BTreeSet<WorkspaceImportEdge> =
        before.dependency_graph.edges.iter().cloned().collect();
    let after_imp: BTreeSet<WorkspaceImportEdge> =
        after.dependency_graph.edges.iter().cloned().collect();
    let added_import_edges: Vec<WorkspaceImportEdge> =
        after_imp.difference(&before_imp).cloned().collect();
    let removed_import_edges: Vec<WorkspaceImportEdge> =
        before_imp.difference(&after_imp).cloned().collect();

    let before_nodes: BTreeMap<&str, &GraphNode> = before
        .unified_nodes
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();
    let after_nodes: BTreeMap<&str, &GraphNode> = after
        .unified_nodes
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();

    let unified_added_nodes: Vec<GraphNode> = after_nodes
        .iter()
        .filter(|(id, _)| !before_nodes.contains_key(*id))
        .map(|(_, node)| (*node).clone())
        .collect();
    let unified_removed_nodes: Vec<GraphNode> = before_nodes
        .iter()
        .filter(|(id, _)| !after_nodes.contains_key(*id))
        .map(|(_, node)| (*node).clone())
        .collect();

    let before_edges: BTreeSet<GraphEdge> = before.unified_edges.iter().cloned().collect();
    let after_edges: BTreeSet<GraphEdge> = after.unified_edges.iter().cloned().collect();
    let unified_added_edges: Vec<GraphEdge> =
        after_edges.difference(&before_edges).cloned().collect();
    let unified_removed_edges: Vec<GraphEdge> =
        before_edges.difference(&after_edges).cloned().collect();

    // Seed R4 transitive invalidation with all modified and added files in `after`.
    let mut invalidation_seeds: BTreeSet<String> = BTreeSet::new();
    for f in &modified_files {
        invalidation_seeds.insert(f.clone());
    }
    for f in &added_files {
        invalidation_seeds.insert(f.clone());
    }
    let transitive_invalidation =
        compute_transitive_invalidation(&after.dependency_graph, &invalidation_seeds);

    let is_empty = added_files.is_empty()
        && removed_files.is_empty()
        && modified_files.is_empty()
        && added_import_edges.is_empty()
        && removed_import_edges.is_empty()
        && per_module_diffs.is_empty()
        && unified_added_nodes.is_empty()
        && unified_removed_nodes.is_empty()
        && unified_added_edges.is_empty()
        && unified_removed_edges.is_empty();

    WorkspaceGraphDiff {
        schema: "gift.workspace-architecture-graph-diff/1".to_owned(),
        added_files,
        removed_files,
        modified_files,
        unchanged_files,
        added_import_edges,
        removed_import_edges,
        per_module_diffs,
        unified_added_nodes,
        unified_removed_nodes,
        unified_added_edges,
        unified_removed_edges,
        transitive_invalidation,
        is_empty,
    }
}

// ============================================================================
// Multi-File Workspace Compilation (Rust-Only M1+)
// ============================================================================

fn sanitize_rust_mod_ident(file_path: &str) -> String {
    let stem = file_path.strip_suffix(".gift").unwrap_or(file_path);
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "mod_");
    }
    out
}


// ============================================================================
// Cross-File `record` / `enum` Type Resolution (Line-Number Preserving)
// ============================================================================

/// Extracts top-level `record <Name> { ... }` and `enum <Name> { ... }` declarations
/// from a `.gift` source string in deterministic name order.
pub fn extract_top_level_type_decls(src: &str) -> BTreeMap<String, String> {
    let mut decls = BTreeMap::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut brace_depth = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if brace_depth == 0 && (b.is_ascii_alphabetic() || b == b'_') {
            let kw_start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let kw = &src[kw_start..i];
            if kw == "record" || kw == "enum" {
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let name_start = j;
                while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                let name = &src[name_start..j];
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if !name.is_empty() && j < bytes.len() && bytes[j] == b'{' {
                    let mut depth = 0usize;
                    while j < bytes.len() {
                        if bytes[j] == b'{' {
                            depth += 1;
                        } else if bytes[j] == b'}' {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        j += 1;
                    }
                    decls.insert(name.to_owned(), src[kw_start..j].to_owned());
                    i = j;
                    continue;
                }
            }
            continue;
        }
        i += 1;
    }
    decls
}

/// Resolves cross-file `record`/`enum` references for `file` from its transitive upstream
/// imports while preserving 100% of original line numbers in `file` (imported type blocks
/// are appended strictly after the end of `file`, and any `alias.TypeName` qualification
/// is normalized in-place on the same line).
pub fn materialize_cross_file_types(
    file: &str,
    src: &str,
    dep_graph: &WorkspaceDependencyGraph,
    workspace: &WorkspaceGiftInput,
) -> (String, Vec<String>) {
    // Collect transitive upstream files in deterministic topological order.
    let mut upstream_set: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = dep_graph
        .dependencies
        .get(file)
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    while let Some(u) = stack.pop() {
        if upstream_set.insert(u.clone()) {
            if let Some(parents) = dep_graph.dependencies.get(&u) {
                for p in parents {
                    stack.push(p.clone());
                }
            }
        }
    }
    if upstream_set.is_empty() {
        return (src.to_owned(), Vec::new());
    }

    let local_types = extract_top_level_type_decls(src);
    let mut upstream_types: BTreeMap<String, String> = BTreeMap::new();
    for up_file in &dep_graph.topo_order {
        if !upstream_set.contains(up_file) {
            continue;
        }
        if let Some(up_src) = workspace.files.get(up_file) {
            for (tname, tdecl) in extract_top_level_type_decls(up_src) {
                if !local_types.contains_key(&tname) {
                    upstream_types.entry(tname).or_insert(tdecl);
                }
            }
        }
    }
    if upstream_types.is_empty() {
        return (src.to_owned(), Vec::new());
    }

    // Rewrite `alias.TypeName` -> `TypeName` in-place on the same line for direct imports.
    let mut effective_src = src.to_owned();
    for edge in &dep_graph.edges {
        if edge.from_file == file {
            for tname in upstream_types.keys() {
                let qualified = format!("{}.{tname}", edge.alias);
                effective_src = replace_qualified_ident_token_aware(&effective_src, &qualified, tname);
            }
        }
    }

    // Fixpoint-collect all upstream types referenced directly or transitively by `effective_src`.
    let mut needed: BTreeSet<String> = BTreeSet::new();
    let mut changed = true;
    while changed {
        changed = false;
        let scan_pool: Vec<String> = std::iter::once(effective_src.clone())
            .chain(needed.iter().filter_map(|k| upstream_types.get(k).cloned()))
            .collect();
        for (tname, _) in &upstream_types {
            if needed.contains(tname) {
                continue;
            }
            if scan_pool.iter().any(|text| contains_ident_token_aware(text, tname.as_str())) {
                needed.insert(tname.clone());
                changed = true;
            }
        }
    }

    if needed.is_empty() {
        return (effective_src, Vec::new());
    }

    // Append needed upstream type declarations strictly AFTER all original lines so line numbers never shift.
    if !effective_src.ends_with('\n') {
        effective_src.push('\n');
    }
    let mut resolved_names = Vec::new();
    for tname in &needed {
        if let Some(decl) = upstream_types.get(tname) {
            effective_src.push_str("\n// [cross-file resolved type]\n");
            effective_src.push_str(decl);
            effective_src.push('\n');
            resolved_names.push(tname.clone());
        }
    }
    (effective_src, resolved_names)
}

fn strip_crate_level_attrs(src: &str) -> String {
    let mut lines = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("#![crate_name")
            || trimmed.starts_with("#![crate_type")
            || trimmed.starts_with("#![forbid(unsafe_code)]")
        {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n")
}

struct SingleCompilePayload {
    verdict: M0BoundaryVerdict,
    dlf_class: DlfClass,
    dlf_certificate: DlfProofCertificate,
    artifacts: Vec<Artifact>,
    diagnostics: Vec<BusinessDiagnostic>,
    unresolved_holes: Vec<UnresolvedHoleRecord>,
    architecture_graph: ArchitectureGraph,
}

#[derive(Deserialize)]
#[serde(tag = "tag", rename_all = "snake_case")]
enum VerdictWire {
    Complete,
    Halted {
        categories: Vec<M0BoundaryCategory>,
        needs_count: usize,
        problems_count: usize,
    },
}

impl From<VerdictWire> for M0BoundaryVerdict {
    fn from(w: VerdictWire) -> Self {
        match w {
            VerdictWire::Complete => M0BoundaryVerdict::Complete,
            VerdictWire::Halted { categories, needs_count, problems_count } => {
                M0BoundaryVerdict::Halted { categories, needs_count, problems_count }
            }
        }
    }
}

#[derive(Deserialize)]
struct ArtifactWire {
    path: String,
    content: String,
}

impl From<ArtifactWire> for Artifact {
    fn from(w: ArtifactWire) -> Self {
        Artifact {
            path: w.path,
            content: w.content,
        }
    }
}

/// Compiles a multi-file `.gift` workspace in deterministic Kahn topological order.
/// - On cycle detection: halts honestly with `verdict = Halted` and clear Chinese cycle path.
/// - On unresolved local import: halts honestly with `verdict = Halted` and clean Chinese diagnostic.
/// - On success: compiles every module via M1 Rust-Only target and emits a unified multi-module
///   Rust workspace crate (`lib.rs` + per-module `.rs` files in topological order).
pub fn compile_workspace(workspace: &WorkspaceGiftInput) -> Result<WorkspaceCompileReport, Diagnostic> {
    let dep_graph = match build_dependency_graph(workspace) {
        Ok(g) => g,
        Err(WorkspaceGraphBuildError::Cycle(cycle_err)) => {
            let locations: Vec<BusinessLocation> = cycle_err
                .cycle_path
                .iter()
                .map(|file| BusinessLocation {
                    file: file.clone(),
                    line: 1,
                    column: 1,
                    clause_name: file.clone(),
                    clause_kind: ClauseKind::Design,
                    via_sugar: Vec::new(),
                })
                .collect();
            let diag = BusinessDiagnostic {
                category: M0BoundaryCategory::SemanticRejection,
                severity: BlameSeverity::HardConflict,
                summary: cycle_err.message.clone(),
                locations,
                remediation: Some(
                    "请拆分或解除上述模块间的循环引用，使工作区依赖形成有向无环图。".to_owned(),
                ),
            };
            return Ok(WorkspaceCompileReport {
                schema: "gift.workspace-rust-compile/1".to_owned(),
                verdict: M0BoundaryVerdict::Halted {
                    categories: vec![M0BoundaryCategory::SemanticRejection],
                    needs_count: 1,
                    problems_count: 1,
                },
                topo_order: Vec::new(),
                modules: BTreeMap::new(),
                workspace_artifacts: Vec::new(),
                cycle_error: Some(cycle_err),
                diagnostics: vec![diag],
                architecture_graph: None,
            });
        }
        Err(WorkspaceGraphBuildError::Diagnostic(diag)) => {
            let bdiag = BusinessDiagnostic {
                category: M0BoundaryCategory::UnresolvedInput,
                severity: BlameSeverity::BoundaryHalt,
                summary: format!("工作区依赖解析失败：{}", diag.message),
                locations: if diag.path.is_empty() {
                    Vec::new()
                } else {
                    vec![BusinessLocation {
                        file: diag.path.clone(),
                        line: 1,
                        column: 1,
                        clause_name: diag.path.clone(),
                        clause_kind: ClauseKind::Design,
                        via_sugar: Vec::new(),
                    }]
                },
                remediation: Some(
                    "请检查导入路径是否正确，并确保被引用的 .gift 文件位于工作区目录内。".to_owned(),
                ),
            };
            return Ok(WorkspaceCompileReport {
                schema: "gift.workspace-rust-compile/1".to_owned(),
                verdict: M0BoundaryVerdict::Halted {
                    categories: vec![M0BoundaryCategory::UnresolvedInput],
                    needs_count: 1,
                    problems_count: 1,
                },
                topo_order: Vec::new(),
                modules: BTreeMap::new(),
                workspace_artifacts: Vec::new(),
                cycle_error: None,
                diagnostics: vec![bdiag],
                architecture_graph: None,
            });
        }
    };

    let arch_graph = match project_workspace_architecture_graph(workspace) {
        Ok(g) => g,
        Err(WorkspaceGraphBuildError::Diagnostic(d)) => return Err(d),
        Err(WorkspaceGraphBuildError::Cycle(c)) => {
            return Err(fail("WorkspaceImportCycle", "", c.message));
        }
    };

    let mut modules: BTreeMap<String, WorkspaceModuleCompileResult> = BTreeMap::new();
    let mut all_diagnostics: Vec<BusinessDiagnostic> = Vec::new();
    let mut halted_categories: BTreeSet<M0BoundaryCategory> = BTreeSet::new();
    let mut total_needs = 0usize;
    let mut total_problems = 0usize;
    let mut all_complete = true;

    for file in &dep_graph.topo_order {
        let src = workspace
            .files
            .get(file)
            .expect("topo_order file must exist");
        let mod_ident = sanitize_rust_mod_ident(file);
        let (resolved_src, _) = materialize_cross_file_types(file, src, &dep_graph, workspace);
        let req = json!({
            "schema": "gift.m1-compile-request/1",
            "locator": file,
            "crate_name": mod_ident,
            "source": resolved_src,
        });
        let req_bytes =
            serde_json::to_vec(&req).map_err(|e| fail("OutputFailure", file, e.to_string()))?;
        let resp_bytes = compile_gift_request_json(&req_bytes)?;
        let raw_val: Value = serde_json::from_slice(&resp_bytes)
            .map_err(|e| fail("OutputFailure", file, e.to_string()))?;

        let artifacts_wire: Vec<ArtifactWire> =
            serde_json::from_value(raw_val["artifacts"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?;
        let artifacts: Vec<Artifact> = artifacts_wire.into_iter().map(Artifact::from).collect();

        let verdict_wire: VerdictWire = serde_json::from_value(raw_val["verdict"].clone())
            .map_err(|e| fail("OutputFailure", file, e.to_string()))?;
        let payload = SingleCompilePayload {
            verdict: verdict_wire.into(),
            dlf_class: serde_json::from_value(raw_val["dlf_class"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?,
            dlf_certificate: serde_json::from_value(raw_val["dlf_certificate"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?,
            artifacts,
            diagnostics: serde_json::from_value(raw_val["diagnostics"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?,
            unresolved_holes: serde_json::from_value(raw_val["unresolved_holes"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?,
            architecture_graph: serde_json::from_value(raw_val["architecture_graph"].clone())
                .map_err(|e| fail("OutputFailure", file, e.to_string()))?,
        };

        if let M0BoundaryVerdict::Halted {
            categories,
            needs_count,
            problems_count,
        } = &payload.verdict
        {
            all_complete = false;
            for c in categories {
                halted_categories.insert(*c);
            }
            total_needs += needs_count;
            total_problems += problems_count;
        }
        all_diagnostics.extend(payload.diagnostics.clone());

        let source_revision = crate::digest(src.as_bytes());
        modules.insert(
            file.clone(),
            WorkspaceModuleCompileResult {
                file: file.clone(),
                module_id: payload.architecture_graph.module_id,
                rust_module_ident: mod_ident,
                source_revision,
                verdict: payload.verdict,
                dlf_class: payload.dlf_class,
                dlf_certificate: payload.dlf_certificate,
                artifacts: payload.artifacts,
                diagnostics: payload.diagnostics,
                unresolved_holes: payload.unresolved_holes,
            },
        );
    }

    let workspace_verdict = if all_complete {
        M0BoundaryVerdict::Complete
    } else {
        M0BoundaryVerdict::Halted {
            categories: halted_categories.into_iter().collect(),
            needs_count: total_needs,
            problems_count: total_problems,
        }
    };

    let mut workspace_artifacts = Vec::new();
    if all_complete {
        let mut root_lib = String::from(
            "// Generated by gift-author-kernel (M1 Multi-File Workspace, Rust-Only, Zero-AI-Inside-Compiler)\n\
             #![forbid(unsafe_code)]\n\n",
        );
        for file in &dep_graph.topo_order {
            if let Some(m) = modules.get(file) {
                if let Some(lib_art) = m.artifacts.iter().find(|a| a.path == "lib.rs") {
                    let mod_ident = &m.rust_module_ident;
                    root_lib.push_str(&format!("pub mod {mod_ident};\n"));
                    workspace_artifacts.push(Artifact {
                        path: format!("{mod_ident}.rs"),
                        content: strip_crate_level_attrs(&lib_art.content),
                    });
                }
            }
        }
        workspace_artifacts.insert(
            0,
            Artifact {
                path: "lib.rs".to_owned(),
                content: root_lib,
            },
        );
    }

    Ok(WorkspaceCompileReport {
        schema: "gift.workspace-rust-compile/1".to_owned(),
        verdict: workspace_verdict,
        topo_order: dep_graph.topo_order,
        modules,
        workspace_artifacts,
        cycle_error: None,
        diagnostics: all_diagnostics,
        architecture_graph: Some(arch_graph),
    })
}

// ============================================================================
// CLI Entry Points (`--compile-workspace <dir>` & `--diff-workspace <old> <new>`)
// ============================================================================

/// CLI entry point for `--compile-workspace <dir>`, returning bit-identical JSON bytes.
pub fn compile_workspace_dir_json(dir: &Path) -> Result<Vec<u8>, Diagnostic> {
    let input = WorkspaceGiftInput::load_from_dir(dir)?;
    let report = compile_workspace(&input)?;
    serde_json::to_vec(&report).map_err(|e| fail("OutputFailure", "", e.to_string()))
}

/// CLI entry point for `--diff-workspace <old_dir> <new_dir>`, returning bit-identical JSON bytes.
pub fn diff_workspace_dirs_json(old_dir: &Path, new_dir: &Path) -> Result<Vec<u8>, Diagnostic> {
    let old_ws = WorkspaceGiftInput::load_from_dir(old_dir)?;
    let new_ws = WorkspaceGiftInput::load_from_dir(new_dir)?;
    let old_graph = project_workspace_architecture_graph(&old_ws).map_err(|err| match err {
        WorkspaceGraphBuildError::Cycle(c) => fail("WorkspaceImportCycle", "", c.message),
        WorkspaceGraphBuildError::Diagnostic(d) => d,
    })?;
    let new_graph = project_workspace_architecture_graph(&new_ws).map_err(|err| match err {
        WorkspaceGraphBuildError::Cycle(c) => fail("WorkspaceImportCycle", "", c.message),
        WorkspaceGraphBuildError::Diagnostic(d) => d,
    })?;
    let diff = diff_workspace_graphs(&old_graph, &new_graph);
    serde_json::to_vec(&diff).map_err(|e| fail("OutputFailure", "", e.to_string()))
}


fn is_gift_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Token-boundary-aware replacement of `needle` (e.g. `alias.TypeName`) skipping comments & strings.
pub fn replace_qualified_ident_token_aware(src: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return src.to_owned();
    }
    let bytes = src.as_bytes();
    let nbytes = needle.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_str = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while i < bytes.len() {
        if in_line_comment {
            if bytes[i] == b'\n' {
                in_line_comment = false;
            }
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        if in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                out.push_str("*/");
                i += 2;
                in_block_comment = false;
            } else {
                out.push(bytes[i] as char);
                i += 1;
            }
            continue;
        }
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i] as char);
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            in_line_comment = true;
            out.push_str("//");
            i += 2;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            in_block_comment = true;
            out.push_str("/*");
            i += 2;
            continue;
        }
        if i + nbytes.len() <= bytes.len() && &bytes[i..i + nbytes.len()] == nbytes {
            let prev_ok = i == 0 || !is_gift_ident_byte(bytes[i - 1]);
            let next_ok = i + nbytes.len() == bytes.len() || !is_gift_ident_byte(bytes[i + nbytes.len()]);
            if prev_ok && next_ok {
                out.push_str(replacement);
                i += nbytes.len();
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Token-boundary-aware whole-identifier search skipping comments & strings.
pub fn contains_ident_token_aware(src: &str, ident: &str) -> bool {
    replace_qualified_ident_token_aware(src, ident, "\u{0000}") != src
}
