//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Manifest discovery, recursive `.gift` collection, and topological module ordering.

const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::module_resolver::is_companion_test_file;
use crate::spine_stage1_cst_hir::SourceFile;
use crate::workspace_manifest::{ERR_PKG_CYCLE, GiftManifest, WorkspaceGraph, parse_gift_toml};

use super::codegen::collect_external_dependencies;
use super::parser::parse_gift_source;
use super::util::{normalize_rel_path, sanitize_rust_ident};
use super::validation::{validate_package_name, validate_safe_rel_path};
use super::{DiscoveredModule, DiscoveredWorkspace};

fn collect_gift_source_files_recursive(
    dir: &Path,
    rel_prefix: &str,
    out: &mut BTreeMap<String, SourceFile>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("failed to read source directory '{}': {err}", dir.display()))?;

    let mut ordered_entries: BTreeMap<String, PathBuf> = BTreeMap::new();
    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("failed to inspect entry in '{}': {err}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().to_string();
        ordered_entries.insert(name, entry.path());
    }

    for (name, path) in ordered_entries {
        let rel_path = normalize_rel_path(&format!("{rel_prefix}/{name}"));
        if path.is_dir() {
            collect_gift_source_files_recursive(&path, &rel_path, out)?;
        } else if path.is_file()
            && path.extension().and_then(|s| s.to_str()) == Some("gift")
            && !is_companion_test_file(&rel_path)
        {
            let content = fs::read_to_string(&path)
                .map_err(|err| format!("failed to read Gift source '{}': {err}", path.display()))?;
            out.insert(
                rel_path.clone(),
                SourceFile {
                    path: rel_path,
                    content,
                },
            );
        }
    }

    Ok(())
}

/// Loads `gift.toml` from `dir_or_manifest` (either a workspace directory or a
/// `gift.toml` path), validates package names, acyclic package dependencies
/// (`E-PKG-CYCLIC-DEPENDENCY`), and diamond dependency coherence
/// (`E-PKG-DIAMOND-CONFLICT`), and discovers all production `.gift` source files
/// in deterministic `BTreeMap` order for single-spine compilation.
pub fn discover_workspace_from_manifest_dir(
    dir_or_manifest: &Path,
) -> Result<DiscoveredWorkspace, String> {
    let manifest_path = if dir_or_manifest.is_dir() {
        dir_or_manifest.join(MANIFEST_GIFT_TOML)
    } else {
        dir_or_manifest.to_path_buf()
    };

    let manifest_src = fs::read_to_string(&manifest_path).map_err(|err| {
        format!(
            "failed to read manifest '{}': {err}",
            manifest_path.display()
        )
    })?;
    let root_manifest = parse_gift_toml(&manifest_src)
        .map_err(|err| format!("failed to parse '{}': {err}", manifest_path.display()))?;

    if let Some(pkg) = &root_manifest.package {
        validate_package_name(&pkg.name)?;
        if let Some(entry) = &pkg.entry {
            validate_safe_rel_path(entry)?;
        }
    }
    for dep_name in root_manifest.dependencies.keys() {
        validate_package_name(dep_name)?;
    }

    let workspace_root = manifest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let mut member_manifests: BTreeMap<String, GiftManifest> = BTreeMap::new();
    let mut member_dirs: BTreeMap<String, PathBuf> = BTreeMap::new();
    let has_root_src = workspace_root.join("src").is_dir();

    if let Some(ws) = &root_manifest.workspace {
        let excluded: BTreeSet<&str> = ws.exclude.iter().map(String::as_str).collect();
        for member_rel in &ws.members {
            if excluded.contains(member_rel.as_str()) {
                continue;
            }
            let safe_member_rel = validate_safe_rel_path(member_rel)?;
            let member_dir = workspace_root.join(&safe_member_rel);
            let member_manifest_path = member_dir.join(MANIFEST_GIFT_TOML);
            if member_manifest_path.is_file() {
                let member_src = fs::read_to_string(&member_manifest_path).map_err(|err| {
                    format!(
                        "failed to read workspace member manifest '{}': {err}",
                        member_manifest_path.display()
                    )
                })?;
                let parsed_member = parse_gift_toml(&member_src).map_err(|err| {
                    format!(
                        "failed to parse workspace member manifest '{}': {err}",
                        member_manifest_path.display()
                    )
                })?;
                if let Some(pkg) = &parsed_member.package {
                    validate_package_name(&pkg.name)?;
                    if let Some(entry) = &pkg.entry {
                        validate_safe_rel_path(entry)?;
                    }
                    member_dirs.insert(pkg.name.clone(), member_dir);
                }
                for dep_name in parsed_member.dependencies.keys() {
                    validate_package_name(dep_name)?;
                }
                member_manifests.insert(safe_member_rel, parsed_member);
            } else if root_manifest.package.is_some() && has_root_src {
                // Single-package workspace whose `[workspace] members` lists logical
                // file-is-module units under `src/` (e.g. `examples/workspaces/vault_ledger`).
                continue;
            } else {
                return Err(format!(
                    "failed to read workspace member manifest '{}': file not found",
                    member_manifest_path.display()
                ));
            }
        }
    }

    let mut graph_root_manifest = root_manifest.clone();
    if member_manifests.is_empty() {
        // Logical single-package workspace: clear synthetic member names before graph build.
        graph_root_manifest.workspace = None;
        let root_pkg_name = graph_root_manifest.package.as_ref().map(|p| p.name.clone());
        graph_root_manifest.dependencies.retain(|dep_name, spec| {
            spec.path.is_none() || root_pkg_name.as_deref() == Some(dep_name.as_str())
        });
    }

    let graph = WorkspaceGraph::from_manifests(Some(&graph_root_manifest), &member_manifests)
        .map_err(|err| format!("workspace graph validation failed: {err}"))?;
    let package_build_order = graph.resolve_build_order().map_err(|err| {
        if err.code == ERR_PKG_CYCLE {
            format!("E-PKG-CYCLIC-DEPENDENCY: workspace dependency resolution failed: {err}")
        } else {
            format!("workspace dependency resolution failed: {err}")
        }
    })?;

    let mut internal_packages: BTreeSet<String> = BTreeSet::new();
    if let Some(pkg) = &root_manifest.package {
        internal_packages.insert(pkg.name.clone());
    }
    for pkg_name in member_dirs.keys() {
        internal_packages.insert(pkg_name.clone());
    }
    let _external_deps =
        collect_external_dependencies(&root_manifest, &member_manifests, &internal_packages)?;

    let (package_name, package_version, entry_hint) = if let Some(pkg) = &root_manifest.package {
        (pkg.name.clone(), pkg.version.clone(), pkg.entry.clone())
    } else if let Some(first_pkg) = package_build_order.last() {
        let meta = graph
            .packages()
            .get(first_pkg)
            .and_then(|m| m.package.as_ref());
        (
            first_pkg.clone(),
            meta.map(|m| m.version.clone())
                .unwrap_or_else(|| "0.1.0".to_string()),
            meta.and_then(|m| m.entry.clone()),
        )
    } else {
        ("gift_workspace".to_string(), "0.1.0".to_string(), None)
    };

    let mut discovered_files: BTreeMap<String, SourceFile> = BTreeMap::new();
    if root_manifest.package.is_some() || member_dirs.is_empty() {
        let root_src_dir = workspace_root.join("src");
        if root_src_dir.is_dir() {
            collect_gift_source_files_recursive(&root_src_dir, "src", &mut discovered_files)?;
        }
    }

    for pkg_name in &package_build_order {
        if let Some(dir) = member_dirs.get(pkg_name) {
            let member_src_dir = dir.join("src");
            if member_src_dir.is_dir() {
                let rel_prefix = dir
                    .strip_prefix(workspace_root)
                    .ok()
                    .map(|p| format!("{}/src", p.to_string_lossy().replace('\\', "/")))
                    .unwrap_or_else(|| format!("{pkg_name}/src"));
                collect_gift_source_files_recursive(
                    &member_src_dir,
                    &rel_prefix,
                    &mut discovered_files,
                )?;
            }
        }
    }

    if discovered_files.is_empty() {
        return Err(format!(
            "no .gift source modules discovered under '{}/src'",
            workspace_root.display()
        ));
    }

    Ok(DiscoveredWorkspace {
        package_name,
        package_version,
        entry_hint,
        manifest: root_manifest,
        source_files: discovered_files.into_values().collect(),
    })
}

pub(super) fn discover_gift_dir(
    src_dir: &Path,
    rel_prefix: &str,
    pkg_prefix: Option<&str>,
    discovered: &mut BTreeMap<String, DiscoveredModule>,
    lock_inputs: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries = fs::read_dir(src_dir).map_err(|err| {
        format!(
            "failed to read source directory '{}': {err}",
            src_dir.display()
        )
    })?;

    let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    for entry_res in entries {
        let entry = entry_res
            .map_err(|err| format!("failed to inspect entry in '{}': {err}", src_dir.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("gift") {
            let file_name = entry.file_name().to_string_lossy().to_string();
            paths.insert(file_name, path);
        }
    }

    for (file_name, path) in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module");
        let base_ident = sanitize_rust_ident(stem);
        let mod_name = match pkg_prefix {
            Some(prefix) if discovered.contains_key(&base_ident) => {
                format!("{prefix}_{base_ident}")
            }
            _ => base_ident,
        };
        let source = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read Gift source '{}': {err}", path.display()))?;
        let rel_path = normalize_rel_path(&format!("{rel_prefix}/{file_name}"));
        lock_inputs.insert(rel_path.clone(), source.clone());
        let parsed = parse_gift_source(&source, &rel_path)?;

        discovered.insert(
            mod_name.clone(),
            DiscoveredModule {
                mod_name,
                rel_path,
                source,
                parsed,
            },
        );
    }

    Ok(())
}

pub(super) fn resolve_module_build_order(
    modules: &BTreeMap<String, DiscoveredModule>,
) -> Result<Vec<String>, String> {
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut deps_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    // Map both file-stem module names and declared `module <name>` aliases to canonical mod_name.
    let mut alias_to_mod: BTreeMap<String, String> = BTreeMap::new();
    for (mod_name, info) in modules {
        in_degree.insert(mod_name.clone(), 0);
        dependents.insert(mod_name.clone(), BTreeSet::new());
        deps_map.insert(mod_name.clone(), BTreeSet::new());
        alias_to_mod.insert(mod_name.clone(), mod_name.clone());
        if let Some(decl) = &info.parsed.declared_module {
            let clean = sanitize_rust_ident(decl);
            alias_to_mod
                .entry(clean)
                .or_insert_with(|| mod_name.clone());
        }
    }

    for (mod_name, info) in modules {
        for raw_import in &info.parsed.imports {
            let target_opt = resolve_import_target(raw_import, &alias_to_mod);
            if let Some(dep_mod) = target_opt {
                if &dep_mod == mod_name {
                    continue;
                }
                if let Some(deps) = deps_map.get_mut(mod_name)
                    && deps.insert(dep_mod.clone())
                {
                    if let Some(deg) = in_degree.get_mut(mod_name) {
                        *deg += 1;
                    }
                    if let Some(rev) = dependents.get_mut(&dep_mod) {
                        rev.insert(mod_name.clone());
                    }
                }
            }
        }
    }

    let mut ready: BTreeSet<String> = BTreeSet::new();
    for (mod_name, &deg) in &in_degree {
        if deg == 0 {
            ready.insert(mod_name.clone());
        }
    }

    let mut order = Vec::with_capacity(modules.len());
    while let Some(current) = ready.pop_first() {
        order.push(current.clone());
        if let Some(rev_nodes) = dependents.get(&current) {
            for dep in rev_nodes {
                if let Some(deg) = in_degree.get_mut(dep) {
                    *deg -= 1;
                    if *deg == 0 {
                        ready.insert(dep.clone());
                    }
                }
            }
        }
    }

    if order.len() != modules.len() {
        let remaining: Vec<String> = in_degree
            .into_iter()
            .filter_map(|(k, deg)| if deg > 0 { Some(k) } else { None })
            .collect();
        return Err(format!(
            "E-MOD-CYCLE (E-PKG-CYCLIC-DEPENDENCY): cyclic module dependency detected among: {}",
            remaining.join(", ")
        ));
    }

    Ok(order)
}

fn resolve_import_target(
    raw_import: &str,
    alias_to_mod: &BTreeMap<String, String>,
) -> Option<String> {
    let normalized = raw_import.trim().trim_end_matches(';').replace("::", ".");
    let segments: Vec<&str> = normalized
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "crate" && *s != "super" && *s != "self")
        .collect();
    if segments.is_empty() || segments[0] == "std" {
        return None;
    }
    let first = sanitize_rust_ident(segments[0]);
    if let Some(found) = alias_to_mod.get(&first) {
        return Some(found.clone());
    }
    if let Some(last) = segments.last() {
        let last_clean = sanitize_rust_ident(last);
        if let Some(found) = alias_to_mod.get(&last_clean) {
            return Some(found.clone());
        }
    }
    None
}

pub(super) fn select_entry_module(build_order: &[String], entry_hint: Option<&str>) -> String {
    if let Some(hint) = entry_hint {
        let stem = Path::new(hint)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(hint);
        let candidate = sanitize_rust_ident(stem);
        if build_order.iter().any(|m| m == &candidate) {
            return candidate;
        }
    }
    if build_order.iter().any(|m| m == "main") {
        return "main".to_string();
    }
    build_order
        .last()
        .cloned()
        .unwrap_or_else(|| "main".to_string())
}
