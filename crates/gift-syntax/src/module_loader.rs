// SPDX-License-Identifier: MPL-2.0
//! Multi-file module graph resolution, `std.*` standard library linking, and
//! reachability-based dead-function tree-shaking for Gift Core v1.0 (`gift-syntax`).
//!
//! Supports both canonical Gift v1.0 `bind` imports (`bind std.core.math`,
//! `bind std.core.math.{gcd_i64, clamp_i64}`, `bind ./helper`) and `use`
//! import directives (`use std.core.math`, `use std.core.math.{...}`,
//! `use ./helper`, `use ../shared`).
//!
//! Resolution is strictly fail-closed (`NotFound`, `CycleDetected`, `MissingSymbol`,
//! `ParseError`). Modules are merged in deterministic topological order (dependencies
//! strictly before dependents) and tree-shaken from `main` plus contract/exported roots.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::{env, fmt, fs};

use crate::cst::{CstElement, CstNode, CstToken, SyntaxKind};
use crate::parser::parse;

/// Environment variable overriding the `std/` standard library root directory.
pub const GIFT_STD_DIR_ENV: &str = "GIFT_STD_DIR";

/// Known subdirectories under `std/` searched when resolving two-segment `std.<mod>` imports.
const STD_CATEGORIES: [&str; 5] = ["core", "data", "dist", "math", "sys"];

/// Reachability-based dead-function tree-shaking statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TreeShakeStats {
    /// Total number of `fn` declarations across all loaded modules before pruning.
    pub total_fns: usize,
    /// Number of `fn` declarations retained as reachable from roots.
    pub kept_fns: usize,
    /// Number of dead `fn` declarations pruned (`total_fns - kept_fns`).
    pub pruned_fns: usize,
}

/// Parsed representation of a single module import directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportTarget {
    /// Standard library import such as `std.core.math` -> `["core", "math"]`.
    Std(Vec<String>),
    /// Relative filesystem import such as `./helper` or `../common/util`.
    Relative(String),
}

/// A parsed import directive extracted from a Gift source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDirective {
    /// Raw directive text as written in source.
    pub raw: String,
    /// Resolved target kind (`std.*` or relative path).
    pub target: ImportTarget,
    /// Optional explicit symbol list from `.{a, b}` imports.
    pub symbols: Vec<String>,
    /// Optional module alias (`: alias` or `as alias`).
    pub alias: Option<String>,
}

/// Metadata for a single module loaded in topological order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedModuleInfo {
    /// Canonicalized (or normalized) filesystem path of the module.
    pub path: PathBuf,
    /// Human-readable module identifier (e.g. `std.core.math` or file stem).
    pub module_id: String,
    /// Raw import directives declared by this module.
    pub imports: Vec<String>,
    /// Number of `fn` declarations in this module before tree-shaking.
    pub total_fns: usize,
    /// Number of `fn` declarations kept from this module after tree-shaking.
    pub kept_fns: usize,
}

/// Complete output of multi-file module loading, merging, and tree-shaking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProgram {
    /// Entry file path.
    pub entry_path: PathBuf,
    /// Loaded modules in deterministic topological order (dependencies before dependents).
    pub module_order: Vec<LoadedModuleInfo>,
    /// Unified, tree-shaken Gift Core v1.0 source ready for frontend compilation.
    pub merged_source: String,
    /// Dead-function tree-shaking statistics.
    pub tree_shake: TreeShakeStats,
}

/// Fail-closed errors returned by [`ModuleLoader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleLoadError {
    /// Failed to read a source file from disk.
    IoError { path: PathBuf, message: String },
    /// An import target could not be resolved to an existing `.gift` file.
    NotFound {
        import_spec: String,
        from_file: PathBuf,
        searched: Vec<PathBuf>,
    },
    /// A cyclic dependency was detected while traversing imports.
    CycleDetected { cycle: Vec<PathBuf> },
    /// An explicitly imported symbol (`mod.{sym}`) does not exist in the target module.
    MissingSymbol {
        symbol: String,
        import_spec: String,
        target_path: PathBuf,
    },
    /// A loaded module failed to parse cleanly.
    ParseError {
        path: PathBuf,
        error_count: usize,
        first_message: String,
    },
}

impl fmt::Display for ModuleLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let join_paths = |paths: &[PathBuf], sep: &str| -> String {
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(sep)
        };
        match self {
            Self::IoError { path, message } => {
                write!(f, "failed to read module `{}`: {message}", path.display())
            }
            Self::NotFound {
                import_spec,
                from_file,
                searched,
            } => {
                let tried = if searched.is_empty() {
                    String::from("<none>")
                } else {
                    join_paths(searched, ", ")
                };
                write!(
                    f,
                    "unresolved module import `{import_spec}` from `{}` (searched: {tried})",
                    from_file.display()
                )
            }
            Self::CycleDetected { cycle } => write!(
                f,
                "cyclic module import detected: {}",
                join_paths(cycle, " -> ")
            ),
            Self::MissingSymbol {
                symbol,
                import_spec,
                target_path,
            } => {
                write!(
                    f,
                    "imported symbol `{symbol}` from `{import_spec}` not found in `{}`",
                    target_path.display()
                )
            }
            Self::ParseError {
                path,
                error_count,
                first_message,
            } => {
                write!(
                    f,
                    "parse failed in module `{}` ({error_count} error(s)): {first_message}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for ModuleLoadError {}

/// Multi-file Gift module resolver, linker, and dead-function tree-shaker.
#[derive(Debug, Clone, Default)]
pub struct ModuleLoader {
    /// Optional explicit `std/` directory override (takes precedence over `GIFT_STD_DIR`).
    std_dir: Option<PathBuf>,
    /// Additional exported function roots preserved during tree-shaking.
    extra_roots: BTreeSet<String>,
}

impl ModuleLoader {
    /// Creates a new `ModuleLoader` using automatic `std/` discovery (`GIFT_STD_DIR`,
    /// ancestor search from entry file, and ancestor search from CWD).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures an explicit `std/` standard library root directory.
    #[must_use]
    pub fn with_std_dir(mut self, std_dir: impl Into<PathBuf>) -> Self {
        self.std_dir = Some(std_dir.into());
        self
    }

    /// Registers an additional function name to retain as a reachability root.
    #[must_use]
    pub fn with_extra_root(mut self, fn_name: impl Into<String>) -> Self {
        self.extra_roots.insert(fn_name.into());
        self
    }

    /// Loads `entry_path` and all transitive dependencies, returning a merged,
    /// tree-shaken [`LoadedProgram`].
    ///
    /// # Errors
    /// Returns [`ModuleLoadError`] if reading `entry_path` or any transitive import fails,
    /// or if an import cycle, missing symbol, or invalid module syntax is encountered.
    pub fn load_file(
        &self,
        entry_path: impl AsRef<Path>,
    ) -> Result<LoadedProgram, ModuleLoadError> {
        let entry = entry_path.as_ref();
        let src = fs::read_to_string(entry).map_err(|e| ModuleLoadError::IoError {
            path: entry.to_path_buf(),
            message: e.to_string(),
        })?;
        self.load_source_with_path(entry, &src)
    }

    /// Loads a program from already-read entry source text anchored at `entry_path`
    /// (used for relative imports and `std/` ancestor discovery).
    ///
    /// # Errors
    /// Returns [`ModuleLoadError`] if any transitive import cannot be resolved, forms a cycle,
    /// or fails parsing.
    pub fn load_source_with_path(
        &self,
        entry_path: impl AsRef<Path>,
        entry_src: &str,
    ) -> Result<LoadedProgram, ModuleLoadError> {
        let canonical_entry = canonicalize_or_normalize(entry_path.as_ref());
        let resolved_std = self.discover_std_dir(&canonical_entry);
        let (mut visiting, mut visited, mut topo_modules) =
            (Vec::new(), BTreeSet::new(), Vec::new());

        self.load_recursive(
            &canonical_entry,
            Some(entry_src),
            resolved_std.as_deref(),
            &mut visiting,
            &mut visited,
            &mut topo_modules,
        )?;
        Ok(merge_and_tree_shake(
            canonical_entry,
            entry_src,
            topo_modules,
            &self.extra_roots,
        ))
    }

    fn discover_std_dir(&self, entry_path: &Path) -> Option<PathBuf> {
        self.std_dir
            .as_deref()
            .filter(|d| d.is_dir())
            .map(canonicalize_or_normalize)
            .or_else(|| {
                let raw = env::var(GIFT_STD_DIR_ENV).ok()?;
                let trimmed = raw.trim();
                let cand = PathBuf::from(trimmed);
                (!trimmed.is_empty() && cand.is_dir()).then(|| canonicalize_or_normalize(&cand))
            })
            .or_else(|| find_std_in_ancestors(entry_path.parent().unwrap_or(entry_path)))
            .or_else(|| {
                env::current_dir()
                    .ok()
                    .and_then(|cwd| find_std_in_ancestors(&cwd))
            })
    }

    fn load_recursive(
        &self,
        path: &Path,
        preloaded_src: Option<&str>,
        std_dir: Option<&Path>,
        visiting: &mut Vec<PathBuf>,
        visited: &mut BTreeSet<PathBuf>,
        out: &mut Vec<ParsedModule>,
    ) -> Result<(), ModuleLoadError> {
        let key = canonicalize_or_normalize(path);
        if let Some(cycle_start) = visiting.iter().position(|p| p == &key) {
            let mut cycle = visiting[cycle_start..].to_vec();
            cycle.push(key);
            return Err(ModuleLoadError::CycleDetected { cycle });
        }
        if visited.contains(&key) {
            return Ok(());
        }

        let src = match preloaded_src {
            Some(s) => s.to_owned(),
            None => fs::read_to_string(&key).map_err(|e| ModuleLoadError::IoError {
                path: key.clone(),
                message: e.to_string(),
            })?,
        };

        visiting.push(key.clone());
        let (imports, stripped_src, stripped_any) = extract_imports_and_strip(&src);

        // Post-order DFS guarantees deterministic topological order.
        let mut import_targets = Vec::with_capacity(imports.len());
        for directive in &imports {
            let dep_path = resolve_import_path(directive, &key, std_dir)?;
            self.load_recursive(&dep_path, None, std_dir, visiting, visited, out)?;
            import_targets.push((directive.clone(), dep_path));
        }

        let parsed_mod = parse_single_module(&key, &stripped_src, &imports, stripped_any, std_dir)?;

        for (directive, dep_path) in &import_targets {
            if !directive.symbols.is_empty()
                && let Some(target_mod) = out.iter().find(|m| m.path == *dep_path)
            {
                for sym in &directive.symbols {
                    if !target_mod.defined_symbols.contains(sym) {
                        visiting.pop();
                        return Err(ModuleLoadError::MissingSymbol {
                            symbol: sym.clone(),
                            import_spec: directive.raw.clone(),
                            target_path: dep_path.clone(),
                        });
                    }
                }
            }
        }

        visiting.pop();
        visited.insert(key);
        out.push(parsed_mod);
        Ok(())
    }
}

// --- Internal Parsed Module & Item Representation ---

#[derive(Debug, Clone)]
enum TopItem {
    NonFn {
        text: String,
        referenced_idents: BTreeSet<String>,
        is_contract_or_const: bool,
    },
    Fn {
        name: String,
        text: String,
        referenced_idents: BTreeSet<String>,
    },
}

#[derive(Debug, Clone)]
struct ParsedModule {
    path: PathBuf,
    module_id: String,
    imports: Vec<String>,
    stripped_any_import: bool,
    items: Vec<TopItem>,
    defined_symbols: BTreeSet<String>,
}

fn parse_single_module(
    path: &Path,
    stripped_src: &str,
    imports: &[ImportDirective],
    stripped_any_import: bool,
    std_dir: Option<&Path>,
) -> Result<ParsedModule, ModuleLoadError> {
    let parsed = parse(stripped_src);
    if !parsed.diagnostics.is_empty() {
        return Err(ModuleLoadError::ParseError {
            path: path.to_path_buf(),
            error_count: parsed.diagnostics.len(),
            first_message: parsed
                .diagnostics
                .first()
                .map_or_else(|| String::from("syntax error"), |d| d.message.clone()),
        });
    }

    let (mut items, mut defined_symbols) = (Vec::new(), BTreeSet::new());

    for node in parsed.cst.child_nodes() {
        let range = node.text_range();
        let slice = stripped_src
            .get(range.start as usize..range.end as usize)
            .unwrap_or("")
            .trim();
        if slice.is_empty() {
            continue;
        }

        let (mut refs, mut is_contract_or_const) = (BTreeSet::new(), false);
        match node.kind() {
            SyntaxKind::FnDecl => {
                if let Some(name) = first_lower_ident(node) {
                    defined_symbols.insert(name.clone());
                    collect_lower_idents(node, &mut refs);
                    refs.remove(&name);
                    items.push(TopItem::Fn {
                        name,
                        text: slice.to_owned(),
                        referenced_idents: refs,
                    });
                }
                continue;
            }
            SyntaxKind::TopBindDecl => {
                if !has_direct_token(node, SyntaxKind::Eq) {
                    continue;
                }
                if let Some(name) = first_lower_ident(node).or_else(|| first_upper_ident(node)) {
                    defined_symbols.insert(name);
                }
                collect_lower_idents(node, &mut refs);
                is_contract_or_const = true;
            }
            SyntaxKind::AlwaysDecl
            | SyntaxKind::KeepDecl
            | SyntaxKind::NeverDecl
            | SyntaxKind::CheckDecl => {
                collect_lower_idents(node, &mut refs);
                is_contract_or_const = true;
            }
            SyntaxKind::TypeDecl | SyntaxKind::UnitDecl | SyntaxKind::PortDecl => {
                if let Some(name) = first_upper_ident(node) {
                    defined_symbols.insert(name);
                }
            }
            _ => {}
        }
        items.push(TopItem::NonFn {
            text: slice.to_owned(),
            referenced_idents: refs,
            is_contract_or_const,
        });
    }

    Ok(ParsedModule {
        path: path.to_path_buf(),
        module_id: derive_module_id(path, std_dir),
        imports: imports.iter().map(|d| d.raw.clone()).collect(),
        stripped_any_import,
        items,
        defined_symbols,
    })
}

fn merge_and_tree_shake(
    entry_path: PathBuf,
    original_entry_src: &str,
    topo_modules: Vec<ParsedModule>,
    extra_roots: &BTreeSet<String>,
) -> LoadedProgram {
    let (mut all_fn_names, mut entry_fn_names, mut contract_roots) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut call_graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut total_fns = 0usize;
    let entry_idx = topo_modules.len().saturating_sub(1);

    for (idx, module) in topo_modules.iter().enumerate() {
        for item in &module.items {
            match item {
                TopItem::Fn {
                    name,
                    referenced_idents,
                    ..
                } => {
                    total_fns = total_fns.saturating_add(1);
                    all_fn_names.insert(name.clone());
                    call_graph
                        .entry(name.clone())
                        .or_default()
                        .extend(referenced_idents.iter().cloned());
                    if idx == entry_idx {
                        entry_fn_names.insert(name.clone());
                    }
                }
                TopItem::NonFn {
                    referenced_idents,
                    is_contract_or_const: true,
                    ..
                } => {
                    contract_roots.extend(referenced_idents.iter().cloned());
                }
                TopItem::NonFn { .. } => {}
            }
        }
    }

    let mut roots: BTreeSet<String> = if all_fn_names.contains("main") {
        BTreeSet::from([String::from("main")])
    } else {
        entry_fn_names
    };
    roots.extend(
        contract_roots
            .into_iter()
            .chain(extra_roots.iter().cloned())
            .filter(|id| all_fn_names.contains(id)),
    );

    let (mut reachable, mut queue) = (BTreeSet::new(), VecDeque::new());
    for root in roots {
        if reachable.insert(root.clone()) {
            queue.push_back(root);
        }
    }
    while let Some(curr) = queue.pop_front() {
        if let Some(callees) = call_graph.get(&curr) {
            for callee in callees {
                if all_fn_names.contains(callee) && reachable.insert(callee.clone()) {
                    queue.push_back(callee.clone());
                }
            }
        }
    }

    let is_single_unstripped = topo_modules.len() == 1 && !topo_modules[0].stripped_any_import;
    let (mut kept_fns, mut module_order, mut merged_sections) =
        (0usize, Vec::with_capacity(topo_modules.len()), Vec::new());

    for module in topo_modules {
        let (mut mod_total_fns, mut mod_kept_fns, mut mod_chunks) = (0usize, 0usize, Vec::new());
        for item in module.items {
            match item {
                TopItem::NonFn { text, .. } => mod_chunks.push(text),
                TopItem::Fn { name, text, .. } => {
                    mod_total_fns = mod_total_fns.saturating_add(1);
                    if reachable.contains(&name) {
                        mod_kept_fns = mod_kept_fns.saturating_add(1);
                        kept_fns = kept_fns.saturating_add(1);
                        mod_chunks.push(text);
                    }
                }
            }
        }
        if !mod_chunks.is_empty() {
            merged_sections.push(format!(
                "// --- module: {} ---\n{}",
                module.module_id,
                mod_chunks.join("\n\n")
            ));
        }
        module_order.push(LoadedModuleInfo {
            path: module.path,
            module_id: module.module_id,
            imports: module.imports,
            total_fns: mod_total_fns,
            kept_fns: mod_kept_fns,
        });
    }

    let merged_source = if is_single_unstripped && total_fns == kept_fns {
        original_entry_src.to_owned()
    } else if merged_sections.is_empty() {
        String::new()
    } else {
        format!("{}\n", merged_sections.join("\n\n"))
    };

    LoadedProgram {
        entry_path,
        module_order,
        merged_source,
        tree_shake: TreeShakeStats {
            total_fns,
            kept_fns,
            pruned_fns: total_fns.saturating_sub(kept_fns),
        },
    }
}

// --- Import Directive Extraction & Path Resolution ---

fn extract_imports_and_strip(src: &str) -> (Vec<ImportDirective>, String, bool) {
    let (mut directives, mut out, mut stripped_any, mut brace_depth) =
        (Vec::new(), String::with_capacity(src.len()), false, 0i32);

    for line in src.split_inclusive('\n') {
        let code_part = strip_line_comment(line.trim()).trim();
        if brace_depth == 0
            && let Some(dir) = parse_import_line(code_part)
        {
            directives.push(dir);
            stripped_any = true;
            if line.ends_with('\n') {
                out.push('\n');
            }
            continue;
        }
        brace_depth = update_brace_depth(brace_depth, code_part);
        out.push_str(line);
    }

    (directives, out, stripped_any)
}

fn parse_import_line(code_part: &str) -> Option<ImportDirective> {
    let (is_use, rest) = if let Some(r) = code_part.strip_prefix("use ") {
        (true, r.trim())
    } else {
        (false, code_part.strip_prefix("bind ")?.trim())
    };
    if rest.is_empty() || (!is_use && rest.contains('=')) {
        return None;
    }

    let rest = rest.trim_end_matches(';').trim();
    let is_rel = rest.starts_with("./") || rest.starts_with("../");
    if !is_rel && !rest.starts_with("std.") {
        return None;
    }

    let (path_part, symbols, alias) = split_target_symbols_alias(rest)?;
    let target = if is_rel {
        ImportTarget::Relative(path_part)
    } else {
        let segments: Vec<String> = path_part
            .split('.')
            .skip(1)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if segments.is_empty() {
            return None;
        }
        ImportTarget::Std(segments)
    };
    Some(ImportDirective {
        raw: code_part.to_owned(),
        target,
        symbols,
        alias,
    })
}

fn split_target_symbols_alias(spec: &str) -> Option<(String, Vec<String>, Option<String>)> {
    if let Some((left, after)) = spec.split_once(".{") {
        let target = left.trim().to_owned();
        let (inner, _) = after.split_once('}')?;
        let symbols = inner
            .split(',')
            .map(|item| {
                let item = item.trim();
                item.split(':')
                    .next()
                    .unwrap_or(item)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_owned()
            })
            .filter(|s| !s.is_empty())
            .collect();
        return (!target.is_empty()).then_some((target, symbols, None));
    }

    for sep in [":", " as "] {
        if let Some((left, right)) = spec.split_once(sep) {
            let (target, alias) = (left.trim().to_owned(), right.trim().to_owned());
            return (!target.is_empty()).then_some((
                target,
                Vec::new(),
                (!alias.is_empty()).then_some(alias),
            ));
        }
    }

    let target = spec.trim().to_owned();
    (!target.is_empty()).then_some((target, Vec::new(), None))
}

fn resolve_import_path(
    directive: &ImportDirective,
    from_file: &Path,
    std_dir: Option<&Path>,
) -> Result<PathBuf, ModuleLoadError> {
    let mut candidates = Vec::new();
    match &directive.target {
        ImportTarget::Relative(rel) => {
            let base = from_file.parent().unwrap_or_else(|| Path::new("."));
            let rel_path = Path::new(rel);
            if rel_path.extension().is_some() {
                candidates.push(base.join(rel_path));
            } else {
                candidates.push(base.join(format!("{rel}.gift")));
                candidates.push(base.join(rel_path).join("mod.gift"));
            }
        }
        ImportTarget::Std(segments) => {
            if let (Some(root), Some(last)) = (std_dir, segments.last()) {
                let mut direct = root.to_path_buf();
                direct.extend(&segments[..segments.len() - 1]);
                candidates.push(direct.join(format!("{last}.gift")));
                candidates.push(direct.join(last).join("mod.gift"));
                if segments.len() == 1 {
                    candidates.extend(
                        STD_CATEGORIES
                            .iter()
                            .map(|cat| root.join(cat).join(format!("{last}.gift"))),
                    );
                }
            }
        }
    }

    let mut searched = Vec::new();
    for cand in candidates {
        let norm = canonicalize_or_normalize(&cand);
        if norm.is_file() {
            return Ok(norm);
        }
        searched.push(cand);
    }

    Err(ModuleLoadError::NotFound {
        import_spec: directive.raw.clone(),
        from_file: from_file.to_path_buf(),
        searched,
    })
}

fn find_std_in_ancestors(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        let cand = dir.join("std");
        (cand.is_dir() && (cand.join("core").is_dir() || cand.join("MANIFEST.json").is_file()))
            .then(|| canonicalize_or_normalize(&cand))
    })
}

fn canonicalize_or_normalize(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push("..");
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn derive_module_id(path: &Path, std_dir: Option<&Path>) -> String {
    if let Some(root) = std_dir
        && let Ok(rel) = path.strip_prefix(root)
    {
        let mut parts = vec![String::from("std")];
        for comp in rel.components() {
            if let Component::Normal(s) = comp {
                let s = s.to_string_lossy();
                parts.push(s.strip_suffix(".gift").unwrap_or(&s).to_owned());
            }
        }
        return parts.join(".");
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.display().to_string(), str::to_owned)
}

fn scan_code_bytes(s: &str, mut f: impl FnMut(usize, u8) -> bool) {
    let (mut in_str, mut escaped) = (false, false);
    for (i, b) in s.bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if !f(i, b) {
            break;
        }
    }
}

fn strip_line_comment(line: &str) -> &str {
    let (bytes, mut end) = (line.as_bytes(), line.len());
    scan_code_bytes(line, |i, b| {
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            end = i;
            return false;
        }
        true
    });
    &line[..end]
}

fn update_brace_depth(mut depth: i32, code_part: &str) -> i32 {
    scan_code_bytes(code_part, |_, b| {
        if b == b'{' {
            depth = depth.saturating_add(1);
        } else if b == b'}' {
            depth = depth.saturating_sub(1).max(0);
        }
        true
    });
    depth
}

// --- CST Inspection Helpers ---

const fn is_ident_token(tok: &CstToken) -> bool {
    matches!(
        tok.kind(),
        SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy
    )
}

fn has_direct_token(node: &CstNode, kind: SyntaxKind) -> bool {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .any(|t| t.kind() == kind)
}

fn first_token_text(node: &CstNode, pred: impl Fn(&CstToken) -> bool) -> Option<String> {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .find(|t| pred(t))
        .map(|t| t.text().to_owned())
}

fn first_lower_ident(node: &CstNode) -> Option<String> {
    first_token_text(node, is_ident_token)
}
fn first_upper_ident(node: &CstNode) -> Option<String> {
    first_token_text(node, |t| t.kind() == SyntaxKind::UpperIdent)
}

fn collect_lower_idents(node: &CstNode, out: &mut BTreeSet<String>) {
    for child in node.children() {
        match child {
            CstElement::Token(tok) if is_ident_token(tok) => {
                out.insert(tok.text().to_owned());
            }
            CstElement::Node(sub) => collect_lower_idents(sub, out),
            CstElement::Token(_) => {}
        }
    }
}

// --- Unit Tests ---

#[cfg(test)]
#[path = "module_loader_tests.rs"]
mod tests;
