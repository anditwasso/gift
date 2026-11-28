//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::toml_values::{
    TomlValue, build_dependency_spec, ensure_unique_limit_key, expect_bool,
    expect_non_empty_string, expect_string, expect_u8, expect_u32, expect_u64,
    expect_unique_non_empty_array, expect_usize, has_unclosed_delimiters, parse_key_name,
    parse_toml_value, split_key_value, strip_toml_comment,
};
use super::{
    DependencySpec, GiftManifest, LimitsConfig, ManifestError, PackageMeta, WorkspaceConfig,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveSection {
    None,
    Package,
    Workspace,
    Dependencies,
    DependencyTable(String),
    LimitsCoreM0,
    LimitsTarget(String),
    LimitsCodec,
    LimitsWire,
    LimitsSmt,
    LimitsCompiler,
    LimitsLsp,
    LimitsVm,
    LimitsRuntime,
    LimitsOps,
    LimitsResilience,
    LimitsObserve,
    LimitsRust0Mechanization,
    LimitsRust0Architecture,
}

/// Parses a Gift v1.0 `gift.toml` manifest supporting `[package]`, `[workspace]`,
/// `[dependencies]`, and `[dependencies.<name>]` sections.
pub fn parse_gift_toml(input: &str) -> Result<GiftManifest, ManifestError> {
    let lines: Vec<&str> = input.lines().collect();
    let mut section = ActiveSection::None;

    let mut seen_package_section = false;
    let mut seen_workspace_section = false;
    let mut seen_dependencies_section = false;
    let mut seen_dep_subtables: BTreeSet<String> = BTreeSet::new();

    let mut pkg_name: Option<String> = None;
    let mut pkg_version: Option<String> = None;
    let mut pkg_edition: Option<String> = None;
    let mut pkg_entry: Option<String> = None;
    let mut pkg_description: Option<String> = None;

    let mut ws_members: Option<Vec<String>> = None;
    let mut ws_exclude: Option<Vec<String>> = None;
    let mut ws_resolver: Option<String> = None;

    let mut dependencies: BTreeMap<String, DependencySpec> = BTreeMap::new();
    let mut dep_subtable_fields: BTreeMap<String, (usize, BTreeMap<String, TomlValue>)> =
        BTreeMap::new();

    let mut limits = LimitsConfig::default();
    let mut seen_limit_sections: BTreeSet<String> = BTreeSet::new();
    let mut seen_limit_keys: BTreeSet<(String, String)> = BTreeSet::new();

    let mut idx = 0usize;
    while idx < lines.len() {
        let line_no = idx + 1;
        let stripped = strip_toml_comment(lines[idx]).trim();
        idx += 1;

        if stripped.is_empty() {
            continue;
        }

        if stripped.starts_with('[') {
            if !stripped.ends_with(']') || stripped.starts_with("[[") {
                return Err(ManifestError::parse(
                    line_no,
                    format!("invalid section header '{stripped}'"),
                ));
            }
            let header = stripped[1..stripped.len() - 1].trim();
            if header.is_empty() {
                return Err(ManifestError::parse(line_no, "empty section header"));
            }

            if header == "package" {
                if seen_package_section {
                    return Err(ManifestError::parse(line_no, "duplicate [package] section"));
                }
                seen_package_section = true;
                section = ActiveSection::Package;
            } else if header == "workspace" {
                if seen_workspace_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [workspace] section",
                    ));
                }
                seen_workspace_section = true;
                section = ActiveSection::Workspace;
            } else if header == "dependencies" {
                if seen_dependencies_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [dependencies] section",
                    ));
                }
                seen_dependencies_section = true;
                section = ActiveSection::Dependencies;
            } else if let Some(dep_name_raw) = header.strip_prefix("dependencies.") {
                let dep_name = parse_key_name(dep_name_raw.trim(), line_no)?;
                if !seen_dep_subtables.insert(dep_name.clone())
                    || dependencies.contains_key(&dep_name)
                {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{dep_name}'"),
                    ));
                }
                dep_subtable_fields.insert(dep_name.clone(), (line_no, BTreeMap::new()));
                section = ActiveSection::DependencyTable(dep_name);
            } else if header == "limits.core_m0" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.core_m0] section",
                    ));
                }
                section = ActiveSection::LimitsCoreM0;
            } else if let Some(target_raw) = header.strip_prefix("limits.targets.") {
                let target_name = parse_key_name(target_raw.trim(), line_no)?;
                let canonical = format!("limits.targets.{target_name}");
                if !seen_limit_sections.insert(canonical) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate [limits.targets.{target_name}] section"),
                    ));
                }
                limits.targets.entry(target_name.clone()).or_default();
                section = ActiveSection::LimitsTarget(target_name);
            } else if header == "limits.codec" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.codec] section",
                    ));
                }
                section = ActiveSection::LimitsCodec;
            } else if header == "limits.wire" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.wire] section",
                    ));
                }
                section = ActiveSection::LimitsWire;
            } else if header == "limits.smt" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.smt] section",
                    ));
                }
                section = ActiveSection::LimitsSmt;
            } else if header == "limits.compiler" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.compiler] section",
                    ));
                }
                section = ActiveSection::LimitsCompiler;
            } else if header == "limits.lsp" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.lsp] section",
                    ));
                }
                section = ActiveSection::LimitsLsp;
            } else if header == "limits.vm" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.vm] section",
                    ));
                }
                section = ActiveSection::LimitsVm;
            } else if header == "limits.runtime" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.runtime] section",
                    ));
                }
                section = ActiveSection::LimitsRuntime;
            } else if header == "limits.ops" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.ops] section",
                    ));
                }
                section = ActiveSection::LimitsOps;
            } else if header == "limits.resilience" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.resilience] section",
                    ));
                }
                section = ActiveSection::LimitsResilience;
            } else if header == "limits.observe" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.observe] section",
                    ));
                }
                section = ActiveSection::LimitsObserve;
            } else if header == "limits.rust0_mechanization" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.rust0_mechanization] section",
                    ));
                }
                section = ActiveSection::LimitsRust0Mechanization;
            } else if header == "limits.rust0_architecture" {
                if !seen_limit_sections.insert(header.to_string()) {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [limits.rust0_architecture] section",
                    ));
                }
                section = ActiveSection::LimitsRust0Architecture;
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unsupported section '[{header}]'"),
                ));
            }
            continue;
        }

        if section == ActiveSection::None {
            return Err(ManifestError::parse(
                line_no,
                "key-value pair found before any section header",
            ));
        }

        let (raw_key, raw_val_head) = split_key_value(stripped, line_no)?;
        let key = parse_key_name(raw_key, line_no)?;

        // Support multi-line arrays and inline tables.
        let mut raw_val = raw_val_head.to_string();
        while has_unclosed_delimiters(&raw_val) {
            if idx >= lines.len() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unterminated array or inline table for key '{key}'"),
                ));
            }
            let next_part = strip_toml_comment(lines[idx]).trim();
            idx += 1;
            if !next_part.is_empty() {
                raw_val.push(' ');
                raw_val.push_str(next_part);
            }
        }

        let value = parse_toml_value(raw_val.trim(), line_no)?;

        match &section {
            ActiveSection::None => {
                return Err(ManifestError::parse(
                    line_no,
                    "key-value pair found before any section header",
                ));
            }
            ActiveSection::Package => match key.as_str() {
                "name" => {
                    if pkg_name.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.name"));
                    }
                    let s = expect_non_empty_string(value, "package.name", line_no)?;
                    pkg_name = Some(s);
                }
                "version" => {
                    if pkg_version.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.version"));
                    }
                    let s = expect_non_empty_string(value, "package.version", line_no)?;
                    pkg_version = Some(s);
                }
                "license" | "authors" => {
                    let _ = expect_non_empty_string(value, "package.meta", line_no)?;
                }
                "edition" => {
                    if pkg_edition.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.edition"));
                    }
                    let s = expect_non_empty_string(value, "package.edition", line_no)?;
                    pkg_edition = Some(s);
                }
                "entry" => {
                    if pkg_entry.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.entry"));
                    }
                    let s = expect_non_empty_string(value, "package.entry", line_no)?;
                    pkg_entry = Some(s);
                }
                "description" => {
                    if pkg_description.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate package.description",
                        ));
                    }
                    let s = expect_string(value, "package.description", line_no)?;
                    pkg_description = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [package]"),
                    ));
                }
            },
            ActiveSection::Workspace => match key.as_str() {
                "members" => {
                    if ws_members.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.members"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.members", line_no)?;
                    ws_members = Some(arr);
                }
                "exclude" => {
                    if ws_exclude.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.exclude"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.exclude", line_no)?;
                    ws_exclude = Some(arr);
                }
                "resolver" => {
                    if ws_resolver.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate workspace.resolver",
                        ));
                    }
                    let s = expect_non_empty_string(value, "workspace.resolver", line_no)?;
                    ws_resolver = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [workspace]"),
                    ));
                }
            },
            ActiveSection::Dependencies => {
                if dependencies.contains_key(&key) || dep_subtable_fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{key}'"),
                    ));
                }
                let spec = build_dependency_spec(&key, value, line_no)?;
                dependencies.insert(key, spec);
            }
            ActiveSection::DependencyTable(dep_name) => {
                let (_, fields) = dep_subtable_fields
                    .get_mut(dep_name)
                    .ok_or_else(|| ManifestError::parse(line_no, "internal subtable error"))?;
                if fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate key '{key}' in [dependencies.{dep_name}]"),
                    ));
                }
                fields.insert(key, value);
            }
            ActiveSection::LimitsCoreM0 => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.core_m0", &key, line_no)?;
                match key.as_str() {
                    "max_step_stack_bytes" => {
                        limits.core_m0.max_step_stack_bytes = Some(expect_usize(
                            value,
                            "limits.core_m0.max_step_stack_bytes",
                            line_no,
                        )?);
                    }
                    "max_step_fuel" => {
                        limits.core_m0.max_step_fuel =
                            expect_u64(value, "limits.core_m0.max_step_fuel", line_no)?;
                    }
                    "max_scratch_bytes" => {
                        limits.core_m0.max_scratch_bytes =
                            expect_usize(value, "limits.core_m0.max_scratch_bytes", line_no)?;
                    }
                    "max_call_depth" => {
                        limits.core_m0.max_call_depth =
                            expect_usize(value, "limits.core_m0.max_call_depth", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.core_m0]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsTarget(target_name) => {
                let section_label = format!("limits.targets.{target_name}");
                ensure_unique_limit_key(&mut seen_limit_keys, &section_label, &key, line_no)?;
                let target = limits.targets.entry(target_name.clone()).or_default();
                match key.as_str() {
                    "ptr_bytes" => {
                        target.ptr_bytes =
                            expect_u8(value, &format!("{section_label}.ptr_bytes"), line_no)?;
                    }
                    "thread_stack_bytes" => {
                        target.thread_stack_bytes = expect_usize(
                            value,
                            &format!("{section_label}.thread_stack_bytes"),
                            line_no,
                        )?;
                    }
                    "max_step_stack_bytes" => {
                        target.max_step_stack_bytes = Some(expect_usize(
                            value,
                            &format!("{section_label}.max_step_stack_bytes"),
                            line_no,
                        )?);
                    }
                    "max_heap_bytes" => {
                        target.max_heap_bytes = Some(expect_usize(
                            value,
                            &format!("{section_label}.max_heap_bytes"),
                            line_no,
                        )?);
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [{section_label}]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsCodec => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.codec", &key, line_no)?;
                match key.as_str() {
                    "zone_a_max_depth" => {
                        limits.codec.zone_a_max_depth =
                            expect_u32(value, "limits.codec.zone_a_max_depth", line_no)?;
                    }
                    "zone_c_max_depth" => {
                        limits.codec.zone_c_max_depth =
                            expect_u32(value, "limits.codec.zone_c_max_depth", line_no)?;
                    }
                    "max_payload_bytes" => {
                        limits.codec.max_payload_bytes =
                            expect_usize(value, "limits.codec.max_payload_bytes", line_no)?;
                    }
                    "max_collection_len" => {
                        limits.codec.max_collection_len =
                            expect_usize(value, "limits.codec.max_collection_len", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.codec]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsWire => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.wire", &key, line_no)?;
                match key.as_str() {
                    "max_frame_bytes" => {
                        limits.wire.max_frame_bytes =
                            expect_usize(value, "limits.wire.max_frame_bytes", line_no)?;
                    }
                    "max_gfc1_steps" => {
                        limits.wire.max_gfc1_steps =
                            expect_usize(value, "limits.wire.max_gfc1_steps", line_no)?;
                    }
                    "max_gfi1_symbols" => {
                        limits.wire.max_gfi1_symbols =
                            expect_usize(value, "limits.wire.max_gfi1_symbols", line_no)?;
                    }
                    "max_header_bytes" => {
                        limits.wire.max_header_bytes =
                            expect_usize(value, "limits.wire.max_header_bytes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.wire]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsSmt => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.smt", &key, line_no)?;
                match key.as_str() {
                    "timeout_ms" => {
                        limits.smt.timeout_ms =
                            expect_u64(value, "limits.smt.timeout_ms", line_no)?;
                    }
                    "rlimit" => {
                        limits.smt.rlimit = expect_u64(value, "limits.smt.rlimit", line_no)?;
                    }
                    "max_vc_obligations" => {
                        limits.smt.max_vc_obligations =
                            expect_usize(value, "limits.smt.max_vc_obligations", line_no)?;
                    }
                    "max_parallel_workers" => {
                        limits.smt.max_parallel_workers =
                            expect_usize(value, "limits.smt.max_parallel_workers", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.smt]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsCompiler => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.compiler", &key, line_no)?;
                match key.as_str() {
                    "max_diagnostics" => {
                        limits.compiler.max_diagnostics =
                            expect_usize(value, "limits.compiler.max_diagnostics", line_no)?;
                    }
                    "max_type_unify_depth" => {
                        limits.compiler.max_type_unify_depth =
                            expect_usize(value, "limits.compiler.max_type_unify_depth", line_no)?;
                    }
                    "max_mono_instantiations" => {
                        limits.compiler.max_mono_instantiations = expect_usize(
                            value,
                            "limits.compiler.max_mono_instantiations",
                            line_no,
                        )?;
                    }
                    "max_inline_cost" => {
                        limits.compiler.max_inline_cost =
                            expect_usize(value, "limits.compiler.max_inline_cost", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.compiler]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsLsp => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.lsp", &key, line_no)?;
                match key.as_str() {
                    "debounce_ms" => {
                        limits.lsp.debounce_ms =
                            expect_u64(value, "limits.lsp.debounce_ms", line_no)?;
                    }
                    "max_completion_items" => {
                        limits.lsp.max_completion_items =
                            expect_usize(value, "limits.lsp.max_completion_items", line_no)?;
                    }
                    "max_hover_bytes" => {
                        limits.lsp.max_hover_bytes =
                            expect_usize(value, "limits.lsp.max_hover_bytes", line_no)?;
                    }
                    "max_open_documents" => {
                        limits.lsp.max_open_documents =
                            expect_usize(value, "limits.lsp.max_open_documents", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.lsp]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsVm => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.vm", &key, line_no)?;
                match key.as_str() {
                    "max_instructions" => {
                        limits.vm.max_instructions =
                            expect_u64(value, "limits.vm.max_instructions", line_no)?;
                    }
                    "max_call_frames" => {
                        limits.vm.max_call_frames =
                            expect_usize(value, "limits.vm.max_call_frames", line_no)?;
                    }
                    "max_heap_objects" => {
                        limits.vm.max_heap_objects =
                            expect_usize(value, "limits.vm.max_heap_objects", line_no)?;
                    }
                    "max_bytecode_bytes" => {
                        limits.vm.max_bytecode_bytes =
                            expect_usize(value, "limits.vm.max_bytecode_bytes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.vm]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsRuntime => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.runtime", &key, line_no)?;
                match key.as_str() {
                    "max_cps_recursion_depth" => {
                        limits.runtime.max_cps_recursion_depth = expect_u32(
                            value,
                            "limits.runtime.max_cps_recursion_depth",
                            line_no,
                        )?;
                    }
                    "inbox_retention_secs" => {
                        limits.runtime.inbox_retention_secs =
                            expect_u64(value, "limits.runtime.inbox_retention_secs", line_no)?;
                    }
                    "broker_topic_retention_secs" => {
                        limits.runtime.broker_topic_retention_secs = expect_u64(
                            value,
                            "limits.runtime.broker_topic_retention_secs",
                            line_no,
                        )?;
                    }
                    "max_inflight_effects" => {
                        limits.runtime.max_inflight_effects =
                            expect_usize(value, "limits.runtime.max_inflight_effects", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.runtime]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsOps => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.ops", &key, line_no)?;
                match key.as_str() {
                    "k8s_termination_grace_secs" => {
                        limits.ops.k8s_termination_grace_secs = expect_u64(
                            value,
                            "limits.ops.k8s_termination_grace_secs",
                            line_no,
                        )?;
                    }
                    "k8s_pre_stop_secs" => {
                        limits.ops.k8s_pre_stop_secs =
                            expect_u64(value, "limits.ops.k8s_pre_stop_secs", line_no)?;
                    }
                    "shutdown_grace_ms" => {
                        limits.ops.shutdown_grace_ms =
                            expect_u64(value, "limits.ops.shutdown_grace_ms", line_no)?;
                    }
                    "k8s_safety_buffer_secs" => {
                        limits.ops.k8s_safety_buffer_secs =
                            expect_u64(value, "limits.ops.k8s_safety_buffer_secs", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.ops]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsResilience => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.resilience", &key, line_no)?;
                match key.as_str() {
                    "cb_failure_threshold_bps" => {
                        limits.resilience.cb_failure_threshold_bps = expect_u32(
                            value,
                            "limits.resilience.cb_failure_threshold_bps",
                            line_no,
                        )?;
                    }
                    "retry_backoff_base_ms" => {
                        limits.resilience.retry_backoff_base_ms = expect_u64(
                            value,
                            "limits.resilience.retry_backoff_base_ms",
                            line_no,
                        )?;
                    }
                    "retry_backoff_max_ms" => {
                        limits.resilience.retry_backoff_max_ms = expect_u64(
                            value,
                            "limits.resilience.retry_backoff_max_ms",
                            line_no,
                        )?;
                    }
                    "cb_half_open_max_probes" => {
                        limits.resilience.cb_half_open_max_probes = expect_u32(
                            value,
                            "limits.resilience.cb_half_open_max_probes",
                            line_no,
                        )?;
                    }
                    "cb_half_open_success_threshold" => {
                        limits.resilience.cb_half_open_success_threshold = expect_u32(
                            value,
                            "limits.resilience.cb_half_open_success_threshold",
                            line_no,
                        )?;
                    }
                    "codel_target_sojourn_ms" => {
                        limits.resilience.codel_target_sojourn_ms = expect_u64(
                            value,
                            "limits.resilience.codel_target_sojourn_ms",
                            line_no,
                        )?;
                    }
                    "codel_interval_ms" => {
                        limits.resilience.codel_interval_ms =
                            expect_u64(value, "limits.resilience.codel_interval_ms", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.resilience]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsObserve => {
                ensure_unique_limit_key(&mut seen_limit_keys, "limits.observe", &key, line_no)?;
                match key.as_str() {
                    "ring_cap" => {
                        limits.observe.ring_cap =
                            expect_usize(value, "limits.observe.ring_cap", line_no)?;
                    }
                    "default_series_per_metric" => {
                        limits.observe.default_series_per_metric = expect_usize(
                            value,
                            "limits.observe.default_series_per_metric",
                            line_no,
                        )?;
                    }
                    "max_series_per_metric" => {
                        limits.observe.max_series_per_metric =
                            expect_usize(value, "limits.observe.max_series_per_metric", line_no)?;
                    }
                    "max_span_attributes" => {
                        limits.observe.max_span_attributes =
                            expect_usize(value, "limits.observe.max_span_attributes", line_no)?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.observe]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsRust0Mechanization => {
                ensure_unique_limit_key(
                    &mut seen_limit_keys,
                    "limits.rust0_mechanization",
                    &key,
                    line_no,
                )?;
                match key.as_str() {
                    "enum_map_max_inline_bytes" => {
                        limits.rust0_mechanization.enum_map_max_inline_bytes = expect_usize(
                            value,
                            "limits.rust0_mechanization.enum_map_max_inline_bytes",
                            line_no,
                        )?;
                    }
                    "bitset_max_bits" => {
                        limits.rust0_mechanization.bitset_max_bits = expect_usize(
                            value,
                            "limits.rust0_mechanization.bitset_max_bits",
                            line_no,
                        )?;
                    }
                    "inline_vec_max_bytes" => {
                        limits.rust0_mechanization.inline_vec_max_bytes = expect_usize(
                            value,
                            "limits.rust0_mechanization.inline_vec_max_bytes",
                            line_no,
                        )?;
                    }
                    "cow_min_read_paths" => {
                        limits.rust0_mechanization.cow_min_read_paths = expect_usize(
                            value,
                            "limits.rust0_mechanization.cow_min_read_paths",
                            line_no,
                        )?;
                    }
                    "allow_private_const_fn_auto" => {
                        limits.rust0_mechanization.allow_private_const_fn_auto = expect_bool(
                            value,
                            "limits.rust0_mechanization.allow_private_const_fn_auto",
                            line_no,
                        )?;
                    }
                    "forbid_pub_const_fn_auto" => {
                        limits.rust0_mechanization.forbid_pub_const_fn_auto = expect_bool(
                            value,
                            "limits.rust0_mechanization.forbid_pub_const_fn_auto",
                            line_no,
                        )?;
                    }
                    "require_explicit_callsite_try" => {
                        limits.rust0_mechanization.require_explicit_callsite_try = expect_bool(
                            value,
                            "limits.rust0_mechanization.require_explicit_callsite_try",
                            line_no,
                        )?;
                    }
                    "forbid_silent_aos_to_soa" => {
                        limits.rust0_mechanization.forbid_silent_aos_to_soa = expect_bool(
                            value,
                            "limits.rust0_mechanization.forbid_silent_aos_to_soa",
                            line_no,
                        )?;
                    }
                    "forbid_blind_cacheline_align" => {
                        limits.rust0_mechanization.forbid_blind_cacheline_align = expect_bool(
                            value,
                            "limits.rust0_mechanization.forbid_blind_cacheline_align",
                            line_no,
                        )?;
                    }
                    "forbid_silent_simd_chunk_rewrite" => {
                        limits.rust0_mechanization.forbid_silent_simd_chunk_rewrite = expect_bool(
                            value,
                            "limits.rust0_mechanization.forbid_silent_simd_chunk_rewrite",
                            line_no,
                        )?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.rust0_mechanization]"),
                        ));
                    }
                }
            }
            ActiveSection::LimitsRust0Architecture => {
                ensure_unique_limit_key(
                    &mut seen_limit_keys,
                    "limits.rust0_architecture",
                    &key,
                    line_no,
                )?;
                match key.as_str() {
                    "typestate_max_states" => {
                        limits.rust0_architecture.typestate_max_states = expect_usize(
                            value,
                            "limits.rust0_architecture.typestate_max_states",
                            line_no,
                        )?;
                    }
                    "monomorph_max_port_combos" => {
                        limits.rust0_architecture.monomorph_max_port_combos = expect_usize(
                            value,
                            "limits.rust0_architecture.monomorph_max_port_combos",
                            line_no,
                        )?;
                    }
                    "monomorph_max_code_bytes" => {
                        limits.rust0_architecture.monomorph_max_code_bytes = expect_usize(
                            value,
                            "limits.rust0_architecture.monomorph_max_code_bytes",
                            line_no,
                        )?;
                    }
                    "auto_upgrade_workspace_on_io_ports" => {
                        limits.rust0_architecture.auto_upgrade_workspace_on_io_ports = expect_bool(
                            value,
                            "limits.rust0_architecture.auto_upgrade_workspace_on_io_ports",
                            line_no,
                        )?;
                    }
                    "auto_privatize_invariant_fields" => {
                        limits.rust0_architecture.auto_privatize_invariant_fields = expect_bool(
                            value,
                            "limits.rust0_architecture.auto_privatize_invariant_fields",
                            line_no,
                        )?;
                    }
                    "forbid_box_dyn_in_core" => {
                        limits.rust0_architecture.forbid_box_dyn_in_core = expect_bool(
                            value,
                            "limits.rust0_architecture.forbid_box_dyn_in_core",
                            line_no,
                        )?;
                    }
                    "forbid_silent_macro_architecture_guess" => {
                        limits
                            .rust0_architecture
                            .forbid_silent_macro_architecture_guess = expect_bool(
                            value,
                            "limits.rust0_architecture.forbid_silent_macro_architecture_guess",
                            line_no,
                        )?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in [limits.rust0_architecture]"),
                        ));
                    }
                }
            }
        }
    }

    for (dep_name, (sub_line, fields)) in dep_subtable_fields {
        let spec = build_dependency_spec(&dep_name, TomlValue::InlineTable(fields), sub_line)?;
        dependencies.insert(dep_name, spec);
    }

    let package = if seen_package_section {
        let name = pkg_name.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'name'")
        })?;
        let version = pkg_version.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'version'")
        })?;
        Some(PackageMeta {
            name,
            version,
            edition: pkg_edition.unwrap_or_else(|| "1.0".to_string()),
            entry: pkg_entry,
            description: pkg_description,
        })
    } else {
        None
    };

    let workspace = if seen_workspace_section {
        Some(WorkspaceConfig {
            members: ws_members.unwrap_or_default(),
            exclude: ws_exclude.unwrap_or_default(),
            resolver: ws_resolver,
        })
    } else {
        None
    };

    if package.is_none() && workspace.is_none() {
        return Err(ManifestError::parse_global(
            "manifest must declare at least a [package] or [workspace] section",
        ));
    }

    Ok(GiftManifest {
        package,
        workspace,
        dependencies,
        limits,
    })
}
