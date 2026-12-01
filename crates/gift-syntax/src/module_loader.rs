//! Multi-file module graph resolution, `std.*` standard library linking, and
//! reachability-based dead-function tree-shaking for Gift Core v1.0 (`gift-syntax`).
//!
//! Supports both canonical Gift v1.0 `bind` imports (`bind std.core.math`,
//! `bind std.core.math.{gcd_i64, clamp_i64}`, `bind ./helper`) and `use`
//! import directives (`use std.core.math`, `use std.core.math.{...}`,
//! `use ./helper`, `use ../shared`).
//!
//! Resolution is strictly fail-closed:
//! - Missing files or unknown `std.*` modules return [`ModuleLoadError::NotFound`].
//! - Cyclic module graphs return [`ModuleLoadError::CycleDetected`] with the
//!   exact cycle chain.
//! - Explicitly named symbols missing from their target module return
//!   [`ModuleLoadError::MissingSymbol`].
//! - Syntax errors in any loaded module return [`ModuleLoadError::ParseError`].
//!
//! Modules are merged in deterministic topological order (dependencies strictly
//! before dependents) and tree-shaken from `main` plus contract/exported roots.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::env;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::cst::{CstElement, CstNode, CstToken, SyntaxKind};
use crate::parser::parse;

/// Environment variable overriding the `std/` standard library root directory.
pub const GIFT_STD_DIR_ENV: &str = "GIFT_STD_DIR";

/// Known subdirectories under `std/` searched when resolving two-segment `std.<mod>` imports.
const STD_CATEGORIES: [&str; 4] = ["core", "data", "dist", "sys"];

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
        match self {
            Self::IoError { path, message } => {
                write!(f, "failed to read module `{}`: {message}", path.display())
            }
            Self::NotFound {
                import_spec,
                from_file,
                searched,
            } => {
                let tried: Vec<String> = searched.iter().map(|p| p.display().to_string()).collect();
                write!(
                    f,
                    "unresolved module import `{import_spec}` from `{}` (searched: {})",
                    from_file.display(),
                    if tried.is_empty() {
                        String::from("<none>")
                    } else {
                        tried.join(", ")
                    }
                )
            }
            Self::CycleDetected { cycle } => {
                let chain: Vec<String> = cycle.iter().map(|p| p.display().to_string()).collect();
                write!(f, "cyclic module import detected: {}", chain.join(" -> "))
            }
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
    pub fn load_file(&self, entry_path: impl AsRef<Path>) -> Result<LoadedProgram, ModuleLoadError> {
        let entry = entry_path.as_ref();
        let src = fs::read_to_string(entry).map_err(|e| ModuleLoadError::IoError {
            path: entry.to_path_buf(),
            message: e.to_string(),
        })?;
        self.load_source_with_path(entry, &src)
    }

    /// Loads a program from already-read entry source text anchored at `entry_path`
    /// (used for relative imports and `std/` ancestor discovery).
    pub fn load_source_with_path(
        &self,
        entry_path: impl AsRef<Path>,
        entry_src: &str,
    ) -> Result<LoadedProgram, ModuleLoadError> {
        let canonical_entry = canonicalize_or_normalize(entry_path.as_ref());
        let resolved_std = self.discover_std_dir(&canonical_entry);

        let mut visiting: Vec<PathBuf> = Vec::new();
        let mut visited: BTreeSet<PathBuf> = BTreeSet::new();
        let mut topo_modules: Vec<ParsedModule> = Vec::new();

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
        if let Some(ref dir) = self.std_dir
            && dir.is_dir()
        {
            return Some(canonicalize_or_normalize(dir));
        }
        if let Ok(env_dir) = env::var(GIFT_STD_DIR_ENV) {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                let candidate = PathBuf::from(trimmed);
                if candidate.is_dir() {
                    return Some(canonicalize_or_normalize(&candidate));
                }
            }
        }
        if let Some(found) = find_std_in_ancestors(entry_path.parent().unwrap_or(entry_path)) {
            return Some(found);
        }
        if let Ok(cwd) = env::current_dir()
            && let Some(found) = find_std_in_ancestors(&cwd)
        {
            return Some(found);
        }
        None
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

        // Load all dependencies before this module (post-order DFS => deterministic topological order).
        let mut import_targets: Vec<(ImportDirective, PathBuf)> = Vec::with_capacity(imports.len());
        for directive in &imports {
            let dep_path = resolve_import_path(directive, &key, std_dir)?;
            self.load_recursive(&dep_path, None, std_dir, visiting, visited, out)?;
            import_targets.push((directive.clone(), dep_path));
        }

        let parsed_mod = parse_single_module(&key, &stripped_src, &imports, stripped_any, std_dir)?;

        // Fail-closed validation of explicit `.{sym1, sym2}` import lists against loaded targets.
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

// ---------------------------------------------------------------------------
// Internal Parsed Module & Item Representation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum TopItem {
    /// Non-function top-level item (`type`, `unit`, `port`, contract, top-level value `bind`).
    NonFn {
        text: String,
        referenced_idents: BTreeSet<String>,
        is_contract_or_const: bool,
    },
    /// Function declaration (`fn name(...) -> ... { ... }`).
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
        let first_message = parsed
            .diagnostics
            .first()
            .map_or_else(|| String::from("syntax error"), |d| d.message.clone());
        return Err(ModuleLoadError::ParseError {
            path: path.to_path_buf(),
            error_count: parsed.diagnostics.len(),
            first_message,
        });
    }

    let mut items = Vec::new();
    let mut defined_symbols = BTreeSet::new();

    for node in parsed.cst.child_nodes() {
        let range = node.text_range();
        let slice = stripped_src
            .get(range.start as usize..range.end as usize)
            .unwrap_or("")
            .trim();
        if slice.is_empty() {
            continue;
        }

        match node.kind() {
            SyntaxKind::FnDecl => {
                if let Some(name) = first_lower_ident(node) {
                    defined_symbols.insert(name.clone());
                    let mut refs = BTreeSet::new();
                    collect_lower_idents(node, &mut refs);
                    refs.remove(&name);
                    items.push(TopItem::Fn {
                        name,
                        text: slice.to_owned(),
                        referenced_idents: refs,
                    });
                }
            }
            SyntaxKind::TopBindDecl => {
                // Skip pure import `bind` statements (those without `=`); keep value bindings.
                if !has_direct_token(node, SyntaxKind::Eq) {
                    continue;
                }
                if let Some(name) = first_lower_ident(node).or_else(|| first_upper_ident(node)) {
                    defined_symbols.insert(name);
                }
                let mut refs = BTreeSet::new();
                collect_lower_idents(node, &mut refs);
                items.push(TopItem::NonFn {
                    text: slice.to_owned(),
                    referenced_idents: refs,
                    is_contract_or_const: true,
                });
            }
            SyntaxKind::AlwaysDecl
            | SyntaxKind::KeepDecl
            | SyntaxKind::NeverDecl
            | SyntaxKind::CheckDecl => {
                let mut refs = BTreeSet::new();
                collect_lower_idents(node, &mut refs);
                items.push(TopItem::NonFn {
                    text: slice.to_owned(),
                    referenced_idents: refs,
                    is_contract_or_const: true,
                });
            }
            SyntaxKind::TypeDecl | SyntaxKind::UnitDecl | SyntaxKind::PortDecl => {
                if let Some(name) = first_upper_ident(node) {
                    defined_symbols.insert(name);
                }
                items.push(TopItem::NonFn {
                    text: slice.to_owned(),
                    referenced_idents: BTreeSet::new(),
                    is_contract_or_const: false,
                });
            }
            _ => {
                items.push(TopItem::NonFn {
                    text: slice.to_owned(),
                    referenced_idents: BTreeSet::new(),
                    is_contract_or_const: false,
                });
            }
        }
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
    // 1. Index all function definitions and call/reference edges across all modules.
    let mut all_fn_names: BTreeSet<String> = BTreeSet::new();
    let mut call_graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut entry_fn_names: BTreeSet<String> = BTreeSet::new();
    let mut contract_roots: BTreeSet<String> = BTreeSet::new();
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

    // 2. Determine root set: `main` (if present) + contract/const roots + explicit extra roots.
    //    If no `main` exists (library module), all entry-module functions are exported roots.
    let mut roots: BTreeSet<String> = BTreeSet::new();
    if all_fn_names.contains("main") {
        roots.insert(String::from("main"));
    } else {
        roots.extend(entry_fn_names.iter().cloned());
    }
    for ident in contract_roots.into_iter().chain(extra_roots.iter().cloned()) {
        if all_fn_names.contains(&ident) {
            roots.insert(ident);
        }
    }

    // 3. Deterministic BFS reachability over the call graph.
    let mut reachable: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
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

    // 4. Emit merged source in deterministic topological order and tally per-module stats.
    let mut kept_fns = 0usize;
    let mut module_order = Vec::with_capacity(topo_modules.len());
    let mut merged_sections: Vec<String> = Vec::new();
    let mut single_file_untouched = false;

    if topo_modules.len() == 1 {
        let only = &topo_modules[0];
        let only_total = only
            .items
            .iter()
            .filter(|it| matches!(it, TopItem::Fn { .. }))
            .count();
        let only_kept = only
            .items
            .iter()
            .filter(|it| matches!(it, TopItem::Fn { name, .. } if reachable.contains(name)))
            .count();
        if !only.stripped_any_import && only_total == only_kept {
            single_file_untouched = true;
        }
    }

    for module in topo_modules {
        let mut mod_total_fns = 0usize;
        let mut mod_kept_fns = 0usize;
        let mut mod_chunks: Vec<String> = Vec::new();

        for item in module.items {
            match item {
                TopItem::NonFn { text, .. } => {
                    mod_chunks.push(text);
                }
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

    let merged_source = if single_file_untouched {
        original_entry_src.to_owned()
    } else if merged_sections.is_empty() {
        String::new()
    } else {
        let mut out = merged_sections.join("\n\n");
        out.push('\n');
        out
    };

    let pruned_fns = total_fns.saturating_sub(kept_fns);
    LoadedProgram {
        entry_path,
        module_order,
        merged_source,
        tree_shake: TreeShakeStats {
            total_fns,
            kept_fns,
            pruned_fns,
        },
    }
}

// ---------------------------------------------------------------------------
// Import Directive Extraction & Path Resolution
// ---------------------------------------------------------------------------

/// Scans top-level import directives (`use ...` and `bind std....` / `bind ./...`)
/// and returns `(directives, stripped_source, stripped_any)`.
fn extract_imports_and_strip(src: &str) -> (Vec<ImportDirective>, String, bool) {
    let mut directives = Vec::new();
    let mut out = String::with_capacity(src.len());
    let mut stripped_any = false;
    let mut brace_depth: i32 = 0;

    for line in src.split_inclusive('\n') {
        let trimmed = line.trim();
        let code_part = strip_line_comment(trimmed).trim();

        if brace_depth == 0
            && let Some(dir) = parse_import_line(code_part)
        {
            directives.push(dir);
            stripped_any = true;
            // Preserve line count with a blank line so diagnostics remain readable.
            if line.ends_with('\n') {
                out.push('\n');
            }
            continue;
        }

        // Update brace depth outside string literals for top-level detection.
        brace_depth = update_brace_depth(brace_depth, code_part);
        out.push_str(line);
    }

    (directives, out, stripped_any)
}

fn parse_import_line(code_part: &str) -> Option<ImportDirective> {
    let (is_use, rest) = if let Some(r) = code_part.strip_prefix("use ") {
        (true, r.trim())
    } else {
        let r = code_part.strip_prefix("bind ")?;
        (false, r.trim())
    };

    if rest.is_empty() {
        return None;
    }

    // Top-level value bindings (`bind x = ...`) are never imports.
    if !is_use && rest.contains('=') {
        return None;
    }

    // Strip optional trailing semicolon (defensive for `use` lines).
    let rest = rest.trim_end_matches(';').trim();

    // Parse relative import: `./foo`, `./sub/bar`, `../shared`, `./foo.{a, b}`, `./foo: alias`, `./foo as alias`.
    if rest.starts_with("./") || rest.starts_with("../") {
        let (path_part, symbols, alias) = split_target_symbols_alias(rest)?;
        return Some(ImportDirective {
            raw: code_part.to_owned(),
            target: ImportTarget::Relative(path_part),
            symbols,
            alias,
        });
    }

    // Parse standard library import: `std.core.math`, `std.core.math.{gcd_i64, clamp_i64}`, `std.core.math: m`.
    if rest.starts_with("std.") {
        let (path_part, symbols, alias) = split_target_symbols_alias(rest)?;
        let segments: Vec<String> = path_part
            .split('.')
            .skip(1) // skip leading "std"
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if segments.is_empty() {
            return None;
        }
        return Some(ImportDirective {
            raw: code_part.to_owned(),
            target: ImportTarget::Std(segments),
            symbols,
            alias,
        });
    }

    None
}

fn split_target_symbols_alias(spec: &str) -> Option<(String, Vec<String>, Option<String>)> {
    // Handle `.{sym1, sym2}` suffix.
    if let Some(brace_idx) = spec.find(".{") {
        let target = spec[..brace_idx].trim().to_owned();
        let after = &spec[brace_idx + 2..];
        let close_idx = after.find('}')?;
        let inner = &after[..close_idx];
        let symbols: Vec<String> = inner
            .split(',')
            .map(|item| {
                let item = item.trim();
                // Support `sym: alias` or `sym as alias` inside `{ ... }` by keeping the original symbol name.
                item.split(':').next().unwrap_or(item)
                    .split_whitespace().next().unwrap_or("")
                    .trim()
                    .to_owned()
            })
            .filter(|s| !s.is_empty())
            .collect();
        return (!target.is_empty()).then_some((target, symbols, None));
    }

    // Handle `: alias` suffix.
    if let Some(colon_idx) = spec.find(':') {
        let target = spec[..colon_idx].trim().to_owned();
        let alias = spec[colon_idx + 1..].trim().to_owned();
        return (!target.is_empty()).then_some((
            target,
            Vec::new(),
            (!alias.is_empty()).then_some(alias),
        ));
    }

    // Handle ` as alias` suffix.
    if let Some(as_idx) = spec.find(" as ") {
        let target = spec[..as_idx].trim().to_owned();
        let alias = spec[as_idx + 4..].trim().to_owned();
        return (!target.is_empty()).then_some((
            target,
            Vec::new(),
            (!alias.is_empty()).then_some(alias),
        ));
    }

    let target = spec.trim().to_owned();
    (!target.is_empty()).then_some((target, Vec::new(), None))
}

fn resolve_import_path(
    directive: &ImportDirective,
    from_file: &Path,
    std_dir: Option<&Path>,
) -> Result<PathBuf, ModuleLoadError> {
    let mut searched = Vec::new();
    match &directive.target {
        ImportTarget::Relative(rel) => {
            let base_dir = from_file.parent().unwrap_or_else(|| Path::new("."));
            let rel_path = Path::new(rel);
            let candidates = if rel_path.extension().is_some() {
                vec![base_dir.join(rel_path)]
            } else {
                vec![
                    base_dir.join(format!("{rel}.gift")),
                    base_dir.join(rel_path).join("mod.gift"),
                ]
            };
            for cand in candidates {
                let norm = canonicalize_or_normalize(&cand);
                if norm.is_file() {
                    return Ok(norm);
                }
                searched.push(cand);
            }
        }
        ImportTarget::Std(segments) => {
            if let Some(root) = std_dir {
                // Direct path: std/<seg0>/<seg1>/.../<last>.gift
                let mut direct = root.to_path_buf();
                for seg in &segments[..segments.len().saturating_sub(1)] {
                    direct.push(seg);
                }
                if let Some(last) = segments.last() {
                    let file_cand = direct.join(format!("{last}.gift"));
                    if file_cand.is_file() {
                        return Ok(canonicalize_or_normalize(&file_cand));
                    }
                    searched.push(file_cand);

                    let mod_cand = direct.join(last).join("mod.gift");
                    if mod_cand.is_file() {
                        return Ok(canonicalize_or_normalize(&mod_cand));
                    }
                    searched.push(mod_cand);

                    // Convenience fallback for 2-segment `std.<mod>` (e.g. `std.math` -> `std/core/math.gift`).
                    if segments.len() == 1 {
                        for cat in STD_CATEGORIES {
                            let cat_cand = root.join(cat).join(format!("{last}.gift"));
                            if cat_cand.is_file() {
                                return Ok(canonicalize_or_normalize(&cat_cand));
                            }
                            searched.push(cat_cand);
                        }
                    }
                }
            }
        }
    }

    Err(ModuleLoadError::NotFound {
        import_spec: directive.raw.clone(),
        from_file: from_file.to_path_buf(),
        searched,
    })
}

fn find_std_in_ancestors(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("std");
        if candidate.is_dir()
            && (candidate.join("core").is_dir() || candidate.join("MANIFEST.json").is_file())
        {
            return Some(canonicalize_or_normalize(&candidate));
        }
        cur = dir.parent();
    }
    None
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

fn strip_line_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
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
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn update_brace_depth(mut depth: i32, code_part: &str) -> i32 {
    let mut in_str = false;
    let mut escaped = false;
    for b in code_part.bytes() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth = depth.saturating_add(1),
                b'}' => depth = depth.saturating_sub(1).max(0),
                _ => {}
            }
        }
    }
    depth
}

// ---------------------------------------------------------------------------
// CST Inspection Helpers
// ---------------------------------------------------------------------------

fn has_direct_token(node: &CstNode, kind: SyntaxKind) -> bool {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .any(|t| t.kind() == kind)
}

fn first_lower_ident(node: &CstNode) -> Option<String> {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .find(|t| matches!(t.kind(), SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy))
        .map(|t| t.text().to_owned())
}

fn first_upper_ident(node: &CstNode) -> Option<String> {
    node.children()
        .iter()
        .filter_map(CstElement::as_token)
        .find(|t| t.kind() == SyntaxKind::UpperIdent)
        .map(|t| t.text().to_owned())
}

fn collect_lower_idents(node: &CstNode, out: &mut BTreeSet<String>) {
    for child in node.children() {
        match child {
            CstElement::Token(tok) => {
                if is_ident_token(tok) {
                    out.insert(tok.text().to_owned());
                }
            }
            CstElement::Node(sub) => collect_lower_idents(sub, out),
        }
    }
}

const fn is_ident_token(tok: &CstToken) -> bool {
    matches!(tok.kind(), SyntaxKind::LowerIdent | SyntaxKind::KwIn | SyntaxKind::KwBy)
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::lower_source_file;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let path = env::temp_dir().join(format!("gift_modloader_{label}_{pid}_{id}"));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp test dir");
            Self { path }
        }

        fn write(&self, rel: &str, content: &str) -> PathBuf {
            let full = self.path.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("create parent dirs");
            }
            fs::write(&full, content).expect("write temp file");
            full
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn resolves_multifile_relative_imports_in_topological_order() {
        let dir = TempDir::new("rel_topo");
        dir.write(
            "base.gift",
            "fn base_val(x: I64) -> I64 {\n  x + 10\n}\n\nfn unused_base(x: I64) -> I64 {\n  x * 99\n}\n",
        );
        dir.write(
            "mid.gift",
            "use ./base\n\nfn mid_step(x: I64) -> I64 {\n  base_val(x) * 2\n}\n\nfn unused_mid() -> I64 {\n  404\n}\n",
        );
        let entry = dir.write(
            "app.gift",
            "use ./mid\nuse ./base\n\nfn main() -> I64 {\n  mid_step(5) + base_val(2)\n}\n",
        );

        let loaded = ModuleLoader::new().load_file(&entry).expect("load succeeds");
        let ids: Vec<&str> = loaded.module_order.iter().map(|m| m.module_id.as_str()).collect();
        assert_eq!(ids, vec!["base", "mid", "app"]);
        assert_eq!(
            loaded.tree_shake,
            TreeShakeStats {
                total_fns: 5,
                kept_fns: 3,
                pruned_fns: 2,
            }
        );
        assert!(loaded.merged_source.contains("fn base_val"));
        assert!(loaded.merged_source.contains("fn mid_step"));
        assert!(loaded.merged_source.contains("fn main"));
        assert!(!loaded.merged_source.contains("fn unused_base"));
        assert!(!loaded.merged_source.contains("fn unused_mid"));

        let parsed = parse(&loaded.merged_source);
        assert!(parsed.diagnostics.is_empty(), "merged source must parse cleanly");
        let lowered = lower_source_file("app", &parsed.cst, &loaded.merged_source);
        assert!(lowered.is_ok(), "merged source must lower cleanly: {:?}", lowered.diagnostics);
    }

    #[test]
    fn links_real_std_core_modules_and_prunes_dead_functions() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_std = manifest_dir
            .parent()
            .and_then(Path::parent)
            .expect("workspace root")
            .join("std");
        assert!(workspace_std.join("core/math.gift").is_file());
        assert!(workspace_std.join("core/num.gift").is_file());

        let dir = TempDir::new("std_link");
        let entry = dir.write(
            "stdlib_demo.gift",
            "use std.core.math\nbind std.core.num\n\nfn main() -> I64 {\n  bind g = gcd_i64(48, 18)\n  bind c = clamp_i64(g * 10, 0, 50)\n  bind d = checked_div(c, 5)\n  d.value\n}\n",
        );

        let loaded = ModuleLoader::new()
            .with_std_dir(&workspace_std)
            .load_file(&entry)
            .expect("std linking succeeds");

        let ids: Vec<&str> = loaded.module_order.iter().map(|m| m.module_id.as_str()).collect();
        assert_eq!(ids, vec!["std.core.math", "std.core.num", "stdlib_demo"]);
        // math.gift has 7 fns, num.gift has 8 fns, entry has 1 fn => 16 total.
        // Reachable from main: main, gcd_i64, clamp_i64, checked_div, checked_ok, checked_err => 6 kept, 10 pruned.
        assert_eq!(
            loaded.tree_shake,
            TreeShakeStats {
                total_fns: 16,
                kept_fns: 6,
                pruned_fns: 10,
            }
        );
        assert!(loaded.merged_source.contains("fn gcd_i64"));
        assert!(loaded.merged_source.contains("fn clamp_i64"));
        assert!(loaded.merged_source.contains("fn checked_div"));
        assert!(loaded.merged_source.contains("fn checked_ok"));
        assert!(loaded.merged_source.contains("fn checked_err"));
        assert!(!loaded.merged_source.contains("fn is_power_of_two"));
        assert!(!loaded.merged_source.contains("fn div_mod_i64"));

        let parsed = parse(&loaded.merged_source);
        assert!(parsed.diagnostics.is_empty(), "merged std program parses cleanly");
        let lowered = lower_source_file("stdlib_demo", &parsed.cst, &loaded.merged_source);
        assert!(lowered.is_ok(), "merged std program lowers cleanly: {:?}", lowered.diagnostics);
    }

    #[test]
    fn rejects_direct_and_transitive_import_cycles_fail_closed() {
        let dir = TempDir::new("cycle");
        let a = dir.write("a.gift", "use ./b\nfn fa() -> I64 { 1 }\n");
        dir.write("b.gift", "use ./c\nfn fb() -> I64 { 2 }\n");
        dir.write("c.gift", "use ./a\nfn fc() -> I64 { 3 }\n");

        let err = ModuleLoader::new().load_file(&a).expect_err("cycle must fail");
        match err {
            ModuleLoadError::CycleDetected { cycle } => {
                assert_eq!(cycle.len(), 4, "expected A -> B -> C -> A cycle: {cycle:?}");
                assert_eq!(cycle.first(), cycle.last());
            }
            other => panic!("expected CycleDetected, got {other:?}"),
        }
    }

    #[test]
    fn preserves_contract_and_extra_roots_and_library_exports() {
        let dir = TempDir::new("roots");
        let entry = dir.write(
            "contract_app.gift",
            "fn inv_helper(x: I64) -> I64 { x + 1 }\nfn dead_fn(x: I64) -> I64 { x - 1 }\nfn exported_hook() -> I64 { 7 }\nalways positive_check: inv_helper(1) > 0\nfn main() -> I64 { 42 }\n",
        );

        let loaded = ModuleLoader::new()
            .with_extra_root("exported_hook")
            .load_file(&entry)
            .expect("load with roots succeeds");
        assert_eq!(
            loaded.tree_shake,
            TreeShakeStats {
                total_fns: 4,
                kept_fns: 3,
                pruned_fns: 1,
            }
        );
        assert!(loaded.merged_source.contains("fn inv_helper"));
        assert!(loaded.merged_source.contains("fn exported_hook"));
        assert!(!loaded.merged_source.contains("fn dead_fn"));

        // Library module without `main` keeps all its own functions as exported roots.
        let lib = dir.write(
            "lib_only.gift",
            "fn alpha(x: I64) -> I64 { x + 1 }\nfn beta(x: I64) -> I64 { x + 2 }\n",
        );
        let loaded_lib = ModuleLoader::new().load_file(&lib).expect("library loads cleanly");
        assert_eq!(
            loaded_lib.tree_shake,
            TreeShakeStats {
                total_fns: 2,
                kept_fns: 2,
                pruned_fns: 0,
            }
        );
    }

    #[test]
    fn fails_closed_on_missing_module_or_missing_named_symbol() {
        let dir = TempDir::new("missing");
        let bad_mod = dir.write("bad_mod.gift", "use ./does_not_exist\nfn main() -> I64 { 0 }\n");
        let err = ModuleLoader::new().load_file(&bad_mod).expect_err("missing module must fail");
        assert!(matches!(err, ModuleLoadError::NotFound { .. }), "got {err:?}");

        dir.write("helper.gift", "fn real_fn() -> I64 { 1 }\n");
        let bad_sym = dir.write(
            "bad_sym.gift",
            "bind ./helper.{nonexistent_fn}\nfn main() -> I64 { 0 }\n",
        );
        let err2 = ModuleLoader::new().load_file(&bad_sym).expect_err("missing symbol must fail");
        assert!(matches!(err2, ModuleLoadError::MissingSymbol { .. }), "got {err2:?}");
    }
}
