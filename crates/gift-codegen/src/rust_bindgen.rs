//! Highest-quality Zone B/C Rust 2024 `GFABI1` host-interop bindgen.
//!
//! Emits `#![forbid(unsafe_code)]`, `rustfmt`-clean, `clippy -D warnings`-compliant
//! Rust 2024 bindings directly from [`gift_ir::module::UpqModule`] while keeping
//! 0-`rustc` on the primary Gift compilation path.

use core::fmt::Write as _;

use gift_ir::module::{
    BuiltinIntrinsic, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

/// Strict and reserved Rust 2024 keywords (including `gen`).
const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

/// Emits `#![forbid(unsafe_code)]`, `rustfmt`-clean, `clippy -D warnings`-compliant
/// Rust 2024 Zone B/C `GFABI1` host-interop bindings for `module`.
///
/// The generated source includes:
/// 1. Module documentation covering `GFABI1` stability, `ZERO-PAD-INVARIANT`,
///    and the Zone A/B/C execution boundary.
/// 2. Canonical `Outcome4Tag` (`#[repr(u8)]`) and 24-byte `Outcome4Abi` (`#[repr(C)]`)
///    with compile-time size/alignment assertions and zero-padded constructors.
/// 3. Typed `#[repr(C)]` structs for every non-primitive [`IrTypeInfo`] in `module.types`.
/// 4. An idiomatic `pub trait <ModuleName>HostAdapter` exposing typed methods for
///    every non-builtin [`IrFnSig`] in `module.fn_sigs`, annotated with Zone, Effect,
///    and contract doc comments from `module.contracts`.
#[must_use]
pub fn emit_rust_2024_interop(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let mod_display = if module.name.trim().is_empty() {
        "gift_module"
    } else {
        module.name.trim()
    };
    let adapter_name = format!("{}HostAdapter", sanitize_type_ident(mod_display));

    emit_header(&mut out, mod_display);
    emit_outcome4_abi(&mut out);

    let mut used_type_names = vec![
        String::from("Outcome4Tag"),
        String::from("Outcome4Abi"),
        adapter_name.clone(),
    ];
    let mut type_name_map: Vec<(TypeId, String)> = Vec::new();

    for info in &module.types {
        if is_primitive_type(info) {
            continue;
        }
        let unique_name = unique_type_ident(&info.name, info.id, &mut used_type_names);
        emit_type_struct(&mut out, info, &unique_name);
        type_name_map.push((info.id, unique_name));
    }

    emit_host_adapter_trait(&mut out, module, mod_display, &adapter_name, &type_name_map);

    out
}

/// Converts an arbitrary module or type name into a valid ASCII UpperCamelCase
/// Rust 2024 identifier.
#[must_use]
pub fn sanitize_type_ident(raw: &str) -> String {
    let mut result = String::new();
    let mut capitalize_next = true;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                result.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                result.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }

    if result.is_empty() {
        return String::from("GiftModule");
    }

    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "Gift");
    }

    if is_rust_keyword(&result) {
        result.push_str("Ty");
    }

    result
}

/// Converts an arbitrary function name into a valid ASCII `snake_case` Rust 2024 identifier.
#[must_use]
pub fn sanitize_fn_ident(raw: &str) -> String {
    let mut result = String::new();
    let mut prev_was_sep = true;
    let mut prev_was_lower_or_digit = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !result.is_empty() && !prev_was_sep && prev_was_lower_or_digit {
                    result.push('_');
                }
                result.push(ch.to_ascii_lowercase());
                prev_was_lower_or_digit = false;
            } else {
                result.push(ch);
                prev_was_lower_or_digit = true;
            }
            prev_was_sep = false;
        } else if !prev_was_sep && !result.is_empty() {
            result.push('_');
            prev_was_sep = true;
            prev_was_lower_or_digit = false;
        }
    }

    while result.ends_with('_') {
        result.pop();
    }

    if result.is_empty() {
        return String::from("gift_fn");
    }

    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "fn_");
    }

    if is_rust_keyword(&result) {
        result.push_str("_fn");
    }

    result
}

/// Returns `true` if `ident` is a valid non-keyword ASCII Rust 2024 identifier.
#[must_use]
pub fn is_valid_rust_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if ident == "_" {
        return false;
    }
    if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return false;
    }
    !is_rust_keyword(ident)
}

/// Returns `true` if all `{}` / `()` / `[]` delimiters in `src` are balanced
/// outside string literals and `//` line comments.
#[must_use]
pub fn has_balanced_braces(src: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let bytes = src.as_bytes();
    let mut idx = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    while idx < bytes.len() {
        let ch = bytes[idx] as char;

        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            idx += 1;
            continue;
        }

        if ch == '/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }

        if ch == '"' {
            in_string = true;
            idx += 1;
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

    !in_string && stack.is_empty()
}

fn emit_header(out: &mut String, mod_display: &str) {
    let clean_mod = sanitize_doc_inline(mod_display);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Auto-generated Gift Rust 2024 Zone B/C host-interop bindings for `{clean_mod}`."
    );
    let _ = writeln!(out, "//!");
    let _ = writeln!(out, "//! # ABI & Boundary Guarantees");
    let _ = writeln!(
        out,
        "//! - **`GFABI1` stability**: declaration-order struct layout, zero field reordering,"
    );
    let _ = writeln!(
        out,
        "//!   zero niche compression, 1-byte ZST sentinel, and canonical 24-byte `Outcome4Abi`."
    );
    let _ = writeln!(
        out,
        "//! - **`ZERO-PAD-INVARIANT`**: every padding byte range MUST be zero-initialized"
    );
    let _ = writeln!(out, "//!   before values cross any Zone B/C FFI boundary.");
    let _ = writeln!(out, "//! - **Zone A/B/C boundary**:");
    let _ = writeln!(
        out,
        "//!   - `ZoneA`: deterministic pure core (no host panics, no ambient effects)."
    );
    let _ = writeln!(
        out,
        "//!   - `ZoneB`: effectful/linear host boundary with explicit capability passing."
    );
    let _ = writeln!(
        out,
        "//!   - `ZoneC`: external FFI boundary with strict panic containment into `Outcome4Abi`."
    );
    let _ = writeln!(
        out,
        "//! - **Zero-`rustc` primary path**: generated directly from `UpqModule` IR for"
    );
    let _ = writeln!(
        out,
        "//!   typed Rust 2024 host consumption without invoking `rustc` on Gift builds."
    );
    let _ = writeln!(out);
}

fn emit_outcome4_abi(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Canonical 1-byte `GFABI1` 4-state outcome discriminant."
    );
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub enum Outcome4Tag {{");
    let _ = writeln!(out, "    /// Normal successful completion.");
    let _ = writeln!(out, "    Ok = 0,");
    let _ = writeln!(out, "    /// Typed recoverable domain failure.");
    let _ = writeln!(out, "    Fail = 1,");
    let _ = writeln!(out, "    /// Cooperative cancellation.");
    let _ = writeln!(out, "    Cancel = 2,");
    let _ = writeln!(
        out,
        "    /// Deterministic trap, bounded abort, or contained host panic."
    );
    let _ = writeln!(out, "    Halt = 3,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Canonical 24-byte `GFABI1` outcome envelope enforcing `ZERO-PAD-INVARIANT`."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]");
    let _ = writeln!(out, "pub struct Outcome4Abi {{");
    let _ = writeln!(out, "    /// 4-state outcome discriminant.");
    let _ = writeln!(out, "    pub tag: Outcome4Tag,");
    let _ = writeln!(
        out,
        "    /// Explicit 7-byte zero-initialized padding (`ZERO-PAD-INVARIANT`)."
    );
    let _ = writeln!(out, "    pub _pad: [u8; 7],");
    let _ = writeln!(out, "    /// Low 64 bits of the 16-byte ABI payload.");
    let _ = writeln!(out, "    pub payload_lo: u64,");
    let _ = writeln!(out, "    /// High 64 bits of the 16-byte ABI payload.");
    let _ = writeln!(out, "    pub payload_hi: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);"
    );
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::align_of::<Outcome4Abi>() == 8);"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Outcome4Abi {{");
    emit_outcome_ctor(out, "ok", "Outcome4Tag::Ok", "normal completion");
    let _ = writeln!(out);
    emit_outcome_ctor(out, "fail", "Outcome4Tag::Fail", "typed domain failure");
    let _ = writeln!(out);
    emit_outcome_ctor(out, "cancel", "Outcome4Tag::Cancel", "cancellation");
    let _ = writeln!(out);
    emit_outcome_ctor(out, "halt", "Outcome4Tag::Halt", "halt / contained panic");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_outcome_ctor(out: &mut String, fn_name: &str, tag_expr: &str, desc: &str) {
    let _ = writeln!(
        out,
        "    /// Constructs a zero-padded `Outcome4Abi` for {desc}."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    pub const fn {fn_name}(payload_lo: u64, payload_hi: u64) -> Self {{"
    );
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            tag: {tag_expr},");
    let _ = writeln!(out, "            _pad: [0u8; 7],");
    let _ = writeln!(out, "            payload_lo,");
    let _ = writeln!(out, "            payload_hi,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
}

fn emit_type_struct(out: &mut String, info: &IrTypeInfo, ident: &str) {
    let is_zst = info.size_bytes == 0;
    let eff_align = if is_zst {
        1u32
    } else {
        normalize_align(info.align_bytes)
    };
    let eff_size = if is_zst {
        1u32
    } else {
        align_up_pow2(info.size_bytes, eff_align)
    };
    let raw_name = sanitize_doc_inline(&info.name);

    let _ = writeln!(
        out,
        "/// `GFABI1` record layout for Gift type `{raw_name}` (`TypeId({})`).",
        info.id.raw()
    );
    let _ = writeln!(
        out,
        "/// - Fields: `{}` | Size: `{eff_size}` bytes | Align: `{eff_align}` bytes",
        info.field_count
    );
    let _ = writeln!(
        out,
        "/// - Qualifiers: `copy={}`, `linear={}`, `secret={}`",
        info.is_copy, info.is_linear, info.is_secret
    );
    if is_zst {
        let _ = writeln!(
            out,
            "/// - Zero-sized Gift type lowered to the `GFABI1` 1-byte zero sentinel."
        );
    }
    if info.is_linear {
        let _ = writeln!(
            out,
            "/// - Linear discipline: `Copy` and `Clone` are intentionally omitted."
        );
    }
    if info.is_secret {
        let _ = writeln!(
            out,
            "/// - Secret taint: `Debug`, `Eq`, `PartialEq`, and `Hash` are intentionally omitted."
        );
    }

    if eff_align > 1 {
        let _ = writeln!(out, "#[repr(C, align({eff_align}))]");
    } else {
        let _ = writeln!(out, "#[repr(C)]");
    }

    let derives = derive_list_for_type(info);
    if !derives.is_empty() {
        let _ = writeln!(out, "#[derive({})]", derives.join(", "));
    }

    let _ = writeln!(out, "pub struct {ident} {{");
    if is_zst {
        let _ = writeln!(
            out,
            "    /// Mandatory 1-byte `GFABI1` ZST sentinel (`ZERO-PAD-INVARIANT`)."
        );
        let _ = writeln!(out, "    pub _zst_sentinel: u8,");
    } else {
        let _ = writeln!(
            out,
            "    /// Declaration-order `GFABI1` payload bytes (`ZERO-PAD-INVARIANT`)."
        );
        let _ = writeln!(out, "    pub raw_bytes: [u8; {eff_size}],");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::size_of::<{ident}>() == {eff_size});"
    );
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::align_of::<{ident}>() == {eff_align});"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {ident} {{");
    let _ = writeln!(
        out,
        "    /// Constructs a zero-initialized `{ident}` satisfying `ZERO-PAD-INVARIANT`."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn zeroed() -> Self {{");
    if is_zst {
        let _ = writeln!(out, "        Self {{ _zst_sentinel: 0 }}");
    } else {
        let _ = writeln!(out, "        Self {{ raw_bytes: [0u8; {eff_size}] }}");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_host_adapter_trait(
    out: &mut String,
    module: &UpqModule,
    mod_display: &str,
    adapter_name: &str,
    type_name_map: &[(TypeId, String)],
) {
    let clean_mod = sanitize_doc_inline(mod_display);
    let non_builtin_sigs: Vec<&IrFnSig> = module
        .fn_sigs
        .iter()
        .filter(|sig| !is_builtin_sig(sig))
        .collect();

    let _ = writeln!(
        out,
        "/// Typed Zone B/C Rust 2024 host adapter for Gift module `{clean_mod}`."
    );
    let _ = writeln!(
        out,
        "/// Exposes {} non-builtin function binding(s) under `GFABI1`.",
        non_builtin_sigs.len()
    );

    let module_contracts: Vec<&ContractDef> = module
        .contracts
        .iter()
        .filter(|c| match c.name.as_deref() {
            None => true,
            Some(target) => !non_builtin_sigs.iter().any(|s| s.name == target),
        })
        .collect();

    if !module_contracts.is_empty() {
        let _ = writeln!(out, "///");
        let _ = writeln!(out, "/// # Module Contracts");
        for contract in module_contracts {
            emit_contract_doc_line(out, "", contract);
        }
    }

    let _ = writeln!(out, "pub trait {adapter_name} {{");

    let mut used_fn_names: Vec<String> = Vec::with_capacity(non_builtin_sigs.len());

    for (idx, sig) in non_builtin_sigs.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }

        let method_name = unique_fn_ident(&sig.name, sig.fn_def_id, &mut used_fn_names);
        let raw_sig_name = sanitize_doc_inline(&sig.name);
        let zone_label = zone_tag_label(sig.zone);
        let unwind_label = unwind_tier_label(sig.unwind_tier);
        let effects_label = format_effects(module, &sig.declared_effects);

        let _ = writeln!(
            out,
            "    /// Host binding for `{raw_sig_name}` (`fn_def_id = {}`).",
            sig.fn_def_id
        );
        let _ = writeln!(
            out,
            "    /// - Zone: `{zone_label}` | Unwind: `{unwind_label}` | Forbid CoW Clone: `{}`",
            sig.forbid_cow_clone
        );
        let _ = writeln!(out, "    /// - Effects: {effects_label}");

        let fn_contracts: Vec<&ContractDef> = module
            .contracts
            .iter()
            .filter(|c| c.name.as_deref() == Some(sig.name.as_str()))
            .collect();
        for contract in fn_contracts {
            emit_contract_doc_line(out, "    ", contract);
        }

        let receiver = if sig.zone == ZoneTag::ZoneA && sig.declared_effects.is_empty() {
            "&self"
        } else {
            "&mut self"
        };

        let mut params: Vec<String> = Vec::with_capacity(sig.param_types.len() + 1);
        params.push(String::from(receiver));
        for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
            let rust_ty = rust_type_for_id(module, param_ty, type_name_map, false);
            params.push(format!("arg{p_idx}: {rust_ty}"));
        }

        let ret_suffix = match sig.unwind_tier {
            UnwindTier::NoUnwind => {
                if sig.ret_type == TY_UNIT {
                    String::new()
                } else {
                    let ret_ty = rust_type_for_id(module, sig.ret_type, type_name_map, true);
                    format!(" -> {ret_ty}")
                }
            }
            UnwindTier::TypedErr | UnwindTier::BoundedAbort | UnwindTier::HostPanic => {
                let ret_ty = rust_type_for_id(module, sig.ret_type, type_name_map, true);
                format!(" -> Result<{ret_ty}, Outcome4Abi>")
            }
        };

        let single_line = format!("    fn {method_name}({}){ret_suffix};", params.join(", "));
        if single_line.len() <= 100 {
            let _ = writeln!(out, "{single_line}");
        } else {
            let _ = writeln!(out, "    fn {method_name}(");
            for param in &params {
                let _ = writeln!(out, "        {param},");
            }
            let _ = writeln!(out, "    ){ret_suffix};");
        }
    }

    let _ = writeln!(out, "}}");
}

fn emit_contract_doc_line(out: &mut String, indent: &str, contract: &ContractDef) {
    let kind = sanitize_doc_inline(&contract.kind);
    let expr = sanitize_doc_inline(&contract.expr_src);
    if let Some(target) = &contract.name {
        let target_clean = sanitize_doc_inline(target);
        let _ = writeln!(
            out,
            "{indent}/// - Contract (`{kind}` on `{target_clean}`): `{expr}`"
        );
    } else {
        let _ = writeln!(out, "{indent}/// - Contract (`{kind}`): `{expr}`");
    }
}

fn format_effects(module: &UpqModule, declared_effects: &[u32]) -> String {
    if declared_effects.is_empty() {
        return String::from("`none` (pure)");
    }
    let mut parts = Vec::with_capacity(declared_effects.len());
    for &idx in declared_effects {
        let name = module
            .effect_names
            .get(idx as usize)
            .map(|s| sanitize_doc_inline(s))
            .unwrap_or_else(|| format!("effect_{idx}"));
        parts.push(format!("`{name}`"));
    }
    parts.join(", ")
}

fn rust_type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
    is_return: bool,
) -> String {
    if ty_id == TY_UNIT {
        return String::from("()");
    }
    if ty_id == TY_BOOL {
        return String::from("bool");
    }
    if ty_id == TY_I64 {
        return String::from("i64");
    }
    if ty_id == TY_U64 {
        return String::from("u64");
    }
    if ty_id == TY_F64 {
        return String::from("f64");
    }
    if ty_id == TY_STR {
        return if is_return {
            String::from("String")
        } else {
            String::from("&str")
        };
    }

    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }

    if let Some(info) = module.type_by_id(ty_id) {
        return sanitize_type_ident(&info.name);
    }

    String::from("u64")
}

fn derive_list_for_type(info: &IrTypeInfo) -> Vec<&'static str> {
    let mut derives = Vec::new();
    if !info.is_secret {
        derives.push("Debug");
    }
    if !info.is_linear {
        if info.is_copy {
            derives.push("Copy");
        }
        derives.push("Clone");
    }
    if !info.is_secret {
        derives.push("Eq");
        derives.push("PartialEq");
        derives.push("Hash");
    }
    derives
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

fn is_rust_keyword(ident: &str) -> bool {
    RUST_2024_KEYWORDS.contains(&ident)
}

fn unique_type_ident(raw: &str, id: TypeId, used: &mut Vec<String>) -> String {
    let base = sanitize_type_ident(raw);
    if !used.contains(&base) {
        used.push(base.clone());
        return base;
    }
    let candidate = format!("{base}T{}", id.raw());
    if !used.contains(&candidate) {
        used.push(candidate.clone());
        return candidate;
    }
    let mut suffix = 1u32;
    loop {
        let next = format!("{candidate}_{suffix}");
        if !used.contains(&next) {
            used.push(next.clone());
            return next;
        }
        suffix += 1;
    }
}

fn unique_fn_ident(raw: &str, fn_def_id: u64, used: &mut Vec<String>) -> String {
    let base = sanitize_fn_ident(raw);
    if !used.contains(&base) {
        used.push(base.clone());
        return base;
    }
    let candidate = format!("{base}_{fn_def_id}");
    if !used.contains(&candidate) {
        used.push(candidate.clone());
        return candidate;
    }
    let mut suffix = 1u32;
    loop {
        let next = format!("{candidate}_{suffix}");
        if !used.contains(&next) {
            used.push(next.clone());
            return next;
        }
        suffix += 1;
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

fn sanitize_doc_inline(raw: &str) -> String {
    raw.chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            '`' => '\'',
            _ => ch,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_module() -> UpqModule {
        let mut module = UpqModule::new("ledger_transfer");
        module.intern_default_types();

        module.types.push(IrTypeInfo {
            id: TypeId(10),
            name: String::from("AccountSnapshot"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 3,
            size_bytes: 20,
            align_bytes: 8,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(11),
            name: String::from("CapabilityToken"),
            is_copy: false,
            is_linear: true,
            is_secret: false,
            field_count: 0,
            size_bytes: 0,
            align_bytes: 1,
        });
        module.types.push(IrTypeInfo {
            id: TypeId(12),
            name: String::from("SessionKey"),
            is_copy: false,
            is_linear: true,
            is_secret: true,
            field_count: 1,
            size_bytes: 32,
            align_bytes: 8,
        });

        module.effect_names.push(String::from("LedgerWrite"));
        module.effect_names.push(String::from("AuditLog"));

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("__gift_print_i64"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("compute_fee"),
            param_count: 2,
            param_types: vec![TY_U64, TypeId(10)],
            ret_type: TY_U64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 3,
            name: String::from("post_transfer"),
            param_count: 3,
            param_types: vec![TY_STR, TypeId(10), TypeId(11)],
            ret_type: TY_BOOL,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: true,
            declared_effects: vec![0, 1],
            unwind_tier: UnwindTier::TypedErr,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 4,
            name: String::from("seal_payload"),
            param_count: 1,
            param_types: vec![TypeId(12)],
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneC,
            forbid_cow_clone: false,
            declared_effects: vec![1],
            unwind_tier: UnwindTier::HostPanic,
        });

        module.contracts.push(ContractDef {
            kind: String::from("invariant"),
            name: None,
            expr_src: String::from("total_supply == sum(balances)"),
        });
        module.contracts.push(ContractDef {
            kind: String::from("requires"),
            name: Some(String::from("post_transfer")),
            expr_src: String::from("amount > 0"),
        });

        module
    }

    #[test]
    fn emits_forbid_unsafe_repr_c_outcome4_and_balanced_braces() {
        let module = sample_module();
        let emitted = emit_rust_2024_interop(&module);

        assert!(emitted.contains("#![forbid(unsafe_code)]"));
        assert!(emitted.contains("GFABI1"));
        assert!(emitted.contains("ZERO-PAD-INVARIANT"));
        assert!(emitted.contains("#[repr(u8)]"));
        assert!(emitted.contains("pub enum Outcome4Tag"));
        assert!(emitted.contains("#[repr(C)]"));
        assert!(emitted.contains("pub struct Outcome4Abi"));
        assert!(
            emitted.contains("const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);")
        );

        // Non-primitive types emitted with exact GFABI1 size/align assertions.
        assert!(emitted.contains("pub struct AccountSnapshot"));
        assert!(emitted.contains("size_of::<AccountSnapshot>() == 24"));
        assert!(emitted.contains("pub struct CapabilityToken"));
        assert!(emitted.contains("pub _zst_sentinel: u8,"));
        assert!(emitted.contains("pub struct SessionKey"));
        assert!(emitted.contains(
            "Secret taint: `Debug`, `Eq`, `PartialEq`, and `Hash` are intentionally omitted."
        ));

        // Host adapter trait with Zone/Effect/Contract docs and builtin filtering.
        assert!(emitted.contains("pub trait LedgerTransferHostAdapter"));
        assert!(!emitted.contains("fn gift_print_i64"));
        assert!(!emitted.contains("fn __gift_print_i64"));
        assert!(
            emitted.contains("fn compute_fee(&self, arg0: u64, arg1: AccountSnapshot) -> u64;")
        );
        assert!(
            emitted.contains("fn post_transfer(") || emitted.contains("fn post_transfer(&mut self")
        );
        assert!(emitted.contains("-> Result<bool, Outcome4Abi>;"));
        assert!(emitted.contains("-> Result<(), Outcome4Abi>;"));
        assert!(emitted.contains("`LedgerWrite`, `AuditLog`"));
        assert!(emitted.contains("total_supply == sum(balances)"));
        assert!(emitted.contains("amount > 0"));

        assert!(has_balanced_braces(&emitted));
    }

    #[test]
    fn sanitizes_identifiers_and_rust_2024_keywords() {
        assert_eq!(sanitize_type_ident("ledger_transfer"), "LedgerTransfer");
        assert_eq!(sanitize_type_ident("01-core.v2"), "Gift01CoreV2");
        assert_eq!(sanitize_type_ident(""), "GiftModule");
        assert_eq!(sanitize_type_ident("Self"), "SelfTy");

        assert_eq!(sanitize_fn_ident("computeFee"), "compute_fee");
        assert_eq!(sanitize_fn_ident("gen"), "gen_fn");
        assert_eq!(sanitize_fn_ident("match"), "match_fn");
        assert_eq!(sanitize_fn_ident("async"), "async_fn");
        assert_eq!(sanitize_fn_ident("99-bottles"), "fn_99_bottles");
        assert_eq!(sanitize_fn_ident(""), "gift_fn");

        assert!(is_valid_rust_ident("Outcome4Abi"));
        assert!(is_valid_rust_ident("compute_fee"));
        assert!(!is_valid_rust_ident("gen"));
        assert!(!is_valid_rust_ident("123abc"));
        assert!(!is_valid_rust_ident("_"));
        assert!(!is_valid_rust_ident(""));
    }

    #[test]
    fn emitted_declarations_have_valid_unique_identifiers() {
        let mut module = sample_module();
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 99,
            name: String::from("gen"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 100,
            name: String::from("compute-fee"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::BoundedAbort,
        });

        let emitted = emit_rust_2024_interop(&module);
        assert!(has_balanced_braces(&emitted));

        let mut decl_idents = Vec::new();
        for line in emitted.lines() {
            let trimmed = line.trim();
            let maybe_ident = trimmed
                .strip_prefix("pub enum ")
                .or_else(|| trimmed.strip_prefix("pub struct "))
                .or_else(|| trimmed.strip_prefix("pub trait "))
                .or_else(|| trimmed.strip_prefix("fn "))
                .and_then(|rest| {
                    rest.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                        .next()
                });

            if let Some(ident) = maybe_ident {
                assert!(
                    is_valid_rust_ident(ident),
                    "invalid emitted Rust identifier: {ident}"
                );
                decl_idents.push(ident.to_string());
            }
        }

        assert!(decl_idents.contains(&String::from("Outcome4Tag")));
        assert!(decl_idents.contains(&String::from("Outcome4Abi")));
        assert!(decl_idents.contains(&String::from("LedgerTransferHostAdapter")));
        assert!(decl_idents.contains(&String::from("gen_fn")));
        assert!(decl_idents.contains(&String::from("compute_fee_100")));
    }

    #[test]
    fn handles_empty_module_cleanly() {
        let module = UpqModule::new("");
        let emitted = emit_rust_2024_interop(&module);

        assert!(emitted.contains("#![forbid(unsafe_code)]"));
        assert!(emitted.contains("pub struct Outcome4Abi"));
        assert!(emitted.contains("pub trait GiftModuleHostAdapter"));
        assert!(has_balanced_braces(&emitted));
    }
}
