//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_4K: usize = 4_096;
use super::*;
use crate::{EffectDecl, Type};
use std::fmt::Write as _;

// ============================================================================
// 3. Zero-Drift Polyglot Client SDK Backend (TypeScript, Python, Go)
// ============================================================================

/// Deterministically emits synchronized TypeScript (`.ts`), Python (`.py`), and
/// Go (`.go`) client SDKs with runtime validators/guards from P-1 `type`/`port`
/// declarations in [`Program`].
#[must_use]
pub fn emit_p1_polyglot_sdks(module_name: &str, program: &Program) -> P1PolyglotSdkBundle {
    let clean_module = sanitize_module_name(module_name);
    let schema_fp = compute_program_fingerprint(&clean_module, program);

    let known_enums: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let known_records: BTreeSet<String> = program.records.iter().map(|r| r.name.clone()).collect();

    let typescript_ts = emit_typescript_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );
    let python_py = emit_python_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );
    let go_go = emit_go_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );

    let type_count = program
        .records
        .len()
        .saturating_add(program.enums.len())
        .saturating_add(program.designs.len().saturating_mul(2));
    let port_count = program.effects.len();

    P1PolyglotSdkBundle {
        module_name: clean_module,
        schema_fingerprint: schema_fp,
        typescript_ts,
        python_py,
        go_go,
        type_count,
        port_count,
    }
}

// --- 3A. TypeScript SDK (.ts: interface + runtime validator + port client) ---

fn emit_typescript_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(
        out,
        "// Auto-emitted P-1 Stage 6 Zero-Drift TypeScript SDK for `{module_name}`"
    );
    let _ = writeln!(
        out,
        "export const SCHEMA_FINGERPRINT = \"0x{schema_fp:016x}\" as const;"
    );
    let _ = writeln!(out);

    // Enums + validators
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let variants: Vec<String> = if en.variants.is_empty() {
            vec!["DefaultVariant".to_owned()]
        } else {
            en.variants.clone()
        };
        let union_str: Vec<String> = variants
            .iter()
            .map(|v| format!("\"{}\"", escape_string_lit(v)))
            .collect();
        let _ = writeln!(out, "export type {ename} = {};", union_str.join(" | "));
        let _ = writeln!(
            out,
            "export const {ename}_VALUES: ReadonlySet<string> = new Set([{}]);",
            union_str.join(", ")
        );
        let _ = writeln!(
            out,
            "export function validate{ename}(value: unknown): value is {ename} {{"
        );
        let _ = writeln!(
            out,
            "  return typeof value === \"string\" && {ename}_VALUES.has(value);"
        );
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Records + validators
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let _ = writeln!(out, "export interface {rname} {{");
        for f in &rec.fields {
            let fname = to_ts_ident(&f.name, "field");
            let fty = map_type_to_ts(&f.ty, known_enums, known_records);
            let _ = writeln!(out, "  readonly {fname}: {fty};");
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);

        let _ = writeln!(
            out,
            "export function validate{rname}(value: unknown): value is {rname} {{"
        );
        let _ = writeln!(
            out,
            "  if (typeof value !== \"object\" || value === null) {{"
        );
        let _ = writeln!(out, "    return false;");
        let _ = writeln!(out, "  }}");
        let _ = writeln!(out, "  const rec = value as Record<string, unknown>;");
        for f in &rec.fields {
            let fname = to_ts_ident(&f.name, "field");
            let check = ts_field_validator(
                &format!("rec[\"{fname}\"]"),
                &f.ty,
                known_enums,
                known_records,
            );
            let _ = writeln!(out, "  if (!({check})) {{ return false; }}");
        }
        let _ = writeln!(out, "  return true;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Design state interfaces + validators
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let _ = writeln!(out, "export interface {sname} {{");
        for st in &design.states {
            let fnm = to_ts_ident(&st.name, "state");
            let fty = map_type_to_ts(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "  readonly {fnm}: {fty};");
        }
        let _ = writeln!(out, "  readonly step_count: number;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);

        let _ = writeln!(
            out,
            "export function validate{sname}(value: unknown): value is {sname} {{"
        );
        let _ = writeln!(
            out,
            "  if (typeof value !== \"object\" || value === null) {{"
        );
        let _ = writeln!(out, "    return false;");
        let _ = writeln!(out, "  }}");
        let _ = writeln!(out, "  const rec = value as Record<string, unknown>;");
        for st in &design.states {
            let fnm = to_ts_ident(&st.name, "state");
            let check = ts_field_validator(
                &format!("rec[\"{fnm}\"]"),
                &st.ty,
                known_enums,
                known_records,
            );
            let _ = writeln!(out, "  if (!({check})) {{ return false; }}");
        }
        let _ = writeln!(
            out,
            "  if (!(typeof rec[\"step_count\"] === \"number\" && Number.isSafeInteger(rec[\"step_count\"]) && (rec[\"step_count\"] as number) >= 0)) {{ return false; }}"
        );
        let _ = writeln!(out, "  return true;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Port interfaces (P-1 `effect`/`port`)
    for eff in &program.effects {
        emit_ts_port(&mut out, eff, known_enums, known_records);
    }

    out
}

fn emit_ts_port(
    out: &mut String,
    eff: &EffectDecl,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) {
    let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
    let _ = writeln!(out, "export interface {pname} {{");
    if eff.ops.is_empty() {
        let _ = writeln!(out, "  ping(): Promise<boolean>;");
    } else {
        for op in &eff.ops {
            let oname = to_ts_ident(&op.name, "op");
            let params: Vec<String> = op
                .params
                .iter()
                .map(|p| {
                    let pn = to_ts_ident(&p.name, "arg");
                    let pt = map_type_to_ts(&p.ty, known_enums, known_records);
                    format!("{pn}: {pt}")
                })
                .collect();
            let ret = map_type_to_ts(&op.ret_ty, known_enums, known_records);
            let _ = writeln!(out, "  {oname}({}): Promise<{ret}>;", params.join(", "));
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn map_type_to_ts(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "number".to_owned(),
        Type::Bool => "boolean".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "void".to_owned(),
                "Bool" | "bool" => "boolean".to_owned(),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "Duration"
                | "Timestamp" => "number".to_owned(),
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    "string".to_owned()
                }
                "Bytes" => "Uint8Array".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!(
                    "{} | null",
                    map_type_to_ts(inner, known_enums, known_records)
                )
            }
            ("Vec", [inner]) => {
                format!(
                    "readonly ({})[]",
                    map_type_to_ts(inner, known_enums, known_records)
                )
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "Record<{}, {}>",
                map_type_to_ts(k, known_enums, known_records),
                map_type_to_ts(v, known_enums, known_records)
            ),
            ("Decimal", _) => "string".to_owned(),
            _ => "unknown".to_owned(),
        },
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params
                .iter()
                .enumerate()
                .map(|(idx, p)| {
                    format!(
                        "arg{idx}: {}",
                        map_type_to_ts(p, known_enums, known_records)
                    )
                })
                .collect();
            format!(
                "({}) => {}",
                rendered.join(", "),
                map_type_to_ts(ret, known_enums, known_records)
            )
        }
    }
}

fn ts_field_validator(
    expr: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => format!("typeof {expr} === \"number\" && Number.isSafeInteger({expr})"),
        Type::Bool => format!("typeof {expr} === \"boolean\""),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return format!("validate{}({expr})", to_pascal(name, "Type"));
            }
            match name.as_str() {
                "Bool" | "bool" => format!("typeof {expr} === \"boolean\""),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "Duration"
                | "Timestamp" => {
                    format!("typeof {expr} === \"number\" && Number.isSafeInteger({expr})")
                }
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    format!("typeof {expr} === \"string\"")
                }
                "Bytes" => format!("{expr} instanceof Uint8Array"),
                _ => format!("{expr} !== undefined"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                let inner_v = ts_field_validator(expr, inner, known_enums, known_records);
                format!("({expr} === null || ({inner_v}))")
            }
            ("Vec", [inner]) => {
                let elem_v = ts_field_validator("item", inner, known_enums, known_records);
                format!(
                    "(Array.isArray({expr}) && ({expr} as unknown[]).every((item) => {elem_v}))"
                )
            }
            _ => format!("{expr} !== undefined"),
        },
        Type::Fn { .. } => format!("typeof {expr} === \"function\""),
    }
}

// --- 3B. Python SDK (.py: @dataclass(frozen=True) + guard + Protocol port) ---

fn emit_python_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(
        out,
        "# Auto-emitted P-1 Stage 6 Zero-Drift Python SDK for `{module_name}`"
    );
    let _ = writeln!(out, "from __future__ import annotations");
    let _ = writeln!(out, "from dataclasses import dataclass");
    let _ = writeln!(out, "from enum import Enum");
    let _ = writeln!(out, "from typing import Optional, Protocol");
    let _ = writeln!(out);
    let _ = writeln!(out, "SCHEMA_FINGERPRINT: str = \"0x{schema_fp:016x}\"");
    let _ = writeln!(out);

    // Enums + guards
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let snake = to_py_snake(&en.name, "enum_type");
        let _ = writeln!(out, "class {ename}(str, Enum):");
        if en.variants.is_empty() {
            let _ = writeln!(out, "    DEFAULT_VARIANT = \"DefaultVariant\"");
        } else {
            let mut seen = BTreeSet::new();
            for (idx, var) in en.variants.iter().enumerate() {
                let member = unique_ident(
                    &to_py_snake(var, &format!("variant_{idx}")).to_ascii_uppercase(),
                    '_',
                    &mut seen,
                );
                let _ = writeln!(out, "    {member} = \"{}\"", escape_string_lit(var));
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {ename}:");
        let _ = writeln!(out, "    if isinstance(value, {ename}):");
        let _ = writeln!(out, "        return value");
        let _ = writeln!(out, "    if isinstance(value, str):");
        let _ = writeln!(out, "        return {ename}(value)");
        let _ = writeln!(
            out,
            "    raise TypeError(f\"expected {ename}, got {{type(value).__name__}}\")"
        );
        let _ = writeln!(out);
    }

    // Records + guards
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let snake = to_py_snake(&rec.name, "record_type");
        let _ = writeln!(out, "@dataclass(frozen=True)");
        let _ = writeln!(out, "class {rname}:");
        if rec.fields.is_empty() {
            let _ = writeln!(out, "    pass");
        } else {
            for f in &rec.fields {
                let fnm = to_py_snake(&f.name, "field");
                let fty = map_type_to_py(&f.ty, known_enums, known_records);
                let _ = writeln!(out, "    {fnm}: {fty}");
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {rname}:");
        let _ = writeln!(out, "    if not isinstance(value, {rname}):");
        let _ = writeln!(
            out,
            "        raise TypeError(f\"expected {rname}, got {{type(value).__name__}}\")"
        );
        for f in &rec.fields {
            let fnm = to_py_snake(&f.name, "field");
            let cond = py_field_guard(&format!("value.{fnm}"), &f.ty, known_enums, known_records);
            let _ = writeln!(out, "    if not ({cond}):");
            let _ = writeln!(
                out,
                "        raise ValueError(\"invalid field `{fnm}` on `{rname}`\")"
            );
        }
        let _ = writeln!(out, "    return value");
        let _ = writeln!(out);
    }

    // Design state dataclasses + guards
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let snake = format!("{}_state", to_py_snake(&design.name, "design"));
        let _ = writeln!(out, "@dataclass(frozen=True)");
        let _ = writeln!(out, "class {sname}:");
        for st in &design.states {
            let fnm = to_py_snake(&st.name, "state");
            let fty = map_type_to_py(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "    {fnm}: {fty}");
        }
        let _ = writeln!(out, "    step_count: int = 0");
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {sname}:");
        let _ = writeln!(out, "    if not isinstance(value, {sname}):");
        let _ = writeln!(
            out,
            "        raise TypeError(f\"expected {sname}, got {{type(value).__name__}}\")"
        );
        for st in &design.states {
            let fnm = to_py_snake(&st.name, "state");
            let cond = py_field_guard(&format!("value.{fnm}"), &st.ty, known_enums, known_records);
            let _ = writeln!(out, "    if not ({cond}):");
            let _ = writeln!(
                out,
                "        raise ValueError(\"invalid state field `{fnm}` on `{sname}`\")"
            );
        }
        let _ = writeln!(
            out,
            "    if not (isinstance(value.step_count, int) and not isinstance(value.step_count, bool) and value.step_count >= 0):"
        );
        let _ = writeln!(
            out,
            "        raise ValueError(\"invalid `step_count` on `{sname}`\")"
        );
        let _ = writeln!(out, "    return value");
        let _ = writeln!(out);
    }

    // Port Protocols
    for eff in &program.effects {
        let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
        let _ = writeln!(out, "class {pname}(Protocol):");
        if eff.ops.is_empty() {
            let _ = writeln!(out, "    def ping(self) -> bool: ...");
        } else {
            for op in &eff.ops {
                let oname = to_py_snake(&op.name, "op");
                let mut params = vec!["self".to_owned()];
                for p in &op.params {
                    let pn = to_py_snake(&p.name, "arg");
                    let pt = map_type_to_py(&p.ty, known_enums, known_records);
                    params.push(format!("{pn}: {pt}"));
                }
                let ret = map_type_to_py(&op.ret_ty, known_enums, known_records);
                let _ = writeln!(out, "    def {oname}({}) -> {ret}: ...", params.join(", "));
            }
        }
        let _ = writeln!(out);
    }

    out
}

fn map_type_to_py(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "int".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "None".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "I128" | "i128"
                | "U128" | "u128" | "Duration" | "Timestamp" => "int".to_owned(),
                "Decimal" | "Str" | "String" | "Text" => "str".to_owned(),
                "Bytes" => "bytes".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!(
                    "Optional[{}]",
                    map_type_to_py(inner, known_enums, known_records)
                )
            }
            ("Vec", [inner]) => {
                format!(
                    "tuple[{}, ...]",
                    map_type_to_py(inner, known_enums, known_records)
                )
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "dict[{}, {}]",
                map_type_to_py(k, known_enums, known_records),
                map_type_to_py(v, known_enums, known_records)
            ),
            ("Decimal", _) => "str".to_owned(),
            _ => "object".to_owned(),
        },
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params
                .iter()
                .map(|p| map_type_to_py(p, known_enums, known_records))
                .collect();
            format!(
                "Callable[[{}], {}]",
                rendered.join(", "),
                map_type_to_py(ret, known_enums, known_records)
            )
        }
    }
}

fn py_field_guard(
    expr: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => format!("isinstance({expr}, int) and not isinstance({expr}, bool)"),
        Type::Bool => format!("isinstance({expr}, bool)"),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return format!("isinstance({expr}, {})", to_pascal(name, "Type"));
            }
            match name.as_str() {
                "Bool" | "bool" => format!("isinstance({expr}, bool)"),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "I128" | "i128"
                | "U128" | "u128" | "Duration" | "Timestamp" => {
                    format!("isinstance({expr}, int) and not isinstance({expr}, bool)")
                }
                "Decimal" | "Str" | "String" | "Text" => format!("isinstance({expr}, str)"),
                "Bytes" => format!("isinstance({expr}, bytes)"),
                _ => format!("{expr} is not None"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                let inner_g = py_field_guard(expr, inner, known_enums, known_records);
                format!("({expr} is None or ({inner_g}))")
            }
            ("Vec", [inner]) => {
                let elem_g = py_field_guard("item", inner, known_enums, known_records);
                format!(
                    "(isinstance({expr}, (list, tuple)) and all(({elem_g}) for item in {expr}))"
                )
            }
            _ => "True".to_owned(),
        },
        Type::Fn { .. } => format!("callable({expr})"),
    }
}

// --- 3C. Go SDK (.go: struct + Validate() error + port interface) ---

fn emit_go_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let pkg = to_go_pkg(module_name);
    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(
        out,
        "// Auto-emitted P-1 Stage 6 Zero-Drift Go SDK for `{module_name}`"
    );
    let _ = writeln!(out, "package {pkg}");
    let _ = writeln!(out);
    let _ = writeln!(out, "import \"errors\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "const SchemaFingerprint = \"0x{schema_fp:016x}\"");
    let _ = writeln!(out);

    // Enums + Validate()
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let _ = writeln!(out, "type {ename} string");
        let _ = writeln!(out);
        let _ = writeln!(out, "const (");
        let variants: Vec<String> = if en.variants.is_empty() {
            vec!["DefaultVariant".to_owned()]
        } else {
            en.variants.clone()
        };
        let mut const_names = Vec::with_capacity(variants.len());
        let mut seen = BTreeSet::new();
        for (idx, var) in variants.iter().enumerate() {
            let cname = unique_ident(
                &format!("{ename}{}", to_pascal(var, &format!("Variant{idx}"))),
                '_',
                &mut seen,
            );
            let _ = writeln!(out, "\t{cname} {ename} = \"{}\"", escape_string_lit(var));
            const_names.push(cname);
        }
        let _ = writeln!(out, ")");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {ename}) Validate() error {{");
        let _ = writeln!(out, "\tswitch v {{");
        let _ = writeln!(out, "\tcase {}:", const_names.join(", "));
        let _ = writeln!(out, "\t\treturn nil");
        let _ = writeln!(out, "\tdefault:");
        let _ = writeln!(out, "\t\treturn errors.New(\"invalid {ename} variant\")");
        let _ = writeln!(out, "\t}}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Records + Validate()
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let _ = writeln!(out, "type {rname} struct {{");
        for f in &rec.fields {
            let fname = to_pascal(&f.name, "Field");
            let jname = to_py_snake(&f.name, "field");
            let fty = map_type_to_go(&f.ty, known_enums, known_records);
            let _ = writeln!(out, "\t{fname} {fty} `json:\"{jname}\"`");
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {rname}) Validate() error {{");
        for f in &rec.fields {
            let fname = to_pascal(&f.name, "Field");
            emit_go_field_validation(&mut out, &fname, &f.ty, known_enums, known_records);
        }
        let _ = writeln!(out, "\treturn nil");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Design state structs + Validate()
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let _ = writeln!(out, "type {sname} struct {{");
        for st in &design.states {
            let fname = to_pascal(&st.name, "State");
            let jname = to_py_snake(&st.name, "state");
            let fty = map_type_to_go(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "\t{fname} {fty} `json:\"{jname}\"`");
        }
        let _ = writeln!(out, "\tStepCount uint64 `json:\"step_count\"`");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {sname}) Validate() error {{");
        for st in &design.states {
            let fname = to_pascal(&st.name, "State");
            emit_go_field_validation(&mut out, &fname, &st.ty, known_enums, known_records);
        }
        let _ = writeln!(out, "\treturn nil");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Port interfaces
    for eff in &program.effects {
        let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
        let _ = writeln!(out, "type {pname} interface {{");
        if eff.ops.is_empty() {
            let _ = writeln!(out, "\tPing() (bool, error)");
        } else {
            for op in &eff.ops {
                let oname = to_pascal(&op.name, "Op");
                let params: Vec<String> = op
                    .params
                    .iter()
                    .map(|p| {
                        let pn = to_go_param(&p.name, "arg");
                        let pt = map_type_to_go(&p.ty, known_enums, known_records);
                        format!("{pn} {pt}")
                    })
                    .collect();
                let ret = map_type_to_go(&op.ret_ty, known_enums, known_records);
                let _ = writeln!(out, "\t{oname}({}) ({ret}, error)", params.join(", "));
            }
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    out
}

fn emit_go_field_validation(
    out: &mut String,
    field_pascal: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) {
    match ty {
        Type::Named(name) if known_enums.contains(name) || known_records.contains(name) => {
            let _ = writeln!(
                out,
                "\tif err := v.{field_pascal}.Validate(); err != nil {{"
            );
            let _ = writeln!(out, "\t\treturn err");
            let _ = writeln!(out, "\t}}");
        }
        Type::Named(name) if matches!(name.as_str(), "Str" | "String" | "Text" | "Decimal") => {
            let _ = writeln!(out, "\tif v.{field_pascal} == \"\" {{");
            let _ = writeln!(
                out,
                "\t\treturn errors.New(\"field {field_pascal} must be non-empty\")"
            );
            let _ = writeln!(out, "\t}}");
        }
        Type::Generic { name, args } if name == "Option" => {
            if let Some(Type::Named(inner)) = args.first()
                && (known_enums.contains(inner) || known_records.contains(inner))
            {
                let _ = writeln!(out, "\tif v.{field_pascal} != nil {{");
                let _ = writeln!(
                    out,
                    "\t\tif err := v.{field_pascal}.Validate(); err != nil {{"
                );
                let _ = writeln!(out, "\t\t\treturn err");
                let _ = writeln!(out, "\t\t}}");
                let _ = writeln!(out, "\t}}");
            }
        }
        Type::Generic { name, args } if name == "Vec" => {
            if let Some(Type::Named(inner)) = args.first()
                && (known_enums.contains(inner) || known_records.contains(inner))
            {
                let _ = writeln!(out, "\tfor _, item := range v.{field_pascal} {{");
                let _ = writeln!(out, "\t\tif err := item.Validate(); err != nil {{");
                let _ = writeln!(out, "\t\t\treturn err");
                let _ = writeln!(out, "\t\t}}");
                let _ = writeln!(out, "\t}}");
            }
        }
        _ => {}
    }
}

fn map_type_to_go(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "int64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "struct{}".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "U8" | "u8" => "uint8".to_owned(),
                "I8" | "i8" => "int8".to_owned(),
                "U16" | "u16" => "uint16".to_owned(),
                "I16" | "i16" => "int16".to_owned(),
                "U32" | "u32" => "uint32".to_owned(),
                "I32" | "i32" => "int32".to_owned(),
                "U64" | "u64" => "uint64".to_owned(),
                "I64" | "i64" | "Int" | "Duration" | "Timestamp" => "int64".to_owned(),
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    "string".to_owned()
                }
                "Bytes" => "[]byte".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!("*{}", map_type_to_go(inner, known_enums, known_records))
            }
            ("Vec", [inner]) => {
                format!("[]{}", map_type_to_go(inner, known_enums, known_records))
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "map[{}]{}",
                map_type_to_go(k, known_enums, known_records),
                map_type_to_go(v, known_enums, known_records)
            ),
            ("Decimal", _) => "string".to_owned(),
            _ => "any".to_owned(),
        },
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params
                .iter()
                .map(|p| map_type_to_go(p, known_enums, known_records))
                .collect();
            format!(
                "func({}) {}",
                rendered.join(", "),
                map_type_to_go(ret, known_enums, known_records)
            )
        }
    }
}
