//! Deterministic Polyglot SDK & Interface Bindgen for Gift `UpqModule` IR.
//!
//! Emits idiomatic, zero-drift bindings directly from [`gift_ir::module::UpqModule`]
//! across three target ecosystems without external crate dependencies or nondeterministic
//! map iteration:
//! 1. TypeScript declaration files (`.d.ts`) via [`emit_typescript_dts`].
//! 2. Python 3.11+ typed modules (`.py`) via [`emit_python_typing`].
//! 3. WebAssembly Component Model WIT interfaces (`.wit`) via [`emit_wit_interface`].

use core::fmt::Write as _;

use gift_ir::module::{
    BuiltinIntrinsic, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

/// Reserved TypeScript / ECMAScript keywords and built-in primitive type names.
const TS_KEYWORDS: &[&str] = &[
    "abstract",
    "any",
    "as",
    "async",
    "await",
    "bigint",
    "boolean",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "declare",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "from",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "module",
    "namespace",
    "never",
    "new",
    "null",
    "number",
    "object",
    "of",
    "package",
    "private",
    "protected",
    "public",
    "readonly",
    "return",
    "static",
    "string",
    "super",
    "switch",
    "symbol",
    "this",
    "throw",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "unknown",
    "var",
    "void",
    "while",
    "with",
    "yield",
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
    "as",
    "async",
    "bool",
    "borrow",
    "char",
    "constructor",
    "enum",
    "error-context",
    "export",
    "f32",
    "f64",
    "flags",
    "from",
    "func",
    "future",
    "import",
    "include",
    "interface",
    "list",
    "option",
    "own",
    "package",
    "record",
    "resource",
    "result",
    "s8",
    "s16",
    "s32",
    "s64",
    "static",
    "stream",
    "string",
    "tuple",
    "type",
    "u8",
    "u16",
    "u32",
    "u64",
    "use",
    "variant",
    "with",
    "world",
];

/// Emits a deterministic TypeScript `.d.ts` declaration file for `module`.
///
/// The generated declaration includes:
/// - `Outcome4Tag`, `Outcome4Error`, and the `Outcome4<T, E>` discriminated union
///   (`"ok" | "fail" | "cancel" | "halt"`).
/// - `readonly` interfaces for every non-primitive [`IrTypeInfo`] in `module.types`.
/// - A typed `<Module>HostAdapter` interface with JSDoc comments covering Zone,
///   Unwind tier, effects, and contracts.
/// - Exported function declarations (`export declare function ...`) with JSDoc comments
///   for every non-builtin [`IrFnSig`] in `module.fn_sigs`.
#[must_use]
pub fn emit_typescript_dts(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let mod_display = module_display_name(module);
    let mod_clean = sanitize_jsdoc_inline(mod_display);
    let adapter_name = format!("{}HostAdapter", sanitize_ts_type_ident(mod_display));

    let _ = writeln!(out, "/**");
    let _ = writeln!(
        out,
        " * Auto-generated Gift TypeScript bindings for `{mod_clean}`."
    );
    let _ = writeln!(
        out,
        " * ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen."
    );
    let _ = writeln!(out, " */");
    let _ = writeln!(out);

    emit_ts_outcome4(&mut out);

    let mut used_types = vec![
        String::from("Outcome4Tag"),
        String::from("Outcome4Error"),
        String::from("Outcome4"),
        adapter_name.clone(),
    ];
    let mut type_name_map: Vec<(TypeId, String)> = Vec::new();

    for info in &module.types {
        if is_primitive_type(info) {
            continue;
        }
        let ident = unique_ts_type_ident(&info.name, info.id, &mut used_types);
        emit_ts_record_interface(&mut out, info, &ident);
        type_name_map.push((info.id, ident));
    }

    let non_builtin_sigs = collect_non_builtin_sigs(module);
    let mut fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    let mut used_fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    for sig in &non_builtin_sigs {
        let name = unique_ts_camel_ident(&sig.name, sig.fn_def_id, &mut used_fn_names);
        fn_names.push(name);
    }

    emit_ts_host_adapter(
        &mut out,
        module,
        mod_display,
        &adapter_name,
        &non_builtin_sigs,
        &fn_names,
        &type_name_map,
    );

    emit_ts_exported_functions(
        &mut out,
        module,
        &non_builtin_sigs,
        &fn_names,
        &type_name_map,
    );

    out
}

/// Emits a deterministic Python 3.11+ typed module for `module`.
///
/// The generated module includes:
/// - `from __future__ import annotations` and standard `typing` / `dataclasses` imports.
/// - `Outcome4Tag` (`Literal["ok", "fail", "cancel", "halt"]`), `Outcome4Error` (`TypedDict`),
///   frozen `@dataclass(frozen=True)` outcome variants, and the `Outcome4[T, E]` type alias.
/// - `@dataclass(frozen=True)` classes for every non-primitive [`IrTypeInfo`] in `module.types`.
/// - A `@runtime_checkable` typed host adapter `Protocol` and module-level function stubs
///   for every non-builtin [`IrFnSig`] in `module.fn_sigs`.
#[must_use]
pub fn emit_python_typing(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let mod_display = module_display_name(module);
    let mod_clean = sanitize_py_doc_inline(mod_display);
    let adapter_name = format!("{}HostAdapter", sanitize_py_type_ident(mod_display));

    let _ = writeln!(
        out,
        "\"\"\"Auto-generated Gift Python 3.11+ typed bindings for `{mod_clean}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen."
    );
    let _ = writeln!(out, "\"\"\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "from __future__ import annotations");
    let _ = writeln!(out);
    let _ = writeln!(out, "from dataclasses import dataclass");
    let _ = writeln!(
        out,
        "from typing import Generic, Literal, Protocol, TypedDict, TypeVar, runtime_checkable"
    );
    let _ = writeln!(out);

    emit_py_outcome4(&mut out);

    let mut used_types = vec![
        String::from("T"),
        String::from("E"),
        String::from("Outcome4Tag"),
        String::from("Outcome4Error"),
        String::from("OutcomeOk"),
        String::from("OutcomeFail"),
        String::from("OutcomeCancel"),
        String::from("OutcomeHalt"),
        String::from("Outcome4"),
        adapter_name.clone(),
    ];
    let mut type_name_map: Vec<(TypeId, String)> = Vec::new();

    for info in &module.types {
        if is_primitive_type(info) {
            continue;
        }
        let ident = unique_py_type_ident(&info.name, info.id, &mut used_types);
        emit_py_record_dataclass(&mut out, info, &ident);
        type_name_map.push((info.id, ident));
    }

    let non_builtin_sigs = collect_non_builtin_sigs(module);
    let mut fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    let mut used_fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    for sig in &non_builtin_sigs {
        let name = unique_py_snake_ident(&sig.name, sig.fn_def_id, &mut used_fn_names);
        fn_names.push(name);
    }

    emit_py_host_adapter(
        &mut out,
        module,
        mod_display,
        &adapter_name,
        &non_builtin_sigs,
        &fn_names,
        &type_name_map,
    );

    emit_py_function_stubs(
        &mut out,
        module,
        &non_builtin_sigs,
        &fn_names,
        &type_name_map,
    );

    out
}

/// Emits a deterministic WebAssembly Component Model WIT (`.wit`) package for `module`.
///
/// The generated WIT file includes:
/// - `package gift:<mod>@0.2.0;`
/// - `interface types` containing `record outcome4-error`, `variant outcome4`, and
///   kebab-case `record` definitions for every non-primitive [`IrTypeInfo`] in `module.types`.
/// - `world <mod>-world` importing shared types from `interface types` and exporting
///   every non-builtin [`IrFnSig`] in `module.fn_sigs`.
#[must_use]
pub fn emit_wit_interface(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let mod_display = module_display_name(module);
    let mod_clean = sanitize_wit_doc_inline(mod_display);
    let pkg_mod = sanitize_wit_kebab_ident(mod_display);

    let _ = writeln!(
        out,
        "// Auto-generated Gift WebAssembly Component Model WIT interface for `{mod_clean}`."
    );
    let _ = writeln!(
        out,
        "// ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "package gift:{pkg_mod}@0.2.0;");
    let _ = writeln!(out);

    let mut used_types = vec![String::from("outcome4-error"), String::from("outcome4")];
    let mut type_name_map: Vec<(TypeId, String)> = Vec::new();
    let mut record_entries: Vec<(&IrTypeInfo, String)> = Vec::new();

    for info in &module.types {
        if is_primitive_type(info) {
            continue;
        }
        let ident = unique_wit_type_ident(&info.name, info.id, &mut used_types);
        type_name_map.push((info.id, ident.clone()));
        record_entries.push((info, ident));
    }

    emit_wit_types_interface(&mut out, &record_entries);

    let non_builtin_sigs = collect_non_builtin_sigs(module);
    let mut fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    let mut used_fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());
    for sig in &non_builtin_sigs {
        let name = unique_wit_fn_ident(&sig.name, sig.fn_def_id, &mut used_fn_names);
        fn_names.push(name);
    }

    emit_wit_world(
        &mut out,
        module,
        &pkg_mod,
        &non_builtin_sigs,
        &fn_names,
        &type_name_map,
    );

    out
}

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` TypeScript type name.
#[must_use]
pub fn sanitize_ts_type_ident(raw: &str) -> String {
    let words = split_ident_words(raw);
    let mut ident = join_upper_camel(&words);
    if ident.is_empty() {
        return String::from("GiftType");
    }
    if ident.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        ident.insert_str(0, "Gift");
    }
    if is_ts_keyword(&ident) {
        ident.push_str("Type");
    }
    ident
}

/// Converts an arbitrary identifier into a valid ASCII `lowerCamelCase` TypeScript function name.
#[must_use]
pub fn sanitize_ts_camel_ident(raw: &str) -> String {
    let words = split_ident_words(raw);
    let mut ident = join_lower_camel(&words);
    if ident.is_empty() {
        return String::from("giftFn");
    }
    if ident.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        ident.insert_str(0, "fn");
    }
    if is_ts_keyword(&ident) {
        ident.push_str("Fn");
    }
    ident
}

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` Python class name.
#[must_use]
pub fn sanitize_py_type_ident(raw: &str) -> String {
    let words = split_ident_words(raw);
    let mut ident = join_upper_camel(&words);
    if ident.is_empty() {
        return String::from("GiftType");
    }
    if ident.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        ident.insert_str(0, "Gift");
    }
    if is_python_keyword(&ident) {
        ident.push_str("Type");
    }
    ident
}

/// Converts an arbitrary identifier into a valid ASCII `snake_case` Python identifier.
#[must_use]
pub fn sanitize_py_snake_ident(raw: &str) -> String {
    let words = split_ident_words(raw);
    let mut ident = words.join("_");
    if ident.is_empty() {
        return String::from("gift_fn");
    }
    if ident.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        ident.insert_str(0, "fn_");
    }
    if is_python_keyword(&ident) {
        ident.push_str("_fn");
    }
    ident
}

/// Converts an arbitrary identifier into a valid WebAssembly Component Model WIT
/// `kebab-case` identifier (`[a-z][a-z0-9]*(-[a-z][a-z0-9]*)*`).
#[must_use]
pub fn sanitize_wit_kebab_ident(raw: &str) -> String {
    let words = split_ident_words(raw);
    if words.is_empty() {
        return String::from("gift-item");
    }

    let mut segments: Vec<String> = Vec::with_capacity(words.len());
    for word in words {
        if word.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            if let Some(prev) = segments.last_mut() {
                prev.push_str(&word);
            } else {
                segments.push(format!("g{word}"));
            }
        } else {
            segments.push(word);
        }
    }

    let mut ident = segments.join("-");
    if is_wit_keyword(&ident) {
        ident.push_str("-item");
    }
    ident
}

/// Returns `true` if all `{}` / `()` / `[]` delimiters in `src` are balanced
/// outside string literals and comments (`//` + `/* */` or `#` + `"""..."""`).
#[must_use]
pub fn has_balanced_delimiters(src: &str, line_comment: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut idx = 0usize;
    let is_c_style = line_comment == "//";
    let is_hash_style = line_comment == "#";

    while idx < chars.len() {
        let ch = chars[idx];

        if is_c_style && ch == '/' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
            idx += 2;
            while idx < chars.len() && chars[idx] != '\n' {
                idx += 1;
            }
            continue;
        }

        if is_c_style && ch == '/' && idx + 1 < chars.len() && chars[idx + 1] == '*' {
            idx += 2;
            let mut closed = false;
            while idx + 1 < chars.len() {
                if chars[idx] == '*' && chars[idx + 1] == '/' {
                    idx += 2;
                    closed = true;
                    break;
                }
                idx += 1;
            }
            if !closed {
                return false;
            }
            continue;
        }

        if is_hash_style && ch == '#' {
            idx += 1;
            while idx < chars.len() && chars[idx] != '\n' {
                idx += 1;
            }
            continue;
        }

        if is_hash_style
            && ch == '"'
            && idx + 2 < chars.len()
            && chars[idx + 1] == '"'
            && chars[idx + 2] == '"'
        {
            idx += 3;
            let mut closed = false;
            while idx + 2 < chars.len() {
                if chars[idx] == '\\' {
                    idx += 2;
                    continue;
                }
                if chars[idx] == '"' && chars[idx + 1] == '"' && chars[idx + 2] == '"' {
                    idx += 3;
                    closed = true;
                    break;
                }
                idx += 1;
            }
            if !closed {
                return false;
            }
            continue;
        }

        if ch == '"' || ch == '\'' {
            let quote = ch;
            idx += 1;
            let mut closed = false;
            while idx < chars.len() {
                if chars[idx] == '\\' {
                    idx += 2;
                    continue;
                }
                if chars[idx] == quote {
                    idx += 1;
                    closed = true;
                    break;
                }
                idx += 1;
            }
            if !closed {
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

// ---------------------------------------------------------------------------
// TypeScript `.d.ts` emission helpers
// ---------------------------------------------------------------------------

fn emit_ts_outcome4(out: &mut String) {
    let _ = writeln!(
        out,
        "/** Canonical 4-state `GFABI1` outcome discriminant tag. */"
    );
    let _ = writeln!(
        out,
        "export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/** Typed failure payload carried by `Outcome4` when `tag === \"fail\"`. */"
    );
    let _ = writeln!(out, "export interface Outcome4Error {{");
    let _ = writeln!(out, "  readonly code: number;");
    let _ = writeln!(out, "  readonly message: string;");
    let _ = writeln!(out, "  readonly payloadLo: bigint;");
    let _ = writeln!(out, "  readonly payloadHi: bigint;");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/** Canonical `GFABI1` 4-state discriminated outcome union. */"
    );
    let _ = writeln!(out, "export type Outcome4<T, E = Outcome4Error> =");
    let _ = writeln!(out, "  | {{ readonly tag: \"ok\"; readonly value: T }}");
    let _ = writeln!(out, "  | {{ readonly tag: \"fail\"; readonly error: E }}");
    let _ = writeln!(
        out,
        "  | {{ readonly tag: \"cancel\"; readonly reason: string }}"
    );
    let _ = writeln!(
        out,
        "  | {{ readonly tag: \"halt\"; readonly code: number; readonly message: string }};"
    );
    let _ = writeln!(out);
}

fn emit_ts_record_interface(out: &mut String, info: &IrTypeInfo, ident: &str) {
    let (eff_size, eff_align, is_zst) = effective_layout(info);
    let raw_name = sanitize_jsdoc_inline(&info.name);

    let _ = writeln!(out, "/**");
    let _ = writeln!(
        out,
        " * `GFABI1` record view for Gift type `{raw_name}` (`TypeId({})`).",
        info.id.raw()
    );
    let _ = writeln!(
        out,
        " * Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes",
        info.field_count
    );
    let _ = writeln!(
        out,
        " * Qualifiers: copy={}, linear={}, secret={}",
        info.is_copy, info.is_linear, info.is_secret
    );
    let _ = writeln!(out, " */");
    let _ = writeln!(out, "export interface {ident} {{");
    if is_zst {
        let _ = writeln!(
            out,
            "  /** Mandatory 1-byte `GFABI1` ZST sentinel (`ZERO-PAD-INVARIANT`). */"
        );
        let _ = writeln!(out, "  readonly zstSentinel: 0;");
    } else {
        let _ = writeln!(
            out,
            "  /** Declaration-order `GFABI1` payload bytes (`ZERO-PAD-INVARIANT`). */"
        );
        let _ = writeln!(out, "  readonly rawBytes: Readonly<Uint8Array>;");
        let _ = writeln!(out, "  /** Canonical `GFABI1` byte size. */");
        let _ = writeln!(out, "  readonly byteLength: {eff_size};");
        let _ = writeln!(out, "  /** Canonical `GFABI1` byte alignment. */");
        let _ = writeln!(out, "  readonly byteAlign: {eff_align};");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_ts_host_adapter(
    out: &mut String,
    module: &UpqModule,
    mod_display: &str,
    adapter_name: &str,
    non_builtin_sigs: &[&IrFnSig],
    fn_names: &[String],
    type_name_map: &[(TypeId, String)],
) {
    let clean_mod = sanitize_jsdoc_inline(mod_display);
    let module_contracts = collect_module_contracts(module, non_builtin_sigs);

    let _ = writeln!(out, "/**");
    let _ = writeln!(
        out,
        " * Typed Zone B/C TypeScript host adapter for Gift module `{clean_mod}`."
    );
    let _ = writeln!(
        out,
        " * Exposes {} non-builtin function binding(s) under `GFABI1`.",
        non_builtin_sigs.len()
    );
    for contract in module_contracts {
        let line = format_contract_text(contract, sanitize_jsdoc_inline);
        let _ = writeln!(out, " * - {line}");
    }
    let _ = writeln!(out, " */");
    let _ = writeln!(out, "export interface {adapter_name} {{");

    for (idx, (sig, method_name)) in non_builtin_sigs.iter().zip(fn_names.iter()).enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        emit_ts_fn_jsdoc(out, "  ", module, sig);
        let params = format_ts_params(module, sig, type_name_map);
        let ret = format_ts_return(module, sig, type_name_map);
        let _ = writeln!(out, "  {method_name}({params}): {ret};");
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_ts_exported_functions(
    out: &mut String,
    module: &UpqModule,
    non_builtin_sigs: &[&IrFnSig],
    fn_names: &[String],
    type_name_map: &[(TypeId, String)],
) {
    for (idx, (sig, fn_name)) in non_builtin_sigs.iter().zip(fn_names.iter()).enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        emit_ts_fn_jsdoc(out, "", module, sig);
        let params = format_ts_params(module, sig, type_name_map);
        let ret = format_ts_return(module, sig, type_name_map);
        let _ = writeln!(out, "export declare function {fn_name}({params}): {ret};");
    }
}

fn emit_ts_fn_jsdoc(out: &mut String, indent: &str, module: &UpqModule, sig: &IrFnSig) {
    let raw_name = sanitize_jsdoc_inline(&sig.name);
    let zone = zone_tag_label(sig.zone);
    let unwind = unwind_tier_label(sig.unwind_tier);
    let effects = format_effects(module, &sig.declared_effects, sanitize_jsdoc_inline);

    let _ = writeln!(out, "{indent}/**");
    let _ = writeln!(
        out,
        "{indent} * Gift binding for `{raw_name}` (`fn_def_id = {}`).",
        sig.fn_def_id
    );
    let _ = writeln!(
        out,
        "{indent} * Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}`",
        sig.forbid_cow_clone
    );
    let _ = writeln!(out, "{indent} * Effects: {effects}");
    for contract in collect_fn_contracts(module, sig) {
        let line = format_contract_text(contract, sanitize_jsdoc_inline);
        let _ = writeln!(out, "{indent} * - {line}");
    }
    let _ = writeln!(out, "{indent} */");
}

fn format_ts_params(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
) -> String {
    let mut parts = Vec::with_capacity(sig.param_types.len());
    for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
        let ts_ty = ts_type_for_id(module, param_ty, type_name_map);
        parts.push(format!("arg{p_idx}: {ts_ty}"));
    }
    parts.join(", ")
}

fn format_ts_return(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
) -> String {
    let base = ts_type_for_id(module, sig.ret_type, type_name_map);
    match sig.unwind_tier {
        UnwindTier::NoUnwind => base,
        UnwindTier::TypedErr | UnwindTier::BoundedAbort | UnwindTier::HostPanic => {
            format!("Outcome4<{base}>")
        }
    }
}

fn ts_type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
) -> String {
    if ty_id == TY_UNIT {
        return String::from("void");
    }
    if ty_id == TY_BOOL {
        return String::from("boolean");
    }
    if ty_id == TY_I64 || ty_id == TY_U64 {
        return String::from("bigint");
    }
    if ty_id == TY_F64 {
        return String::from("number");
    }
    if ty_id == TY_STR {
        return String::from("string");
    }
    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    if let Some(info) = module.type_by_id(ty_id) {
        return sanitize_ts_type_ident(&info.name);
    }
    String::from("bigint")
}

// ---------------------------------------------------------------------------
// Python 3.11+ typing emission helpers
// ---------------------------------------------------------------------------

fn emit_py_outcome4(out: &mut String) {
    let _ = writeln!(out, "T = TypeVar(\"T\")");
    let _ = writeln!(out, "E = TypeVar(\"E\")");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]"
    );
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(out, "class Outcome4Error(TypedDict):");
    let _ = writeln!(
        out,
        "    \"\"\"Typed failure payload carried by `OutcomeFail`.\"\"\""
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    code: int");
    let _ = writeln!(out, "    message: str");
    let _ = writeln!(out, "    payload_lo: int");
    let _ = writeln!(out, "    payload_hi: int");
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(out, "@dataclass(frozen=True)");
    let _ = writeln!(out, "class OutcomeOk(Generic[T]):");
    let _ = writeln!(out, "    \"\"\"Normal successful completion.\"\"\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "    tag: Literal[\"ok\"]");
    let _ = writeln!(out, "    value: T");
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(out, "@dataclass(frozen=True)");
    let _ = writeln!(out, "class OutcomeFail(Generic[E]):");
    let _ = writeln!(out, "    \"\"\"Typed recoverable domain failure.\"\"\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "    tag: Literal[\"fail\"]");
    let _ = writeln!(out, "    error: E");
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(out, "@dataclass(frozen=True)");
    let _ = writeln!(out, "class OutcomeCancel:");
    let _ = writeln!(out, "    \"\"\"Cooperative cancellation.\"\"\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "    tag: Literal[\"cancel\"]");
    let _ = writeln!(out, "    reason: str");
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(out, "@dataclass(frozen=True)");
    let _ = writeln!(out, "class OutcomeHalt:");
    let _ = writeln!(
        out,
        "    \"\"\"Deterministic trap, bounded abort, or contained host panic.\"\"\""
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    tag: Literal[\"halt\"]");
    let _ = writeln!(out, "    code: int");
    let _ = writeln!(out, "    message: str");
    let _ = writeln!(out);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt"
    );
    let _ = writeln!(out);
}

fn emit_py_record_dataclass(out: &mut String, info: &IrTypeInfo, ident: &str) {
    let (eff_size, eff_align, is_zst) = effective_layout(info);
    let raw_name = sanitize_py_doc_inline(&info.name);

    let _ = writeln!(out);
    let _ = writeln!(out, "@dataclass(frozen=True)");
    let _ = writeln!(out, "class {ident}:");
    let _ = writeln!(
        out,
        "    \"\"\"GFABI1 record for Gift type `{raw_name}` (TypeId({})).",
        info.id.raw()
    );
    let _ = writeln!(
        out,
        "    Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes",
        info.field_count
    );
    let _ = writeln!(
        out,
        "    Qualifiers: copy={}, linear={}, secret={}",
        info.is_copy, info.is_linear, info.is_secret
    );
    let _ = writeln!(out, "    \"\"\"");
    let _ = writeln!(out);
    if is_zst {
        let _ = writeln!(out, "    zst_sentinel: int = 0");
    } else {
        let _ = writeln!(out, "    raw_bytes: bytes");
        let _ = writeln!(out, "    byte_length: int = {eff_size}");
        let _ = writeln!(out, "    byte_align: int = {eff_align}");
    }
    let _ = writeln!(out);
}

fn emit_py_host_adapter(
    out: &mut String,
    module: &UpqModule,
    mod_display: &str,
    adapter_name: &str,
    non_builtin_sigs: &[&IrFnSig],
    fn_names: &[String],
    type_name_map: &[(TypeId, String)],
) {
    let clean_mod = sanitize_py_doc_inline(mod_display);
    let module_contracts = collect_module_contracts(module, non_builtin_sigs);

    let _ = writeln!(out);
    let _ = writeln!(out, "@runtime_checkable");
    let _ = writeln!(out, "class {adapter_name}(Protocol):");
    let _ = writeln!(
        out,
        "    \"\"\"Typed Zone B/C Python host adapter for Gift module `{clean_mod}`."
    );
    let _ = writeln!(
        out,
        "    Exposes {} non-builtin function binding(s) under GFABI1.",
        non_builtin_sigs.len()
    );
    for contract in module_contracts {
        let line = format_contract_text(contract, sanitize_py_doc_inline);
        let _ = writeln!(out, "    - {line}");
    }
    let _ = writeln!(out, "    \"\"\"");

    if non_builtin_sigs.is_empty() {
        let _ = writeln!(out, "    ...");
        let _ = writeln!(out);
        return;
    }

    for (sig, method_name) in non_builtin_sigs.iter().zip(fn_names.iter()) {
        let _ = writeln!(out);
        let params = format_py_params(module, sig, type_name_map, true);
        let ret = format_py_return(module, sig, type_name_map);
        let _ = writeln!(out, "    def {method_name}({params}) -> {ret}:");
        emit_py_fn_docstring(out, "        ", module, sig);
        let _ = writeln!(out, "        ...");
    }

    let _ = writeln!(out);
}

fn emit_py_function_stubs(
    out: &mut String,
    module: &UpqModule,
    non_builtin_sigs: &[&IrFnSig],
    fn_names: &[String],
    type_name_map: &[(TypeId, String)],
) {
    for (sig, fn_name) in non_builtin_sigs.iter().zip(fn_names.iter()) {
        let _ = writeln!(out);
        let params = format_py_params(module, sig, type_name_map, false);
        let ret = format_py_return(module, sig, type_name_map);
        let _ = writeln!(out, "def {fn_name}({params}) -> {ret}:");
        emit_py_fn_docstring(out, "    ", module, sig);
        let _ = writeln!(out, "    ...");
        let _ = writeln!(out);
    }
}

fn emit_py_fn_docstring(out: &mut String, indent: &str, module: &UpqModule, sig: &IrFnSig) {
    let raw_name = sanitize_py_doc_inline(&sig.name);
    let zone = zone_tag_label(sig.zone);
    let unwind = unwind_tier_label(sig.unwind_tier);
    let effects = format_effects(module, &sig.declared_effects, sanitize_py_doc_inline);

    let _ = writeln!(
        out,
        "{indent}\"\"\"Gift binding for `{raw_name}` (fn_def_id = {}).",
        sig.fn_def_id
    );
    let _ = writeln!(
        out,
        "{indent}Zone: {zone} | Unwind: {unwind} | Forbid CoW Clone: {}",
        sig.forbid_cow_clone
    );
    let _ = writeln!(out, "{indent}Effects: {effects}");
    for contract in collect_fn_contracts(module, sig) {
        let line = format_contract_text(contract, sanitize_py_doc_inline);
        let _ = writeln!(out, "{indent}- {line}");
    }
    let _ = writeln!(out, "{indent}\"\"\"");
}

fn format_py_params(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
    include_self: bool,
) -> String {
    let mut parts = Vec::with_capacity(sig.param_types.len() + usize::from(include_self));
    if include_self {
        parts.push(String::from("self"));
    }
    for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
        let py_ty = py_type_for_id(module, param_ty, type_name_map);
        parts.push(format!("arg{p_idx}: {py_ty}"));
    }
    parts.join(", ")
}

fn format_py_return(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
) -> String {
    let base = py_type_for_id(module, sig.ret_type, type_name_map);
    match sig.unwind_tier {
        UnwindTier::NoUnwind => base,
        UnwindTier::TypedErr | UnwindTier::BoundedAbort | UnwindTier::HostPanic => {
            format!("Outcome4[{base}, Outcome4Error]")
        }
    }
}

fn py_type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
) -> String {
    if ty_id == TY_UNIT {
        return String::from("None");
    }
    if ty_id == TY_BOOL {
        return String::from("bool");
    }
    if ty_id == TY_I64 || ty_id == TY_U64 {
        return String::from("int");
    }
    if ty_id == TY_F64 {
        return String::from("float");
    }
    if ty_id == TY_STR {
        return String::from("str");
    }
    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    if let Some(info) = module.type_by_id(ty_id) {
        return sanitize_py_type_ident(&info.name);
    }
    String::from("int")
}

// ---------------------------------------------------------------------------
// WebAssembly Component Model WIT emission helpers
// ---------------------------------------------------------------------------

fn emit_wit_types_interface(out: &mut String, record_entries: &[(&IrTypeInfo, String)]) {
    let _ = writeln!(out, "interface types {{");
    let _ = writeln!(
        out,
        "    /// Typed failure payload carried by `outcome4::fail`."
    );
    let _ = writeln!(out, "    record outcome4-error {{");
    let _ = writeln!(out, "        code: u32,");
    let _ = writeln!(out, "        message: string,");
    let _ = writeln!(out, "        payload-lo: u64,");
    let _ = writeln!(out, "        payload-hi: u64,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Canonical `GFABI1` 4-state outcome envelope (`ok`, `fail`, `cancel`, `halt`)."
    );
    let _ = writeln!(out, "    variant outcome4 {{");
    let _ = writeln!(out, "        ok(list<u8>),");
    let _ = writeln!(out, "        fail(outcome4-error),");
    let _ = writeln!(out, "        cancel(string),");
    let _ = writeln!(out, "        halt(u32),");
    let _ = writeln!(out, "    }}");

    for (info, ident) in record_entries {
        let (eff_size, eff_align, is_zst) = effective_layout(info);
        let raw_name = sanitize_wit_doc_inline(&info.name);
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "    /// `GFABI1` record for Gift type `{raw_name}` (`TypeId({})`).",
            info.id.raw()
        );
        let _ = writeln!(
            out,
            "    /// Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes | copy={}, linear={}, secret={}",
            info.field_count, info.is_copy, info.is_linear, info.is_secret
        );
        let _ = writeln!(out, "    record {ident} {{");
        if is_zst {
            let _ = writeln!(out, "        zst-sentinel: u8,");
        } else {
            let _ = writeln!(out, "        raw-bytes: list<u8>,");
            let _ = writeln!(out, "        byte-length: u32,");
            let _ = writeln!(out, "        byte-align: u32,");
        }
        let _ = writeln!(out, "    }}");
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_wit_world(
    out: &mut String,
    module: &UpqModule,
    pkg_mod: &str,
    non_builtin_sigs: &[&IrFnSig],
    fn_names: &[String],
    type_name_map: &[(TypeId, String)],
) {
    let module_contracts = collect_module_contracts(module, non_builtin_sigs);
    let _ = writeln!(
        out,
        "/// WebAssembly Component Model world exporting `{pkg_mod}` functions."
    );
    for contract in module_contracts {
        let line = format_contract_text(contract, sanitize_wit_doc_inline);
        let _ = writeln!(out, "/// - {line}");
    }
    let _ = writeln!(out, "world {pkg_mod}-world {{");

    let mut use_items = vec![String::from("outcome4")];
    for (_, ident) in type_name_map {
        use_items.push(ident.clone());
    }
    let _ = writeln!(out, "    use types.{{{}}};", use_items.join(", "));

    for (sig, fn_name) in non_builtin_sigs.iter().zip(fn_names.iter()) {
        let _ = writeln!(out);
        let raw_name = sanitize_wit_doc_inline(&sig.name);
        let zone = zone_tag_label(sig.zone);
        let unwind = unwind_tier_label(sig.unwind_tier);
        let effects = format_effects(module, &sig.declared_effects, sanitize_wit_doc_inline);

        let _ = writeln!(
            out,
            "    /// Gift export for `{raw_name}` (`fn_def_id = {}`).",
            sig.fn_def_id
        );
        let _ = writeln!(
            out,
            "    /// Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}` | Effects: {effects}",
            sig.forbid_cow_clone
        );
        for contract in collect_fn_contracts(module, sig) {
            let line = format_contract_text(contract, sanitize_wit_doc_inline);
            let _ = writeln!(out, "    /// - {line}");
        }

        let params = format_wit_params(module, sig, type_name_map);
        let ret_clause = format_wit_return_clause(module, sig, type_name_map);
        let _ = writeln!(out, "    export {fn_name}: func({params}){ret_clause};");
    }

    let _ = writeln!(out, "}}");
}

fn format_wit_params(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
) -> String {
    let mut parts = Vec::with_capacity(sig.param_types.len());
    for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
        let wit_ty = wit_type_for_id(module, param_ty, type_name_map);
        parts.push(format!("arg{p_idx}: {wit_ty}"));
    }
    parts.join(", ")
}

fn format_wit_return_clause(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
) -> String {
    match sig.unwind_tier {
        UnwindTier::NoUnwind => {
            if sig.ret_type == TY_UNIT {
                String::new()
            } else {
                let ret_ty = wit_type_for_id(module, sig.ret_type, type_name_map);
                format!(" -> {ret_ty}")
            }
        }
        UnwindTier::TypedErr | UnwindTier::BoundedAbort | UnwindTier::HostPanic => {
            if sig.ret_type == TY_UNIT {
                String::from(" -> result<_, outcome4>")
            } else {
                let ret_ty = wit_type_for_id(module, sig.ret_type, type_name_map);
                format!(" -> result<{ret_ty}, outcome4>")
            }
        }
    }
}

fn wit_type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
) -> String {
    if ty_id == TY_UNIT {
        return String::from("u8");
    }
    if ty_id == TY_BOOL {
        return String::from("bool");
    }
    if ty_id == TY_I64 {
        return String::from("s64");
    }
    if ty_id == TY_U64 {
        return String::from("u64");
    }
    if ty_id == TY_F64 {
        return String::from("f64");
    }
    if ty_id == TY_STR {
        return String::from("string");
    }
    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    if let Some(info) = module.type_by_id(ty_id) {
        return sanitize_wit_kebab_ident(&info.name);
    }
    String::from("u64")
}

// ---------------------------------------------------------------------------
// Shared deterministic IR & identifier helpers
// ---------------------------------------------------------------------------

fn module_display_name(module: &UpqModule) -> &str {
    let trimmed = module.name.trim();
    if trimmed.is_empty() {
        "gift_module"
    } else {
        trimmed
    }
}

fn is_primitive_type(info: &IrTypeInfo) -> bool {
    matches!(
        info.id,
        TY_UNIT | TY_BOOL | TY_I64 | TY_U64 | TY_F64 | TY_STR
    )
}

fn is_builtin_sig(sig: &IrFnSig) -> bool {
    BuiltinIntrinsic::from_name(&sig.name).is_some() || sig.name.starts_with("__gift_")
}

fn collect_non_builtin_sigs(module: &UpqModule) -> Vec<&IrFnSig> {
    module
        .fn_sigs
        .iter()
        .filter(|sig| !is_builtin_sig(sig))
        .collect()
}

fn collect_module_contracts<'a>(
    module: &'a UpqModule,
    non_builtin_sigs: &[&IrFnSig],
) -> Vec<&'a ContractDef> {
    module
        .contracts
        .iter()
        .filter(|c| match c.name.as_deref() {
            None => true,
            Some(target) => !non_builtin_sigs.iter().any(|s| s.name == target),
        })
        .collect()
}

fn collect_fn_contracts<'a>(module: &'a UpqModule, sig: &IrFnSig) -> Vec<&'a ContractDef> {
    module
        .contracts
        .iter()
        .filter(|c| c.name.as_deref() == Some(sig.name.as_str()))
        .collect()
}

fn format_contract_text(contract: &ContractDef, sanitize: fn(&str) -> String) -> String {
    let kind = sanitize(&contract.kind);
    let expr = sanitize(&contract.expr_src);
    if let Some(target) = &contract.name {
        let target_clean = sanitize(target);
        format!("Contract (`{kind}` on `{target_clean}`): `{expr}`")
    } else {
        format!("Contract (`{kind}`): `{expr}`")
    }
}

fn format_effects(
    module: &UpqModule,
    declared_effects: &[u32],
    sanitize: fn(&str) -> String,
) -> String {
    if declared_effects.is_empty() {
        return String::from("none (pure)");
    }
    let mut parts = Vec::with_capacity(declared_effects.len());
    for &idx in declared_effects {
        let name = module
            .effect_names
            .get(idx as usize)
            .map_or_else(|| format!("effect_{idx}"), |s| sanitize(s));
        parts.push(name);
    }
    parts.join(", ")
}

const fn effective_layout(info: &IrTypeInfo) -> (u32, u32, bool) {
    if info.size_bytes == 0 {
        (1, 1, true)
    } else {
        let eff_align = normalize_align(info.align_bytes);
        let eff_size = align_up_pow2(info.size_bytes, eff_align);
        (eff_size, eff_align, false)
    }
}

const fn normalize_align(align: u32) -> u32 {
    if align <= 1 {
        1
    } else if align.is_power_of_two() {
        align
    } else if align > (1u32 << 30) {
        1u32 << 30
    } else {
        align.next_power_of_two()
    }
}

const fn align_up_pow2(size: u32, align: u32) -> u32 {
    let mask = align.saturating_sub(1);
    size.saturating_add(mask) & !mask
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

fn split_ident_words(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();

    for (idx, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(core::mem::take(&mut current));
            }
            continue;
        }

        if ch.is_ascii_uppercase() && !current.is_empty() {
            let prev = chars[idx - 1];
            let next_is_lower = chars
                .get(idx + 1)
                .is_some_and(char::is_ascii_lowercase);
            let prev_is_lower_or_digit = prev.is_ascii_lowercase() || prev.is_ascii_digit();
            let prev_is_upper = prev.is_ascii_uppercase();

            if prev_is_lower_or_digit || (prev_is_upper && next_is_lower) {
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

fn join_upper_camel(words: &[String]) -> String {
    let mut out = String::new();
    for word in words {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn join_lower_camel(words: &[String]) -> String {
    let mut out = String::new();
    for (idx, word) in words.iter().enumerate() {
        if idx == 0 {
            out.push_str(word);
        } else {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
                out.push_str(chars.as_str());
            }
        }
    }
    out
}

fn is_ts_keyword(ident: &str) -> bool {
    TS_KEYWORDS.contains(&ident)
}

fn is_python_keyword(ident: &str) -> bool {
    PYTHON_KEYWORDS.contains(&ident)
}

fn is_wit_keyword(ident: &str) -> bool {
    WIT_KEYWORDS.contains(&ident)
}

fn unique_ts_type_ident(raw: &str, id: TypeId, used: &mut Vec<String>) -> String {
    let base = sanitize_ts_type_ident(raw);
    dedup_ident(base, &format!("T{}", id.raw()), "_", used)
}

fn unique_ts_camel_ident(raw: &str, fn_def_id: u64, used: &mut Vec<String>) -> String {
    let base = sanitize_ts_camel_ident(raw);
    dedup_ident(base, &format!("Fn{fn_def_id}"), "_", used)
}

fn unique_py_type_ident(raw: &str, id: TypeId, used: &mut Vec<String>) -> String {
    let base = sanitize_py_type_ident(raw);
    dedup_ident(base, &format!("T{}", id.raw()), "_", used)
}

fn unique_py_snake_ident(raw: &str, fn_def_id: u64, used: &mut Vec<String>) -> String {
    let base = sanitize_py_snake_ident(raw);
    dedup_ident(base, &format!("_{fn_def_id}"), "_", used)
}

fn unique_wit_type_ident(raw: &str, id: TypeId, used: &mut Vec<String>) -> String {
    let base = sanitize_wit_kebab_ident(raw);
    dedup_ident(base, &format!("-t{}", id.raw()), "-n", used)
}

fn unique_wit_fn_ident(raw: &str, fn_def_id: u64, used: &mut Vec<String>) -> String {
    let base = sanitize_wit_kebab_ident(raw);
    dedup_ident(base, &format!("-f{fn_def_id}"), "-n", used)
}

fn dedup_ident(
    base: String,
    primary_suffix: &str,
    counter_sep: &str,
    used: &mut Vec<String>,
) -> String {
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

fn sanitize_jsdoc_inline(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            _ => ch,
        })
        .collect();
    collapsed.replace("*/", "* /")
}

fn sanitize_py_doc_inline(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            '\\' => '/',
            _ => ch,
        })
        .collect();
    collapsed.replace("\"\"\"", "'''")
}

fn sanitize_wit_doc_inline(raw: &str) -> String {
    raw.chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            _ => ch,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_module() -> UpqModule {
        let mut module = UpqModule::new("order_book-v2");
        module.intern_default_types();
        module.effect_names.push(String::from("net.http"));
        module.effect_names.push(String::from("clock.mono"));

        module.types.push(IrTypeInfo {
            id: TypeId(10),
            name: String::from("OrderEntry"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 3,
            size_bytes: 24,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(11),
            name: String::from("SecretToken"),
            is_copy: false,
            is_linear: true,
            is_secret: true,
            field_count: 1,
            size_bytes: 32,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(12),
            name: String::from("ZeroMarker"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 0,
            size_bytes: 0,
            align_bytes: 1,
        });

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("submit_order"),
            param_count: 2,
            param_types: vec![TypeId(10), TY_STR],
            ret_type: TY_U64,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: true,
            declared_effects: vec![0, 1],
            unwind_tier: UnwindTier::TypedErr,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("computeSpread"),
            param_count: 2,
            param_types: vec![TY_F64, TY_F64],
            ret_type: TY_F64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: vec![],
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 3,
            name: String::from("reset_book"),
            param_count: 0,
            param_types: vec![],
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneC,
            forbid_cow_clone: false,
            declared_effects: vec![0],
            unwind_tier: UnwindTier::HostPanic,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 99,
            name: String::from("__gift_print_i64"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: false,
            declared_effects: vec![],
            unwind_tier: UnwindTier::NoUnwind,
        });

        module.contracts.push(ContractDef {
            kind: String::from("invariant"),
            name: None,
            expr_src: String::from("bids.len() <= MAX_DEPTH"),
        });
        module.contracts.push(ContractDef {
            kind: String::from("requires"),
            name: Some(String::from("submit_order")),
            expr_src: String::from("arg0.byte_length == 24"),
        });

        module
    }

    #[test]
    fn deterministic_output_across_all_three_targets() {
        let module = sample_module();

        let ts_a = emit_typescript_dts(&module);
        let ts_b = emit_typescript_dts(&module);
        assert_eq!(ts_a, ts_b);

        let py_a = emit_python_typing(&module);
        let py_b = emit_python_typing(&module);
        assert_eq!(py_a, py_b);

        let wit_a = emit_wit_interface(&module);
        let wit_b = emit_wit_interface(&module);
        assert_eq!(wit_a, wit_b);
    }

    #[test]
    fn typescript_dts_contains_outcome4_records_adapter_and_exports() {
        let module = sample_module();
        let ts = emit_typescript_dts(&module);

        assert!(has_balanced_delimiters(&ts, "//"));
        assert!(ts.contains("export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";"));
        assert!(ts.contains("export type Outcome4<T, E = Outcome4Error> ="));
        assert!(ts.contains("export interface OrderEntry {"));
        assert!(ts.contains("readonly rawBytes: Readonly<Uint8Array>;"));
        assert!(ts.contains("export interface ZeroMarker {"));
        assert!(ts.contains("readonly zstSentinel: 0;"));
        assert!(ts.contains("export interface OrderBookV2HostAdapter {"));
        assert!(ts.contains("submitOrder(arg0: OrderEntry, arg1: string): Outcome4<bigint>;"));
        assert!(ts.contains("computeSpread(arg0: number, arg1: number): number;"));
        assert!(ts.contains("resetBook(): Outcome4<void>;"));
        assert!(ts.contains("export declare function submitOrder("));
        assert!(ts.contains("export declare function computeSpread("));
        assert!(!ts.contains("__gift_print_i64"));
    }

    #[test]
    fn python_typing_contains_outcome4_dataclasses_protocol_and_stubs() {
        let module = sample_module();
        let py = emit_python_typing(&module);

        assert!(has_balanced_delimiters(&py, "#"));
        assert!(py.contains("from __future__ import annotations"));
        assert!(py.contains("Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]"));
        assert!(py.contains("class Outcome4Error(TypedDict):"));
        assert!(py.contains("@dataclass(frozen=True)"));
        assert!(py.contains("Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt"));
        assert!(py.contains("class OrderEntry:"));
        assert!(py.contains("class SecretToken:"));
        assert!(py.contains("class ZeroMarker:"));
        assert!(py.contains("zst_sentinel: int = 0"));
        assert!(py.contains("class OrderBookV2HostAdapter(Protocol):"));
        assert!(py.contains("def submit_order(self, arg0: OrderEntry, arg1: str) -> Outcome4[int, Outcome4Error]:"));
        assert!(py.contains("def compute_spread(arg0: float, arg1: float) -> float:"));
        assert!(py.contains("def reset_book() -> Outcome4[None, Outcome4Error]:"));
        assert!(!py.contains("__gift_print_i64"));
    }

    #[test]
    fn wit_interface_contains_package_types_outcome4_records_and_world() {
        let module = sample_module();
        let wit = emit_wit_interface(&module);

        assert!(has_balanced_delimiters(&wit, "//"));
        assert!(wit.contains("package gift:order-book-v2@0.2.0;"));
        assert!(wit.contains("interface types {"));
        assert!(wit.contains("record outcome4-error {"));
        assert!(wit.contains("variant outcome4 {"));
        assert!(wit.contains("record order-entry {"));
        assert!(wit.contains("record secret-token {"));
        assert!(wit.contains("record zero-marker {"));
        assert!(wit.contains("zst-sentinel: u8,"));
        assert!(wit.contains("world order-book-v2-world {"));
        assert!(wit.contains("use types.{outcome4, order-entry, secret-token, zero-marker};"));
        assert!(wit.contains(
            "export submit-order: func(arg0: order-entry, arg1: string) -> result<u64, outcome4>;"
        ));
        assert!(wit.contains("export compute-spread: func(arg0: f64, arg1: f64) -> f64;"));
        assert!(wit.contains("export reset-book: func() -> result<_, outcome4>;"));
        assert!(!wit.contains("__gift_print_i64"));
    }

    #[test]
    fn identifier_sanitization_handles_casing_digits_and_keywords() {
        assert_eq!(sanitize_ts_type_ident("HTTPServer"), "HttpServer");
        assert_eq!(sanitize_ts_type_ident("123_order"), "Gift123Order");
        assert_eq!(sanitize_ts_type_ident("interface"), "Interface");
        assert_eq!(sanitize_ts_type_ident(""), "GiftType");

        assert_eq!(sanitize_ts_camel_ident("HTTPServer"), "httpServer");
        assert_eq!(sanitize_ts_camel_ident("submit_order"), "submitOrder");
        assert_eq!(sanitize_ts_camel_ident("class"), "classFn");
        assert_eq!(sanitize_ts_camel_ident("42_run"), "fn42Run");

        assert_eq!(sanitize_py_type_ident("order-entry"), "OrderEntry");
        assert_eq!(sanitize_py_type_ident("None"), "NoneType");
        assert_eq!(sanitize_py_snake_ident("computeSpread"), "compute_spread");
        assert_eq!(sanitize_py_snake_ident("async"), "async_fn");
        assert_eq!(sanitize_py_snake_ident("9_lives"), "fn_9_lives");

        assert_eq!(sanitize_wit_kebab_ident("HTTPServer"), "http-server");
        assert_eq!(sanitize_wit_kebab_ident("order_2_book"), "order2-book");
        assert_eq!(sanitize_wit_kebab_ident("123_start"), "g123-start");
        assert_eq!(sanitize_wit_kebab_ident("record"), "record-item");
        assert_eq!(sanitize_wit_kebab_ident("!!!"), "gift-item");
    }

    #[test]
    fn deduplicates_colliding_names_and_handles_empty_module() {
        let mut module = UpqModule::new("");
        module.intern_default_types();
        module.types.push(IrTypeInfo {
            id: TypeId(20),
            name: String::from("user_data"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 1,
            size_bytes: 8,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(21),
            name: String::from("user-data"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 2,
            size_bytes: 16,
            align_bytes: 8,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 10,
            name: String::from("run_step"),
            param_count: 0,
            param_types: vec![],
            ret_type: TY_BOOL,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: vec![],
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 11,
            name: String::from("runStep"),
            param_count: 0,
            param_types: vec![],
            ret_type: TY_BOOL,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: vec![],
            unwind_tier: UnwindTier::NoUnwind,
        });

        let ts = emit_typescript_dts(&module);
        assert!(has_balanced_delimiters(&ts, "//"));
        assert!(ts.contains("export interface GiftModuleHostAdapter {"));
        assert!(ts.contains("export interface UserData {"));
        assert!(ts.contains("export interface UserDataT21 {"));
        assert!(ts.contains("runStep(): boolean;"));
        assert!(ts.contains("runStepFn11(): boolean;"));

        let py = emit_python_typing(&module);
        assert!(has_balanced_delimiters(&py, "#"));
        assert!(py.contains("class GiftModuleHostAdapter(Protocol):"));
        assert!(py.contains("class UserData:"));
        assert!(py.contains("class UserDataT21:"));
        assert!(py.contains("def run_step() -> bool:"));
        assert!(py.contains("def run_step_11() -> bool:"));

        let wit = emit_wit_interface(&module);
        assert!(has_balanced_delimiters(&wit, "//"));
        assert!(wit.contains("package gift:gift-module@0.2.0;"));
        assert!(wit.contains("record user-data {"));
        assert!(wit.contains("record user-data-t21 {"));
        assert!(wit.contains("export run-step: func() -> bool;"));
        assert!(wit.contains("export run-step-f11: func() -> bool;"));
    }

    #[test]
    fn delimiter_balance_checker_detects_mismatches() {
        assert!(has_balanced_delimiters("export interface Foo { a: (number[]); }", "//"));
        assert!(!has_balanced_delimiters("export interface Foo { a: (number[]; }", "//"));
        assert!(has_balanced_delimiters("def f(x: int) -> None:\n    \"\"\"unclosed { ok\"\"\"\n    pass\n", "#"));
        assert!(!has_balanced_delimiters("def f(x: int -> None:\n    pass\n", "#"));
    }
}
