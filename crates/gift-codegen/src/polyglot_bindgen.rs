//! Deterministic Polyglot SDK & Interface Bindgen for Gift `UpqModule` IR.
//!
//! Emits zero-drift bindings directly from [`gift_ir::module::UpqModule`] without external
//! dependencies across TypeScript (`.d.ts`), Python 3.11+ (`.py`), and WIT (`.wit`).

use core::fmt::Write as _;

use gift_ir::module::{
    BuiltinIntrinsic, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

const PRIM_IDS: [TypeId; 6] = [TY_UNIT, TY_BOOL, TY_I64, TY_U64, TY_F64, TY_STR];

/// Reserved TypeScript / ECMAScript keywords and built-in primitive type names.
const TS_KEYWORDS: &[&str] = &[
    "abstract", "any", "as", "async", "await", "bigint", "boolean", "break", "case", "catch",
    "class", "const", "continue", "debugger", "declare", "default", "delete", "do", "else", "enum",
    "export", "extends", "false", "finally", "for", "from", "function", "if", "implements",
    "import", "in", "instanceof", "interface", "let", "module", "namespace", "never", "new",
    "null", "number", "object", "of", "package", "private", "protected", "public", "readonly",
    "return", "static", "string", "super", "switch", "symbol", "this", "throw", "true", "try",
    "type", "typeof", "undefined", "unknown", "var", "void", "while", "with", "yield",
];

/// Reserved Python 3.11+ keywords and soft keywords.
const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
    "import", "in", "is", "lambda", "match", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "type", "while", "with", "yield",
];

/// Reserved WebAssembly Component Model WIT keywords and built-in types.
const WIT_KEYWORDS: &[&str] = &[
    "as", "async", "bool", "borrow", "char", "constructor", "enum", "error-context", "export",
    "f32", "f64", "flags", "from", "func", "future", "import", "include", "interface", "list",
    "option", "own", "package", "record", "resource", "result", "s8", "s16", "s32", "s64",
    "static", "stream", "string", "tuple", "type", "u8", "u16", "u32", "u64", "use", "variant",
    "with", "world",
];

#[derive(Clone, Copy)]
enum IdentCase {
    UpperCamel,
    LowerCamel,
    Snake,
    WitKebab,
}

#[derive(Clone, Copy)]
struct IdentSpec {
    case: IdentCase,
    fallback: &'static str,
    digit_prefix: &'static str,
    keywords: &'static [&'static str],
    kw_suffix: &'static str,
}

#[derive(Clone, Copy)]
enum ReturnStyle {
    Wrap(&'static str, &'static str),
    WitClause,
}

#[derive(Clone, Copy)]
struct TargetSpec {
    prims: [&'static str; 7],
    type_ident: IdentSpec,
    fn_ident: IdentSpec,
    type_dedup_prefix: &'static str,
    fn_dedup_prefix: &'static str,
    dedup_sep: &'static str,
    reserved_types: &'static [&'static str],
    escape_backslash: bool,
    doc_replace: Option<(&'static str, &'static str)>,
    return_style: ReturnStyle,
}

const fn ident_spec(
    case: IdentCase,
    fallback: &'static str,
    digit_prefix: &'static str,
    keywords: &'static [&'static str],
    kw_suffix: &'static str,
) -> IdentSpec {
    IdentSpec { case, fallback, digit_prefix, keywords, kw_suffix }
}

const TS_TYPE_IDENT: IdentSpec = ident_spec(IdentCase::UpperCamel, "GiftType", "Gift", TS_KEYWORDS, "Type");
const TS_CAMEL_IDENT: IdentSpec = ident_spec(IdentCase::LowerCamel, "giftFn", "fn", TS_KEYWORDS, "Fn");
const PY_TYPE_IDENT: IdentSpec = ident_spec(IdentCase::UpperCamel, "GiftType", "Gift", PYTHON_KEYWORDS, "Type");
const PY_SNAKE_IDENT: IdentSpec = ident_spec(IdentCase::Snake, "gift_fn", "fn_", PYTHON_KEYWORDS, "_fn");
const WIT_KEBAB_IDENT: IdentSpec = ident_spec(IdentCase::WitKebab, "gift-item", "g", WIT_KEYWORDS, "-item");

const TS_SPEC: TargetSpec = TargetSpec {
    prims: ["void", "boolean", "bigint", "bigint", "number", "string", "bigint"],
    type_ident: TS_TYPE_IDENT,
    fn_ident: TS_CAMEL_IDENT,
    type_dedup_prefix: "T",
    fn_dedup_prefix: "Fn",
    dedup_sep: "_",
    reserved_types: &["Outcome4Tag", "Outcome4Error", "Outcome4"],
    escape_backslash: false,
    doc_replace: Some(("*/", "* /")),
    return_style: ReturnStyle::Wrap("Outcome4<", ">"),
};

const PY_SPEC: TargetSpec = TargetSpec {
    prims: ["None", "bool", "int", "int", "float", "str", "int"],
    type_ident: PY_TYPE_IDENT,
    fn_ident: PY_SNAKE_IDENT,
    type_dedup_prefix: "T",
    fn_dedup_prefix: "_",
    dedup_sep: "_",
    reserved_types: &[
        "T", "E", "Outcome4Tag", "Outcome4Error", "OutcomeOk", "OutcomeFail", "OutcomeCancel",
        "OutcomeHalt", "Outcome4",
    ],
    escape_backslash: true,
    doc_replace: Some(("\"\"\"", "'''")),
    return_style: ReturnStyle::Wrap("Outcome4[", ", Outcome4Error]"),
};

const WIT_SPEC: TargetSpec = TargetSpec {
    prims: ["u8", "bool", "s64", "u64", "f64", "string", "u64"],
    type_ident: WIT_KEBAB_IDENT,
    fn_ident: WIT_KEBAB_IDENT,
    type_dedup_prefix: "-t",
    fn_dedup_prefix: "-f",
    dedup_sep: "-n",
    reserved_types: &["outcome4-error", "outcome4"],
    escape_backslash: false,
    doc_replace: None,
    return_style: ReturnStyle::WitClause,
};

const TS_OUTCOME4: &str = concat!(
    "/** Canonical 4-state `GFABI1` outcome discriminant tag. */\n",
    "export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";\n\n",
    "/** Typed failure payload carried by `Outcome4` when `tag === \"fail\"`. */\n",
    "export interface Outcome4Error {\n",
    "  readonly code: number;\n  readonly message: string;\n",
    "  readonly payloadLo: bigint;\n  readonly payloadHi: bigint;\n}\n\n",
    "/** Canonical `GFABI1` 4-state discriminated outcome union. */\n",
    "export type Outcome4<T, E = Outcome4Error> =\n",
    "  | { readonly tag: \"ok\"; readonly value: T }\n",
    "  | { readonly tag: \"fail\"; readonly error: E }\n",
    "  | { readonly tag: \"cancel\"; readonly reason: string }\n",
    "  | { readonly tag: \"halt\"; readonly code: number; readonly message: string };\n\n",
);

const PY_OUTCOME4: &str = concat!(
    "T = TypeVar(\"T\")\nE = TypeVar(\"E\")\n\n",
    "Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]\n\n\n",
    "class Outcome4Error(TypedDict):\n",
    "    \"\"\"Typed failure payload carried by `OutcomeFail`.\"\"\"\n\n",
    "    code: int\n    message: str\n    payload_lo: int\n    payload_hi: int\n\n\n",
    "@dataclass(frozen=True)\nclass OutcomeOk(Generic[T]):\n",
    "    \"\"\"Normal successful completion.\"\"\"\n\n    tag: Literal[\"ok\"]\n    value: T\n\n\n",
    "@dataclass(frozen=True)\nclass OutcomeFail(Generic[E]):\n",
    "    \"\"\"Typed recoverable domain failure.\"\"\"\n\n    tag: Literal[\"fail\"]\n    error: E\n\n\n",
    "@dataclass(frozen=True)\nclass OutcomeCancel:\n",
    "    \"\"\"Cooperative cancellation.\"\"\"\n\n    tag: Literal[\"cancel\"]\n    reason: str\n\n\n",
    "@dataclass(frozen=True)\nclass OutcomeHalt:\n",
    "    \"\"\"Deterministic trap, bounded abort, or contained host panic.\"\"\"\n\n",
    "    tag: Literal[\"halt\"]\n    code: int\n    message: str\n\n\n",
    "Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt\n\n",
);

const WIT_TYPES_PREAMBLE: &str = concat!(
    "interface types {\n",
    "    /// Typed failure payload carried by `outcome4::fail`.\n",
    "    record outcome4-error {\n",
    "        code: u32,\n        message: string,\n",
    "        payload-lo: u64,\n        payload-hi: u64,\n    }\n\n",
    "    /// Canonical `GFABI1` 4-state outcome envelope (`ok`, `fail`, `cancel`, `halt`).\n",
    "    variant outcome4 {\n",
    "        ok(list<u8>),\n        fail(outcome4-error),\n",
    "        cancel(string),\n        halt(u32),\n    }\n",
);

struct PreparedBindings<'a> {
    mod_clean: String,
    records: Vec<(&'a IrTypeInfo, String)>,
    type_name_map: Vec<(TypeId, String)>,
    non_builtin_sigs: Vec<&'a IrFnSig>,
    fn_names: Vec<String>,
    module_contracts: Vec<&'a ContractDef>,
}

/// Emits a deterministic TypeScript `.d.ts` declaration file for `module`.
#[must_use]
pub fn emit_typescript_dts(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let adapter = format!("{}HostAdapter", sanitize_ts_type_ident(module_display_name(module)));
    let prep = prepare_bindings(module, &TS_SPEC, Some(&adapter));

    let _ = write!(
        out,
        "/**\n * Auto-generated Gift TypeScript bindings for `{}`.\n \
         * ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n */\n\n",
        prep.mod_clean
    );
    out.push_str(TS_OUTCOME4);

    for (info, ident) in &prep.records {
        let (eff_size, eff_align, is_zst) = effective_layout(info);
        let raw = sanitize_doc_inline(&info.name, &TS_SPEC);
        let _ = write!(
            out,
            "/**\n * `GFABI1` record view for Gift type `{raw}` (`TypeId({})`).\n \
             * Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes\n \
             * Qualifiers: copy={}, linear={}, secret={}\n */\nexport interface {ident} {{\n",
            info.id.raw(), info.field_count, info.is_copy, info.is_linear, info.is_secret
        );
        if is_zst {
            out.push_str(
                "  /** Mandatory 1-byte `GFABI1` ZST sentinel (`ZERO-PAD-INVARIANT`). */\n  \
                 readonly zstSentinel: 0;\n",
            );
        } else {
            let _ = write!(
                out,
                "  /** Declaration-order `GFABI1` payload bytes (`ZERO-PAD-INVARIANT`). */\n  \
                 readonly rawBytes: Readonly<Uint8Array>;\n  \
                 /** Canonical `GFABI1` byte size. */\n  readonly byteLength: {eff_size};\n  \
                 /** Canonical `GFABI1` byte alignment. */\n  readonly byteAlign: {eff_align};\n"
            );
        }
        out.push_str("}\n\n");
    }

    let _ = write!(
        out,
        "/**\n * Typed Zone B/C TypeScript host adapter for Gift module `{}`.\n \
         * Exposes {} non-builtin function binding(s) under `GFABI1`.\n",
        prep.mod_clean, prep.non_builtin_sigs.len()
    );
    emit_contracts(&mut out, " * - ", &prep.module_contracts, &TS_SPEC);
    let _ = writeln!(out, " */\nexport interface {adapter} {{");
    emit_ts_fn_list(&mut out, module, &prep, "  ", "");
    out.push_str("}\n\n");
    emit_ts_fn_list(&mut out, module, &prep, "", "export declare function ");
    out
}

/// Emits a deterministic Python 3.11+ typed module for `module`.
#[must_use]
pub fn emit_python_typing(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let adapter = format!("{}HostAdapter", sanitize_py_type_ident(module_display_name(module)));
    let prep = prepare_bindings(module, &PY_SPEC, Some(&adapter));

    let _ = write!(
        out,
        "\"\"\"Auto-generated Gift Python 3.11+ typed bindings for `{}`.\n\n\
         ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n\"\"\"\n\n\
         from __future__ import annotations\n\n\
         from dataclasses import dataclass\n\
         from typing import Generic, Literal, Protocol, TypedDict, TypeVar, runtime_checkable\n\n",
        prep.mod_clean
    );
    out.push_str(PY_OUTCOME4);

    for (info, ident) in &prep.records {
        let (eff_size, eff_align, is_zst) = effective_layout(info);
        let raw = sanitize_doc_inline(&info.name, &PY_SPEC);
        let _ = write!(
            out,
            "\n@dataclass(frozen=True)\nclass {ident}:\n    \
             \"\"\"GFABI1 record for Gift type `{raw}` (TypeId({})).\n    \
             Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes\n    \
             Qualifiers: copy={}, linear={}, secret={}\n    \"\"\"\n\n",
            info.id.raw(), info.field_count, info.is_copy, info.is_linear, info.is_secret
        );
        if is_zst {
            out.push_str("    zst_sentinel: int = 0\n\n");
        } else {
            let _ = write!(
                out,
                "    raw_bytes: bytes\n    byte_length: int = {eff_size}\n    \
                 byte_align: int = {eff_align}\n\n"
            );
        }
    }

    let _ = write!(
        out,
        "\n@runtime_checkable\nclass {adapter}(Protocol):\n    \
         \"\"\"Typed Zone B/C Python host adapter for Gift module `{}`.\n    \
         Exposes {} non-builtin function binding(s) under GFABI1.\n",
        prep.mod_clean, prep.non_builtin_sigs.len()
    );
    emit_contracts(&mut out, "    - ", &prep.module_contracts, &PY_SPEC);
    out.push_str("    \"\"\"\n");

    if prep.non_builtin_sigs.is_empty() {
        out.push_str("    ...\n\n");
    } else {
        emit_py_fn_list(&mut out, module, &prep, true);
        out.push('\n');
    }
    emit_py_fn_list(&mut out, module, &prep, false);
    out
}

/// Emits a deterministic WebAssembly Component Model WIT (`.wit`) package for `module`.
#[must_use]
pub fn emit_wit_interface(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let pkg_mod = sanitize_wit_kebab_ident(module_display_name(module));
    let prep = prepare_bindings(module, &WIT_SPEC, None);

    let _ = write!(
        out,
        "// Auto-generated Gift WebAssembly Component Model WIT interface for `{}`.\n\
         // ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n\n\
         package gift:{pkg_mod}@0.2.0;\n\n",
        prep.mod_clean
    );

    out.push_str(WIT_TYPES_PREAMBLE);
    for (info, ident) in &prep.records {
        let (eff_size, eff_align, is_zst) = effective_layout(info);
        let raw = sanitize_doc_inline(&info.name, &WIT_SPEC);
        let _ = write!(
            out,
            "\n    /// `GFABI1` record for Gift type `{raw}` (`TypeId({})`).\n    \
             /// Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes | copy={}, linear={}, secret={}\n    \
             record {ident} {{\n",
            info.id.raw(), info.field_count, info.is_copy, info.is_linear, info.is_secret
        );
        out.push_str(if is_zst {
            "        zst-sentinel: u8,\n    }\n"
        } else {
            "        raw-bytes: list<u8>,\n        byte-length: u32,\n        byte-align: u32,\n    }\n"
        });
    }
    out.push_str("}\n\n");

    let _ = writeln!(out, "/// WebAssembly Component Model world exporting `{pkg_mod}` functions.");
    emit_contracts(&mut out, "/// - ", &prep.module_contracts, &WIT_SPEC);
    let _ = writeln!(out, "world {pkg_mod}-world {{");

    let mut use_items = vec!["outcome4"];
    use_items.extend(prep.type_name_map.iter().map(|(_, ident)| ident.as_str()));
    let _ = writeln!(out, "    use types.{{{}}};", use_items.join(", "));

    for (sig, name) in prep.non_builtin_sigs.iter().zip(prep.fn_names.iter()) {
        let (raw, zone, unwind, effects) = fn_doc_meta(module, sig, &WIT_SPEC);
        let _ = write!(
            out,
            "\n    /// Gift export for `{raw}` (`fn_def_id = {}`).\n    \
             /// Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}` | Effects: {effects}\n",
            sig.fn_def_id, sig.forbid_cow_clone
        );
        emit_contracts(&mut out, "    /// - ", &collect_fn_contracts(module, sig), &WIT_SPEC);
        let params = format_params(module, sig, &prep.type_name_map, &WIT_SPEC, false);
        let ret = format_return(module, sig, &prep.type_name_map, &WIT_SPEC);
        let _ = writeln!(out, "    export {name}: func({params}){ret};");
    }
    out.push_str("}\n");
    out
}

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` TypeScript type name.
#[must_use]
pub fn sanitize_ts_type_ident(raw: &str) -> String { sanitize_ident(raw, &TS_TYPE_IDENT) }

/// Converts an arbitrary identifier into a valid ASCII `lowerCamelCase` TypeScript function name.
#[must_use]
pub fn sanitize_ts_camel_ident(raw: &str) -> String { sanitize_ident(raw, &TS_CAMEL_IDENT) }

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` Python class name.
#[must_use]
pub fn sanitize_py_type_ident(raw: &str) -> String { sanitize_ident(raw, &PY_TYPE_IDENT) }

/// Converts an arbitrary identifier into a valid ASCII `snake_case` Python identifier.
#[must_use]
pub fn sanitize_py_snake_ident(raw: &str) -> String { sanitize_ident(raw, &PY_SNAKE_IDENT) }

/// Converts an arbitrary identifier into a valid WebAssembly Component Model WIT `kebab-case` identifier.
#[must_use]
pub fn sanitize_wit_kebab_ident(raw: &str) -> String { sanitize_ident(raw, &WIT_KEBAB_IDENT) }

/// Returns `true` if all `{}` / `()` / `[]` delimiters in `src` are balanced
/// outside string literals and comments (`//` + `/* */` or `#` + `"""..."""`).
#[must_use]
pub fn has_balanced_delimiters(src: &str, line_comment: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let (is_c, is_hash) = (line_comment == "//", line_comment == "#");
    let mut idx = 0usize;

    while idx < chars.len() {
        let rest = &chars[idx..];
        let ch = rest[0];
        if (is_c && rest.starts_with(&['/', '/'])) || (is_hash && ch == '#') {
            idx += if is_c { 2 } else { 1 };
            while idx < chars.len() && chars[idx] != '\n' {
                idx += 1;
            }
            continue;
        }
        if is_c && rest.starts_with(&['/', '*']) {
            idx += 2;
            let Some(rel) = chars[idx..].windows(2).position(|w| w == ['*', '/']) else {
                return false;
            };
            idx += rel + 2;
            continue;
        }
        if is_hash && rest.starts_with(&['"', '"', '"']) {
            idx += 3;
            if !skip_escaped_delim(&chars, &mut idx, &['"', '"', '"']) {
                return false;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            idx += 1;
            if !skip_escaped_delim(&chars, &mut idx, &[ch]) {
                return false;
            }
            continue;
        }
        match ch {
            '{' | '(' | '[' => stack.push(ch),
            '}' if stack.pop() != Some('{') => return false,
            ')' if stack.pop() != Some('(') => return false,
            ']' if stack.pop() != Some('[') => return false,
            _ => {}
        }
        idx += 1;
    }
    stack.is_empty()
}

fn skip_escaped_delim(chars: &[char], idx: &mut usize, delim: &[char]) -> bool {
    let dlen = delim.len();
    while *idx + dlen <= chars.len() {
        if chars[*idx] == '\\' {
            *idx += 2;
            continue;
        }
        if &chars[*idx..*idx + dlen] == delim {
            *idx += dlen;
            return true;
        }
        *idx += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Shared target-driven emission, type-mapping, signature & identifier helpers
// ---------------------------------------------------------------------------

fn emit_ts_fn_list(
    out: &mut String,
    module: &UpqModule,
    prep: &PreparedBindings<'_>,
    indent: &str,
    decl_prefix: &str,
) {
    let contract_prefix = format!("{indent} * - ");
    for (idx, (sig, name)) in prep.non_builtin_sigs.iter().zip(prep.fn_names.iter()).enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let (raw, zone, unwind, effects) = fn_doc_meta(module, sig, &TS_SPEC);
        let _ = write!(
            out,
            "{indent}/**\n{indent} * Gift binding for `{raw}` (`fn_def_id = {}`).\n\
             {indent} * Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}`\n\
             {indent} * Effects: {effects}\n",
            sig.fn_def_id, sig.forbid_cow_clone
        );
        emit_contracts(out, &contract_prefix, &collect_fn_contracts(module, sig), &TS_SPEC);
        let params = format_params(module, sig, &prep.type_name_map, &TS_SPEC, false);
        let ret = format_return(module, sig, &prep.type_name_map, &TS_SPEC);
        let _ = writeln!(out, "{indent} */\n{indent}{decl_prefix}{name}({params}): {ret};");
    }
}

fn emit_py_fn_list(
    out: &mut String,
    module: &UpqModule,
    prep: &PreparedBindings<'_>,
    in_protocol: bool,
) {
    let (def_ind, doc_ind, tail) = if in_protocol {
        ("    ", "        ", "        ...\n")
    } else {
        ("", "    ", "    ...\n\n")
    };
    let contract_prefix = format!("{doc_ind}- ");
    for (sig, name) in prep.non_builtin_sigs.iter().zip(prep.fn_names.iter()) {
        let params = format_params(module, sig, &prep.type_name_map, &PY_SPEC, in_protocol);
        let ret = format_return(module, sig, &prep.type_name_map, &PY_SPEC);
        let (raw, zone, unwind, effects) = fn_doc_meta(module, sig, &PY_SPEC);
        let _ = write!(
            out,
            "\n{def_ind}def {name}({params}) -> {ret}:\n\
             {doc_ind}\"\"\"Gift binding for `{raw}` (fn_def_id = {}).\n\
             {doc_ind}Zone: {zone} | Unwind: {unwind} | Forbid CoW Clone: {}\n\
             {doc_ind}Effects: {effects}\n",
            sig.fn_def_id, sig.forbid_cow_clone
        );
        emit_contracts(out, &contract_prefix, &collect_fn_contracts(module, sig), &PY_SPEC);
        let _ = write!(out, "{doc_ind}\"\"\"\n{tail}");
    }
}

fn prepare_bindings<'a>(
    module: &'a UpqModule,
    spec: &TargetSpec,
    extra_reserved: Option<&str>,
) -> PreparedBindings<'a> {
    let mod_clean = sanitize_doc_inline(module_display_name(module), spec);
    let mut used_types: Vec<String> = spec.reserved_types.iter().map(|&s| String::from(s)).collect();
    if let Some(extra) = extra_reserved {
        used_types.push(String::from(extra));
    }

    let (mut records, mut type_name_map) = (Vec::new(), Vec::new());
    for info in &module.types {
        if PRIM_IDS.contains(&info.id) {
            continue;
        }
        let base = sanitize_ident(&info.name, &spec.type_ident);
        let ident = dedup_ident(
            base,
            &format!("{}{}", spec.type_dedup_prefix, info.id.raw()),
            spec.dedup_sep,
            &mut used_types,
        );
        type_name_map.push((info.id, ident.clone()));
        records.push((info, ident));
    }

    let non_builtin_sigs: Vec<&IrFnSig> = module
        .fn_sigs
        .iter()
        .filter(|s| BuiltinIntrinsic::from_name(&s.name).is_none() && !s.name.starts_with("__gift_"))
        .collect();
    let mut used_fn_names = Vec::with_capacity(non_builtin_sigs.len());
    let fn_names = non_builtin_sigs
        .iter()
        .map(|sig| {
            dedup_ident(
                sanitize_ident(&sig.name, &spec.fn_ident),
                &format!("{}{}", spec.fn_dedup_prefix, sig.fn_def_id),
                spec.dedup_sep,
                &mut used_fn_names,
            )
        })
        .collect();

    let module_contracts = module
        .contracts
        .iter()
        .filter(|c| {
            c.name
                .as_deref()
                .is_none_or(|target| !non_builtin_sigs.iter().any(|s| s.name == target))
        })
        .collect();

    PreparedBindings { mod_clean, records, type_name_map, non_builtin_sigs, fn_names, module_contracts }
}

fn type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> String {
    if let Some(idx) = PRIM_IDS.iter().position(|&id| id == ty_id) {
        return String::from(spec.prims[idx]);
    }
    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    if let Some(info) = module.type_by_id(ty_id) {
        return sanitize_ident(&info.name, &spec.type_ident);
    }
    String::from(spec.prims[6])
}

fn format_params(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
    include_self: bool,
) -> String {
    let mut parts = Vec::with_capacity(sig.param_types.len() + usize::from(include_self));
    if include_self {
        parts.push(String::from("self"));
    }
    for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
        parts.push(format!("arg{p_idx}: {}", type_for_id(module, param_ty, type_name_map, spec)));
    }
    parts.join(", ")
}

fn format_return(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> String {
    let no_unwind = matches!(sig.unwind_tier, UnwindTier::NoUnwind);
    match spec.return_style {
        ReturnStyle::Wrap(pre, suf) => {
            let base = type_for_id(module, sig.ret_type, type_name_map, spec);
            if no_unwind { base } else { format!("{pre}{base}{suf}") }
        }
        ReturnStyle::WitClause => match (no_unwind, sig.ret_type == TY_UNIT) {
            (true, true) => String::new(),
            (true, false) => format!(" -> {}", type_for_id(module, sig.ret_type, type_name_map, spec)),
            (false, true) => String::from(" -> result<_, outcome4>"),
            (false, false) => {
                format!(" -> result<{}, outcome4>", type_for_id(module, sig.ret_type, type_name_map, spec))
            }
        },
    }
}

fn fn_doc_meta(
    module: &UpqModule,
    sig: &IrFnSig,
    spec: &TargetSpec,
) -> (String, &'static str, &'static str, String) {
    let effects = if sig.declared_effects.is_empty() {
        String::from("none (pure)")
    } else {
        sig.declared_effects
            .iter()
            .map(|&idx| {
                module
                    .effect_names
                    .get(idx as usize)
                    .map_or_else(|| format!("effect_{idx}"), |s| sanitize_doc_inline(s, spec))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    (sanitize_doc_inline(&sig.name, spec), zone_tag_label(sig.zone), unwind_tier_label(sig.unwind_tier), effects)
}

fn emit_contracts(out: &mut String, prefix: &str, contracts: &[&ContractDef], spec: &TargetSpec) {
    for c in contracts {
        let (kind, expr) = (sanitize_doc_inline(&c.kind, spec), sanitize_doc_inline(&c.expr_src, spec));
        if let Some(target) = &c.name {
            let _ = writeln!(out, "{prefix}Contract (`{kind}` on `{}`): `{expr}`", sanitize_doc_inline(target, spec));
        } else {
            let _ = writeln!(out, "{prefix}Contract (`{kind}`): `{expr}`");
        }
    }
}

fn collect_fn_contracts<'a>(module: &'a UpqModule, sig: &IrFnSig) -> Vec<&'a ContractDef> {
    module.contracts.iter().filter(|c| c.name.as_deref() == Some(sig.name.as_str())).collect()
}

fn module_display_name(module: &UpqModule) -> &str {
    let trimmed = module.name.trim();
    if trimmed.is_empty() { "gift_module" } else { trimmed }
}

const fn effective_layout(info: &IrTypeInfo) -> (u32, u32, bool) {
    if info.size_bytes == 0 {
        return (1, 1, true);
    }
    let a = info.align_bytes;
    let align = if a <= 1 { 1 } else if a.is_power_of_two() { a } else if a > (1u32 << 30) { 1u32 << 30 } else { a.next_power_of_two() };
    let mask = align.saturating_sub(1);
    (info.size_bytes.saturating_add(mask) & !mask, align, false)
}

const fn zone_tag_label(zone: ZoneTag) -> &'static str {
    match zone {
        ZoneTag::ZoneA => "ZoneA",
        ZoneTag::ZoneB => "ZoneB",
        ZoneTag::ZoneC => "ZoneC",
        ZoneTag::PolyZone => "PolyZone",
    }
}

const fn unwind_tier_label(tier: UnwindTier) -> &'static str {
    match tier {
        UnwindTier::NoUnwind => "NoUnwind",
        UnwindTier::TypedErr => "TypedErr",
        UnwindTier::BoundedAbort => "BoundedAbort",
        UnwindTier::HostPanic => "HostPanic",
    }
}

fn sanitize_ident(raw: &str, spec: &IdentSpec) -> String {
    let words = split_ident_words(raw);
    if words.is_empty() {
        return String::from(spec.fallback);
    }
    let mut ident = match spec.case {
        IdentCase::UpperCamel => join_camel(&words, true),
        IdentCase::LowerCamel => join_camel(&words, false),
        IdentCase::Snake => words.join("_"),
        IdentCase::WitKebab => {
            let mut segments: Vec<String> = Vec::with_capacity(words.len());
            for word in words {
                if word.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                    if let Some(prev) = segments.last_mut() {
                        prev.push_str(&word);
                    } else {
                        segments.push(format!("{}{word}", spec.digit_prefix));
                    }
                } else {
                    segments.push(word);
                }
            }
            segments.join("-")
        }
    };
    if !matches!(spec.case, IdentCase::WitKebab)
        && ident.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        ident.insert_str(0, spec.digit_prefix);
    }
    if spec.keywords.contains(&ident.as_str()) {
        ident.push_str(spec.kw_suffix);
    }
    ident
}

fn split_ident_words(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let (mut words, mut current) = (Vec::new(), String::new());
    for (idx, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(core::mem::take(&mut current));
            }
            continue;
        }
        if ch.is_ascii_uppercase() && !current.is_empty() {
            let prev = chars[idx - 1];
            let next_lower = chars.get(idx + 1).is_some_and(char::is_ascii_lowercase);
            if prev.is_ascii_lowercase() || prev.is_ascii_digit() || (prev.is_ascii_uppercase() && next_lower) {
                words.push(core::mem::take(&mut current));
            }
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn join_camel(words: &[String], upper_first: bool) -> String {
    let mut out = String::new();
    for (idx, word) in words.iter().enumerate() {
        if idx == 0 && !upper_first {
            out.push_str(word);
        } else if let Some(first) = word.chars().next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(&word[first.len_utf8()..]);
        }
    }
    out
}

fn dedup_ident(base: String, primary_suffix: &str, counter_sep: &str, used: &mut Vec<String>) -> String {
    if !used.contains(&base) {
        used.push(base.clone());
        return base;
    }
    let candidate = format!("{base}{primary_suffix}");
    if !used.contains(&candidate) {
        used.push(candidate.clone());
        return candidate;
    }
    let mut suffix = 1u32;
    loop {
        let next = format!("{candidate}{counter_sep}{suffix}");
        if !used.contains(&next) {
            used.push(next.clone());
            return next;
        }
        suffix += 1;
    }
}

fn sanitize_doc_inline(raw: &str, spec: &TargetSpec) -> String {
    let collapsed: String = raw
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            '\\' if spec.escape_backslash => '/',
            _ => ch,
        })
        .collect();
    match spec.doc_replace {
        Some((from, to)) => collapsed.replace(from, to),
        None => collapsed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_ty(id: u32, name: &str, flags: (bool, bool, bool), layout: (u32, u32, u32)) -> IrTypeInfo {
        IrTypeInfo {
            id: TypeId(id), name: String::from(name),
            is_copy: flags.0, is_linear: flags.1, is_secret: flags.2,
            field_count: layout.0, size_bytes: layout.1, align_bytes: layout.2,
        }
    }

    fn mk_fn(
        fn_def_id: u64,
        name: &str,
        params: &[TypeId],
        ret_type: TypeId,
        effects: &[u32],
        meta: (ZoneTag, bool, UnwindTier),
    ) -> IrFnSig {
        IrFnSig {
            fn_def_id, name: String::from(name),
            param_count: u32::try_from(params.len()).unwrap_or(0),
            param_types: params.to_vec(), ret_type,
            zone: meta.0, forbid_cow_clone: meta.1,
            declared_effects: effects.to_vec(), unwind_tier: meta.2,
        }
    }

    fn assert_contains_all(haystack: &str, needles: &[&str]) {
        for &needle in needles {
            assert!(haystack.contains(needle), "missing expected fragment: {needle}");
        }
    }

    fn sample_module() -> UpqModule {
        let mut module = UpqModule::new("order_book-v2");
        module.intern_default_types();
        module.effect_names.extend([String::from("net.http"), String::from("clock.mono")]);
        module.types.extend([
            mk_ty(10, "OrderEntry", (true, false, false), (3, 24, 8)),
            mk_ty(11, "SecretToken", (false, true, true), (1, 32, 8)),
            mk_ty(12, "ZeroMarker", (true, false, false), (0, 0, 1)),
        ]);
        module.fn_sigs.extend([
            mk_fn(1, "submit_order", &[TypeId(10), TY_STR], TY_U64, &[0, 1], (ZoneTag::ZoneB, true, UnwindTier::TypedErr)),
            mk_fn(2, "computeSpread", &[TY_F64, TY_F64], TY_F64, &[], (ZoneTag::ZoneA, false, UnwindTier::NoUnwind)),
            mk_fn(3, "reset_book", &[], TY_UNIT, &[0], (ZoneTag::ZoneC, false, UnwindTier::HostPanic)),
            mk_fn(99, "__gift_print_i64", &[TY_I64], TY_UNIT, &[], (ZoneTag::ZoneB, false, UnwindTier::NoUnwind)),
        ]);
        module.contracts.extend([
            ContractDef { kind: String::from("invariant"), name: None, expr_src: String::from("bids.len() <= MAX_DEPTH") },
            ContractDef { kind: String::from("requires"), name: Some(String::from("submit_order")), expr_src: String::from("arg0.byte_length == 24") },
        ]);
        module
    }

    #[test]
    fn deterministic_output_across_all_three_targets() {
        let module = sample_module();
        assert_eq!(emit_typescript_dts(&module), emit_typescript_dts(&module));
        assert_eq!(emit_python_typing(&module), emit_python_typing(&module));
        assert_eq!(emit_wit_interface(&module), emit_wit_interface(&module));
    }

    #[test]
    fn typescript_dts_contains_outcome4_records_adapter_and_exports() {
        let ts = emit_typescript_dts(&sample_module());
        assert!(has_balanced_delimiters(&ts, "//"));
        assert_contains_all(&ts, &[
            "export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";",
            "export type Outcome4<T, E = Outcome4Error> =",
            "export interface OrderEntry {",
            "readonly rawBytes: Readonly<Uint8Array>;",
            "export interface ZeroMarker {",
            "readonly zstSentinel: 0;",
            "export interface OrderBookV2HostAdapter {",
            "submitOrder(arg0: OrderEntry, arg1: string): Outcome4<bigint>;",
            "computeSpread(arg0: number, arg1: number): number;",
            "resetBook(): Outcome4<void>;",
            "export declare function submitOrder(",
            "export declare function computeSpread(",
        ]);
        assert!(!ts.contains("__gift_print_i64"));
    }

    #[test]
    fn python_typing_contains_outcome4_dataclasses_protocol_and_stubs() {
        let py = emit_python_typing(&sample_module());
        assert!(has_balanced_delimiters(&py, "#"));
        assert_contains_all(&py, &[
            "from __future__ import annotations",
            "Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]",
            "class Outcome4Error(TypedDict):",
            "@dataclass(frozen=True)",
            "Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt",
            "class OrderEntry:",
            "class SecretToken:",
            "class ZeroMarker:",
            "zst_sentinel: int = 0",
            "class OrderBookV2HostAdapter(Protocol):",
            "def submit_order(self, arg0: OrderEntry, arg1: str) -> Outcome4[int, Outcome4Error]:",
            "def compute_spread(arg0: float, arg1: float) -> float:",
            "def reset_book() -> Outcome4[None, Outcome4Error]:",
        ]);
        assert!(!py.contains("__gift_print_i64"));
    }

    #[test]
    fn wit_interface_contains_package_types_outcome4_records_and_world() {
        let wit = emit_wit_interface(&sample_module());
        assert!(has_balanced_delimiters(&wit, "//"));
        assert_contains_all(&wit, &[
            "package gift:order-book-v2@0.2.0;",
            "interface types {",
            "record outcome4-error {",
            "variant outcome4 {",
            "record order-entry {",
            "record secret-token {",
            "record zero-marker {",
            "zst-sentinel: u8,",
            "world order-book-v2-world {",
            "use types.{outcome4, order-entry, secret-token, zero-marker};",
            "export submit-order: func(arg0: order-entry, arg1: string) -> result<u64, outcome4>;",
            "export compute-spread: func(arg0: f64, arg1: f64) -> f64;",
            "export reset-book: func() -> result<_, outcome4>;",
        ]);
        assert!(!wit.contains("__gift_print_i64"));
    }

    #[test]
    fn identifier_sanitization_handles_casing_digits_and_keywords() {
        let cases: &[(fn(&str) -> String, &[(&str, &str)])] = &[
            (sanitize_ts_type_ident, &[("HTTPServer", "HttpServer"), ("123_order", "Gift123Order"), ("interface", "Interface"), ("", "GiftType")]),
            (sanitize_ts_camel_ident, &[("HTTPServer", "httpServer"), ("submit_order", "submitOrder"), ("class", "classFn"), ("42_run", "fn42Run")]),
            (sanitize_py_type_ident, &[("order-entry", "OrderEntry"), ("None", "NoneType")]),
            (sanitize_py_snake_ident, &[("computeSpread", "compute_spread"), ("async", "async_fn"), ("9_lives", "fn_9_lives")]),
            (sanitize_wit_kebab_ident, &[("HTTPServer", "http-server"), ("order_2_book", "order2-book"), ("123_start", "g123-start"), ("record", "record-item"), ("!!!", "gift-item")]),
        ];
        for &(f, pairs) in cases {
            for &(raw, expected) in pairs {
                assert_eq!(f(raw), expected);
            }
        }
    }

    #[test]
    fn deduplicates_colliding_names_and_handles_empty_module() {
        let mut module = UpqModule::new("");
        module.intern_default_types();
        module.types.extend([
            mk_ty(20, "user_data", (true, false, false), (1, 8, 8)),
            mk_ty(21, "user-data", (true, false, false), (2, 16, 8)),
        ]);
        module.fn_sigs.extend([
            mk_fn(10, "run_step", &[], TY_BOOL, &[], (ZoneTag::ZoneA, false, UnwindTier::NoUnwind)),
            mk_fn(11, "runStep", &[], TY_BOOL, &[], (ZoneTag::ZoneA, false, UnwindTier::NoUnwind)),
        ]);

        let ts = emit_typescript_dts(&module);
        assert!(has_balanced_delimiters(&ts, "//"));
        assert_contains_all(&ts, &[
            "export interface GiftModuleHostAdapter {",
            "export interface UserData {",
            "export interface UserDataT21 {",
            "runStep(): boolean;",
            "runStepFn11(): boolean;",
        ]);

        let py = emit_python_typing(&module);
        assert!(has_balanced_delimiters(&py, "#"));
        assert_contains_all(&py, &[
            "class GiftModuleHostAdapter(Protocol):",
            "class UserData:",
            "class UserDataT21:",
            "def run_step() -> bool:",
            "def run_step_11() -> bool:",
        ]);

        let wit = emit_wit_interface(&module);
        assert!(has_balanced_delimiters(&wit, "//"));
        assert_contains_all(&wit, &[
            "package gift:gift-module@0.2.0;",
            "record user-data {",
            "record user-data-t21 {",
            "export run-step: func() -> bool;",
            "export run-step-f11: func() -> bool;",
        ]);
    }

    #[test]
    fn delimiter_balance_checker_detects_mismatches() {
        assert!(has_balanced_delimiters("export interface Foo { a: (number[]); }", "//"));
        assert!(!has_balanced_delimiters("export interface Foo { a: (number[]; }", "//"));
        assert!(has_balanced_delimiters("def f(x: int) -> None:\n    \"\"\"unclosed { ok\"\"\"\n    pass\n", "#"));
        assert!(!has_balanced_delimiters("def f(x: int -> None:\n    pass\n", "#"));
    }
}
