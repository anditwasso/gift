// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Multi-File `module`/`use`, 4-Tier Visibility (`Public`, `PubPkg`, `PubSuper`,
//! `Private`), and Acyclic Topological Dependency Resolver for Gift v1.0.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//!
//!   Detects direct, indirect, and self import cycles (`E-MOD-IMPORT-CYCLE`)
//!
//!   Enforces the 4-tier visibility lattice (`E-MOD-PRIVATE-ACCESS`)
//!
//!   Produces a canonical, input-order-independent topological compilation order

use crate::diagnostic_catalog_ssot::ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code for an import cycle in the workspace module dependency graph.
pub const ERR_MOD_IMPORT_CYCLE: &str = "E-MOD-IMPORT-CYCLE";

/// Error code for a visibility violation when importing an inaccessible item.
pub const ERR_MOD_PRIVATE_ACCESS: &str = "E-MOD-PRIVATE-ACCESS";

/// Error code for an import referencing a module that does not exist in the workspace.
pub const ERR_MOD_UNKNOWN_MODULE: &str = "E-MOD-UNKNOWN-MODULE";

/// Error code for an import referencing an item not exported by the target module.
pub const ERR_MOD_UNKNOWN_ITEM: &str = "E-MOD-UNKNOWN-ITEM";

/// Error code for duplicate module definitions with the same fully qualified name.
pub const ERR_MOD_DUPLICATE_MODULE: &str = "E-MOD-DUPLICATE-MODULE";

/// Error code for duplicate exported item names within the same module.
pub const ERR_MOD_DUPLICATE_EXPORT: &str = "E-MOD-DUPLICATE-EXPORT";

/// Error code for forbidden wildcard imports (`use foo::*` / `use foo.*`).
pub const ERR_MOD_WILDCARD_IMPORT_FORBIDDEN: &str = ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN;

/// Derives a canonical dot-separated module name from a relative `.gift` file path
/// following Gift's file-is-module rule (`src/ledger/account.gift` -> `ledger.account`).
pub fn derive_module_name_from_path(rel_path: &str) -> String {
    let normalized = rel_path.trim().replace('\\', "/");
    let no_dot = normalized.trim_start_matches("./");
    let stripped = no_dot.strip_prefix("src/").unwrap_or(no_dot);
    let without_ext = stripped.strip_suffix(".gift").unwrap_or(stripped);
    let segments: Vec<&str> = without_ext
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != ".")
        .collect();
    if segments.is_empty() {
        "main".to_string()
    } else {
        segments.join(".")
    }
}

/// Returns `true` iff `name` uses Gift's lexical module-private `_` prefix (`SPEC-M3`).
pub fn is_private_ident(name: &str) -> bool {
    name.starts_with('_')
}

/// Returns `true` iff `rel_path` is a companion white-box test or DST file
/// (`*.test.gift` / `*.dst.gift`) excluded from production workspace builds.
pub fn is_companion_test_file(rel_path: &str) -> bool {
    let normalized = rel_path.trim().replace('\\', "/");
    normalized.ends_with(".test.gift") || normalized.ends_with(".dst.gift")
}

/// Validates that an import statement or path does not contain a wildcard (`*`),
/// rejecting `use foo::*`, `use foo.*`, or `*` with `E-MOD-WILDCARD-IMPORT-FORBIDDEN`.
pub fn validate_no_wildcard_import(module_name: &str, import_path: &str) -> Result<(), String> {
    let trimmed = import_path.trim().trim_end_matches(';').trim();
    let has_wildcard = trimmed == "*"
        || trimmed.ends_with("::*")
        || trimmed.ends_with(".*")
        || trimmed
            .split(|c: char| c.is_whitespace() || c == '{' || c == '}' || c == ',')
            .any(|tok| tok == "*" || tok.ends_with("::*") || tok.ends_with(".*"));
    if has_wildcard {
        return Err(format!(
            "{ERR_MOD_WILDCARD_IMPORT_FORBIDDEN}: module '{module_name}' uses forbidden wildcard import '{trimmed}'"
        ));
    }
    Ok(())
}

/// 4-tier export visibility lattice for Gift v1.0 modules:
/// `Private < PubSuper < PubPkg < Public`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    PubPkg,
    PubSuper,
    Private,
}

impl Visibility {
    /// Checks whether an item with this visibility declared in `(target_pkg, target_mod)`
    /// is accessible from `(importer_pkg, importer_mod)`.
    pub fn is_accessible_from(
        self,
        importer_pkg: &str,
        importer_mod: &str,
        target_pkg: &str,
        target_mod: &str,
    ) -> bool {
        match self {
            Self::Public => true,
            Self::PubPkg => importer_pkg == target_pkg,
            Self::PubSuper => {
                if importer_pkg != target_pkg {
                    return false;
                }
                let target_segs = split_module_path(target_mod);
                let importer_segs = split_module_path(importer_mod);
                if target_segs.len() <= 1 {
                    // Top-level module in its package: parent scope is the package root.
                    return true;
                }
                let parent_segs = &target_segs[..target_segs.len() - 1];
                importer_segs.len() >= parent_segs.len()
                    && importer_segs[..parent_segs.len()] == *parent_segs
            }
            Self::Private => importer_pkg == target_pkg && importer_mod == target_mod,
        }
    }
}

impl fmt::Display for Visibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Public => f.write_str("Public"),
            Self::PubPkg => f.write_str("PubPkg"),
            Self::PubSuper => f.write_str("PubSuper"),
            Self::Private => f.write_str("Private"),
        }
    }
}

/// An item exported by a `ModuleUnit` with its declared visibility tier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExportedItem {
    pub name: String,
    pub vis: Visibility,
}

/// A compilation unit representing a Gift v1.0 module within a package.
///
/// Each entry in `imports` is a `(target_mod, item_name)` pair representing
/// `use <target_mod>::<item_name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleUnit {
    pub name: String,
    pub pkg: String,
    pub imports: Vec<(String, String)>,
    pub exports: Vec<ExportedItem>,
}

/// Splits a module path into hierarchical segments, supporting both `::` and `.` separators.
fn split_module_path(path: &str) -> Vec<&str> {
    if path.contains("::") {
        path.split("::").filter(|s| !s.is_empty()).collect()
    } else if path.contains('.') {
        path.split('.').filter(|s| !s.is_empty()).collect()
    } else if path.is_empty() {
        Vec::new()
    } else {
        vec![path]
    }
}

/// Resolves all workspace modules, checking for import cycles, missing targets,
/// and 4-tier visibility violations, and returns a deterministic topological
/// compilation order (dependencies before dependents).
pub fn resolve_workspace_modules(mods: &[ModuleUnit]) -> Result<Vec<String>, String> {
    // 1. Index modules deterministically and reject duplicate module names or duplicate exports.
    let mut modules: BTreeMap<&str, &ModuleUnit> = BTreeMap::new();
    let mut exports_by_mod: BTreeMap<&str, BTreeMap<&str, Visibility>> = BTreeMap::new();

    for unit in mods {
        if modules.insert(unit.name.as_str(), unit).is_some() {
            return Err(format!(
                "{ERR_MOD_DUPLICATE_MODULE}: duplicate module '{}'",
                unit.name
            ));
        }

        let mut item_map: BTreeMap<&str, Visibility> = BTreeMap::new();
        for item in &unit.exports {
            if item_map.insert(item.name.as_str(), item.vis).is_some() {
                return Err(format!(
                    "{ERR_MOD_DUPLICATE_EXPORT}: module '{}' exports duplicate item '{}'",
                    unit.name, item.name
                ));
            }
        }
        exports_by_mod.insert(unit.name.as_str(), item_map);
    }

    // 1.5. Reject wildcard imports (`use foo::*` / `use foo.*`) fail-closed.
    for (&mod_name, &unit) in &modules {
        for (target_mod, item_name) in &unit.imports {
            validate_no_wildcard_import(mod_name, target_mod)?;
            validate_no_wildcard_import(mod_name, item_name)?;
        }
    }

    // 2. Build deterministic dependency adjacency structures.
    //    `deps[m]` = set of modules that `m` imports from.
    //    `dependents[t]` = set of modules that import from `t` (edges `t -> m`).
    let mut deps: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut dependents: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut in_degree: BTreeMap<&str, usize> = BTreeMap::new();

    for &mod_name in modules.keys() {
        deps.insert(mod_name, BTreeSet::new());
        dependents.insert(mod_name, BTreeSet::new());
        in_degree.insert(mod_name, 0);
    }

    for (&mod_name, &unit) in &modules {
        for (target_mod, _item_name) in &unit.imports {
            let target = target_mod.as_str();
            if modules.contains_key(target) {
                let inserted = deps.entry(mod_name).or_default().insert(target);
                if inserted {
                    dependents.entry(target).or_default().insert(mod_name);
                    *in_degree.entry(mod_name).or_insert(0) += 1;
                }
            }
        }
    }

    // 3. Deterministic Kahn's topological sort using `BTreeSet` (lexicographical tie-breaking).
    let mut ready: BTreeSet<&str> = BTreeSet::new();
    for (&mod_name, &deg) in &in_degree {
        if deg == 0 {
            ready.insert(mod_name);
        }
    }

    let mut topo_order: Vec<String> = Vec::with_capacity(modules.len());
    while let Some(current) = ready.pop_first() {
        topo_order.push(current.to_owned());
        if let Some(children) = dependents.get(current) {
            for &dependent in children {
                if let Some(deg) = in_degree.get_mut(dependent) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(dependent);
                    }
                }
            }
        }
    }

    // 4. If not all modules were scheduled, extract a deterministic cycle witness.
    if topo_order.len() != modules.len() {
        let cycle = find_deterministic_cycle(&deps);
        return Err(format!(
            "{ERR_MOD_IMPORT_CYCLE}: import cycle detected: {}",
            cycle.join(" -> ")
        ));
    }

    // 5. Enforce target existence, exported item existence, and 4-tier visibility rules
    //    in deterministic module order.
    for (&mod_name, &unit) in &modules {
        for (target_mod, item_name) in &unit.imports {
            let target = target_mod.as_str();
            let Some(&target_unit) = modules.get(target) else {
                return Err(format!(
                    "{ERR_MOD_UNKNOWN_MODULE}: module '{}' (pkg '{}') imports unknown module '{}'",
                    mod_name, unit.pkg, target_mod
                ));
            };

            let Some(target_exports) = exports_by_mod.get(target) else {
                return Err(format!(
                    "{ERR_MOD_UNKNOWN_MODULE}: module '{}' (pkg '{}') imports unknown module '{}'",
                    mod_name, unit.pkg, target_mod
                ));
            };
            let Some(&vis) = target_exports.get(item_name.as_str()) else {
                return Err(format!(
                    "{ERR_MOD_UNKNOWN_ITEM}: module '{}' (pkg '{}') imports unknown item '{}' from module '{}'",
                    mod_name, unit.pkg, item_name, target_mod
                ));
            };

            if !vis.is_accessible_from(&unit.pkg, mod_name, &target_unit.pkg, target) {
                return Err(format!(
                    "{ERR_MOD_PRIVATE_ACCESS}: module '{}' (pkg '{}') cannot access {} item '{}::{}' (pkg '{}')",
                    mod_name, unit.pkg, vis, target_mod, item_name, target_unit.pkg
                ));
            }
        }
    }

    Ok(topo_order)
}

/// Finds a canonical cycle witness in the dependency graph (`importer -> target_mod`)
/// using deterministic DFS over `BTreeMap`/`BTreeSet`.
fn find_deterministic_cycle<'a>(deps: &BTreeMap<&'a str, BTreeSet<&'a str>>) -> Vec<&'a str> {
    // 0 = unvisited, 1 = visiting (on stack), 2 = finished
    let mut state: BTreeMap<&'a str, u8> = BTreeMap::new();
    let mut stack: Vec<&'a str> = Vec::new();

    for &node in deps.keys() {
        if state.get(node).copied().unwrap_or(0) == 0
            && let Some(cycle) = dfs_find_cycle(node, deps, &mut state, &mut stack)
        {
            return cycle;
        }
    }

    Vec::new()
}

fn dfs_find_cycle<'a>(
    node: &'a str,
    deps: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    state: &mut BTreeMap<&'a str, u8>,
    stack: &mut Vec<&'a str>,
) -> Option<Vec<&'a str>> {
    state.insert(node, 1);
    stack.push(node);

    if let Some(neighbors) = deps.get(node) {
        for &next in neighbors {
            match state.get(next).copied().unwrap_or(0) {
                1 => {
                    let start_idx = stack.iter().position(|&n| n == next).unwrap_or(0);
                    let mut cycle: Vec<&'a str> =
                        stack.get(start_idx..).unwrap_or_default().to_vec();
                    cycle.push(next);
                    return Some(cycle);
                }
                0 => {
                    if let Some(cycle) = dfs_find_cycle(next, deps, state, stack) {
                        return Some(cycle);
                    }
                }
                _ => {}
            }
        }
    }

    stack.pop();
    state.insert(node, 2);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, vis: Visibility) -> ExportedItem {
        ExportedItem {
            name: name.to_owned(),
            vis,
        }
    }

    fn module(
        name: &str,
        pkg: &str,
        imports: &[(&str, &str)],
        exports: Vec<ExportedItem>,
    ) -> ModuleUnit {
        ModuleUnit {
            name: name.to_owned(),
            pkg: pkg.to_owned(),
            imports: imports
                .iter()
                .map(|(m, i)| ((*m).to_owned(), (*i).to_owned()))
                .collect(),
            exports,
        }
    }

    #[test]
    fn resolves_diamond_dag_in_deterministic_topological_order() {
        let mods_a = vec![
            module(
                "app",
                "main_pkg",
                &[("db", "connect"), ("auth", "verify")],
                vec![],
            ),
            module(
                "db",
                "main_pkg",
                &[("core", "Config")],
                vec![item("connect", Visibility::Public)],
            ),
            module(
                "auth",
                "main_pkg",
                &[("core", "Config")],
                vec![item("verify", Visibility::PubPkg)],
            ),
            module(
                "core",
                "main_pkg",
                &[],
                vec![item("Config", Visibility::Public)],
            ),
        ];
        let mods_b: Vec<ModuleUnit> = mods_a.iter().cloned().rev().collect();

        let order_a = resolve_workspace_modules(&mods_a).expect("diamond DAG should resolve");
        let order_b = resolve_workspace_modules(&mods_b).expect("reversed input should resolve");

        assert_eq!(order_a, vec!["core", "auth", "db", "app"]);
        assert_eq!(order_a, order_b);
    }

    #[test]
    fn detects_direct_and_indirect_import_cycles() {
        let direct = vec![
            module(
                "a",
                "pkg",
                &[("b", "x")],
                vec![item("y", Visibility::Public)],
            ),
            module(
                "b",
                "pkg",
                &[("a", "y")],
                vec![item("x", Visibility::Public)],
            ),
        ];
        let err = resolve_workspace_modules(&direct).expect_err("direct cycle must fail");
        assert!(
            err.starts_with(ERR_MOD_IMPORT_CYCLE),
            "unexpected error: {err}"
        );

        let indirect = vec![
            module(
                "a",
                "pkg",
                &[("b", "x")],
                vec![item("z", Visibility::Public)],
            ),
            module(
                "b",
                "pkg",
                &[("c", "y")],
                vec![item("x", Visibility::Public)],
            ),
            module(
                "c",
                "pkg",
                &[("a", "z")],
                vec![item("y", Visibility::Public)],
            ),
        ];
        let err = resolve_workspace_modules(&indirect).expect_err("3-node cycle must fail");
        assert!(
            err.starts_with(ERR_MOD_IMPORT_CYCLE),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn detects_self_import_cycle() {
        let self_cycle = vec![module(
            "solo",
            "pkg",
            &[("solo", "f")],
            vec![item("f", Visibility::Public)],
        )];
        let err = resolve_workspace_modules(&self_cycle).expect_err("self-import must fail");
        assert!(
            err.starts_with(ERR_MOD_IMPORT_CYCLE),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn enforces_private_and_pub_pkg_visibility() {
        let private_cross_mod = vec![
            module(
                "secret",
                "pkg_a",
                &[],
                vec![item("key", Visibility::Private)],
            ),
            module("reader", "pkg_a", &[("secret", "key")], vec![]),
        ];
        let err = resolve_workspace_modules(&private_cross_mod)
            .expect_err("Private item must not be accessible from another module");
        assert!(
            err.starts_with(ERR_MOD_PRIVATE_ACCESS),
            "unexpected error: {err}"
        );

        let pub_pkg_cross_pkg = vec![
            module(
                "internal",
                "pkg_a",
                &[],
                vec![item("helper", Visibility::PubPkg)],
            ),
            module("consumer", "pkg_b", &[("internal", "helper")], vec![]),
        ];
        let err = resolve_workspace_modules(&pub_pkg_cross_pkg)
            .expect_err("PubPkg item must not be accessible from another package");
        assert!(
            err.starts_with(ERR_MOD_PRIVATE_ACCESS),
            "unexpected error: {err}"
        );

        let pub_cross_pkg = vec![
            module("api", "pkg_a", &[], vec![item("serve", Visibility::Public)]),
            module("consumer", "pkg_b", &[("api", "serve")], vec![]),
        ];
        let order = resolve_workspace_modules(&pub_cross_pkg)
            .expect("Public item should be accessible across packages");
        assert_eq!(order, vec!["api", "consumer"]);
    }

    #[test]
    fn enforces_pub_super_visibility_hierarchy() {
        let valid_sibling = vec![
            module(
                "app::net::tcp",
                "pkg_a",
                &[],
                vec![item("socket", Visibility::PubSuper)],
            ),
            module(
                "app::net::tls",
                "pkg_a",
                &[("app::net::tcp", "socket")],
                vec![],
            ),
            module("app::net", "pkg_a", &[("app::net::tcp", "socket")], vec![]),
        ];
        let order = resolve_workspace_modules(&valid_sibling)
            .expect("parent and sibling modules in same package may access PubSuper");
        assert_eq!(order, vec!["app::net::tcp", "app::net", "app::net::tls"]);

        let invalid_cousin = vec![
            module(
                "app::net::tcp",
                "pkg_a",
                &[],
                vec![item("socket", Visibility::PubSuper)],
            ),
            module(
                "app::storage",
                "pkg_a",
                &[("app::net::tcp", "socket")],
                vec![],
            ),
        ];
        let err = resolve_workspace_modules(&invalid_cousin)
            .expect_err("outside parent scope must not access PubSuper");
        assert!(
            err.starts_with(ERR_MOD_PRIVATE_ACCESS),
            "unexpected error: {err}"
        );

        let invalid_other_pkg = vec![
            module(
                "app::net::tcp",
                "pkg_a",
                &[],
                vec![item("socket", Visibility::PubSuper)],
            ),
            module(
                "app::net::tls",
                "pkg_b",
                &[("app::net::tcp", "socket")],
                vec![],
            ),
        ];
        let err = resolve_workspace_modules(&invalid_other_pkg)
            .expect_err("different package must not access PubSuper");
        assert!(
            err.starts_with(ERR_MOD_PRIVATE_ACCESS),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_unknown_module_and_unknown_item() {
        let missing_mod = vec![module("a", "pkg", &[("missing", "x")], vec![])];
        let err = resolve_workspace_modules(&missing_mod).expect_err("missing module must fail");
        assert!(
            err.starts_with(ERR_MOD_UNKNOWN_MODULE),
            "unexpected error: {err}"
        );

        let missing_item = vec![
            module("b", "pkg", &[], vec![item("present", Visibility::Public)]),
            module("a", "pkg", &[("b", "absent")], vec![]),
        ];
        let err = resolve_workspace_modules(&missing_item).expect_err("missing item must fail");
        assert!(
            err.starts_with(ERR_MOD_UNKNOWN_ITEM),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_wildcard_imports_with_canonical_code() {
        let wildcard_item = vec![
            module("foo", "pkg", &[], vec![item("bar", Visibility::Public)]),
            module("consumer", "pkg", &[("foo", "*")], vec![]),
        ];
        let err = resolve_workspace_modules(&wildcard_item)
            .expect_err("wildcard item import must be rejected");
        assert!(
            err.contains(ERR_MOD_WILDCARD_IMPORT_FORBIDDEN),
            "unexpected error: {err}"
        );

        let err_colon = validate_no_wildcard_import("main", "use foo::*")
            .expect_err("use foo::* must be rejected");
        assert!(
            err_colon.contains(ERR_MOD_WILDCARD_IMPORT_FORBIDDEN),
            "unexpected error: {err_colon}"
        );

        let err_dot = validate_no_wildcard_import("main", "use foo.*")
            .expect_err("use foo.* must be rejected");
        assert!(
            err_dot.contains(ERR_MOD_WILDCARD_IMPORT_FORBIDDEN),
            "unexpected error: {err_dot}"
        );

        assert!(validate_no_wildcard_import("main", "use foo.bar").is_ok());
    }

    #[test]
    fn derives_file_is_module_names_and_lexical_visibility() {
        assert_eq!(derive_module_name_from_path("src/ledger.gift"), "ledger");
        assert_eq!(
            derive_module_name_from_path("src/ledger/account.gift"),
            "ledger.account"
        );
        assert_eq!(derive_module_name_from_path("./src/main.gift"), "main");
        assert!(is_private_ident("_SecretKey"));
        assert!(is_private_ident("_helper"));
        assert!(!is_private_ident("Vault"));
        assert!(is_companion_test_file("src/vault.test.gift"));
        assert!(is_companion_test_file("src/vault.dst.gift"));
        assert!(!is_companion_test_file("src/vault.gift"));
    }
}
