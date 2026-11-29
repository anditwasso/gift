//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! End-to-end multi-file workspace build orchestration and GFI1/GFTSPAN2 emission.

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
const MANIFEST_GIFT_LOCK: &str = "gift.lock";
const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::wire_contracts::{
    GFTSPAN2_DIGEST_DOMAIN, GFTSPAN2_FLAG_HAS_DEFSYM, GftSpanTable, GiftInterfaceTuple,
    SpanFileEntry, SpanWireEntry, encode_gftspan2_table, sha256_domain_digest, sha256_u64,
};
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
/// artifacts (`GFTSPAN2` + `GFI1`) into `out_dir`.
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

    // 3. Emit src/<mod_name>.rs for every discovered .gift module + collect GFTSPAN2 & GFI1 ifaces.
    let mut span_files: Vec<SpanFileEntry> = Vec::new();
    let mut span_entries: Vec<SpanWireEntry> = Vec::new();
    let mut def_syms: Vec<String> = Vec::new();
    let mut next_ir_node_id: u64 = 1;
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

        let gift_file_id = u32::try_from(file_idx.saturating_mul(2)).unwrap_or(u32::MAX);
        let rust_file_id = gift_file_id.saturating_add(1);
        span_files.push(SpanFileEntry {
            file_id: gift_file_id,
            kind: 0,
            path: module.rel_path.clone(),
        });
        span_files.push(SpanFileEntry {
            file_id: rust_file_id,
            kind: 2,
            path: rel_rs.clone(),
        });

        for local in &module.parsed.spans {
            span_entries.push(SpanWireEntry {
                ir_node_id: next_ir_node_id,
                file_id: gift_file_id,
                byte_start: local.start_byte,
                byte_end: local.end_byte.max(local.start_byte),
                sugar_origin: local.line,
                pass_origin: local.col,
                zone: 0,
                kind: 0,
                reserved: 0,
                def_sym_id: 0,
            });
            next_ir_node_id = next_ir_node_id.saturating_add(1);
        }

        for func in &module.parsed.functions {
            let sym_id = u32::try_from(def_syms.len()).unwrap_or(u32::MAX);
            def_syms.push(format!("{mod_name}::{}", func.name));
            let (gift_line, byte_start, byte_end) =
                find_gift_decl_span(&module.source, "fn ", &func.name);
            let rust_ident = sanitize_rust_ident(&func.name);
            let rust_line = find_rust_decl_line(&rust_source, "pub fn ", &rust_ident)
                .unwrap_or(gift_line);
            span_entries.push(SpanWireEntry {
                ir_node_id: next_ir_node_id,
                file_id: gift_file_id,
                byte_start,
                byte_end: byte_end.max(byte_start),
                sugar_origin: gift_line,
                pass_origin: rust_line,
                zone: 0,
                kind: 1,
                reserved: 0,
                def_sym_id: sym_id,
            });
            next_ir_node_id = next_ir_node_id.saturating_add(1);
        }

        for design in &module.parsed.designs {
            let sym_id = u32::try_from(def_syms.len()).unwrap_or(u32::MAX);
            def_syms.push(format!("{mod_name}::{}", design.name));
            let (gift_line, byte_start, byte_end) =
                find_gift_decl_span(&module.source, "design ", &design.name);
            let rust_line = find_rust_decl_line(&rust_source, "pub struct ", &design.name)
                .unwrap_or(gift_line);
            span_entries.push(SpanWireEntry {
                ir_node_id: next_ir_node_id,
                file_id: gift_file_id,
                byte_start,
                byte_end: byte_end.max(byte_start),
                sugar_origin: gift_line,
                pass_origin: rust_line,
                zone: 0,
                kind: 1,
                reserved: 0,
                def_sym_id: sym_id,
            });
            next_ir_node_id = next_ir_node_id.saturating_add(1);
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

    // 6. Emit target/gift_spans.bin (canonical GFTSPAN2 binary wire file).
    let build_hash = parse_lock_digest_bytes(&lock_digest);
    let flags = if def_syms.is_empty() {
        0
    } else {
        GFTSPAN2_FLAG_HAS_DEFSYM
    };
    let span_table = GftSpanTable {
        flags,
        build_hash,
        files: span_files,
        entries: span_entries,
        def_syms,
    };
    let span_bytes = encode_gftspan2_table(&span_table)
        .map_err(|err| format!("failed to encode GFTSPAN2: {err}"))?;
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

fn parse_lock_digest_bytes(lock_digest: &str) -> [u8; 32] {
    let hex_str = lock_digest.strip_prefix("sha256:").unwrap_or(lock_digest);
    let hex_bytes = hex_str.as_bytes();
    if hex_bytes.len() == 64 {
        let mut out = [0u8; 32];
        let mut ok = true;
        for (idx, slot) in out.iter_mut().enumerate() {
            let hi = hex_bytes.get(idx * 2).copied().and_then(hex_nibble);
            let lo = hex_bytes.get(idx * 2 + 1).copied().and_then(hex_nibble);
            match (hi, lo) {
                (Some(h), Some(l)) => *slot = (h << 4) | l,
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return out;
        }
    }
    sha256_domain_digest(GFTSPAN2_DIGEST_DOMAIN, lock_digest.as_bytes())
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn find_gift_decl_span(source: &str, keyword_prefix: &str, name: &str) -> (u32, u32, u32) {
    let mut byte_offset: usize = 0;
    for (idx, raw_line) in source.split_inclusive('
').enumerate() {
        let trimmed = raw_line.trim_start();
        let after_pub = trimmed.strip_prefix("pub ").unwrap_or(trimmed);
        if let Some(after_kw) = after_pub.strip_prefix(keyword_prefix) {
            let ident_len = after_kw
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            if after_kw.get(..ident_len) == Some(name) {
                let line_num = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
                let start = u32::try_from(byte_offset).unwrap_or(u32::MAX);
                let end = u32::try_from(
                    byte_offset.saturating_add(raw_line.trim_end_matches(['', '
']).len()),
                )
                .unwrap_or(u32::MAX);
                return (line_num, start, end.max(start));
            }
        }
        byte_offset = byte_offset.saturating_add(raw_line.len());
    }
    (1, 0, 0)
}

fn find_rust_decl_line(rust_source: &str, decl_prefix: &str, ident: &str) -> Option<u32> {
    for (idx, raw_line) in rust_source.lines().enumerate() {
        let trimmed = raw_line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(decl_prefix) {
            let ident_len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            if rest.get(..ident_len) == Some(ident) {
                return Some(u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX));
            }
        }
    }
    None
}
