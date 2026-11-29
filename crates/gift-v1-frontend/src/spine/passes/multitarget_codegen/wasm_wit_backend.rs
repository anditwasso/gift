//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_2K: usize = 2_048;
const BUF_CAP_4K: usize = 4_096;
use super::*;
use crate::Type;
use std::collections::BTreeMap;
use std::fmt::Write as _;

// ============================================================================
// 2. Wasm Component Model WIT + `wasm32-wasip2` Host Bridge Glue Backend
// ============================================================================

/// Emits a standard WebAssembly Component Model `.wit` interface definition and
/// `wasm32-wasip2` host bridge glue in Rust 2024 from a P-1 [`Program`].
#[must_use]
pub fn emit_p1_wasm_wit_component(module_name: &str, program: &Program) -> P1WasmWitArtifact {
    let clean_module = sanitize_module_name(module_name);
    let pkg_kebab = to_wit_kebab(&clean_module, "gift-module");
    let wit_package = format!("gift:{pkg_kebab}@1.0.0");
    let wit_world = format!("{pkg_kebab}-component");
    let schema_fp = compute_program_fingerprint(&clean_module, program);

    let known_types = collect_wit_known_types(program);
    let mut imported_ports: Vec<String> = Vec::new();
    let mut wit = String::with_capacity(BUF_CAP_4K);

    let _ = writeln!(
        wit,
        "// Auto-emitted P-1 Stage 6 WebAssembly Component Model WIT (`wasm32-wasip2`)"
    );
    let _ = writeln!(
        wit,
        "// Module: {clean_module} | Schema-FP: 0x{schema_fp:016x}"
    );
    let _ = writeln!(wit, "package {wit_package};");
    let _ = writeln!(wit);

    // Interface: `types`
    let _ = writeln!(wit, "interface types {{");
    let _ = writeln!(wit, "    record step-ctx {{");
    let _ = writeln!(wit, "        logical-mono-ns: u64,");
    let _ = writeln!(wit, "        wall-clock-sec: u64,");
    let _ = writeln!(wit, "        sequence-no: u64,");
    let _ = writeln!(wit, "        schema-fp: u64,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    record core-error {{");
    let _ = writeln!(wit, "        code: string,");
    let _ = writeln!(wit, "        detail: string,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    enum step-status {{");
    let _ = writeln!(wit, "        accepted,");
    let _ = writeln!(wit, "        rejected,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);

    let mut emitted_wit_types: BTreeSet<String> = BTreeSet::new();
    emitted_wit_types.insert("step-ctx".to_owned());
    emitted_wit_types.insert("core-error".to_owned());
    emitted_wit_types.insert("step-status".to_owned());

    // Enums
    for en in &program.enums {
        let ekebab = unique_ident(
            &to_wit_kebab(&en.name, "enum-type"),
            '-',
            &mut emitted_wit_types,
        );
        let _ = writeln!(wit, "    enum {ekebab} {{");
        let mut seen_vars = BTreeSet::new();
        if en.variants.is_empty() {
            let _ = writeln!(wit, "        default-variant,");
        } else {
            for (idx, var) in en.variants.iter().enumerate() {
                let vkebab = unique_ident(
                    &to_wit_kebab(var, &format!("variant-{idx}")),
                    '-',
                    &mut seen_vars,
                );
                let _ = writeln!(wit, "        {vkebab},");
            }
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    // Records
    for rec in &program.records {
        let rkebab = unique_ident(
            &to_wit_kebab(&rec.name, "record-type"),
            '-',
            &mut emitted_wit_types,
        );
        let _ = writeln!(wit, "    record {rkebab} {{");
        let mut seen_fields = BTreeSet::new();
        for (idx, f) in rec.fields.iter().enumerate() {
            let fkebab = unique_ident(
                &to_wit_kebab(&f.name, &format!("field-{idx}")),
                '-',
                &mut seen_fields,
            );
            let wty = map_type_to_wit(&f.ty, &known_types);
            let _ = writeln!(wit, "        {fkebab}: {wty},");
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    // Design state snapshots and commands
    for design in &program.designs {
        let dkebab = to_wit_kebab(&design.name, "design");
        let state_kebab = unique_ident(&format!("{dkebab}-state"), '-', &mut emitted_wit_types);
        let _ = writeln!(wit, "    record {state_kebab} {{");
        let mut seen_sf = BTreeSet::new();
        for (idx, st) in design.states.iter().enumerate() {
            let sk = unique_ident(
                &to_wit_kebab(&st.name, &format!("state-{idx}")),
                '-',
                &mut seen_sf,
            );
            let wty = map_type_to_wit(&st.ty, &known_types);
            let _ = writeln!(wit, "        {sk}: {wty},");
        }
        if seen_sf.insert("step-count".to_owned()) {
            let _ = writeln!(wit, "        step-count: u64,");
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);

        let cmd_kebab = unique_ident(&format!("{dkebab}-command"), '-', &mut emitted_wit_types);
        let _ = writeln!(wit, "    variant {cmd_kebab} {{");
        let mut seen_cmd = BTreeSet::new();
        if design.transitions.is_empty() {
            let _ = writeln!(wit, "        tick,");
        } else {
            for (idx, tr) in design.transitions.iter().enumerate() {
                let ck = unique_ident(
                    &to_wit_kebab(&tr.cmd_name, &format!("cmd-{idx}")),
                    '-',
                    &mut seen_cmd,
                );
                let pty = map_type_to_wit(&tr.param_ty, &known_types);
                let _ = writeln!(wit, "        {ck}({pty}),");
            }
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    let _ = writeln!(wit, "}}");
    let _ = writeln!(wit);

    // Port interfaces (from P-1 `effect`/`port` declarations)
    let mut seen_ports = BTreeSet::new();
    for eff in &program.effects {
        let pkebab = unique_ident(
            &format!("port-{}", to_wit_kebab(&eff.name, "port")),
            '-',
            &mut seen_ports,
        );
        imported_ports.push(pkebab.clone());
        let _ = writeln!(wit, "interface {pkebab} {{");
        let _ = writeln!(wit, "    use types.{{core-error}};");
        let mut seen_ops = BTreeSet::new();
        if eff.ops.is_empty() {
            let _ = writeln!(wit, "    ping: func() -> result<bool, core-error>;");
        } else {
            for (idx, op) in eff.ops.iter().enumerate() {
                let okebab = unique_ident(
                    &to_wit_kebab(&op.name, &format!("op-{idx}")),
                    '-',
                    &mut seen_ops,
                );
                let mut seen_p = BTreeSet::new();
                let params: Vec<String> = op
                    .params
                    .iter()
                    .enumerate()
                    .map(|(pi, p)| {
                        let pk = unique_ident(
                            &to_wit_kebab(&p.name, &format!("arg-{pi}")),
                            '-',
                            &mut seen_p,
                        );
                        let wt = map_type_to_wit(&p.ty, &known_types);
                        format!("{pk}: {wt}")
                    })
                    .collect();
                let ret = map_type_to_wit(&op.ret_ty, &known_types);
                let _ = writeln!(
                    wit,
                    "    {okebab}: func({}) -> result<{ret}, core-error>;",
                    params.join(", ")
                );
            }
        }
        let _ = writeln!(wit, "}}");
        let _ = writeln!(wit);
    }

    // Exported `service` interface
    let _ = writeln!(wit, "interface service {{");
    let mut use_list = vec!["step-ctx".to_owned(), "core-error".to_owned()];
    for name in &emitted_wit_types {
        if name != "step-ctx" && name != "core-error" && name != "step-status" {
            use_list.push(name.clone());
        }
    }
    let _ = writeln!(wit, "    use types.{{{}}};", use_list.join(", "));
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    schema-fingerprint: func() -> u64;");

    let mut emitted_service_fns = BTreeSet::new();
    emitted_service_fns.insert("schema-fingerprint".to_owned());

    for design in &program.designs {
        let dkebab = to_wit_kebab(&design.name, "design");
        let init_fn = unique_ident(
            &format!("{dkebab}-initial-state"),
            '-',
            &mut emitted_service_fns,
        );
        let step_fn = unique_ident(&format!("{dkebab}-step"), '-', &mut emitted_service_fns);
        let _ = writeln!(wit, "    {init_fn}: func() -> {dkebab}-state;");
        let _ = writeln!(
            wit,
            "    {step_fn}: func(state: {dkebab}-state, cmd: {dkebab}-command, ctx: step-ctx) -> result<{dkebab}-state, core-error>;"
        );
    }

    for func in &program.functions {
        let fkebab = unique_ident(
            &to_wit_kebab(&func.name, "op"),
            '-',
            &mut emitted_service_fns,
        );
        let mut seen_p = BTreeSet::new();
        let params: Vec<String> = func
            .params
            .iter()
            .enumerate()
            .map(|(pi, p)| {
                let pk = unique_ident(
                    &to_wit_kebab(&p.name, &format!("arg-{pi}")),
                    '-',
                    &mut seen_p,
                );
                let wt = map_type_to_wit(&p.ty, &known_types);
                format!("{pk}: {wt}")
            })
            .collect();
        let ret = map_type_to_wit(&func.ret_ty, &known_types);
        let _ = writeln!(
            wit,
            "    {fkebab}: func({}) -> result<{ret}, core-error>;",
            params.join(", ")
        );
    }
    let _ = writeln!(wit, "}}");
    let _ = writeln!(wit);

    // Component world
    let _ = writeln!(wit, "world {wit_world} {{");
    for port in &imported_ports {
        let _ = writeln!(wit, "    import {port};");
    }
    let _ = writeln!(wit, "    export types;");
    let _ = writeln!(wit, "    export service;");
    let _ = writeln!(wit, "}}");

    let rust_host_glue =
        emit_wasip2_host_glue(&clean_module, &wit_package, &wit_world, schema_fp, program);

    P1WasmWitArtifact {
        module_name: clean_module,
        wit_package,
        wit_world,
        wit_source: wit,
        rust_host_glue,
        exported_interfaces: vec!["types".to_owned(), "service".to_owned()],
        imported_ports,
        schema_fingerprint: schema_fp,
    }
}

fn emit_wasip2_host_glue(
    module_name: &str,
    wit_package: &str,
    wit_world: &str,
    schema_fp: u64,
    program: &Program,
) -> String {
    let mut out = String::with_capacity(BUF_CAP_2K);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-emitted `wasm32-wasip2` Component Model host bridge glue for `{module_name}`."
    );
    let _ = writeln!(
        out,
        "//! WIT Package: `{wit_package}` | World: `{wit_world}`"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub const WIT_PACKAGE: &str = \"{wit_package}\";");
    let _ = writeln!(out, "pub const WIT_WORLD: &str = \"{wit_world}\";");
    let _ = writeln!(
        out,
        "pub const SCHEMA_FINGERPRINT: u64 = 0x{schema_fp:016x};"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct HostCoreError {{");
    let _ = writeln!(out, "    pub code: String,");
    let _ = writeln!(out, "    pub detail: String,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct HostStepCtx {{");
    let _ = writeln!(out, "    pub logical_mono_ns: u64,");
    let _ = writeln!(out, "    pub wall_clock_sec: u64,");
    let _ = writeln!(out, "    pub sequence_no: u64,");
    let _ = writeln!(out, "    pub schema_fp: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Typed host port traits for each P-1 effect/port.
    for eff in &program.effects {
        let trait_name = format!("{}HostPort", to_rust_pascal(&eff.name, "Effect"));
        let _ = writeln!(
            out,
            "/// Typed `wasm32-wasip2` host capability bridge for P-1 port `{}`.",
            eff.name
        );
        let _ = writeln!(out, "pub trait {trait_name} {{");
        if eff.ops.is_empty() {
            let _ = writeln!(
                out,
                "    fn ping(&mut self) -> Result<bool, HostCoreError>;"
            );
        } else {
            let mut seen_ops = BTreeSet::new();
            for (idx, op) in eff.ops.iter().enumerate() {
                let oname = unique_ident(
                    &to_rust_snake(&op.name, &format!("op_{idx}")),
                    '_',
                    &mut seen_ops,
                );
                let mut seen_p = BTreeSet::new();
                let params: Vec<String> = op
                    .params
                    .iter()
                    .enumerate()
                    .map(|(pi, p)| {
                        let pn = unique_ident(
                            &to_rust_snake(&p.name, &format!("arg_{pi}")),
                            '_',
                            &mut seen_p,
                        );
                        let pt = map_type_to_host_rust(&p.ty);
                        format!("{pn}: {pt}")
                    })
                    .collect();
                let ret = map_type_to_host_rust(&op.ret_ty);
                if params.is_empty() {
                    let _ = writeln!(
                        out,
                        "    fn {oname}(&mut self) -> Result<{ret}, HostCoreError>;"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "    fn {oname}(&mut self, {}) -> Result<{ret}, HostCoreError>;",
                        params.join(", ")
                    );
                }
            }
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Host bridge dispatcher struct (100% concrete, zero `todo!()` / `unimplemented!()`).
    let bridge_name = format!("{}WasmHostBridge", to_rust_pascal(module_name, "Gift"));
    let _ = writeln!(
        out,
        "/// Deterministic `wasm32-wasip2` host bridge verifying schema parity on every call."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {bridge_name} {{");
    let _ = writeln!(out, "    expected_schema_fp: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Default for {bridge_name} {{");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {bridge_name} {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(
        out,
        "        Self {{ expected_schema_fp: SCHEMA_FINGERPRINT }}"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn schema_fingerprint(&self) -> u64 {{");
    let _ = writeln!(out, "        self.expected_schema_fp");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn verify_ctx(&self, ctx: &HostStepCtx) -> Result<(), HostCoreError> {{"
    );
    let _ = writeln!(
        out,
        "        if ctx.schema_fp != self.expected_schema_fp {{"
    );
    let _ = writeln!(out, "            return Err(HostCoreError {{");
    let _ = writeln!(
        out,
        "                code: \"E-WASM-SCHEMA-DRIFT\".to_owned(),"
    );
    let _ = writeln!(
        out,
        "                detail: format!(\"expected 0x{{:016x}}, got 0x{{:016x}}\", self.expected_schema_fp, ctx.schema_fp),"
    );
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        Ok(())");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

fn collect_wit_known_types(program: &Program) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for en in &program.enums {
        map.insert(en.name.clone(), to_wit_kebab(&en.name, "enum-type"));
    }
    for rec in &program.records {
        map.insert(rec.name.clone(), to_wit_kebab(&rec.name, "record-type"));
    }
    map
}

fn map_type_to_wit(ty: &Type, known: &BTreeMap<String, String>) -> String {
    match ty {
        Type::Int => "s64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if let Some(kebab) = known.get(name) {
                return kebab.clone();
            }
            match name.as_str() {
                "Unit" | "()" => "bool".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "U8" | "u8" => "u8".to_owned(),
                "I8" | "i8" => "s8".to_owned(),
                "U16" | "u16" => "u16".to_owned(),
                "I16" | "i16" => "s16".to_owned(),
                "U32" | "u32" => "u32".to_owned(),
                "I32" | "i32" => "s32".to_owned(),
                "U64" | "u64" => "u64".to_owned(),
                "I64" | "i64" | "Int" | "Decimal" | "Duration" | "Timestamp" => "s64".to_owned(),
                "Str" | "String" | "Text" => "string".to_owned(),
                "Bytes" => "list<u8>".to_owned(),
                other => to_wit_kebab(other, "opaque-value"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => format!("option<{}>", map_type_to_wit(inner, known)),
            ("Vec", [inner]) => format!("list<{}>", map_type_to_wit(inner, known)),
            ("Result", [ok, err]) => format!(
                "result<{}, {}>",
                map_type_to_wit(ok, known),
                map_type_to_wit(err, known)
            ),
            ("Decimal", _) => "s64".to_owned(),
            _ => "string".to_owned(),
        },
        Type::Fn { .. } => "u64".to_owned(),
    }
}

fn map_type_to_host_rust(ty: &Type) -> String {
    match ty {
        Type::Int => "i64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" | "()" => "()".to_owned(),
            "Bool" | "bool" => "bool".to_owned(),
            "U8" | "u8" => "u8".to_owned(),
            "I8" | "i8" => "i8".to_owned(),
            "U16" | "u16" => "u16".to_owned(),
            "I16" | "i16" => "i16".to_owned(),
            "U32" | "u32" => "u32".to_owned(),
            "I32" | "i32" => "i32".to_owned(),
            "U64" | "u64" => "u64".to_owned(),
            "I64" | "i64" | "Int" | "Decimal" | "Duration" | "Timestamp" => "i64".to_owned(),
            "Str" | "String" | "Text" => "String".to_owned(),
            "Bytes" => "Vec<u8>".to_owned(),
            _ => "String".to_owned(),
        },
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => format!("Option<{}>", map_type_to_host_rust(inner)),
            ("Vec", [inner]) => format!("Vec<{}>", map_type_to_host_rust(inner)),
            _ => "String".to_owned(),
        },
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params.iter().map(map_type_to_host_rust).collect();
            format!(
                "fn({}) -> {}",
                rendered.join(", "),
                map_type_to_host_rust(ret)
            )
        }
    }
}
