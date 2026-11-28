//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_2K: usize = 2_048;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::helpers::{escape_json_str, map_gift_ty_to_wit, to_wit_ident, unique_name};
use super::{
    ExtractedModel, MAX_PTR4_STACK_BYTES, PTR4_BYTES, ParsedDesign, WasiCapabilitySpec,
    ZERO_WASI_MAX_CAPABILITIES,
};

// ============================================================================
// 1. WebAssembly Component Model WIT Emitter (`wasm32-wasip2`)
// ============================================================================

pub(super) fn emit_wasm_wit(
    project_name: &str,
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
    capabilities: &[WasiCapabilitySpec; 5],
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let pkg_kebab = to_wit_ident(project_name, "gift-app");
    let world_name = format!("{pkg_kebab}-edge");
    let mut out = String::with_capacity(BUF_CAP_2K);

    let _ = writeln!(
        out,
        "// Auto-emitted by gift-v1-frontend (wasm32-wasip2 Component Model WIT)"
    );
    let _ = writeln!(
        out,
        "// Project: {project_name} | Schema-FP: 0x{schema_fp:016x} | PTR=4 Stack: {ptr4_stack_bytes}/{MAX_PTR4_STACK_BYTES} bytes"
    );
    let _ = writeln!(out, "package gift:{pkg_kebab}@1.0.0;");
    let _ = writeln!(out);

    // Interface 1: `types`
    let _ = writeln!(out, "interface types {{");
    let _ = writeln!(out, "    record step-ctx {{");
    let _ = writeln!(out, "        logical-mono-ns: u64,");
    let _ = writeln!(out, "        wall-clock-sec: u64,");
    let _ = writeln!(out, "        sequence-no: u64,");
    let _ = writeln!(out, "        schema-fp: u64,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    record core-error {{");
    let _ = writeln!(out, "        code: string,");
    let _ = writeln!(out, "        detail: string,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    enum step-status {{");
    let _ = writeln!(out, "        accepted,");
    let _ = writeln!(out, "        rejected,");
    let _ = writeln!(out, "        faulted,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // User-declared records (deduplicated by WIT kebab name).
    let mut emitted_record_names: BTreeSet<String> = BTreeSet::new();
    emitted_record_names.insert("step-ctx".to_owned());
    emitted_record_names.insert("core-error".to_owned());
    emitted_record_names.insert("step-status".to_owned());
    emitted_record_names.insert("state-snapshot".to_owned());
    emitted_record_names.insert("command".to_owned());
    emitted_record_names.insert("step-outcome".to_owned());

    for rec in &model.records {
        let rec_kebab = to_wit_ident(&rec.name, "record-item");
        if !emitted_record_names.insert(rec_kebab.clone()) {
            continue;
        }
        let _ = writeln!(out, "    record {rec_kebab} {{");
        let mut seen_fields = BTreeSet::new();
        for (idx, field) in rec.fields.iter().enumerate() {
            let fallback = format!("field-{idx}");
            let fkebab = unique_name(&to_wit_ident(&field.name, &fallback), '-', &mut seen_fields);
            let wty = map_gift_ty_to_wit(&field.ty);
            let _ = writeln!(out, "        {fkebab}: {wty},");
        }
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
    }

    // `state-snapshot` derived from primary design.
    let _ = writeln!(out, "    record state-snapshot {{");
    let mut seen_state_fields = BTreeSet::new();
    for (idx, st) in primary_design.states.iter().enumerate() {
        let fallback = format!("state-{idx}");
        let skebab = unique_name(
            &to_wit_ident(&st.name, &fallback),
            '-',
            &mut seen_state_fields,
        );
        let wty = map_gift_ty_to_wit(&st.ty);
        let _ = writeln!(out, "        {skebab}: {wty},");
    }
    if seen_state_fields.insert("step-count".to_owned()) {
        let _ = writeln!(out, "        step-count: u64,");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `command` variant derived from primary design transitions.
    let _ = writeln!(out, "    variant command {{");
    let mut seen_cmds = BTreeSet::new();
    for (idx, tr) in primary_design.transitions.iter().enumerate() {
        let fallback = format!("cmd-{idx}");
        let ckebab = unique_name(&to_wit_ident(&tr.cmd_name, &fallback), '-', &mut seen_cmds);
        match &tr.param_ty {
            Some(pty) => {
                let wty = map_gift_ty_to_wit(pty);
                let _ = writeln!(out, "        {ckebab}({wty}),");
            }
            None => {
                let _ = writeln!(out, "        {ckebab},");
            }
        }
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    let _ = writeln!(out, "    record step-outcome {{");
    let _ = writeln!(out, "        status: step-status,");
    let _ = writeln!(out, "        state: state-snapshot,");
    let _ = writeln!(out, "        emitted-count: u32,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Interface 2: `core-engine`
    let _ = writeln!(out, "interface core-engine {{");
    let _ = writeln!(
        out,
        "    use types.{{step-ctx, core-error, state-snapshot, command, step-outcome}};"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    schema-fingerprint: func() -> u64;");
    let _ = writeln!(out, "    initial-state: func() -> state-snapshot;");
    let _ = writeln!(
        out,
        "    step: func(state: state-snapshot, cmd: command, ctx: step-ctx) -> result<step-outcome, core-error>;"
    );

    let mut emitted_fns = BTreeSet::new();
    emitted_fns.insert("schema-fingerprint".to_owned());
    emitted_fns.insert("initial-state".to_owned());
    emitted_fns.insert("step".to_owned());

    for func in &model.functions {
        if !func.is_pub {
            continue;
        }
        let fn_kebab = to_wit_ident(&func.name, "op");
        if !emitted_fns.insert(fn_kebab.clone()) {
            continue;
        }
        let mut seen_params = BTreeSet::new();
        let params_rendered: Vec<String> = func
            .params
            .iter()
            .enumerate()
            .map(|(idx, (pn, pt))| {
                let fallback = format!("arg-{idx}");
                let pk = unique_name(&to_wit_ident(pn, &fallback), '-', &mut seen_params);
                let wt = map_gift_ty_to_wit(pt);
                format!("{pk}: {wt}")
            })
            .collect();
        let ret_rendered = func
            .ret_ty
            .as_deref()
            .map(map_gift_ty_to_wit)
            .unwrap_or_else(|| "s64".to_owned());
        let _ = writeln!(
            out,
            "    {fn_kebab}: func({}) -> result<{ret_rendered}, core-error>;",
            params_rendered.join(", ")
        );
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // World: `<project>-edge` with Zero-WASI 5-cap imports/exports.
    let _ = writeln!(out, "world {world_name} {{");
    for cap in capabilities {
        if cap.enabled && cap.mode == "import" {
            let _ = writeln!(out, "    import {};", cap.wasi_interface);
        }
    }
    let _ = writeln!(out, "    export types;");
    let _ = writeln!(out, "    export core-engine;");
    for cap in capabilities {
        if cap.enabled && cap.mode == "export" {
            let _ = writeln!(out, "    export {};", cap.wasi_interface);
        }
    }
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// 2. Zero-WASI 5-Cap Policy JSON Emitter (Pure `std`, Zero `serde_json`)
// ============================================================================

pub(super) fn emit_wasm_policy_json(
    project_name: &str,
    capabilities: &[WasiCapabilitySpec; 5],
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let pkg_kebab = to_wit_ident(project_name, "gift-app");
    let wit_package = format!("gift:{pkg_kebab}@1.0.0");
    let world_name = format!("{pkg_kebab}-edge");
    let enabled_count = capabilities.iter().filter(|c| c.enabled).count();

    let denied_ambient: [&str; 9] = [
        "wasi:filesystem/types@0.2.0",
        "wasi:filesystem/preopens@0.2.0",
        "wasi:sockets/tcp@0.2.0",
        "wasi:sockets/udp@0.2.0",
        "wasi:cli/environment@0.2.0",
        "wasi:cli/stdin@0.2.0",
        "wasi:cli/stdout@0.2.0",
        "wasi:cli/stderr@0.2.0",
        "wasi:random/insecure@0.2.0",
    ];

    let mut out = String::with_capacity(BUF_CAP_2K);
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"schema_version\": \"gift.wasm.policy.v1\",");
    let _ = writeln!(out, "  \"target\": \"wasm32-wasip2\",");
    let _ = writeln!(out, "  \"project\": \"{}\",", escape_json_str(project_name));
    let _ = writeln!(
        out,
        "  \"wit_package\": \"{}\",",
        escape_json_str(&wit_package)
    );
    let _ = writeln!(
        out,
        "  \"wit_world\": \"{}\",",
        escape_json_str(&world_name)
    );
    let _ = writeln!(out, "  \"schema_fingerprint\": \"0x{schema_fp:016x}\",");
    let _ = writeln!(out, "  \"zero_wasi_default_deny\": true,");
    let _ = writeln!(out, "  \"max_capabilities\": {ZERO_WASI_MAX_CAPABILITIES},");
    let _ = writeln!(out, "  \"enabled_capability_count\": {enabled_count},");
    let _ = writeln!(out, "  \"allowed_capabilities\": [");
    for (idx, cap) in capabilities.iter().enumerate() {
        let comma = if idx + 1 < capabilities.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"id\": \"{}\",", escape_json_str(cap.id));
        let _ = writeln!(
            out,
            "      \"wasi_interface\": \"{}\",",
            escape_json_str(cap.wasi_interface)
        );
        let _ = writeln!(out, "      \"mode\": \"{}\",", escape_json_str(cap.mode));
        let _ = writeln!(out, "      \"enabled\": {},", cap.enabled);
        let _ = writeln!(out, "      \"reason\": \"{}\"", escape_json_str(cap.reason));
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ],");

    let _ = writeln!(out, "  \"denied_ambient_wasi\": [");
    for (idx, denied) in denied_ambient.iter().enumerate() {
        let comma = if idx + 1 < denied_ambient.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(out, "    \"{}\"{comma}", escape_json_str(denied));
    }
    let _ = writeln!(out, "  ],");

    let _ = writeln!(out, "  \"memory_and_stack\": {{");
    let _ = writeln!(out, "    \"ptr_bytes\": {PTR4_BYTES},");
    let _ = writeln!(out, "    \"ptr4_stack_bytes\": {ptr4_stack_bytes},");
    let _ = writeln!(out, "    \"max_stack_bytes\": {MAX_PTR4_STACK_BYTES},");
    let _ = writeln!(out, "    \"zero_alloc_core\": true,");
    let _ = writeln!(out, "    \"linear_memory_max_pages\": 16");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");

    out
}
