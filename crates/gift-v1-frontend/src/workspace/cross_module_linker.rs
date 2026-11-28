// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Multi-File Cross-Module Symbol Table, Import Resolver, Visibility Lattice Checker,
//! and Linked Workspace IR for Gift v1.0.
//!
//! Guarantees:
//!
//!   Pure `std` only, `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections
//!
//!   3-tier visibility lattice (`Private < PubPkg < Pub`)
//!
//!   Acyclic inter-module dependency DAG verified via deterministic Kahn's topological sort

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Canonical Error Codes
// ============================================================================

/// Canonical error code for referencing or importing a nonexistent module.
pub const ERR_PKG_UNRESOLVED_MODULE: &str = "E-PKG-UNRESOLVED-MODULE";
/// Canonical error code for referencing or importing a nonexistent symbol.
pub const ERR_PKG_UNRESOLVED_SYMBOL: &str = "E-PKG-UNRESOLVED-SYMBOL";
/// Canonical error code for violating the 3-tier visibility lattice.
pub const ERR_PKG_PRIVATE_ACCESS: &str = "E-PKG-PRIVATE-ACCESS";
/// Canonical error code for importing the same symbol name from multiple sources.
pub const ERR_PKG_AMBIGUOUS_IMPORT: &str = "E-PKG-AMBIGUOUS-IMPORT";
/// Canonical error code for cyclic inter-module dependencies.
pub const ERR_PKG_CYCLE: &str = "E-PKG-CYCLE";
/// Canonical error code for cyclic package/module dependency graphs.
pub const ERR_PKG_CYCLIC_DEPENDENCY: &str = "E-PKG-CYCLIC-DEPENDENCY";
/// Canonical error code for forbidden wildcard imports (`use foo::*` / `use foo.*`).
pub const ERR_MOD_WILDCARD_IMPORT_FORBIDDEN: &str = "E-MOD-WILDCARD-IMPORT-FORBIDDEN";
/// Canonical error code for a private/lower-visibility type escaping a public signature.
pub const ERR_VIS_ESCAPE: &str = "E-VIS-ESCAPE";

// ============================================================================
// Core Types
// ============================================================================

/// 3-tier visibility lattice for Gift v1.0 symbols: `Private < PubPkg < Pub`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Visibility {
    /// Accessible only within the defining module.
    Private,
    /// Accessible within any module belonging to the same package (`pkg`).
    PubPkg,
    /// Accessible from every module across all packages in the workspace.
    Pub,
}

impl Visibility {
    /// Returns `true` iff a symbol with this visibility defined in `(def_module, def_pkg)`
    /// is accessible from `(caller_module, caller_pkg)`.
    pub fn is_accessible_from(
        self,
        def_module: &str,
        def_pkg: &str,
        caller_module: &str,
        caller_pkg: &str,
    ) -> bool {
        match self {
            Self::Private => def_module == caller_module,
            Self::PubPkg => def_pkg == caller_pkg,
            Self::Pub => true,
        }
    }

    /// Lattice meet (greatest lower bound / most restrictive visibility).
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Private, _) | (_, Self::Private) => Self::Private,
            (Self::PubPkg, _) | (_, Self::PubPkg) => Self::PubPkg,
            (Self::Pub, Self::Pub) => Self::Pub,
        }
    }

    /// Lattice join (least upper bound / most permissive visibility).
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Pub, _) | (_, Self::Pub) => Self::Pub,
            (Self::PubPkg, _) | (_, Self::PubPkg) => Self::PubPkg,
            (Self::Private, Self::Private) => Self::Private,
        }
    }
}

impl fmt::Display for Visibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Private => f.write_str("private"),
            Self::PubPkg => f.write_str("pub(pkg)"),
            Self::Pub => f.write_str("pub"),
        }
    }
}

/// Classification of a top-level symbol declared in a Gift v1.0 module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SymbolKind {
    Function,
    Design,
    Struct,
    Enum,
    TypeAlias,
}

impl fmt::Display for SymbolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Function => f.write_str("fn"),
            Self::Design => f.write_str("design"),
            Self::Struct => f.write_str("struct"),
            Self::Enum => f.write_str("enum"),
            Self::TypeAlias => f.write_str("type"),
        }
    }
}

/// Metadata for a symbol declared in a module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExportedSymbol {
    pub module: String,
    pub name: String,
    pub kind: SymbolKind,
    pub visibility: Visibility,
    pub signature: String,
}

/// A single compiled module unit participating in cross-module workspace linking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleUnit {
    pub name: String,
    pub pkg: String,
    /// Explicit imports of the form `(target_module, symbol_name)`.
    pub imports: Vec<(String, String)>,
    /// Symbols declared in this module.
    pub symbols: Vec<ExportedSymbol>,
    /// Symbol references of the form `(target_module, symbol_name)`.
    /// An empty `target_module` resolves against this module's local and imported scope.
    pub references: Vec<(String, String)>,
}

/// Structured cross-module linking errors with canonical `E-PKG-*` codes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkError {
    /// Referenced or imported module does not exist in the workspace.
    UnresolvedModule {
        from_module: String,
        target_module: String,
    },
    /// Referenced or imported symbol does not exist in the target module.
    UnresolvedSymbol {
        from_module: String,
        target_module: String,
        symbol: String,
    },
    /// Symbol exists but is inaccessible under the 3-tier visibility lattice.
    PrivateAccessViolation {
        from_module: String,
        from_pkg: String,
        target_module: String,
        target_pkg: String,
        symbol: String,
        visibility: Visibility,
    },
    /// The same unqualified symbol name is imported from multiple conflicting sources
    /// or collides with a local declaration.
    AmbiguousImport {
        module: String,
        symbol: String,
        candidates: Vec<String>,
    },
    /// Inter-module dependency graph contains a cycle.
    CyclicDependency { cycle: Vec<String> },
}

impl LinkError {
    /// Returns the canonical `E-PKG-*` diagnostic code for this link error.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnresolvedModule { .. } => ERR_PKG_UNRESOLVED_MODULE,
            Self::UnresolvedSymbol { .. } => ERR_PKG_UNRESOLVED_SYMBOL,
            Self::PrivateAccessViolation { .. } => ERR_PKG_PRIVATE_ACCESS,
            Self::AmbiguousImport { .. } => ERR_PKG_AMBIGUOUS_IMPORT,
            Self::CyclicDependency { .. } => ERR_PKG_CYCLE,
        }
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnresolvedModule {
                from_module,
                target_module,
            } => write!(
                f,
                "[{}] module `{}` references unresolved module `{}`",
                self.code(),
                from_module,
                target_module
            ),
            Self::UnresolvedSymbol {
                from_module,
                target_module,
                symbol,
            } => write!(
                f,
                "[{}] module `{}` references unresolved symbol `{}::{}`",
                self.code(),
                from_module,
                target_module,
                symbol
            ),
            Self::PrivateAccessViolation {
                from_module,
                from_pkg,
                target_module,
                target_pkg,
                symbol,
                visibility,
            } => write!(
                f,
                "[{}] module `{}` (pkg `{}`) cannot access {} symbol `{}::{}` (pkg `{}`)",
                self.code(),
                from_module,
                from_pkg,
                visibility,
                target_module,
                symbol,
                target_pkg
            ),
            Self::AmbiguousImport {
                module,
                symbol,
                candidates,
            } => write!(
                f,
                "[{}] module `{}` has ambiguous import for `{}` from candidates: {}",
                self.code(),
                module,
                symbol,
                candidates.join(", ")
            ),
            Self::CyclicDependency { cycle } => write!(
                f,
                "[{}] cyclic module dependency detected: {}",
                self.code(),
                cycle.join(" -> ")
            ),
        }
    }
}

impl std::error::Error for LinkError {}

/// Linked Workspace IR produced after verifying acyclicity, imports, visibility, and references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedWorkspace {
    /// Deterministic topological order of module names (dependencies before dependents).
    pub topo_order: Vec<String>,
    /// Resolved symbol table mapping `(module_name, symbol_name)` to its canonical `ExportedSymbol`.
    pub resolved_table: BTreeMap<(String, String), ExportedSymbol>,
    /// Resolved call/reference edges `(caller_module, "callee_module::symbol_name")`.
    pub call_edges: BTreeSet<(String, String)>,
}

// ============================================================================
// Cross-Module Linker
// ============================================================================

/// Links a slice of [`ModuleUnit`]s into a verified [`LinkedWorkspace`].
///
/// Performs:
///
///   Deterministic symbol table construction across all modules.
///
///   Import resolution, ambiguity detection, and 3-tier visibility enforcement.
///
///   Reference resolution, visibility checking, and call-edge extraction.
///
///   Acyclic inter-module dependency verification via deterministic Kahn's topological sort.
pub fn link_modules(units: &[ModuleUnit]) -> Result<LinkedWorkspace, Vec<LinkError>> {
    let mut errors: Vec<LinkError> = Vec::new();
    let mut seen_errors: BTreeSet<LinkError> = BTreeSet::new();

    let mut push_error = |err: LinkError| {
        if seen_errors.insert(err.clone()) {
            errors.push(err);
        }
    };

    // 1. Index modules and local symbol tables deterministically.
    let mut modules: BTreeMap<String, &ModuleUnit> = BTreeMap::new();
    let mut local_symbols: BTreeMap<String, BTreeMap<String, ExportedSymbol>> = BTreeMap::new();
    let mut resolved_table: BTreeMap<(String, String), ExportedSymbol> = BTreeMap::new();

    for unit in units {
        modules.insert(unit.name.clone(), unit);
        let entry = local_symbols.entry(unit.name.clone()).or_default();
        for sym in &unit.symbols {
            let mut normalized = sym.clone();
            if normalized.module.is_empty() {
                normalized.module = unit.name.clone();
            }
            if entry.contains_key(&normalized.name) {
                push_error(LinkError::AmbiguousImport {
                    module: unit.name.clone(),
                    symbol: normalized.name.clone(),
                    candidates: vec![unit.name.clone(), unit.name.clone()],
                });
            } else {
                resolved_table.insert(
                    (unit.name.clone(), normalized.name.clone()),
                    normalized.clone(),
                );
                entry.insert(normalized.name.clone(), normalized);
            }
        }
    }

    // Dependency graph: `deps[mod_a]` contains every module `mod_b` that `mod_a` depends on.
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for mod_name in modules.keys() {
        deps.insert(mod_name.clone(), BTreeSet::new());
    }

    // Per-module resolved import bindings and ambiguous symbol names.
    let mut resolved_imports: BTreeMap<String, BTreeMap<String, ExportedSymbol>> = BTreeMap::new();
    let mut ambiguous_symbols: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    // 2. Resolve imports, enforce visibility lattice, and detect ambiguous imports.
    for (mod_name, unit) in &modules {
        let mut import_sources: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for (target_mod, sym_name) in &unit.imports {
            let Some(target_unit) = modules.get(target_mod) else {
                push_error(LinkError::UnresolvedModule {
                    from_module: mod_name.clone(),
                    target_module: target_mod.clone(),
                });
                continue;
            };

            let Some(sym) = local_symbols
                .get(target_mod)
                .and_then(|table| table.get(sym_name))
            else {
                push_error(LinkError::UnresolvedSymbol {
                    from_module: mod_name.clone(),
                    target_module: target_mod.clone(),
                    symbol: sym_name.clone(),
                });
                continue;
            };

            if !sym
                .visibility
                .is_accessible_from(target_mod, &target_unit.pkg, mod_name, &unit.pkg)
            {
                push_error(LinkError::PrivateAccessViolation {
                    from_module: mod_name.clone(),
                    from_pkg: unit.pkg.clone(),
                    target_module: target_mod.clone(),
                    target_pkg: target_unit.pkg.clone(),
                    symbol: sym_name.clone(),
                    visibility: sym.visibility,
                });
                continue;
            }

            import_sources
                .entry(sym_name.clone())
                .or_default()
                .insert(target_mod.clone());
            deps.entry(mod_name.clone())
                .or_default()
                .insert(target_mod.clone());
        }

        let mod_locals = local_symbols.get(mod_name);
        let mod_import_map = resolved_imports.entry(mod_name.clone()).or_default();
        let mod_ambiguous = ambiguous_symbols.entry(mod_name.clone()).or_default();

        for (sym_name, sources) in &import_sources {
            let defined_locally = mod_locals.is_some_and(|tbl| tbl.contains_key(sym_name));
            let has_external_conflict =
                sources.len() > 1 || (defined_locally && sources.iter().any(|src| src != mod_name));

            if has_external_conflict {
                let mut candidates_set: BTreeSet<String> = sources.clone();
                if defined_locally {
                    candidates_set.insert(mod_name.clone());
                }
                mod_ambiguous.insert(sym_name.clone());
                push_error(LinkError::AmbiguousImport {
                    module: mod_name.clone(),
                    symbol: sym_name.clone(),
                    candidates: candidates_set.into_iter().collect(),
                });
            } else if let Some(src_mod) = sources.iter().next()
                && let Some(sym) = local_symbols.get(src_mod).and_then(|tbl| tbl.get(sym_name))
            {
                mod_import_map.insert(sym_name.clone(), sym.clone());
                resolved_table.insert((mod_name.clone(), sym_name.clone()), sym.clone());
            }
        }
    }

    // 3. Resolve symbol references, verify visibility, and populate call edges.
    let mut call_edges: BTreeSet<(String, String)> = BTreeSet::new();

    for (mod_name, unit) in &modules {
        let mod_ambiguous = ambiguous_symbols.get(mod_name);

        for (ref_mod, ref_sym) in &unit.references {
            if ref_mod.is_empty() || ref_mod == mod_name {
                if mod_ambiguous.is_some_and(|amb| amb.contains(ref_sym)) {
                    continue;
                }
                if let Some(local_sym) =
                    local_symbols.get(mod_name).and_then(|tbl| tbl.get(ref_sym))
                {
                    call_edges.insert((
                        mod_name.clone(),
                        format!("{}::{}", local_sym.module, local_sym.name),
                    ));
                } else if let Some(imported_sym) = resolved_imports
                    .get(mod_name)
                    .and_then(|tbl| tbl.get(ref_sym))
                {
                    call_edges.insert((
                        mod_name.clone(),
                        format!("{}::{}", imported_sym.module, imported_sym.name),
                    ));
                } else {
                    push_error(LinkError::UnresolvedSymbol {
                        from_module: mod_name.clone(),
                        target_module: mod_name.clone(),
                        symbol: ref_sym.clone(),
                    });
                }
                continue;
            }

            let Some(target_unit) = modules.get(ref_mod) else {
                push_error(LinkError::UnresolvedModule {
                    from_module: mod_name.clone(),
                    target_module: ref_mod.clone(),
                });
                continue;
            };

            let Some(sym) = local_symbols.get(ref_mod).and_then(|tbl| tbl.get(ref_sym)) else {
                push_error(LinkError::UnresolvedSymbol {
                    from_module: mod_name.clone(),
                    target_module: ref_mod.clone(),
                    symbol: ref_sym.clone(),
                });
                continue;
            };

            if !sym
                .visibility
                .is_accessible_from(ref_mod, &target_unit.pkg, mod_name, &unit.pkg)
            {
                push_error(LinkError::PrivateAccessViolation {
                    from_module: mod_name.clone(),
                    from_pkg: unit.pkg.clone(),
                    target_module: ref_mod.clone(),
                    target_pkg: target_unit.pkg.clone(),
                    symbol: ref_sym.clone(),
                    visibility: sym.visibility,
                });
                continue;
            }

            deps.entry(mod_name.clone())
                .or_default()
                .insert(ref_mod.clone());
            call_edges.insert((mod_name.clone(), format!("{}::{}", sym.module, sym.name)));
        }
    }

    // 4. Deterministic Kahn's topological sort for acyclic dependency DAG verification.
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for mod_name in modules.keys() {
        in_degree.insert(mod_name.clone(), 0);
        dependents.insert(mod_name.clone(), BTreeSet::new());
    }

    for (mod_name, dep_set) in &deps {
        for dep in dep_set {
            if modules.contains_key(dep) {
                dependents
                    .entry(dep.clone())
                    .or_default()
                    .insert(mod_name.clone());
                if let Some(deg) = in_degree.get_mut(mod_name) {
                    *deg += 1;
                }
            }
        }
    }

    let mut ready: BTreeSet<String> = in_degree
        .iter()
        .filter_map(|(name, &deg)| if deg == 0 { Some(name.clone()) } else { None })
        .collect();

    let mut topo_order: Vec<String> = Vec::with_capacity(modules.len());

    while let Some(current) = ready.pop_first() {
        topo_order.push(current.clone());
        if let Some(children) = dependents.get(&current) {
            for child in children {
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg -= 1;
                    if *deg == 0 {
                        ready.insert(child.clone());
                    }
                }
            }
        }
    }

    if topo_order.len() < modules.len() {
        let remaining: BTreeSet<String> = in_degree
            .iter()
            .filter_map(|(name, &deg)| if deg > 0 { Some(name.clone()) } else { None })
            .collect();
        let cycle = extract_deterministic_cycle(&remaining, &deps);
        push_error(LinkError::CyclicDependency { cycle });
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(LinkedWorkspace {
        topo_order,
        resolved_table,
        call_edges,
    })
}

/// Extracts a deterministic closed cycle path `[v0, v1, ..., vk, v0]` from the subgraph
/// of nodes with non-zero in-degree remaining after Kahn's sort.
fn extract_deterministic_cycle(
    remaining: &BTreeSet<String>,
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum VisitState {
        Visiting,
        Visited,
    }

    fn dfs(
        node: &str,
        remaining: &BTreeSet<String>,
        deps: &BTreeMap<String, BTreeSet<String>>,
        state: &mut BTreeMap<String, VisitState>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node.to_string(), VisitState::Visiting);
        stack.push(node.to_string());

        if let Some(neighbors) = deps.get(node) {
            for next in neighbors {
                if !remaining.contains(next) {
                    continue;
                }
                match state.get(next).copied() {
                    Some(VisitState::Visiting) => {
                        if let Some(pos) = stack.iter().position(|item| item == next) {
                            let mut cycle = stack[pos..].to_vec();
                            cycle.push(next.clone());
                            return Some(cycle);
                        }
                    }
                    None => {
                        if let Some(cycle) = dfs(next, remaining, deps, state, stack) {
                            return Some(cycle);
                        }
                    }
                    Some(VisitState::Visited) => {}
                }
            }
        }

        stack.pop();
        state.insert(node.to_string(), VisitState::Visited);
        None
    }

    let mut state: BTreeMap<String, VisitState> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();

    for start in remaining {
        if !state.contains_key(start)
            && let Some(cycle) = dfs(start, remaining, deps, &mut state, &mut stack)
        {
            return cycle;
        }
    }

    remaining.iter().cloned().collect()
}

/// Structured diagnostic for a lower-visibility type escaping a higher-visibility signature.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisibilityEscapeError {
    pub module: String,
    pub public_symbol: String,
    pub public_visibility: Visibility,
    pub leaked_type: String,
    pub leaked_visibility: Visibility,
    pub signature: String,
}

impl VisibilityEscapeError {
    /// Returns the canonical `E-VIS-ESCAPE` diagnostic code.
    pub const fn code(&self) -> &'static str {
        "E-VIS-ESCAPE"
    }
}

impl fmt::Display for VisibilityEscapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[E-VIS-ESCAPE] {} symbol `{}::{}` exposes {} type `{}` in signature `{}`",
            self.public_visibility,
            self.module,
            self.public_symbol,
            self.leaked_visibility,
            self.leaked_type,
            self.signature
        )
    }
}

impl std::error::Error for VisibilityEscapeError {}

fn is_builtin_or_keyword_type_token(tok: &str) -> bool {
    matches!(
        tok,
        "fn"
            | "pub"
            | "type"
            | "struct"
            | "enum"
            | "design"
            | "state"
            | "with"
            | "where"
            | "mut"
            | "self"
            | "Self"
            | "Int"
            | "Bool"
            | "Str"
            | "String"
            | "Decimal"
            | "Duration"
            | "Unit"
            | "Outcome"
            | "Option"
            | "Result"
            | "Vec"
            | "BTreeMap"
            | "BTreeSet"
            | "i64"
            | "u64"
            | "i32"
            | "u32"
            | "bool"
    )
}

/// Checks every exported symbol signature across all [`ModuleUnit`]s to ensure no
/// lower-visibility (`Private` or `PubPkg`) type escapes through a higher-visibility
/// (`Pub` or `PubPkg`) signature (`SPEC-M3` visibility non-escape axiom, `E-VIS-ESCAPE`).
pub fn check_visibility_escapes(units: &[ModuleUnit]) -> Result<(), Vec<VisibilityEscapeError>> {
    // Index declared type visibilities per module (`Struct`, `Enum`, `Design`, `TypeAlias`).
    let mut type_vis_by_mod: BTreeMap<String, BTreeMap<String, Visibility>> = BTreeMap::new();
    for unit in units {
        let mod_types = type_vis_by_mod.entry(unit.name.clone()).or_default();
        for sym in &unit.symbols {
            if matches!(
                sym.kind,
                SymbolKind::Struct | SymbolKind::Enum | SymbolKind::Design | SymbolKind::TypeAlias
            ) {
                let effective_vis = if sym.name.starts_with('_') {
                    Visibility::Private
                } else {
                    sym.visibility
                };
                mod_types.insert(sym.name.clone(), effective_vis);
            }
        }
    }

    let mut errors: Vec<VisibilityEscapeError> = Vec::new();
    let mut seen: BTreeSet<VisibilityEscapeError> = BTreeSet::new();

    for unit in units {
        let local_types = type_vis_by_mod.get(&unit.name);

        for sym in &unit.symbols {
            let sym_vis = if sym.name.starts_with('_') {
                Visibility::Private
            } else {
                sym.visibility
            };
            if sym_vis == Visibility::Private {
                continue;
            }

            for tok in sym
                .signature
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            {
                if tok.is_empty()
                    || tok == sym.name
                    || is_builtin_or_keyword_type_token(tok)
                    || tok.bytes().next().is_some_and(|b| b.is_ascii_digit())
                {
                    continue;
                }

                // 1. Check local type declarations in the same module.
                let mut leaked_vis: Option<Visibility> =
                    local_types.and_then(|tbl| tbl.get(tok)).copied();

                // 2. Check imported types from upstream modules.
                if leaked_vis.is_none() {
                    for (target_mod, imp_sym) in &unit.imports {
                        if imp_sym == tok
                            && let Some(vis) = type_vis_by_mod
                                .get(target_mod)
                                .and_then(|tbl| tbl.get(tok))
                                .copied()
                        {
                            leaked_vis = Some(vis);
                            break;
                        }
                    }
                }

                // 3. Lexical `_UpperIdent` private type escape check (`SPEC-M3`).
                if leaked_vis.is_none()
                    && tok.starts_with('_')
                    && tok.chars().nth(1).is_some_and(|c| c.is_ascii_uppercase())
                {
                    leaked_vis = Some(Visibility::Private);
                }

                if let Some(t_vis) = leaked_vis
                    && t_vis < sym_vis
                {
                    let err = VisibilityEscapeError {
                        module: unit.name.clone(),
                        public_symbol: sym.name.clone(),
                        public_visibility: sym_vis,
                        leaked_type: tok.to_string(),
                        leaked_visibility: t_vis,
                        signature: sym.signature.clone(),
                    };
                    if seen.insert(err.clone()) {
                        errors.push(err);
                    }
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Rejects wildcard imports (`use foo::*` / `use foo.*`) across all [`ModuleUnit`]s
/// with canonical `E-MOD-WILDCARD-IMPORT-FORBIDDEN` diagnostics.
pub fn check_wildcard_imports(units: &[ModuleUnit]) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    for unit in units {
        for (target_mod, sym_name) in &unit.imports {
            let t = target_mod.trim();
            let s = sym_name.trim();
            if s == "*" || s.contains('*') || t.ends_with("::*") || t.ends_with(".*") {
                errors.push(format!(
                    "E-MOD-WILDCARD-IMPORT-FORBIDDEN: module `{}` forbids wildcard import `{}::{}`",
                    unit.name, target_mod, sym_name
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Verifies that a package-level dependency graph (`pkg -> {dep_pkgs}`) is acyclic
/// using deterministic Kahn's topological sort, emitting `E-PKG-CYCLIC-DEPENDENCY`
/// with a deterministic closed cycle path on failure.
pub fn validate_package_dependency_dag(
    pkg_edges: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<String>, String> {
    let mut all_nodes: BTreeSet<String> = BTreeSet::new();
    for (pkg, deps) in pkg_edges {
        all_nodes.insert(pkg.clone());
        for dep in deps {
            all_nodes.insert(dep.clone());
        }
    }

    let mut normalized_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for node in &all_nodes {
        normalized_deps.insert(node.clone(), BTreeSet::new());
        in_degree.insert(node.clone(), 0);
        dependents.insert(node.clone(), BTreeSet::new());
    }

    for (pkg, deps) in pkg_edges {
        for dep in deps {
            if normalized_deps
                .entry(pkg.clone())
                .or_default()
                .insert(dep.clone())
            {
                dependents
                    .entry(dep.clone())
                    .or_default()
                    .insert(pkg.clone());
                if let Some(deg) = in_degree.get_mut(pkg) {
                    *deg += 1;
                }
            }
        }
    }

    let mut ready: BTreeSet<String> = in_degree
        .iter()
        .filter_map(|(name, &deg)| if deg == 0 { Some(name.clone()) } else { None })
        .collect();
    let mut topo_order: Vec<String> = Vec::with_capacity(all_nodes.len());

    while let Some(current) = ready.pop_first() {
        topo_order.push(current.clone());
        if let Some(children) = dependents.get(&current) {
            for child in children {
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg -= 1;
                    if *deg == 0 {
                        ready.insert(child.clone());
                    }
                }
            }
        }
    }

    if topo_order.len() < all_nodes.len() {
        let remaining: BTreeSet<String> = in_degree
            .iter()
            .filter_map(|(name, &deg)| if deg > 0 { Some(name.clone()) } else { None })
            .collect();
        let cycle = extract_deterministic_cycle(&remaining, &normalized_deps);
        return Err(format!(
            "E-PKG-CYCLIC-DEPENDENCY: cyclic package dependency detected: {}",
            cycle.join(" -> ")
        ));
    }

    Ok(topo_order)
}

/// Runs full strict linking over [`ModuleUnit`]s: wildcard import rejection
/// (`E-MOD-WILDCARD-IMPORT-FORBIDDEN`), cross-module linking (`link_modules`),
/// visibility escape checking (`E-VIS-ESCAPE`), and cross-package acyclic DAG
/// verification (`E-PKG-CYCLIC-DEPENDENCY`).
pub fn link_modules_strict(units: &[ModuleUnit]) -> Result<LinkedWorkspace, Vec<String>> {
    check_wildcard_imports(units)?;

    let linked = link_modules(units).map_err(|errs| {
        errs.into_iter()
            .map(|err| match err {
                LinkError::CyclicDependency { cycle } => format!(
                    "E-PKG-CYCLIC-DEPENDENCY: cyclic module dependency detected: {}",
                    cycle.join(" -> ")
                ),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
    })?;

    if let Err(escapes) = check_visibility_escapes(units) {
        return Err(escapes.into_iter().map(|e| e.to_string()).collect());
    }

    let pkg_by_mod: BTreeMap<&str, &str> = units
        .iter()
        .map(|u| (u.name.as_str(), u.pkg.as_str()))
        .collect();
    let mut pkg_edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for unit in units {
        pkg_edges.entry(unit.pkg.clone()).or_default();
        for (target_mod, _) in &unit.imports {
            if let Some(&target_pkg) = pkg_by_mod.get(target_mod.as_str())
                && target_pkg != unit.pkg
            {
                pkg_edges
                    .entry(unit.pkg.clone())
                    .or_default()
                    .insert(target_pkg.to_string());
            }
        }
    }
    if let Err(cycle_err) = validate_package_dependency_dag(&pkg_edges) {
        return Err(vec![cycle_err]);
    }

    Ok(linked)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_symbol(
        module: &str,
        name: &str,
        kind: SymbolKind,
        visibility: Visibility,
        signature: &str,
    ) -> ExportedSymbol {
        ExportedSymbol {
            module: module.to_string(),
            name: name.to_string(),
            kind,
            visibility,
            signature: signature.to_string(),
        }
    }

    #[test]
    fn test_valid_multi_package_linking() {
        let core_math = ModuleUnit {
            name: "core::math".to_string(),
            pkg: "core_pkg".to_string(),
            imports: vec![],
            symbols: vec![
                make_symbol(
                    "core::math",
                    "checked_add",
                    SymbolKind::Function,
                    Visibility::Pub,
                    "fn(Int, Int) -> Int",
                ),
                make_symbol(
                    "core::math",
                    "internal_scale",
                    SymbolKind::Function,
                    Visibility::PubPkg,
                    "fn(Int) -> Int",
                ),
                make_symbol(
                    "core::math",
                    "local_helper",
                    SymbolKind::Function,
                    Visibility::Private,
                    "fn(Int) -> Int",
                ),
            ],
            references: vec![("core::math".to_string(), "local_helper".to_string())],
        };

        let core_ledger = ModuleUnit {
            name: "core::ledger".to_string(),
            pkg: "core_pkg".to_string(),
            imports: vec![
                ("core::math".to_string(), "internal_scale".to_string()),
                ("core::math".to_string(), "checked_add".to_string()),
            ],
            symbols: vec![make_symbol(
                "core::ledger",
                "Ledger",
                SymbolKind::Design,
                Visibility::Pub,
                "design Ledger",
            )],
            references: vec![
                ("core::math".to_string(), "internal_scale".to_string()),
                ("".to_string(), "checked_add".to_string()),
            ],
        };

        let app_main = ModuleUnit {
            name: "app::main".to_string(),
            pkg: "app_pkg".to_string(),
            imports: vec![
                ("core::math".to_string(), "checked_add".to_string()),
                ("core::ledger".to_string(), "Ledger".to_string()),
            ],
            symbols: vec![make_symbol(
                "app::main",
                "main",
                SymbolKind::Function,
                Visibility::Pub,
                "fn() -> Int",
            )],
            references: vec![
                ("core::math".to_string(), "checked_add".to_string()),
                ("core::ledger".to_string(), "Ledger".to_string()),
            ],
        };

        let linked = link_modules(&[app_main, core_ledger, core_math])
            .expect("valid multi-package workspace should link cleanly");

        assert_eq!(
            linked.topo_order,
            vec![
                "core::math".to_string(),
                "core::ledger".to_string(),
                "app::main".to_string(),
            ]
        );

        assert!(
            linked
                .resolved_table
                .contains_key(&("core::math".to_string(), "checked_add".to_string()))
        );
        assert!(
            linked
                .resolved_table
                .contains_key(&("app::main".to_string(), "Ledger".to_string()))
        );
        assert!(linked.call_edges.contains(&(
            "core::math".to_string(),
            "core::math::local_helper".to_string()
        )));
        assert!(linked.call_edges.contains(&(
            "core::ledger".to_string(),
            "core::math::internal_scale".to_string()
        )));
        assert!(linked.call_edges.contains(&(
            "core::ledger".to_string(),
            "core::math::checked_add".to_string()
        )));
        assert!(
            linked
                .call_edges
                .contains(&("app::main".to_string(), "core::ledger::Ledger".to_string()))
        );
    }

    #[test]
    fn test_private_access_rejection_same_package() {
        let mod_a = ModuleUnit {
            name: "pkg::a".to_string(),
            pkg: "shared_pkg".to_string(),
            imports: vec![],
            symbols: vec![make_symbol(
                "pkg::a",
                "secret_fn",
                SymbolKind::Function,
                Visibility::Private,
                "fn() -> Int",
            )],
            references: vec![],
        };

        let mod_b = ModuleUnit {
            name: "pkg::b".to_string(),
            pkg: "shared_pkg".to_string(),
            imports: vec![("pkg::a".to_string(), "secret_fn".to_string())],
            symbols: vec![],
            references: vec![("pkg::a".to_string(), "secret_fn".to_string())],
        };

        let errs = link_modules(&[mod_a, mod_b]).expect_err("private symbol must be rejected");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_PKG_PRIVATE_ACCESS);
        assert_eq!(
            errs[0],
            LinkError::PrivateAccessViolation {
                from_module: "pkg::b".to_string(),
                from_pkg: "shared_pkg".to_string(),
                target_module: "pkg::a".to_string(),
                target_pkg: "shared_pkg".to_string(),
                symbol: "secret_fn".to_string(),
                visibility: Visibility::Private,
            }
        );
    }

    #[test]
    fn test_cross_pkg_pub_pkg_rejection() {
        let lib_mod = ModuleUnit {
            name: "bank::vault".to_string(),
            pkg: "bank_pkg".to_string(),
            imports: vec![],
            symbols: vec![make_symbol(
                "bank::vault",
                "VaultState",
                SymbolKind::Struct,
                Visibility::PubPkg,
                "struct VaultState",
            )],
            references: vec![],
        };

        let foreign_mod = ModuleUnit {
            name: "client::api".to_string(),
            pkg: "client_pkg".to_string(),
            imports: vec![("bank::vault".to_string(), "VaultState".to_string())],
            symbols: vec![],
            references: vec![],
        };

        let errs = link_modules(&[lib_mod, foreign_mod])
            .expect_err("cross-package PubPkg access must be rejected");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_PKG_PRIVATE_ACCESS);
        assert_eq!(
            errs[0],
            LinkError::PrivateAccessViolation {
                from_module: "client::api".to_string(),
                from_pkg: "client_pkg".to_string(),
                target_module: "bank::vault".to_string(),
                target_pkg: "bank_pkg".to_string(),
                symbol: "VaultState".to_string(),
                visibility: Visibility::PubPkg,
            }
        );
    }

    #[test]
    fn test_cycle_rejection() {
        let mod_a = ModuleUnit {
            name: "mod_a".to_string(),
            pkg: "ws".to_string(),
            imports: vec![("mod_b".to_string(), "from_b".to_string())],
            symbols: vec![make_symbol(
                "mod_a",
                "from_a",
                SymbolKind::Function,
                Visibility::Pub,
                "fn() -> Int",
            )],
            references: vec![],
        };

        let mod_b = ModuleUnit {
            name: "mod_b".to_string(),
            pkg: "ws".to_string(),
            imports: vec![("mod_c".to_string(), "from_c".to_string())],
            symbols: vec![make_symbol(
                "mod_b",
                "from_b",
                SymbolKind::Function,
                Visibility::Pub,
                "fn() -> Int",
            )],
            references: vec![],
        };

        let mod_c = ModuleUnit {
            name: "mod_c".to_string(),
            pkg: "ws".to_string(),
            imports: vec![("mod_a".to_string(), "from_a".to_string())],
            symbols: vec![make_symbol(
                "mod_c",
                "from_c",
                SymbolKind::Function,
                Visibility::Pub,
                "fn() -> Int",
            )],
            references: vec![],
        };

        let errs = link_modules(&[mod_c, mod_a, mod_b]).expect_err("cycle must be rejected");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_PKG_CYCLE);
        assert_eq!(
            errs[0],
            LinkError::CyclicDependency {
                cycle: vec![
                    "mod_a".to_string(),
                    "mod_b".to_string(),
                    "mod_c".to_string(),
                    "mod_a".to_string(),
                ],
            }
        );
    }

    #[test]
    fn test_ambiguous_import_rejection() {
        let left = ModuleUnit {
            name: "left".to_string(),
            pkg: "p1".to_string(),
            imports: vec![],
            symbols: vec![make_symbol(
                "left",
                "Token",
                SymbolKind::Enum,
                Visibility::Pub,
                "enum Token",
            )],
            references: vec![],
        };

        let right = ModuleUnit {
            name: "right".to_string(),
            pkg: "p2".to_string(),
            imports: vec![],
            symbols: vec![make_symbol(
                "right",
                "Token",
                SymbolKind::TypeAlias,
                Visibility::Pub,
                "type Token = Int",
            )],
            references: vec![],
        };

        let consumer = ModuleUnit {
            name: "consumer".to_string(),
            pkg: "p3".to_string(),
            imports: vec![
                ("left".to_string(), "Token".to_string()),
                ("right".to_string(), "Token".to_string()),
            ],
            symbols: vec![],
            references: vec![("".to_string(), "Token".to_string())],
        };

        let errs =
            link_modules(&[left, right, consumer]).expect_err("ambiguous import must be rejected");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), ERR_PKG_AMBIGUOUS_IMPORT);
        assert_eq!(
            errs[0],
            LinkError::AmbiguousImport {
                module: "consumer".to_string(),
                symbol: "Token".to_string(),
                candidates: vec!["left".to_string(), "right".to_string()],
            }
        );
    }

    #[test]
    fn test_unresolved_module_and_symbol_rejection() {
        let base = ModuleUnit {
            name: "base".to_string(),
            pkg: "p".to_string(),
            imports: vec![],
            symbols: vec![make_symbol(
                "base",
                "ok",
                SymbolKind::Function,
                Visibility::Pub,
                "fn()",
            )],
            references: vec![],
        };

        let broken = ModuleUnit {
            name: "broken".to_string(),
            pkg: "p".to_string(),
            imports: vec![
                ("missing_mod".to_string(), "x".to_string()),
                ("base".to_string(), "missing_sym".to_string()),
            ],
            symbols: vec![],
            references: vec![],
        };

        let errs = link_modules(&[base, broken]).expect_err("unresolved items must fail");
        assert_eq!(errs.len(), 2);
        assert_eq!(errs[0].code(), ERR_PKG_UNRESOLVED_MODULE);
        assert_eq!(errs[1].code(), ERR_PKG_UNRESOLVED_SYMBOL);
    }

    #[test]
    fn test_visibility_lattice_laws() {
        assert!(Visibility::Private < Visibility::PubPkg);
        assert!(Visibility::PubPkg < Visibility::Pub);
        assert_eq!(Visibility::Pub.meet(Visibility::PubPkg), Visibility::PubPkg);
        assert_eq!(
            Visibility::PubPkg.meet(Visibility::Private),
            Visibility::Private
        );
        assert_eq!(
            Visibility::Private.join(Visibility::PubPkg),
            Visibility::PubPkg
        );
        assert_eq!(Visibility::PubPkg.join(Visibility::Pub), Visibility::Pub);
    }

    #[test]
    fn test_visibility_escape_rejection() {
        let leaky = ModuleUnit {
            name: "vault::api".to_string(),
            pkg: "vault_pkg".to_string(),
            imports: vec![],
            symbols: vec![
                make_symbol(
                    "vault::api",
                    "_InternalSecret",
                    SymbolKind::Struct,
                    Visibility::Private,
                    "struct _InternalSecret",
                ),
                make_symbol(
                    "vault::api",
                    "export_secret",
                    SymbolKind::Function,
                    Visibility::Pub,
                    "fn(x: _InternalSecret) -> Int",
                ),
            ],
            references: vec![],
        };

        let errs = check_visibility_escapes(&[leaky])
            .expect_err("public function exposing private type must fail with E-VIS-ESCAPE");
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code(), "E-VIS-ESCAPE");
        assert!(errs[0].to_string().contains("E-VIS-ESCAPE"));
        assert_eq!(errs[0].leaked_type, "_InternalSecret");
    }

    #[test]
    fn test_wildcard_import_and_package_cycle_rejection() {
        let wild_mod = ModuleUnit {
            name: "app::main".to_string(),
            pkg: "app_pkg".to_string(),
            imports: vec![("ledger".to_string(), "*".to_string())],
            symbols: vec![],
            references: vec![],
        };
        let wild_errs = check_wildcard_imports(&[wild_mod])
            .expect_err("wildcard import must fail with E-MOD-WILDCARD-IMPORT-FORBIDDEN");
        assert!(wild_errs[0].contains("E-MOD-WILDCARD-IMPORT-FORBIDDEN"));

        let mut pkg_edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        pkg_edges
            .entry("pkg_a".to_string())
            .or_default()
            .insert("pkg_b".to_string());
        pkg_edges
            .entry("pkg_b".to_string())
            .or_default()
            .insert("pkg_a".to_string());
        let cyc_err = validate_package_dependency_dag(&pkg_edges)
            .expect_err("cyclic package graph must fail with E-PKG-CYCLIC-DEPENDENCY");
        assert!(cyc_err.contains("E-PKG-CYCLIC-DEPENDENCY"));
    }
}
