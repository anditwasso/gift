//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! End-to-end multi-file workspace build orchestration and GFI1/GFTSPAN1 emission.

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
const MANIFEST_GIFT_LOCK: &str = "gift.lock";
const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::wire_contracts::{GiftInterfaceTuple, SpanRecord, SpanTable, sha256_u64};
use crate::workspace_manifest::{
    ERR_PKG_CYCLE, GiftLockfile, GiftManifest, WorkspaceGraph, parse_gift_toml,
};

use super::codegen::{
    collect_external_dependencies, emit_rust_module, render_cargo_toml, render_lib_rs,
    render_main_rs,
};
use super::discovery::{discover_gift_dir, resolve_module_build_order, select_entry_module};
use super::util::{
    normalize_rel_path, sanitize_cargo_name, sanitize_rust_ident, write_output_file,
};
use super::validation::{validate_package_name, validate_safe_rel_path, verify_workspace_lockfile};
use super::{DiscoveredModule, GiftParam, WorkspaceBuildOutput};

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
    lock_inputs.insert(MANIFEST_GIFT_TOML.to_string(), manifest_src);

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
            let member_manifest_path = member_dir.join(MANIFEST_GIFT_TOML);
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
    let existing_lock_path = workspace_root.join(MANIFEST_GIFT_LOCK);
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
        MANIFEST_CARGO_TOML,
        cargo_toml.as_bytes(),
        &mut generated_files,
    )?;

    // 2. Emit gift.lock for offline reproducibility.
    let lock_text = lockfile.to_lock_string();
    write_output_file(
        out_dir,
        MANIFEST_GIFT_LOCK,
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
