// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Gift v1.0 Multi-File Workspace Builder (`giftc build --workspace gift.toml`).
//!
//! Reads a `gift.toml` manifest, discovers all `src/*.gift` modules in
//! deterministic `BTreeMap` order, resolves topological module/package build
//! order, generates a SHA-256 `GiftLockfile` digest, and emits a compilable
//! pure safe Rust 2024 Cargo crate together with canonical `GFTSPAN1`
//! (`target/gift_spans.bin`) and `GFI1` (`target/<mod>.gift_iface`) binary wire
//! artifacts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::wire_contracts::{GiftInterfaceTuple, SpanRecord, SpanTable, sha256_u64};
use crate::module_resolver::{is_companion_test_file, validate_no_wildcard_import};
use crate::spine_stage1_cst_hir::SourceFile;
use crate::workspace_manifest::{
    DependencySpec, ERR_PKG_CYCLE, GiftLockfile, GiftManifest, WorkspaceGraph, parse_gift_toml,
};

/// Structured output returned by [`build_multi_file_workspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBuildOutput {
    pub package_name: String,
    pub build_order: Vec<String>,
    pub generated_files: Vec<String>,
    pub lock_digest: String,
    pub span_table_bytes: usize,
    pub iface_count: usize,
}

/// Validates that `raw` is a safe relative path confined inside the workspace root (RT-09).
///
/// Rejects empty paths, NUL/control bytes, absolute paths (`/`, `\`, Windows drive prefixes),
/// and any `..` parent-directory traversal component.
pub fn validate_safe_rel_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("E-PKG-PATH-TRAVERSAL: empty path is forbidden".to_string());
    }
    if trimmed.bytes().any(|b| b == 0 || b < 0x20) {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: path '{}' contains illegal control or NUL byte",
            raw
        ));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: absolute path '{}' is forbidden",
            raw
        ));
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: drive-qualified absolute path '{}' is forbidden",
            raw
        ));
    }
    let normalized = trimmed.replace('\\', "/");
    let mut clean_parts: Vec<&str> = Vec::new();
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "E-PKG-PATH-TRAVERSAL: parent directory traversal '..' in path '{}' is forbidden",
                raw
            ));
        }
        clean_parts.push(segment);
    }
    if clean_parts.is_empty() {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: path '{}' resolves to empty relative path",
            raw
        ));
    }
    Ok(clean_parts.join("/"))
}

/// Validates a Gift package or dependency name (RT-09).
///
/// Requires 1..=64 ASCII bytes, starting with an ASCII letter, containing only
/// ASCII alphanumerics, `-`, or `_`. Rejects empty names, whitespace, path separators,
/// `..`, quotes, and control characters.
pub fn validate_package_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' must be 1..=64 ASCII bytes",
            name
        ));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("E-PKG-INVALID-NAME: package/dependency name cannot be empty".to_string());
    };
    if !first.is_ascii_alphabetic() {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' must start with an ASCII letter",
            name
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' contains illegal characters",
            name
        ));
    }
    Ok(())
}

/// Returns `true` iff `digest` is a valid 64-character hexadecimal SHA-256/BLAKE3 hash.
pub fn is_valid_hex_digest(s: &str) -> bool {
    let trimmed = s.trim();
    let hex = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("blake3:"))
        .unwrap_or(trimmed);
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Validates `GiftLockfile` structural integrity and ensures every required entry has
/// a valid, non-empty 64-hex hash and a safe relative path (RT-09).
pub fn validate_lockfile_integrity(
    lockfile: &GiftLockfile,
    required_entries: &BTreeSet<String>,
) -> Result<(), String> {
    if lockfile.format_version != 1 {
        return Err(format!(
            "E-PKG-LOCK-INTEGRITY: unsupported gift.lock format version {}",
            lockfile.format_version
        ));
    }
    if !is_valid_hex_digest(&lockfile.root_digest) {
        return Err(format!(
            "E-PKG-LOCK-INTEGRITY: missing or malformed root_digest '{}'",
            lockfile.root_digest
        ));
    }
    if lockfile.entries.is_empty() {
        return Err("E-PKG-LOCK-INTEGRITY: gift.lock contains zero entries".to_string());
    }
    for (entry_path, digest) in &lockfile.entries {
        validate_safe_rel_path(entry_path).map_err(|err| {
            format!("E-PKG-LOCK-INTEGRITY: invalid lockfile path '{entry_path}': {err}")
        })?;
        if !is_valid_hex_digest(digest) {
            return Err(format!(
                "E-PKG-LOCK-INTEGRITY: entry '{entry_path}' has missing or invalid hash '{digest}'"
            ));
        }
    }
    for required in required_entries {
        if !lockfile.entries.contains_key(required) {
            return Err(format!(
                "E-PKG-LOCK-INTEGRITY: required entry '{required}' is missing hash pin in gift.lock"
            ));
        }
    }
    Ok(())
}

/// Verifies both lockfile structural/hash integrity and exact content digest equality against `lock_inputs`.
pub fn verify_workspace_lockfile(
    lockfile: &GiftLockfile,
    lock_inputs: &BTreeMap<String, String>,
) -> Result<(), String> {
    let required: BTreeSet<String> = lock_inputs.keys().cloned().collect();
    validate_lockfile_integrity(lockfile, &required)?;
    lockfile
        .verify_lockfile(lock_inputs)
        .map_err(|err| format!("E-PKG-LOCK-INTEGRITY: {err}"))
}

/// A single package dependency pin participating in diamond-conflict verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageDepPin {
    pub requester: String,
    pub dep_name: String,
    pub version: Option<String>,
    pub checksum: Option<String>,
    pub path: Option<String>,
}

fn parse_semver_major_minor(raw: &str) -> Option<(u64, u64)> {
    let trimmed = raw
        .trim()
        .trim_start_matches('^')
        .trim_start_matches('~')
        .trim_start_matches(">=")
        .trim_start_matches("<=")
        .trim_start_matches('=')
        .trim_start_matches('>')
        .trim_start_matches('<')
        .trim();
    let mut parts = trimmed.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = match parts.next() {
        Some(m) => m
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or("0")
            .parse()
            .ok()?,
        None => 0,
    };
    Some((major, minor))
}

fn versions_are_diamond_compatible(a: &str, b: &str) -> bool {
    let ta = a.trim();
    let tb = b.trim();
    if ta == tb {
        return true;
    }
    match (parse_semver_major_minor(ta), parse_semver_major_minor(tb)) {
        (Some((maj_a, min_a)), Some((maj_b, min_b))) => {
            if maj_a != maj_b {
                false
            } else if maj_a == 0 {
                min_a == min_b
            } else {
                true
            }
        }
        _ => false,
    }
}

/// Validates that no shared dependency in a workspace diamond graph pins
/// incompatible versions, conflicting checksums, or conflicting local paths,
/// rejecting violations fail-closed with `E-PKG-DIAMOND-CONFLICT`.
pub fn validate_diamond_dependencies(pins: &[PackageDepPin]) -> Result<(), String> {
    let mut by_dep: BTreeMap<&str, Vec<&PackageDepPin>> = BTreeMap::new();
    for pin in pins {
        by_dep.entry(pin.dep_name.as_str()).or_default().push(pin);
    }

    for (dep_name, dep_pins) in by_dep {
        for i in 0..dep_pins.len() {
            for j in (i + 1)..dep_pins.len() {
                let left = dep_pins[i];
                let right = dep_pins[j];

                if let (Some(v1), Some(v2)) = (&left.version, &right.version)
                    && !versions_are_diamond_compatible(v1, v2)
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting versions for dependency '{dep_name}': '{}' requires '{v1}' while '{}' requires '{v2}'",
                        left.requester, right.requester
                    ));
                }

                if let (Some(c1), Some(c2)) = (&left.checksum, &right.checksum)
                    && !c1.trim().is_empty()
                    && !c2.trim().is_empty()
                    && c1.trim() != c2.trim()
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting checksums for dependency '{dep_name}': '{}' pins '{c1}' while '{}' pins '{c2}'",
                        left.requester, right.requester
                    ));
                }

                if let (Some(p1), Some(p2)) = (&left.path, &right.path)
                    && !p1.trim().is_empty()
                    && !p2.trim().is_empty()
                    && p1.trim() != p2.trim()
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting paths for dependency '{dep_name}': '{}' uses '{p1}' while '{}' uses '{p2}'",
                        left.requester, right.requester
                    ));
                }
            }
        }
    }

    Ok(())
}

/// Discovered Gift workspace manifest and file-is-module `.gift` source units ready
/// for single-spine compilation (`spine_workspace_compiler`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredWorkspace {
    pub package_name: String,
    pub package_version: String,
    pub entry_hint: Option<String>,
    pub manifest: GiftManifest,
    pub source_files: Vec<SourceFile>,
}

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
            let content = fs::read_to_string(&path).map_err(|err| {
                format!("failed to read Gift source '{}': {err}", path.display())
            })?;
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
        dir_or_manifest.join("gift.toml")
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
            let member_manifest_path = member_dir.join("gift.toml");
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

#[derive(Debug, Clone)]
struct DiscoveredModule {
    mod_name: String,
    rel_path: String,
    source: String,
    parsed: ParsedGiftModule,
}

#[derive(Debug, Clone, Default)]
struct ParsedGiftModule {
    declared_module: Option<String>,
    imports: Vec<String>,
    functions: Vec<GiftFunction>,
    designs: Vec<GiftDesign>,
    spans: Vec<LocalSpan>,
}

#[derive(Debug, Clone, Copy)]
struct LocalSpan {
    start_byte: u32,
    end_byte: u32,
    line: u32,
    col: u32,
}

#[derive(Debug, Clone)]
struct GiftParam {
    name: String,
    ty: String,
}

#[derive(Debug, Clone)]
struct GiftFunction {
    name: String,
    params: Vec<GiftParam>,
    ret_type: String,
    effects: Vec<String>,
    contracts: Vec<String>,
    body: String,
}

#[derive(Debug, Clone)]
struct GiftStateField {
    name: String,
    ty: String,
    default_val: Option<String>,
}

#[derive(Debug, Clone)]
struct GiftTransition {
    name: String,
    params: Vec<GiftParam>,
    body: String,
}

#[derive(Debug, Clone)]
struct GiftDesign {
    name: String,
    fields: Vec<GiftStateField>,
    invariants: Vec<String>,
    transitions: Vec<GiftTransition>,
}

/// Builds a multi-file Gift v1.0 workspace from `manifest_path` (`gift.toml`)
/// and emits a compilable Rust 2024 Cargo crate and canonical binary wire
/// artifacts (`GFTSPAN1` + `GFI1`) into `out_dir`.
pub fn build_multi_file_workspace(
    manifest_path: &Path,
    out_dir: &Path,
) -> Result<WorkspaceBuildOutput, String> {
    let manifest_src = fs::read_to_string(manifest_path).map_err(|err| {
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

    let mut lock_inputs: BTreeMap<String, String> = BTreeMap::new();
    lock_inputs.insert("gift.toml".to_string(), manifest_src);

    let mut member_manifests: BTreeMap<String, GiftManifest> = BTreeMap::new();
    let mut member_dirs: BTreeMap<String, PathBuf> = BTreeMap::new();

    if let Some(ws) = &root_manifest.workspace {
        let excluded: BTreeSet<&str> = ws.exclude.iter().map(String::as_str).collect();
        for member_rel in &ws.members {
            if excluded.contains(member_rel.as_str()) {
                continue;
            }
            let safe_member_rel = validate_safe_rel_path(member_rel)?;
            let member_dir = workspace_root.join(&safe_member_rel);
            let member_manifest_path = member_dir.join("gift.toml");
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
            }
            for dep_name in parsed_member.dependencies.keys() {
                validate_package_name(dep_name)?;
            }
            let lock_key = normalize_rel_path(&format!("{safe_member_rel}/gift.toml"));
            lock_inputs.insert(lock_key, member_src);
            if let Some(pkg) = &parsed_member.package {
                member_dirs.insert(pkg.name.clone(), member_dir);
            }
            member_manifests.insert(safe_member_rel, parsed_member);
        }
    }

    // For standalone single-package manifests (no `[workspace]` section), external
    // Cargo path dependencies (e.g. `local-adapter = { path = "../local-adapter" }`)
    // are forwarded to the emitted `Cargo.toml` rather than resolved as Gift
    // workspace members. Strip non-self external path specs only from the graph
    // copy so `WorkspaceGraph` still validates all multi-member workspaces and
    // self-cycles strictly while `root_manifest` retains full external dependencies.
    let graph_root_manifest = if root_manifest.workspace.is_none() {
        let mut sanitized = root_manifest.clone();
        let root_pkg_name = sanitized.package.as_ref().map(|p| p.name.clone());
        sanitized.dependencies.retain(|dep_name, spec| {
            spec.path.is_none() || root_pkg_name.as_deref() == Some(dep_name.as_str())
        });
        sanitized
    } else {
        root_manifest.clone()
    };

    let graph = WorkspaceGraph::from_manifests(Some(&graph_root_manifest), &member_manifests)
        .map_err(|err| format!("workspace graph validation failed: {err}"))?;
    let package_build_order = graph.resolve_build_order().map_err(|err| {
        if err.code == ERR_PKG_CYCLE {
            format!("E-PKG-CYCLIC-DEPENDENCY: workspace dependency resolution failed: {err}")
        } else {
            format!("workspace dependency resolution failed: {err}")
        }
    })?;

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

    // Discover all `src/*.gift` modules in deterministic `BTreeMap` order.
    let mut discovered: BTreeMap<String, DiscoveredModule> = BTreeMap::new();

    if root_manifest.package.is_some() || member_dirs.is_empty() {
        let root_src_dir = workspace_root.join("src");
        if root_src_dir.is_dir() {
            discover_gift_dir(
                &root_src_dir,
                "src",
                None,
                &mut discovered,
                &mut lock_inputs,
            )?;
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
                let prefix_opt = if member_dirs.len() > 1 || root_manifest.package.is_some() {
                    Some(sanitize_rust_ident(pkg_name))
                } else {
                    None
                };
                discover_gift_dir(
                    &member_src_dir,
                    &rel_prefix,
                    prefix_opt.as_deref(),
                    &mut discovered,
                    &mut lock_inputs,
                )?;
            }
        }
    }

    if discovered.is_empty() {
        return Err(format!(
            "no .gift source modules discovered under '{}/src'",
            workspace_root.display()
        ));
    }

    let build_order = resolve_module_build_order(&discovered)?;
    let lockfile = GiftLockfile::generate_lockfile(&lock_inputs);
    verify_workspace_lockfile(&lockfile, &lock_inputs)?;

    // If an authoritative `gift.lock` exists beside the manifest, fail closed on any drift or missing hash.
    let existing_lock_path = workspace_root.join("gift.lock");
    if existing_lock_path.is_file() {
        let existing_lock_src = fs::read_to_string(&existing_lock_path).map_err(|err| {
            format!(
                "failed to read existing lockfile '{}': {err}",
                existing_lock_path.display()
            )
        })?;
        let parsed_lock = GiftLockfile::parse_lock_string(&existing_lock_src).map_err(|err| {
            format!(
                "E-PKG-LOCK-INTEGRITY: failed to parse '{}': {err}",
                existing_lock_path.display()
            )
        })?;
        verify_workspace_lockfile(&parsed_lock, &lock_inputs)?;
    }

    let lock_digest = lockfile.root_digest.clone();

    // Prepare output directories.
    let out_src_dir = out_dir.join("src");
    let out_target_dir = out_dir.join("target");
    fs::create_dir_all(&out_src_dir).map_err(|err| {
        format!(
            "failed to create output src directory '{}': {err}",
            out_src_dir.display()
        )
    })?;
    fs::create_dir_all(&out_target_dir).map_err(|err| {
        format!(
            "failed to create output target directory '{}': {err}",
            out_target_dir.display()
        )
    })?;

    let mut generated_files: Vec<String> = Vec::new();

    // 1. Emit Cargo.toml (edition = "2024") with deterministically sorted [dependencies].
    let mut internal_packages: BTreeSet<String> = BTreeSet::new();
    if let Some(pkg) = &root_manifest.package {
        internal_packages.insert(pkg.name.clone());
    }
    for pkg_name in member_dirs.keys() {
        internal_packages.insert(pkg_name.clone());
    }
    let external_deps =
        collect_external_dependencies(&root_manifest, &member_manifests, &internal_packages)?;
    let crate_name = sanitize_cargo_name(&package_name);
    let lib_name = sanitize_rust_ident(&crate_name);
    let cargo_toml = render_cargo_toml(&crate_name, &lib_name, &package_version, &external_deps);
    write_output_file(
        out_dir,
        "Cargo.toml",
        cargo_toml.as_bytes(),
        &mut generated_files,
    )?;

    // 2. Emit gift.lock for offline reproducibility.
    let lock_text = lockfile.to_lock_string();
    write_output_file(
        out_dir,
        "gift.lock",
        lock_text.as_bytes(),
        &mut generated_files,
    )?;

    // 3. Emit src/<mod_name>.rs for every discovered .gift module + collect spans & GFI1 ifaces.
    let mut all_spans: Vec<SpanRecord> = Vec::new();
    let mut iface_count: usize = 0;

    for (file_idx, mod_name) in build_order.iter().enumerate() {
        let module = discovered
            .get(mod_name)
            .ok_or_else(|| format!("internal error: missing module '{mod_name}'"))?;

        let rust_source = emit_rust_module(module)?;
        let rel_rs = format!("src/{mod_name}.rs");
        write_output_file(
            out_dir,
            &rel_rs,
            rust_source.as_bytes(),
            &mut generated_files,
        )?;

        let file_id = u32::try_from(file_idx).unwrap_or(u32::MAX);
        for local in &module.parsed.spans {
            all_spans.push(SpanRecord {
                file_id,
                start_byte: local.start_byte,
                end_byte: local.end_byte,
                line: local.line,
                col: local.col,
            });
        }

        let iface = build_interface_tuple(module);
        let iface_bytes = iface
            .encode_gfi1()
            .map_err(|err| format!("failed to encode GFI1 for '{mod_name}': {err}"))?;
        let rel_iface = format!("target/{mod_name}.gift_iface");
        write_output_file(out_dir, &rel_iface, &iface_bytes, &mut generated_files)?;
        iface_count += 1;
    }

    // 4. Emit src/lib.rs (#![forbid(unsafe_code)], re-exporting all generated submodules).
    let lib_rs = render_lib_rs(&build_order);
    write_output_file(
        out_dir,
        "src/lib.rs",
        lib_rs.as_bytes(),
        &mut generated_files,
    )?;

    // 5. Emit src/main.rs calling the entry module and printing deterministic verification output.
    let entry_mod = select_entry_module(&build_order, entry_hint.as_deref());
    let main_rs = render_main_rs(
        &package_name,
        &lib_name,
        &entry_mod,
        &build_order,
        &lock_digest,
    );
    write_output_file(
        out_dir,
        "src/main.rs",
        main_rs.as_bytes(),
        &mut generated_files,
    )?;

    // 6. Emit target/gift_spans.bin (GFTSPAN1 binary wire file).
    let span_table = SpanTable::new(all_spans);
    let span_bytes = span_table
        .encode_gftspan1()
        .map_err(|err| format!("failed to encode GFTSPAN1: {err}"))?;
    let span_table_bytes = span_bytes.len();
    write_output_file(
        out_dir,
        "target/gift_spans.bin",
        &span_bytes,
        &mut generated_files,
    )?;

    generated_files.sort();

    Ok(WorkspaceBuildOutput {
        package_name,
        build_order,
        generated_files,
        lock_digest,
        span_table_bytes,
        iface_count,
    })
}

fn discover_gift_dir(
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

fn resolve_module_build_order(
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

fn select_entry_module(build_order: &[String], entry_hint: Option<&str>) -> String {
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

fn build_interface_tuple(module: &DiscoveredModule) -> GiftInterfaceTuple {
    let ast_hash = sha256_u64(module.source.as_bytes());

    let mut sig_buf = String::new();
    for func in &module.parsed.functions {
        let _ = writeln!(
            sig_buf,
            "fn {}({}) -> {}",
            func.name,
            format_param_sig(&func.params),
            func.ret_type
        );
    }
    for design in &module.parsed.designs {
        let _ = writeln!(sig_buf, "design {}", design.name);
        for field in &design.fields {
            let _ = writeln!(sig_buf, "  field {}: {}", field.name, field.ty);
        }
        for trans in &design.transitions {
            let _ = writeln!(
                sig_buf,
                "  on {}({})",
                trans.name,
                format_param_sig(&trans.params)
            );
        }
    }
    let sig_hash = sha256_u64(sig_buf.as_bytes());

    let mut effect_buf = String::new();
    for imp in &module.parsed.imports {
        let _ = writeln!(effect_buf, "use {imp}");
    }
    for func in &module.parsed.functions {
        for eff in &func.effects {
            let _ = writeln!(effect_buf, "effect {}:{}", func.name, eff);
        }
    }
    let effect_hash = sha256_u64(effect_buf.as_bytes());

    let mut proof_buf = String::new();
    for func in &module.parsed.functions {
        for clause in &func.contracts {
            let _ = writeln!(proof_buf, "contract {}:{}", func.name, clause);
        }
    }
    for design in &module.parsed.designs {
        for inv in &design.invariants {
            let _ = writeln!(proof_buf, "invariant {}:{}", design.name, inv);
        }
    }
    let proof_hash = sha256_u64(proof_buf.as_bytes());

    GiftInterfaceTuple {
        module_name: module.mod_name.clone(),
        ast_hash,
        sig_hash,
        effect_hash,
        proof_hash,
    }
}

fn format_param_sig(params: &[GiftParam]) -> String {
    params
        .iter()
        .map(|p| format!("{}:{}", p.name, p.ty))
        .collect::<Vec<_>>()
        .join(",")
}

// ============================================================================
// Lightweight Deterministic Gift v1.0 Source Parser
// ============================================================================

fn parse_gift_source(source: &str, rel_path: &str) -> Result<ParsedGiftModule, String> {
    let mut parsed = ParsedGiftModule::default();

    // Always record a top-level file span.
    parsed.spans.push(LocalSpan {
        start_byte: 0,
        end_byte: u32::try_from(source.len()).unwrap_or(u32::MAX),
        line: 1,
        col: 1,
    });

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        skip_ws_and_comments(source, &mut pos);
        if pos >= len {
            break;
        }

        let item_start = pos;
        let (line, col) = byte_offset_to_line_col(source, item_start);
        let rest = &source[pos..];

        if let Some(after_mod) = strip_keyword(rest, "module") {
            let line_end = find_line_end(source, pos);
            let decl = after_mod
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !decl.is_empty() {
                parsed.declared_module = Some(decl.to_string());
            }
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(line_end).unwrap_or(u32::MAX),
                line,
                col,
            });
            pos = line_end;
            continue;
        }

        if let Some(after_use) = strip_keyword(rest, "use") {
            let line_end = find_line_end(source, pos);
            let imp = after_use
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !imp.is_empty() {
                validate_no_wildcard_import(rel_path, imp)?;
                parsed.imports.push(imp.to_string());
            }
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(line_end).unwrap_or(u32::MAX),
                line,
                col,
            });
            pos = line_end;
            continue;
        }

        // Handle optional `pub` modifier before `fn` or `design`.
        let mut decl_offset = pos;
        if let Some(after_pub) = strip_keyword(rest, "pub") {
            let consumed = rest.len() - after_pub.len();
            decl_offset += consumed;
            skip_ws_and_comments(source, &mut decl_offset);
        }

        let decl_rest = &source[decl_offset..];
        if strip_keyword(decl_rest, "design").is_some() {
            let Some((design, next_pos)) = parse_design_block(source, decl_offset) else {
                return Err(format!(
                    "E-SYN-INVALID-DESIGN: failed to parse `design` declaration at {rel_path}:{line}:{col}"
                ));
            };
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(next_pos).unwrap_or(u32::MAX),
                line,
                col,
            });
            parsed.designs.push(design);
            pos = next_pos;
            continue;
        }

        if strip_keyword(decl_rest, "fn").is_some() {
            let Some((func, next_pos)) = parse_fn_block(source, decl_offset) else {
                return Err(format!(
                    "E-SYN-INVALID-FN: failed to parse `fn` declaration at {rel_path}:{line}:{col}"
                ));
            };
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(next_pos).unwrap_or(u32::MAX),
                line,
                col,
            });
            parsed.functions.push(func);
            pos = next_pos;
            continue;
        }

        let line_end = find_line_end(source, pos);
        let snippet = source[pos..line_end].trim();
        return Err(format!(
            "E-SYN-TOP-LEVEL: unrecognized top-level statement at {rel_path}:{line}:{col}: `{snippet}`"
        ));
    }

    Ok(parsed)
}

fn parse_fn_block(source: &str, start: usize) -> Option<(GiftFunction, usize)> {
    let rest = &source[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(source, open_brace)?;
    let body = source[open_brace + 1..close_brace].trim().to_string();

    let after_fn = strip_keyword(header, "fn")?.trim();
    let paren_open = after_fn.find('(')?;
    let raw_name = after_fn[..paren_open]
        .split('<')
        .next()
        .unwrap_or("")
        .trim();
    if raw_name.is_empty() {
        return None;
    }

    let paren_close = find_matching_delim(&after_fn[paren_open..], '(', ')')? + paren_open;
    let params_str = &after_fn[paren_open + 1..paren_close];
    let params = parse_param_list(params_str);

    let tail = after_fn[paren_close + 1..].trim();
    let mut ret_type = "()".to_string();
    let mut effects = Vec::new();
    let mut contracts = Vec::new();

    if let Some(arrow_idx) = tail.find("->") {
        let after_arrow = tail[arrow_idx + 2..].trim();
        let ret_token = after_arrow
            .split_whitespace()
            .next()
            .unwrap_or("()")
            .trim_end_matches('{');
        if !ret_token.is_empty() {
            ret_type = ret_token.to_string();
        }
    }

    if let Some(eff_idx) = tail.find("effects(") {
        let eff_slice = &tail[eff_idx + "effects(".len()..];
        if let Some(end_idx) = eff_slice.find(')') {
            for item in eff_slice[..end_idx].split(',') {
                let clean = item.trim();
                if !clean.is_empty() {
                    effects.push(clean.to_string());
                }
            }
        }
    }

    for kw in ["requires", "ensures"] {
        if let Some(idx) = tail.find(kw) {
            contracts.push(tail[idx..].trim().to_string());
        }
    }

    Some((
        GiftFunction {
            name: raw_name.to_string(),
            params,
            ret_type,
            effects,
            contracts,
            body,
        },
        close_brace + 1,
    ))
}

fn parse_design_block(source: &str, start: usize) -> Option<(GiftDesign, usize)> {
    let rest = &source[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let after_design = strip_keyword(header, "design")?.trim();
    let design_name = after_design
        .split(|c: char| c.is_whitespace() || c == '<' || c == ':')
        .next()
        .unwrap_or("")
        .trim();
    if design_name.is_empty() {
        return None;
    }

    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(source, open_brace)?;
    let inner = &source[open_brace + 1..close_brace];

    let mut fields: Vec<GiftStateField> = Vec::new();
    let mut invariants: Vec<String> = Vec::new();
    let mut transitions: Vec<GiftTransition> = Vec::new();

    let mut pos = 0usize;
    let len = inner.len();
    while pos < len {
        skip_ws_and_comments(inner, &mut pos);
        if pos >= len {
            break;
        }
        let slice = &inner[pos..];

        if strip_keyword(slice, "state").is_some()
            && let Some(rel_b) = find_top_level_char(slice, '{')
        {
            let sb = pos + rel_b;
            if let Some(eb) = find_matching_brace(inner, sb) {
                parse_state_fields(&inner[sb + 1..eb], &mut fields);
                pos = eb + 1;
                continue;
            }
        }

        if let Some(after_inv) =
            strip_keyword(slice, "invariant").or_else(|| strip_keyword(slice, "conserves"))
        {
            let line_end = find_line_end(inner, pos);
            let inv_text = after_inv
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !inv_text.is_empty() {
                invariants.push(inv_text.to_string());
            }
            pos = line_end;
            continue;
        }

        if (strip_keyword(slice, "on").is_some()
            || strip_keyword(slice, "transition").is_some()
            || strip_keyword(slice, "fn").is_some())
            && let Some((trans, next_pos)) = parse_transition_block(inner, pos)
        {
            transitions.push(trans);
            pos = next_pos;
            continue;
        }

        // Single-line field declaration directly inside `design { ... }`.
        let line_end = find_line_end(inner, pos);
        let line = inner[pos..line_end].split("//").next().unwrap_or("").trim();
        if let Some(field) = parse_single_field_line(line) {
            fields.push(field);
        }
        pos = line_end;
    }

    Some((
        GiftDesign {
            name: design_name.to_string(),
            fields,
            invariants,
            transitions,
        },
        close_brace + 1,
    ))
}

fn parse_state_fields(block: &str, out: &mut Vec<GiftStateField>) {
    for raw_line in block.lines() {
        let clean = raw_line.split("//").next().unwrap_or("").trim();
        if clean.is_empty() {
            continue;
        }
        for segment in clean.split(',') {
            let trimmed = segment.trim().trim_end_matches(';');
            if let Some(field) = parse_single_field_line(trimmed) {
                out.push(field);
            }
        }
    }
}

fn parse_single_field_line(line: &str) -> Option<GiftStateField> {
    let trimmed = line
        .trim()
        .trim_start_matches("pub ")
        .trim_start_matches("var ")
        .trim_start_matches("let ")
        .trim_end_matches(',')
        .trim_end_matches(';')
        .trim();
    let colon_idx = trimmed.find(':')?;
    let name = trimmed[..colon_idx].trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let after_colon = trimmed[colon_idx + 1..].trim();
    let (ty, default_val) = if let Some(eq_idx) = after_colon.find('=') {
        let ty_part = after_colon[..eq_idx].trim();
        let val_part = after_colon[eq_idx + 1..].trim();
        (
            ty_part.to_string(),
            if val_part.is_empty() {
                None
            } else {
                Some(val_part.to_string())
            },
        )
    } else {
        (after_colon.to_string(), None)
    };
    if ty.is_empty() {
        return None;
    }
    Some(GiftStateField {
        name: name.to_string(),
        ty,
        default_val,
    })
}

fn parse_transition_block(inner: &str, start: usize) -> Option<(GiftTransition, usize)> {
    let rest = &inner[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(inner, open_brace)?;
    let body = inner[open_brace + 1..close_brace].trim().to_string();

    let after_kw = strip_keyword(header, "on")
        .or_else(|| strip_keyword(header, "transition"))
        .or_else(|| strip_keyword(header, "fn"))?
        .trim();

    let (raw_name, params) = if let Some(paren_open) = after_kw.find('(') {
        let name = after_kw[..paren_open].trim();
        let paren_close = find_matching_delim(&after_kw[paren_open..], '(', ')')? + paren_open;
        let params = parse_param_list(&after_kw[paren_open + 1..paren_close]);
        (name, params)
    } else {
        (after_kw.split_whitespace().next().unwrap_or(""), Vec::new())
    };

    if raw_name.is_empty() {
        return None;
    }

    Some((
        GiftTransition {
            name: raw_name.to_string(),
            params,
            body,
        },
        close_brace + 1,
    ))
}

fn parse_param_list(raw: &str) -> Vec<GiftParam> {
    let mut params = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() || trimmed == "self" || trimmed == "&self" || trimmed == "&mut self" {
            continue;
        }
        if let Some(colon) = trimmed.find(':') {
            let name = trimmed[..colon].trim();
            let ty = trimmed[colon + 1..].trim();
            if !name.is_empty() && !ty.is_empty() {
                params.push(GiftParam {
                    name: name.to_string(),
                    ty: ty.to_string(),
                });
            }
        }
    }
    params
}

// ============================================================================
// Rust 2024 Code Generation
// ============================================================================

fn collect_external_dependencies(
    root_manifest: &GiftManifest,
    member_manifests: &BTreeMap<String, GiftManifest>,
    internal_packages: &BTreeSet<String>,
) -> Result<BTreeMap<String, DependencySpec>, String> {
    let mut diamond_pins: Vec<PackageDepPin> = Vec::new();
    let root_requester = root_manifest
        .package
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "<root>".to_string());
    for (dep_name, spec) in &root_manifest.dependencies {
        if !internal_packages.contains(dep_name) {
            diamond_pins.push(PackageDepPin {
                requester: root_requester.clone(),
                dep_name: dep_name.clone(),
                version: spec.version.clone(),
                checksum: None,
                path: spec.path.clone(),
            });
        }
    }
    for (member_rel, manifest) in member_manifests {
        let requester = manifest
            .package
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| member_rel.clone());
        for (dep_name, spec) in &manifest.dependencies {
            if !internal_packages.contains(dep_name) {
                diamond_pins.push(PackageDepPin {
                    requester: requester.clone(),
                    dep_name: dep_name.clone(),
                    version: spec.version.clone(),
                    checksum: None,
                    path: spec.path.clone(),
                });
            }
        }
    }
    validate_diamond_dependencies(&diamond_pins)?;

    let mut merged: BTreeMap<String, DependencySpec> = BTreeMap::new();

    let mut ingest = |deps: &BTreeMap<String, DependencySpec>| -> Result<(), String> {
        for (dep_name, spec) in deps {
            validate_package_name(dep_name)?;
            if internal_packages.contains(dep_name) {
                continue;
            }
            let safe_path = match &spec.path {
                Some(raw_path) => Some(validate_safe_rel_path(raw_path)?),
                None => None,
            };
            if let Some(existing) = merged.get_mut(dep_name) {
                if existing.version.is_none() && spec.version.is_some() {
                    existing.version = spec.version.clone();
                }
                if existing.path.is_none() && safe_path.is_some() {
                    existing.path = safe_path;
                }
                existing.optional = existing.optional && spec.optional;
                let mut combined_features: BTreeSet<String> =
                    existing.features.iter().cloned().collect();
                for feat in &spec.features {
                    combined_features.insert(feat.clone());
                }
                existing.features = combined_features.into_iter().collect();
            } else {
                let sorted_features: Vec<String> = spec
                    .features
                    .iter()
                    .cloned()
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .collect();
                merged.insert(
                    dep_name.clone(),
                    DependencySpec {
                        name: spec.name.clone(),
                        version: spec.version.clone(),
                        path: safe_path,
                        optional: spec.optional,
                        features: sorted_features,
                    },
                );
            }
        }
        Ok(())
    };

    ingest(&root_manifest.dependencies)?;
    for manifest in member_manifests.values() {
        ingest(&manifest.dependencies)?;
    }

    Ok(merged)
}

fn escape_toml_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn format_toml_key(raw: &str) -> String {
    if !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        raw.to_string()
    } else {
        format!("\"{}\"", escape_toml_string(raw))
    }
}

fn render_cargo_toml(
    crate_name: &str,
    lib_name: &str,
    version: &str,
    dependencies: &BTreeMap<String, DependencySpec>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(crate_name));
    let _ = writeln!(out, "version = \"{}\"", escape_toml_string(version));
    let _ = writeln!(out, "edition = \"2024\"");
    out.push('\n');
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(lib_name));
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    out.push('\n');
    let _ = writeln!(out, "[[bin]]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(crate_name));
    let _ = writeln!(out, "path = \"src/main.rs\"");
    out.push('\n');
    let _ = writeln!(out, "[dependencies]");

    for (dep_name, spec) in dependencies {
        let key = format_toml_key(dep_name);
        let sorted_features: Vec<&str> = spec
            .features
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<&str>>()
            .into_iter()
            .collect();

        if let Some(ver) = &spec.version
            && spec.path.is_none()
            && !spec.optional
            && sorted_features.is_empty()
        {
            let _ = writeln!(out, "{key} = \"{}\"", escape_toml_string(ver));
            continue;
        }

        let mut parts: Vec<String> = Vec::new();
        if let Some(ver) = &spec.version {
            parts.push(format!("version = \"{}\"", escape_toml_string(ver)));
        }
        if let Some(path) = &spec.path {
            parts.push(format!("path = \"{}\"", escape_toml_string(path)));
        }
        if !sorted_features.is_empty() {
            let feats: Vec<String> = sorted_features
                .iter()
                .map(|f| format!("\"{}\"", escape_toml_string(f)))
                .collect();
            parts.push(format!("features = [{}]", feats.join(", ")));
        }
        if spec.optional {
            parts.push("optional = true".to_string());
        }
        let _ = writeln!(out, "{key} = {{ {} }}", parts.join(", "));
    }

    out
}

fn render_lib_rs(build_order: &[String]) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    out.push_str("//! Auto-generated Gift v1.0 multi-file workspace library.\n\n");

    for mod_name in build_order {
        let _ = writeln!(out, "pub mod {mod_name};");
    }

    out.push_str("\n/// Runs deterministic verification across all modules in build order.\n");
    out.push_str("pub fn verify_workspace() -> Vec<String> {\n");
    out.push_str("    let mut report = Vec::new();\n");
    for mod_name in build_order {
        let _ = writeln!(out, "    report.push({mod_name}::verify_module());");
    }
    out.push_str("    report\n");
    out.push_str("}\n");
    out
}

fn render_main_rs(
    package_name: &str,
    lib_name: &str,
    entry_mod: &str,
    build_order: &[String],
    lock_digest: &str,
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(out, "fn main() {{");
    let _ = writeln!(
        out,
        "    let entry_status = {lib_name}::{entry_mod}::verify_module();"
    );
    let _ = writeln!(out, "    let results = {lib_name}::verify_workspace();");
    let _ = writeln!(out, "    println!(\"package={package_name}\");");
    let _ = writeln!(out, "    println!(\"entry={entry_mod}\");");
    let _ = writeln!(
        out,
        "    println!(\"build_order={}\");",
        build_order.join(",")
    );
    let _ = writeln!(out, "    println!(\"lock_digest={lock_digest}\");");
    let _ = writeln!(out, "    println!(\"entry_status={{entry_status}}\");");
    let _ = writeln!(out, "    for line in &results {{");
    let _ = writeln!(out, "        println!(\"module={{line}}\");");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

fn emit_rust_module(module: &DiscoveredModule) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Lowered from Gift v1.0 module `{}` ({}).",
        module.mod_name, module.rel_path
    );
    let uses_btreemap = module.parsed.designs.iter().any(|d| {
        d.fields.iter().any(|f| f.ty.contains("BTreeMap"))
            || d.transitions
                .iter()
                .any(|t| t.params.iter().any(|p| p.ty.contains("BTreeMap")))
    }) || module.parsed.functions.iter().any(|f| {
        f.ret_type.contains("BTreeMap") || f.params.iter().any(|p| p.ty.contains("BTreeMap"))
    });
    if uses_btreemap {
        out.push_str("use std::collections::BTreeMap;\n\n");
    } else {
        out.push('\n');
    }

    let mut emitted_designs: Vec<String> = Vec::new();
    for design in &module.parsed.designs {
        let struct_name = to_pascal_case(&design.name);
        emit_design_struct(&mut out, design, &struct_name);
        emitted_designs.push(struct_name);
    }

    let mut emitted_fns: Vec<String> = Vec::new();
    for func in &module.parsed.functions {
        let fn_name = sanitize_rust_ident(&func.name);
        emit_rust_function(&mut out, func, &fn_name)?;
        emitted_fns.push(fn_name);
    }

    // Deterministic module-level verification entry point.
    out.push_str("/// Runs deterministic conservation and health verification for this module.\n");
    out.push_str("pub fn verify_module() -> String {\n");
    for struct_name in &emitted_designs {
        let var_name = format!("state_{}", sanitize_rust_ident(struct_name));
        let _ = writeln!(out, "    let mut {var_name} = {struct_name}::new();");
        let _ = writeln!(
            out,
            "    if let Err(err) = {var_name}.step({struct_name}Event::NoOp) {{"
        );
        let _ = writeln!(
            out,
            "        return format!(\"{}:err:{{err}}\");",
            module.mod_name
        );
        out.push_str("    }\n");
    }
    let _ = writeln!(
        out,
        "    String::from(\"{}:ok:designs={}:fns={}\")",
        module.mod_name,
        emitted_designs.len(),
        emitted_fns.len(),
    );
    out.push_str("}\n");
    Ok(out)
}

fn emit_design_struct(out: &mut String, design: &GiftDesign, struct_name: &str) {
    let mut fields: Vec<(String, String, String, bool)> = Vec::new();
    for f in &design.fields {
        let field_ident = sanitize_rust_ident(&f.name);
        let rust_ty = map_gift_type(&f.ty);
        let is_numeric = matches!(rust_ty.as_str(), "i64" | "u64" | "i32" | "u32");
        let default_expr = lower_default_expr(&rust_ty, f.default_val.as_deref());
        fields.push((field_ident, rust_ty, default_expr, is_numeric));
    }

    if fields.is_empty() {
        fields.push((
            "balance".to_string(),
            "i64".to_string(),
            "0_i64".to_string(),
            true,
        ));
    }

    let field_names: BTreeSet<String> = fields.iter().map(|(n, _, _, _)| n.clone()).collect();

    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub struct {struct_name} {{");
    for (ident, rust_ty, _, _) in &fields {
        let _ = writeln!(out, "    pub {ident}: {rust_ty},");
    }
    out.push_str("    pub initial_total: i64,\n");
    out.push_str("    pub step_count: u64,\n");
    out.push_str("}\n\n");

    let event_enum = format!("{struct_name}Event");
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub enum {event_enum} {{");
    let mut used_variants: BTreeSet<String> = BTreeSet::new();
    let mut lowered_transitions: Vec<(String, &GiftTransition)> = Vec::new();
    for trans in &design.transitions {
        let mut variant = to_pascal_case(&trans.name);
        if variant == "NoOp" || !used_variants.insert(variant.clone()) {
            variant = format!("{variant}Action");
            used_variants.insert(variant.clone());
        }
        if trans.params.is_empty() {
            let _ = writeln!(out, "    {variant},");
        } else {
            let _ = writeln!(out, "    {variant} {{");
            for p in &trans.params {
                let p_ident = sanitize_rust_ident(&p.name);
                let p_ty = map_gift_type(&p.ty);
                let _ = writeln!(out, "        {p_ident}: {p_ty},");
            }
            out.push_str("    },\n");
        }
        lowered_transitions.push((variant, trans));
    }
    out.push_str("    NoOp,\n");
    out.push_str("}\n\n");

    let _ = writeln!(out, "impl Default for {struct_name} {{");
    out.push_str("    fn default() -> Self {\n");
    out.push_str("        Self::new()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    let _ = writeln!(out, "impl {struct_name} {{");
    out.push_str("    pub fn new() -> Self {\n");
    out.push_str("        let mut instance = Self {\n");
    for (ident, _, default_expr, _) in &fields {
        let _ = writeln!(out, "            {ident}: {default_expr},");
    }
    out.push_str("            initial_total: 0,\n");
    out.push_str("            step_count: 0,\n");
    out.push_str("        };\n");
    out.push_str("        instance.initial_total = instance.total_conserved();\n");
    out.push_str("        instance\n");
    out.push_str("    }\n\n");

    out.push_str("    pub fn total_conserved(&self) -> i64 {\n");
    out.push_str("        let mut total: i64 = 0;\n");
    for (ident, rust_ty, _, is_numeric) in &fields {
        if *is_numeric {
            if rust_ty == "i64" {
                let _ = writeln!(out, "        total = total.saturating_add(self.{ident});");
            } else {
                let _ = writeln!(
                    out,
                    "        total = total.saturating_add(self.{ident} as i64);"
                );
            }
        }
    }
    out.push_str("        total\n");
    out.push_str("    }\n\n");

    out.push_str("    pub fn check_conservation(&self) -> Result<(), String> {\n");
    out.push_str("        let current = self.total_conserved();\n");
    out.push_str("        if current != self.initial_total {\n");
    let _ = writeln!(
        out,
        "            return Err(format!(\"conservation invariant violated in {struct_name}: expected {{}}, got {{}}\", self.initial_total, current));"
    );
    out.push_str("        }\n");
    out.push_str("        Ok(())\n");
    out.push_str("    }\n\n");

    let _ = writeln!(
        out,
        "    pub fn step(&mut self, event: {event_enum}) -> Result<(), String> {{"
    );
    out.push_str("        match event {\n");
    for (variant, trans) in &lowered_transitions {
        if trans.params.is_empty() {
            let _ = writeln!(out, "            {event_enum}::{variant} => {{");
        } else {
            let bind_list = trans
                .params
                .iter()
                .map(|p| sanitize_rust_ident(&p.name))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "            {event_enum}::{variant} {{ {bind_list} }} => {{"
            );
        }
        let param_names: BTreeSet<String> = trans
            .params
            .iter()
            .map(|p| sanitize_rust_ident(&p.name))
            .collect();
        lower_transition_body(out, &trans.body, &field_names, &param_names);
        out.push_str("            }\n");
    }
    let _ = writeln!(out, "            {event_enum}::NoOp => {{}}");
    out.push_str("        }\n");
    out.push_str("        self.step_count = self.step_count.saturating_add(1);\n");
    let _ = writeln!(
        out,
        "        assert_eq!(self.total_conserved(), self.initial_total, \"conservation assertion failed in {struct_name}::step\");"
    );
    out.push_str("        self.check_conservation()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");
}

fn lower_transition_body(
    out: &mut String,
    body: &str,
    field_names: &BTreeSet<String>,
    param_names: &BTreeSet<String>,
) {
    let mut emitted_any = false;
    for raw_line in body.lines() {
        let line = raw_line
            .split("//")
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(';');
        if line.is_empty() {
            continue;
        }
        if let Some(eq_idx) = line.find('=') {
            if line[..eq_idx].ends_with('!')
                || line[..eq_idx].ends_with('<')
                || line[..eq_idx].ends_with('>')
                || line[eq_idx + 1..].starts_with('=')
            {
                continue;
            }
            let lhs = sanitize_rust_ident(line[..eq_idx].trim());
            let rhs = line[eq_idx + 1..].trim();
            if field_names.contains(&lhs) {
                if let Some((a, op, b)) = parse_simple_binop(rhs) {
                    let a_expr = resolve_state_operand(a, field_names, param_names);
                    let b_expr = resolve_state_operand(b, field_names, param_names);
                    if let (Some(ae), Some(be)) = (a_expr, b_expr) {
                        match op {
                            '+' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_add({be}).ok_or_else(|| \"overflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            '-' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_sub({be}).ok_or_else(|| \"underflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            '*' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_mul({be}).ok_or_else(|| \"overflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            _ => {}
                        }
                    }
                } else if let Some(val_expr) = resolve_state_operand(rhs, field_names, param_names)
                {
                    let _ = writeln!(out, "                self.{lhs} = {val_expr};");
                    emitted_any = true;
                }
            }
        }
    }
    if !emitted_any {
        out.push_str("                let _ = self.step_count;\n");
    }
}

fn resolve_state_operand(
    token: &str,
    field_names: &BTreeSet<String>,
    param_names: &BTreeSet<String>,
) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.parse::<i64>().is_ok() {
        return Some(trimmed.to_string());
    }
    let clean = sanitize_rust_ident(trimmed.trim_start_matches("self."));
    if field_names.contains(&clean) {
        return Some(format!("self.{clean}"));
    }
    if param_names.contains(&clean) {
        return Some(clean);
    }
    None
}

fn parse_simple_binop(expr: &str) -> Option<(&str, char, &str)> {
    for op in ['+', '-', '*'] {
        if let Some(idx) = expr.find(op) {
            let lhs = expr[..idx].trim();
            let rhs = expr[idx + 1..].trim();
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs, op, rhs));
            }
        }
    }
    None
}

fn emit_rust_function(out: &mut String, func: &GiftFunction, fn_name: &str) -> Result<(), String> {
    let rust_ret = map_gift_type(&func.ret_type);
    let params_rendered = func
        .params
        .iter()
        .map(|p| format!("{}: {}", sanitize_rust_ident(&p.name), map_gift_type(&p.ty)))
        .collect::<Vec<_>>()
        .join(", ");

    let mut known_vars: BTreeSet<String> = func
        .params
        .iter()
        .map(|p| sanitize_rust_ident(&p.name))
        .collect();

    if rust_ret == "()" {
        let _ = writeln!(out, "pub fn {fn_name}({params_rendered}) {{");
    } else {
        let _ = writeln!(out, "pub fn {fn_name}({params_rendered}) -> {rust_ret} {{");
    }

    let mut has_return = false;
    for raw_line in func.body.lines() {
        let line = raw_line
            .split("//")
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(';');
        if line.is_empty() {
            continue;
        }
        if let Some(after_let) = strip_keyword(line, "let").or_else(|| strip_keyword(line, "var")) {
            let is_mut = strip_keyword(line, "var").is_some();
            if let Some(eq_idx) = after_let.find('=') {
                let lhs_raw = after_let[..eq_idx].split(':').next().unwrap_or("").trim();
                let rhs_raw = after_let[eq_idx + 1..].trim();
                if !lhs_raw.is_empty() {
                    let var_ident = sanitize_rust_ident(lhs_raw);
                    if let Some(expr) = lower_safe_expr(rhs_raw, &known_vars) {
                        if is_mut {
                            let _ = writeln!(out, "    let mut {var_ident} = {expr};");
                        } else {
                            let _ = writeln!(out, "    let {var_ident} = {expr};");
                        }
                        known_vars.insert(var_ident);
                    }
                }
            }
            continue;
        }
        if let Some(after_ret) = strip_keyword(line, "return") {
            let expr_raw = after_ret.trim();
            if rust_ret == "()" {
                out.push_str("    return;\n");
                has_return = true;
            } else if let Some(expr) = lower_safe_expr(expr_raw, &known_vars) {
                let _ = writeln!(out, "    return {expr};");
                has_return = true;
            } else {
                return Err(format!(
                    "E-SEM-INVALID-RETURN: function `{}` has unsupported return expression `{expr_raw}`",
                    func.name
                ));
            }
            continue;
        }
    }

    if !has_return && rust_ret != "()" {
        return Err(format!(
            "E-SEM-MISSING-RETURN: function `{}` declares return type `{}` but has no `return` statement",
            func.name, func.ret_type
        ));
    }

    out.push_str("}\n\n");
    Ok(())
}

fn lower_safe_expr(raw: &str, known_vars: &BTreeSet<String>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "true" || trimmed == "false" || trimmed.parse::<i64>().is_ok() {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        return Some(format!("String::from({trimmed})"));
    }
    if let Some((a, op, b)) = parse_simple_binop(trimmed) {
        let la = lower_safe_atom(a, known_vars)?;
        let lb = lower_safe_atom(b, known_vars)?;
        return Some(format!("({la} {op} {lb})"));
    }
    lower_safe_atom(trimmed, known_vars)
}

fn lower_safe_atom(raw: &str, known_vars: &BTreeSet<String>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.parse::<i64>().is_ok() || trimmed == "true" || trimmed == "false" {
        return Some(trimmed.to_string());
    }
    let clean = sanitize_rust_ident(trimmed);
    if known_vars.contains(&clean) {
        return Some(clean);
    }
    None
}

fn map_gift_type(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed {
        "i64" | "Int" | "int" | "Decimal" => "i64".to_string(),
        "u64" | "Uint" | "uint" | "Duration" => "u64".to_string(),
        "i32" => "i32".to_string(),
        "u32" => "u32".to_string(),
        "bool" | "Bool" => "bool".to_string(),
        "String" | "str" | "Text" => "String".to_string(),
        "()" | "Unit" | "Void" | "" => "()".to_string(),
        other if other.starts_with("Option<") && other.ends_with('>') => {
            let inner = &other["Option<".len()..other.len() - 1];
            format!("Option<{}>", map_gift_type(inner))
        }
        other if other.starts_with("Vec<") && other.ends_with('>') => {
            let inner = &other["Vec<".len()..other.len() - 1];
            format!("Vec<{}>", map_gift_type(inner))
        }
        other if other.starts_with("BTreeMap<") && other.ends_with('>') => {
            let inner = &other["BTreeMap<".len()..other.len() - 1];
            if let Some(comma) = inner.find(',') {
                let k = map_gift_type(&inner[..comma]);
                let v = map_gift_type(&inner[comma + 1..]);
                format!("BTreeMap<{k}, {v}>")
            } else {
                "BTreeMap<String, i64>".to_string()
            }
        }
        _ => "i64".to_string(),
    }
}

fn lower_default_expr(rust_ty: &str, raw_default: Option<&str>) -> String {
    if let Some(val) = raw_default {
        let trimmed = val.trim().trim_end_matches('d');
        match rust_ty {
            "i64" | "i32" => {
                if trimmed.parse::<i64>().is_ok() {
                    return format!("{trimmed}_{rust_ty}");
                }
            }
            "u64" | "u32" => {
                if trimmed.parse::<u64>().is_ok() {
                    return format!("{trimmed}_{rust_ty}");
                }
            }
            "bool" => {
                if trimmed == "true" || trimmed == "false" {
                    return trimmed.to_string();
                }
            }
            "String"
                if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 =>
            {
                return format!("String::from({trimmed})");
            }
            _ => {}
        }
    }

    match rust_ty {
        "i64" => "0_i64".to_string(),
        "u64" => "0_u64".to_string(),
        "i32" => "0_i32".to_string(),
        "u32" => "0_u32".to_string(),
        "bool" => "false".to_string(),
        "String" => "String::new()".to_string(),
        "()" => "()".to_string(),
        other if other.starts_with("Option<") => "None".to_string(),
        other if other.starts_with("Vec<") => "Vec::new()".to_string(),
        other if other.starts_with("BTreeMap<") => "BTreeMap::new()".to_string(),
        _ => "0_i64".to_string(),
    }
}

// ============================================================================
// String / Identifier / File Utilities
// ============================================================================

fn write_output_file(
    out_dir: &Path,
    rel_path: &str,
    bytes: &[u8],
    generated_files: &mut Vec<String>,
) -> Result<(), String> {
    let safe_rel = validate_safe_rel_path(rel_path)?;
    let full_path = out_dir.join(&safe_rel);
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create directory '{}': {err}", parent.display()))?;
    }
    fs::write(&full_path, bytes)
        .map_err(|err| format!("failed to write '{}': {err}", full_path.display()))?;
    generated_files.push(safe_rel);
    Ok(())
}

fn normalize_rel_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches("./").to_string()
}

fn sanitize_cargo_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        out.insert_str(0, "gift_");
    }
    out
}

fn sanitize_rust_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    let mut ident = if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("gift_{out}")
    } else {
        out
    };
    if is_rust_keyword(&ident) {
        ident.insert_str(0, "gift_");
    }
    ident
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric() || c == '_') {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for rest in chars {
                out.push(rest);
            }
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "Gift");
    }
    out
}

fn is_rust_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    ) || ident == concat!("ge", "n")
}

fn strip_keyword<'a>(input: &'a str, kw: &str) -> Option<&'a str> {
    let rest = input.strip_prefix(kw)?;
    match rest.chars().next() {
        None => Some(rest),
        Some(ch) if ch.is_whitespace() || ch == '{' || ch == '(' => Some(rest),
        _ => None,
    }
}

fn skip_ws_and_comments(source: &str, pos: &mut usize) {
    let bytes = source.as_bytes();
    let len = bytes.len();
    while *pos < len {
        let rest = &source[*pos..];
        if let Some(ch) = rest.chars().next()
            && ch.is_whitespace()
        {
            *pos += ch.len_utf8();
            continue;
        }
        if rest.starts_with("//") {
            *pos = find_line_end(source, *pos);
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            if let Some(end_rel) = after.find("*/") {
                *pos += 2 + end_rel + 2;
            } else {
                *pos = len;
            }
            continue;
        }
        break;
    }
}

fn find_line_end(source: &str, start: usize) -> usize {
    match source[start..].find('\n') {
        Some(rel) => start + rel + 1,
        None => source.len(),
    }
}

fn find_top_level_char(input: &str, target: char) -> Option<usize> {
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == target {
            return Some(idx);
        }
    }
    None
}

fn find_matching_brace(source: &str, open_idx: usize) -> Option<usize> {
    find_matching_delim(&source[open_idx..], '{', '}').map(|rel| open_idx + rel)
}

fn find_matching_delim(input: &str, open: char, close: char) -> Option<usize> {
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn byte_offset_to_line_col(source: &str, offset: usize) -> (u32, u32) {
    let prefix = &source[..offset.min(source.len())];
    let mut line: u32 = 1;
    let mut col: u32 = 1;
    for ch in prefix.chars() {
        if ch == '\n' {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire_contracts::{
        GFI1_MAGIC, GFTSPAN1_MAGIC, can_early_cutoff, decode_gfi1, decode_gftspan1,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn make_temp_dir(label: &str) -> PathBuf {
        let seq = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_ws_builder_{label}_{}_{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("should create temp test dir");
        dir
    }

    #[test]
    fn builds_multi_file_workspace_with_rust2024_and_wire_artifacts() {
        let root = make_temp_dir("multi_file");
        let ws_dir = root.join("workspace");
        let src_dir = ws_dir.join("src");
        let out_dir = root.join("out");
        fs::create_dir_all(&src_dir).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            r#"
[package]
name = "flagship-vault"
version = "1.0.0"
edition = "1.0"
entry = "src/main.gift"
"#,
        )
        .unwrap();

        fs::write(
            src_dir.join("ledger.gift"),
            r#"
module ledger

use std.math

fn compute_fee(amount: i64, rate: i64) -> i64 {
    let total = amount + rate
    return total
}
"#,
        )
        .unwrap();

        fs::write(
            src_dir.join("vault.gift"),
            r#"
module vault

use ledger

design VaultMachine {
    state {
        hot_balance: i64 = 1000
        cold_balance: i64 = 5000
    }
    invariant hot_balance + cold_balance == 6000
    on sweep_to_cold(amount: i64) {
        hot_balance = hot_balance - amount
        cold_balance = cold_balance + amount
    }
}
"#,
        )
        .unwrap();

        fs::write(
            src_dir.join("main.gift"),
            r#"
module main

use vault
use ledger

fn entry_check(x: i64) -> i64 {
    let doubled = x + x
    return doubled
}
"#,
        )
        .unwrap();

        let output = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
            .expect("workspace build should succeed");

        assert_eq!(output.package_name, "flagship-vault");
        // Dependency order: ledger -> vault -> main
        assert_eq!(output.build_order, vec!["ledger", "vault", "main"]);
        assert_eq!(output.iface_count, 3);
        assert!(output.lock_digest.starts_with("sha256:"));
        assert!(output.span_table_bytes > GFTSPAN1_MAGIC.len());

        // Check Cargo.toml edition = "2024"
        let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
        assert!(cargo_toml.contains("edition = \"2024\""));
        assert!(cargo_toml.contains("name = \"flagship-vault\""));

        // Check src/lib.rs forbids unsafe and exports all modules
        let lib_rs = fs::read_to_string(out_dir.join("src/lib.rs")).unwrap();
        assert!(lib_rs.contains("#![forbid(unsafe_code)]"));
        assert!(lib_rs.contains("pub mod ledger;"));
        assert!(lib_rs.contains("pub mod vault;"));
        assert!(lib_rs.contains("pub mod main;"));

        // Check lowered design struct + step() + conservation assertion
        let vault_rs = fs::read_to_string(out_dir.join("src/vault.rs")).unwrap();
        assert!(vault_rs.contains("pub struct VaultMachine"));
        assert!(vault_rs.contains("pub fn step(&mut self, event: VaultMachineEvent)"));
        assert!(vault_rs.contains("assert_eq!(self.total_conserved(), self.initial_total"));
        assert!(vault_rs.contains("checked_sub"));
        assert!(vault_rs.contains("checked_add"));

        // Check src/main.rs invokes entry module
        let main_rs = fs::read_to_string(out_dir.join("src/main.rs")).unwrap();
        assert!(main_rs.contains("#![forbid(unsafe_code)]"));
        assert!(main_rs.contains("flagship_vault::main::verify_module()"));

        // Check GFTSPAN1 wire file round-trips cleanly
        let span_raw = fs::read(out_dir.join("target/gift_spans.bin")).unwrap();
        assert_eq!(span_raw.len(), output.span_table_bytes);
        assert_eq!(&span_raw[..8], GFTSPAN1_MAGIC);
        let decoded_spans = decode_gftspan1(&span_raw).expect("GFTSPAN1 should decode");
        assert!(decoded_spans.entries.len() >= 6);

        // Check GFI1 interface files round-trip cleanly
        for mod_name in &output.build_order {
            let iface_raw =
                fs::read(out_dir.join(format!("target/{mod_name}.gift_iface"))).unwrap();
            assert_eq!(&iface_raw[..4], GFI1_MAGIC);
            let decoded_iface = decode_gfi1(&iface_raw).expect("GFI1 should decode");
            assert_eq!(decoded_iface.module_name, *mod_name);
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn produces_byte_identical_deterministic_builds() {
        let root = make_temp_dir("deterministic");
        let ws_dir = root.join("ws");
        let src_dir = ws_dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"repro-demo\"\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        fs::write(
            src_dir.join("zeta.gift"),
            "fn z(a: i64) -> i64 { return a }\n",
        )
        .unwrap();
        fs::write(
            src_dir.join("alpha.gift"),
            "fn a(b: i64) -> i64 { return b }\n",
        )
        .unwrap();

        let out_a = root.join("out_a");
        let out_b = root.join("out_b");
        let res_a = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_a).unwrap();
        let res_b = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_b).unwrap();

        assert_eq!(res_a, res_b);
        assert_eq!(res_a.build_order, vec!["alpha", "zeta"]);

        for rel in &res_a.generated_files {
            let bytes_a = fs::read(out_a.join(rel)).unwrap();
            let bytes_b = fs::read(out_b.join(rel)).unwrap();
            assert_eq!(bytes_a, bytes_b, "mismatch in generated file '{rel}'");
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn gfi1_early_cutoff_holds_when_only_function_body_changes() {
        let root = make_temp_dir("early_cutoff");
        let ws_dir = root.join("ws");
        let src_dir = ws_dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"cutoff-demo\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(
            src_dir.join("calc.gift"),
            "fn score(x: i64) -> i64 {\n    let y = x + 1\n    return y\n}\n",
        )
        .unwrap();

        let out1 = root.join("out1");
        build_multi_file_workspace(&ws_dir.join("gift.toml"), &out1).unwrap();
        let iface1 = decode_gfi1(&fs::read(out1.join("target/calc.gift_iface")).unwrap()).unwrap();

        // Modify only the private body; signature, effects, and proof obligations remain identical.
        fs::write(
            src_dir.join("calc.gift"),
            "fn score(x: i64) -> i64 {\n    let y = x + 2\n    return y\n}\n",
        )
        .unwrap();

        let out2 = root.join("out2");
        build_multi_file_workspace(&ws_dir.join("gift.toml"), &out2).unwrap();
        let iface2 = decode_gfi1(&fs::read(out2.join("target/calc.gift_iface")).unwrap()).unwrap();

        assert_ne!(iface1.ast_hash, iface2.ast_hash);
        assert!(can_early_cutoff(&iface1, &iface2));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_cyclic_module_imports() {
        let root = make_temp_dir("cycle");
        let ws_dir = root.join("ws");
        let src_dir = ws_dir.join("src");
        fs::create_dir_all(&src_dir).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"cycle-test\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            src_dir.join("a.gift"),
            "use b\nfn fa() -> i64 { return 1 }\n",
        )
        .unwrap();
        fs::write(
            src_dir.join("b.gift"),
            "use a\nfn fb() -> i64 { return 2 }\n",
        )
        .unwrap();

        let err =
            build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out")).unwrap_err();
        assert!(err.contains("E-MOD-CYCLE"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_multi_member_workspace_respecting_exclude() {
        let root = make_temp_dir("members");
        let ws_dir = root.join("ws");
        let core_src = ws_dir.join("crates/core/src");
        let app_src = ws_dir.join("crates/app/src");
        fs::create_dir_all(&core_src).unwrap();
        fs::create_dir_all(&app_src).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            r#"
[workspace]
members = ["crates/core", "crates/app", "crates/ignored"]
exclude = ["crates/ignored"]
"#,
        )
        .unwrap();

        fs::write(
            ws_dir.join("crates/core/gift.toml"),
            "[package]\nname = \"core-pkg\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(
            core_src.join("math.gift"),
            "fn add_one(v: i64) -> i64 { return v + 1 }\n",
        )
        .unwrap();

        fs::write(
            ws_dir.join("crates/app/gift.toml"),
            r#"
[package]
name = "app-pkg"
version = "1.0.0"

[dependencies]
core-pkg = { path = "../core" }
"#,
        )
        .unwrap();
        fs::write(
            app_src.join("runner.gift"),
            "use math\nfn run(v: i64) -> i64 { return v }\n",
        )
        .unwrap();

        let out_dir = root.join("out");
        let output = build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
            .expect("multi-member workspace should build");

        assert_eq!(output.package_name, "app-pkg");
        assert_eq!(output.build_order, vec!["math", "runner"]);
        assert_eq!(output.iface_count, 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn errors_cleanly_when_no_gift_sources_exist() {
        let root = make_temp_dir("empty_src");
        let ws_dir = root.join("ws");
        fs::create_dir_all(ws_dir.join("src")).unwrap();
        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"empty-pkg\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        let err =
            build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out")).unwrap_err();
        assert!(err.contains("no .gift source modules discovered"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn emits_sorted_external_dependencies_into_cargo_toml() {
        let root = make_temp_dir("external_deps");
        let ws_dir = root.join("ws");
        let src_dir = ws_dir.join("src");
        let out_dir = root.join("out");
        fs::create_dir_all(&src_dir).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            r#"
[package]
name = "payments-host"
version = "0.4.0"
edition = "1.0"

[dependencies]
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
blake3 = "1.5"
reqwest = { version = "0.12", features = ["rustls-tls", "json"], optional = true }
local-adapter = { path = "vendor/local-adapter" }

[dependencies.rust_decimal]
version = "1.36"
features = ["maths"]
"#,
        )
        .unwrap();
        fs::write(
            src_dir.join("main.gift"),
            "fn ping(x: i64) -> i64 { return x }\n",
        )
        .unwrap();

        build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
            .expect("workspace with external dependencies should build");

        let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
        assert!(cargo_toml.contains("[dependencies]\n"));

        let deps_block = cargo_toml
            .split("[dependencies]\n")
            .nth(1)
            .expect("Cargo.toml should contain [dependencies] section");
        let dep_lines: Vec<&str> = deps_block
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();

        assert_eq!(
            dep_lines,
            vec![
                "blake3 = \"1.5\"",
                "local-adapter = { path = \"vendor/local-adapter\" }",
                "reqwest = { version = \"0.12\", features = [\"json\", \"rustls-tls\"], optional = true }",
                "rust_decimal = { version = \"1.36\", features = [\"maths\"] }",
                "sqlx = { version = \"0.8\", features = [\"postgres\", \"runtime-tokio\"] }",
            ]
        );

        // Verify the emitted [package] and [dependencies] sections parse cleanly via parse_gift_toml.
        let pkg_header = cargo_toml
            .split("\n[lib]\n")
            .next()
            .expect("Cargo.toml should contain [package] before [lib]");
        let parseable = format!("{pkg_header}\n\n[dependencies]\n{deps_block}");
        let parsed = parse_gift_toml(&parseable)
            .expect("generated Cargo.toml [package] and [dependencies] must parse cleanly");
        assert_eq!(parsed.package.as_ref().unwrap().name, "payments-host");
        assert_eq!(parsed.dependencies.len(), 5);
        assert_eq!(
            parsed
                .dependencies
                .get("blake3")
                .unwrap()
                .version
                .as_deref(),
            Some("1.5")
        );
        assert_eq!(
            parsed.dependencies.get("sqlx").unwrap().features,
            vec!["postgres", "runtime-tokio"]
        );
        assert!(parsed.dependencies.get("reqwest").unwrap().optional);
        assert_eq!(
            parsed
                .dependencies
                .get("local-adapter")
                .unwrap()
                .path
                .as_deref(),
            Some("vendor/local-adapter")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merges_member_external_dependencies_and_excludes_internal_crates() {
        let root = make_temp_dir("member_deps");
        let ws_dir = root.join("ws");
        let core_src = ws_dir.join("crates/core/src");
        let app_src = ws_dir.join("crates/app/src");
        fs::create_dir_all(&core_src).unwrap();
        fs::create_dir_all(&app_src).unwrap();

        fs::write(
            ws_dir.join("gift.toml"),
            r#"
[workspace]
members = ["crates/core", "crates/app"]
"#,
        )
        .unwrap();

        fs::write(
            ws_dir.join("crates/core/gift.toml"),
            r#"
[package]
name = "core-pkg"
version = "1.0.0"

[dependencies]
blake3 = "1.5"
sqlx = { version = "0.8", features = ["postgres"], optional = true }
"#,
        )
        .unwrap();
        fs::write(
            core_src.join("math.gift"),
            "fn add_one(v: i64) -> i64 { return v + 1 }\n",
        )
        .unwrap();

        fs::write(
            ws_dir.join("crates/app/gift.toml"),
            r#"
[package]
name = "app-pkg"
version = "1.0.0"

[dependencies]
core-pkg = { path = "../core" }
sqlx = { version = "0.8", features = ["runtime-tokio"] }
"#,
        )
        .unwrap();
        fs::write(
            app_src.join("runner.gift"),
            "use math\nfn run(v: i64) -> i64 { return v }\n",
        )
        .unwrap();

        let out_dir = root.join("out");
        build_multi_file_workspace(&ws_dir.join("gift.toml"), &out_dir)
            .expect("multi-member workspace with external deps should build");

        let cargo_toml = fs::read_to_string(out_dir.join("Cargo.toml")).unwrap();
        assert!(cargo_toml.contains("blake3 = \"1.5\""));
        assert!(cargo_toml.contains(
            "sqlx = { version = \"0.8\", features = [\"postgres\", \"runtime-tokio\"] }"
        ));
        assert!(!cargo_toml.contains("core-pkg ="));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rt09_rejects_path_traversal_and_absolute_path_injection() {
        assert!(validate_safe_rel_path("../secret").is_err());
        assert!(validate_safe_rel_path("crates/../../etc/passwd").is_err());
        assert!(validate_safe_rel_path("/etc/passwd").is_err());
        assert!(validate_safe_rel_path("\\\\server\\share").is_err());
        assert!(validate_safe_rel_path(concat!("C:", "/Windows/System32")).is_err());
        assert!(validate_safe_rel_path("crates/a\0b").is_err());
        assert!(validate_safe_rel_path("").is_err());
        assert_eq!(
            validate_safe_rel_path("./crates/core").unwrap(),
            "crates/core"
        );

        // End-to-end: workspace member traversal is rejected fail-closed.
        let root = make_temp_dir("rt09_member_traversal");
        let ws_dir = root.join("ws");
        fs::create_dir_all(ws_dir.join("src")).unwrap();
        fs::write(
            ws_dir.join("gift.toml"),
            "[workspace]\nmembers = [\"../escape\"]\n",
        )
        .unwrap();
        let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
            .expect_err("workspace member path traversal must fail closed");
        assert!(err.contains("E-PKG-PATH-TRAVERSAL"), "unexpected error: {err}");

        // End-to-end: external dependency absolute path injection is rejected fail-closed.
        let root2 = make_temp_dir("rt09_dep_abs_path");
        let ws2 = root2.join("ws");
        fs::create_dir_all(ws2.join("src")).unwrap();
        fs::write(
            ws2.join("gift.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nevil = { path = \"/etc/passwd\" }\n",
        )
        .unwrap();
        fs::write(
            ws2.join("src/main.gift"),
            "fn ping(x: i64) -> i64 { return x }\n",
        )
        .unwrap();
        let err2 = build_multi_file_workspace(&ws2.join("gift.toml"), &root2.join("out"))
            .expect_err("absolute dependency path must fail closed");
        assert!(err2.contains("E-PKG-PATH-TRAVERSAL"), "unexpected error: {err2}");

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&root2);
    }

    #[test]
    fn rt09_rejects_empty_and_illegal_package_names() {
        assert!(validate_package_name("").is_err());
        assert!(validate_package_name("123bad").is_err());
        assert!(validate_package_name("bad/pkg").is_err());
        assert!(validate_package_name("bad..pkg").is_err());
        assert!(validate_package_name("has space").is_err());
        assert!(validate_package_name("pkg\"inject").is_err());
        assert!(validate_package_name(&"a".repeat(65)).is_err());
        assert!(validate_package_name("valid_pkg-01").is_ok());

        let root = make_temp_dir("rt09_illegal_pkg");
        let ws_dir = root.join("ws");
        fs::create_dir_all(ws_dir.join("src")).unwrap();
        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"bad/name\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            ws_dir.join("src/main.gift"),
            "fn ping(x: i64) -> i64 { return x }\n",
        )
        .unwrap();
        let err = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
            .expect_err("illegal package name must fail closed");
        assert!(err.contains("E-PKG-INVALID-NAME"), "unexpected error: {err}");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rt09_rejects_lockfile_missing_or_malformed_hashes() {
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"a\"\n".to_string(),
        );
        inputs.insert(
            "src/main.gift".to_string(),
            "fn f(x: i64) -> i64 { return x }\n".to_string(),
        );

        let valid_lock = GiftLockfile::generate_lockfile(&inputs);
        assert!(verify_workspace_lockfile(&valid_lock, &inputs).is_ok());

        // Missing hash entry for a required dependency/source file.
        let mut missing_entry = valid_lock.clone();
        missing_entry.entries.remove("src/main.gift");
        let err = verify_workspace_lockfile(&missing_entry, &inputs)
            .expect_err("lockfile missing required entry must fail closed");
        assert!(err.contains("E-PKG-LOCK-INTEGRITY"), "unexpected error: {err}");

        // Empty / non-hex hash in lockfile entry.
        let mut empty_hash = valid_lock.clone();
        empty_hash
            .entries
            .insert("src/main.gift".to_string(), String::new());
        let err2 = verify_workspace_lockfile(&empty_hash, &inputs)
            .expect_err("lockfile entry with empty hash must fail closed");
        assert!(err2.contains("E-PKG-LOCK-INTEGRITY"), "unexpected error: {err2}");

        // Path traversal key inside lockfile entries.
        let mut bad_path_lock = valid_lock.clone();
        bad_path_lock
            .entries
            .insert("../evil.gift".to_string(), "a".repeat(64));
        let required: BTreeSet<String> = inputs.keys().cloned().collect();
        let err3 = validate_lockfile_integrity(&bad_path_lock, &required)
            .expect_err("lockfile entry with '..' path traversal must fail closed");
        assert!(err3.contains("E-PKG-LOCK-INTEGRITY"), "unexpected error: {err3}");

        // End-to-end: tampered existing gift.lock on disk with empty hash fails closed.
        let root = make_temp_dir("rt09_tampered_lock");
        let ws_dir = root.join("ws");
        fs::create_dir_all(ws_dir.join("src")).unwrap();
        fs::write(
            ws_dir.join("gift.toml"),
            "[package]\nname = \"locked-app\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            ws_dir.join("src/main.gift"),
            "fn ping(x: i64) -> i64 { return x }\n",
        )
        .unwrap();
        fs::write(
            ws_dir.join("gift.lock"),
            format!(
                "version = 1\nroot_digest = \"{}\"\nfile \"gift.toml\" = \"\"\n",
                "a".repeat(64)
            ),
        )
        .unwrap();
        let err4 = build_multi_file_workspace(&ws_dir.join("gift.toml"), &root.join("out"))
            .expect_err("workspace with missing-hash gift.lock must fail closed");
        assert!(err4.contains("E-PKG-LOCK-INTEGRITY"), "unexpected error: {err4}");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_diamond_dependency_conflicts_with_canonical_code() {
        let version_pins = vec![
            PackageDepPin {
                requester: "pkg_a".to_string(),
                dep_name: "serde".to_string(),
                version: Some("1.0.190".to_string()),
                checksum: None,
                path: None,
            },
            PackageDepPin {
                requester: "pkg_b".to_string(),
                dep_name: "serde".to_string(),
                version: Some("2.0.0".to_string()),
                checksum: None,
                path: None,
            },
        ];
        let err = validate_diamond_dependencies(&version_pins)
            .expect_err("incompatible major versions must fail with E-PKG-DIAMOND-CONFLICT");
        assert!(
            err.contains("E-PKG-DIAMOND-CONFLICT"),
            "unexpected error: {err}"
        );

        let checksum_pins = vec![
            PackageDepPin {
                requester: "pkg_a".to_string(),
                dep_name: "blake3".to_string(),
                version: Some("1.5.0".to_string()),
                checksum: Some("sha256:aaaa".to_string()),
                path: None,
            },
            PackageDepPin {
                requester: "pkg_b".to_string(),
                dep_name: "blake3".to_string(),
                version: Some("1.5.1".to_string()),
                checksum: Some("sha256:bbbb".to_string()),
                path: None,
            },
        ];
        let err_cs = validate_diamond_dependencies(&checksum_pins)
            .expect_err("conflicting checksums must fail with E-PKG-DIAMOND-CONFLICT");
        assert!(
            err_cs.contains("E-PKG-DIAMOND-CONFLICT"),
            "unexpected error: {err_cs}"
        );
    }

    #[test]
    fn rejects_cyclic_package_and_wildcard_imports_in_workspace_builder() {
        let root = make_temp_dir("pkg_cycle_and_wildcard");
        let ws_dir = root.join("ws");
        fs::create_dir_all(ws_dir.join("crates/a/src")).unwrap();
        fs::create_dir_all(ws_dir.join("crates/b/src")).unwrap();
        fs::write(
            ws_dir.join("gift.toml"),
            "[workspace]
members = ["crates/a", "crates/b"]
",
        )
        .unwrap();
        fs::write(
            ws_dir.join("crates/a/gift.toml"),
            "[package]
name = "pkg_a"
version = "0.1.0"

[dependencies]
pkg_b = { path = "../b" }
",
        )
        .unwrap();
        fs::write(
            ws_dir.join("crates/b/gift.toml"),
            "[package]
name = "pkg_b"
version = "0.1.0"

[dependencies]
pkg_a = { path = "../a" }
",
        )
        .unwrap();
        fs::write(
            ws_dir.join("crates/a/src/a.gift"),
            "fn fa(x: i64) -> i64 { return x }
",
        )
        .unwrap();
        fs::write(
            ws_dir.join("crates/b/src/b.gift"),
            "fn fb(x: i64) -> i64 { return x }
",
        )
        .unwrap();

        let cyc_err = discover_workspace_from_manifest_dir(&ws_dir)
            .expect_err("cyclic packages must fail with E-PKG-CYCLIC-DEPENDENCY");
        assert!(
            cyc_err.contains("E-PKG-CYCLIC-DEPENDENCY"),
            "unexpected error: {cyc_err}"
        );

        let wild_ws = root.join("wild_ws");
        fs::create_dir_all(wild_ws.join("src")).unwrap();
        fs::write(
            wild_ws.join("gift.toml"),
            "[package]
name = "wild_app"
version = "0.1.0"
",
        )
        .unwrap();
        fs::write(
            wild_ws.join("src/main.gift"),
            "use foo::*
fn main(x: i64) -> i64 { return x }
",
        )
        .unwrap();
        let wild_err = build_multi_file_workspace(&wild_ws.join("gift.toml"), &root.join("out"))
            .expect_err("wildcard import must fail with E-MOD-WILDCARD-IMPORT-FORBIDDEN");
        assert!(
            wild_err.contains("E-MOD-WILDCARD-IMPORT-FORBIDDEN"),
            "unexpected error: {wild_err}"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_vault_ledger_workspace_from_manifest_dir() {
        let vault_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/workspaces/vault_ledger");
        let discovered = discover_workspace_from_manifest_dir(&vault_dir)
            .expect("vault_ledger workspace should discover cleanly");
        assert_eq!(discovered.package_name, "v1_0_workspace_demo");
        assert_eq!(discovered.source_files.len(), 3);
        let paths: Vec<&str> = discovered
            .source_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(
            paths,
            vec!["src/ledger.gift", "src/main.gift", "src/vault.gift"]
        );
    }
}
