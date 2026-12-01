//! Highest-quality Zone B/C Rust 2024 `GFABI1` host-interop bindgen.
//! Emits `#![forbid(unsafe_code)]`, `rustfmt`-clean, `clippy -D warnings`-compliant
//! Rust 2024 bindings directly from [`gift_ir::module::UpqModule`].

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

/// Primitive Gift `TypeId` -> `(param_rust_type, return_rust_type)` mapping table.
const PRIMITIVE_TYPES: &[(TypeId, &str, &str)] = &[
    (TY_UNIT, "()", "()"),
    (TY_BOOL, "bool", "bool"),
    (TY_I64, "i64", "i64"),
    (TY_U64, "u64", "u64"),
    (TY_F64, "f64", "f64"),
    (TY_STR, "&str", "String"),
];

const HEADER_BODY: &str = concat!(
    "//!\n//! # ABI & Boundary Guarantees\n",
    "//! - **`GFABI1` stability**: declaration-order struct layout, zero field reordering,\n",
    "//!   zero niche compression, 1-byte ZST sentinel, and canonical 24-byte `Outcome4Abi`.\n",
    "//! - **`ZERO-PAD-INVARIANT`**: every padding byte range MUST be zero-initialized\n",
    "//!   before values cross any Zone B/C FFI boundary.\n",
    "//! - **Zone A/B/C boundary**:\n",
    "//!   - `ZoneA`: deterministic pure core (no host panics, no ambient effects).\n",
    "//!   - `ZoneB`: effectful/linear host boundary with explicit capability passing.\n",
    "//!   - `ZoneC`: external FFI boundary with strict panic containment into `Outcome4Abi`.\n",
    "//! - **Zero-`rustc` primary path**: generated directly from `UpqModule` IR for\n",
    "//!   typed Rust 2024 host consumption without invoking `rustc` on Gift builds.\n",
);

const OUTCOME4_DECLS: &str = concat!(
    "/// Canonical 1-byte `GFABI1` 4-state outcome discriminant.\n",
    "#[repr(u8)]\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]\npub enum Outcome4Tag {\n",
    "    /// Normal successful completion.\n    Ok = 0,\n",
    "    /// Typed recoverable domain failure.\n    Fail = 1,\n",
    "    /// Cooperative cancellation.\n    Cancel = 2,\n",
    "    /// Deterministic trap, bounded abort, or contained host panic.\n    Halt = 3,\n}\n\n",
    "/// Canonical 24-byte `GFABI1` outcome envelope enforcing `ZERO-PAD-INVARIANT`.\n",
    "#[repr(C)]\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]\npub struct Outcome4Abi {\n",
    "    /// 4-state outcome discriminant.\n    pub tag: Outcome4Tag,\n",
    "    /// Explicit 7-byte zero-initialized padding (`ZERO-PAD-INVARIANT`).\n    pub _pad: [u8; 7],\n",
    "    /// Low 64 bits of the 16-byte ABI payload.\n    pub payload_lo: u64,\n",
    "    /// High 64 bits of the 16-byte ABI payload.\n    pub payload_hi: u64,\n}\n\n",
    "const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);\n",
    "const _: () = assert!(core::mem::align_of::<Outcome4Abi>() == 8);\n",
);

const OUTCOME4_CTORS: &[(&str, &str, &str)] = &[
    ("ok", "Outcome4Tag::Ok", "normal completion"),
    ("fail", "Outcome4Tag::Fail", "typed domain failure"),
    ("cancel", "Outcome4Tag::Cancel", "cancellation"),
    ("halt", "Outcome4Tag::Halt", "halt / contained panic"),
];

/// Emits `#![forbid(unsafe_code)]`, `rustfmt`-clean, `clippy -D warnings`-compliant
/// Rust 2024 Zone B/C `GFABI1` host-interop bindings for `module`.
#[must_use]
pub fn emit_rust_2024_interop(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let mod_display = match module.name.trim() {
        "" => "gift_module",
        name => name,
    };
    let adapter_name = format!("{}HostAdapter", sanitize_type_ident(mod_display));

    emit_header(&mut out, mod_display);
    emit_outcome4_abi(&mut out);

    let mut used_types = vec![
        String::from("Outcome4Tag"),
        String::from("Outcome4Abi"),
        adapter_name.clone(),
    ];
    let mut type_map: Vec<(TypeId, String)> = Vec::new();
    for info in &module.types {
        if PRIMITIVE_TYPES.iter().any(|(id, _, _)| *id == info.id) {
            continue;
        }
        let ident = unique_ident(
            sanitize_type_ident(&info.name),
            format!("T{}", info.id.raw()),
            &mut used_types,
        );
        emit_type_struct(&mut out, info, &ident);
        type_map.push((info.id, ident));
    }

    emit_host_adapter_trait(&mut out, module, mod_display, &adapter_name, &type_map);
    out
}

/// Fail-closed Rust 2024 bindgen that rejects exporting functions returning a `Secret` type.
///
/// # Errors
/// Returns an error if any non-builtin exported function returns a `Secret`-tainted type.
pub fn emit_rust_2024_interop_checked(module: &UpqModule) -> Result<String, String> {
    for sig in &module.fn_sigs {
        if BuiltinIntrinsic::from_name(&sig.name).is_some() || sig.name.starts_with("__gift_") {
            continue;
        }
        if module.type_by_id(sig.ret_type).is_some_and(|t| t.is_secret) {
            return Err(format!(
                "secret boundary violation: exported function `{}` returns secret type `{}`",
                sig.name,
                module
                    .type_by_id(sig.ret_type)
                    .map_or("Secret", |t| t.name.as_str())
            ));
        }
    }
    Ok(emit_rust_2024_interop(module))
}

/// Converts an arbitrary module or type name into a valid ASCII UpperCamelCase Rust 2024 identifier.
#[must_use]
pub fn sanitize_type_ident(raw: &str) -> String {
    let (mut result, mut cap_next) = (String::new(), true);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            result.push(if cap_next {
                ch.to_ascii_uppercase()
            } else {
                ch
            });
            cap_next = false;
        } else {
            cap_next = true;
        }
    }
    if result.is_empty() {
        return String::from("GiftModule");
    }
    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert_str(0, "Gift");
    }
    if RUST_2024_KEYWORDS.contains(&result.as_str()) {
        result.push_str("Ty");
    }
    result
}

/// Converts an arbitrary function name into a valid ASCII `snake_case` Rust 2024 identifier.
#[must_use]
pub fn sanitize_fn_ident(raw: &str) -> String {
    let (mut result, mut prev_sep, mut prev_ld) = (String::new(), true, false);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if !result.is_empty() && !prev_sep && prev_ld {
                    result.push('_');
                }
                result.push(ch.to_ascii_lowercase());
                prev_ld = false;
            } else {
                result.push(ch);
                prev_ld = true;
            }
            prev_sep = false;
        } else if !prev_sep && !result.is_empty() {
            result.push('_');
            prev_sep = true;
            prev_ld = false;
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
    if RUST_2024_KEYWORDS.contains(&result.as_str()) {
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
    ident != "_"
        && (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && !RUST_2024_KEYWORDS.contains(&ident)
}

/// Returns `true` if all `{}` / `()` / `[]` delimiters in `src` are balanced
/// outside string literals and `//` line comments.
#[must_use]
pub fn has_balanced_braces(src: &str) -> bool {
    let (mut stack, bytes) = (Vec::new(), src.as_bytes());
    let (mut idx, mut in_str, mut esc) = (0usize, false, false);
    while idx < bytes.len() {
        let ch = bytes[idx] as char;
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            idx += 1;
            continue;
        }
        if ch == '/' && bytes.get(idx + 1) == Some(&b'/') {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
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
    !in_str && stack.is_empty()
}

fn emit_header(out: &mut String, mod_display: &str) {
    let clean_mod = sanitize_doc_inline(mod_display);
    let _ = writeln!(
        out,
        "#![forbid(unsafe_code)]\n//! Auto-generated Gift Rust 2024 Zone B/C host-interop bindings for `{clean_mod}`.\n{HEADER_BODY}"
    );
}

fn emit_outcome4_abi(out: &mut String) {
    let _ = writeln!(out, "{OUTCOME4_DECLS}\nimpl Outcome4Abi {{");
    for (idx, &(fn_name, tag_expr, desc)) in OUTCOME4_CTORS.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        let _ = writeln!(
            out,
            "    /// Constructs a zero-padded `Outcome4Abi` for {desc}.\n    #[must_use]\n    pub const fn {fn_name}(payload_lo: u64, payload_hi: u64) -> Self {{\n        Self {{\n            tag: {tag_expr},\n            _pad: [0u8; 7],\n            payload_lo,\n            payload_hi,\n        }}\n    }}"
        );
    }
    let _ = writeln!(out, "}}\n");
}

fn emit_type_struct(out: &mut String, info: &IrTypeInfo, ident: &str) {
    let is_zst = info.size_bytes == 0;
    let eff_align = if is_zst {
        1
    } else {
        normalize_align(info.align_bytes)
    };
    let eff_size = if is_zst {
        1
    } else {
        align_up_pow2(info.size_bytes, eff_align)
    };
    let raw_name = sanitize_doc_inline(&info.name);

    let _ = writeln!(
        out,
        "/// `GFABI1` record layout for Gift type `{raw_name}` (`TypeId({})`).\n/// - Fields: `{}` | Size: `{eff_size}` bytes | Align: `{eff_align}` bytes\n/// - Qualifiers: `copy={}`, `linear={}`, `secret={}`",
        info.id.raw(),
        info.field_count,
        info.is_copy,
        info.is_linear,
        info.is_secret,
    );
    for (flag, note) in [
        (
            is_zst,
            "Zero-sized Gift type lowered to the `GFABI1` 1-byte zero sentinel.",
        ),
        (
            info.is_linear,
            "Linear discipline: `Copy` and `Clone` are intentionally omitted.",
        ),
        (
            info.is_secret,
            "Secret taint: `Debug`, `Eq`, `PartialEq`, and `Hash` are intentionally omitted.",
        ),
    ] {
        if flag {
            let _ = writeln!(out, "/// - {note}");
        }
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
    let (field_doc, field_decl, zero_init) = if is_zst {
        (
            "Mandatory 1-byte `GFABI1` ZST sentinel (`ZERO-PAD-INVARIANT`).",
            String::from("pub _zst_sentinel: u8,"),
            String::from("Self { _zst_sentinel: 0 }"),
        )
    } else if info.is_secret {
        (
            "Encapsulated `Secret` `GFABI1` payload bytes (private; never exposed to public serializers).",
            format!("_redacted_raw_bytes: [u8; {eff_size}],"),
            format!("Self {{ _redacted_raw_bytes: [0u8; {eff_size}] }}"),
        )
    } else {
        (
            "Declaration-order `GFABI1` payload bytes (`ZERO-PAD-INVARIANT`).",
            format!("pub raw_bytes: [u8; {eff_size}],"),
            format!("Self {{ raw_bytes: [0u8; {eff_size}] }}"),
        )
    };
    let _ = writeln!(
        out,
        "pub struct {ident} {{\n    /// {field_doc}\n    {field_decl}\n}}\n\nconst _: () = assert!(core::mem::size_of::<{ident}>() == {eff_size});\nconst _: () = assert!(core::mem::align_of::<{ident}>() == {eff_align});\n\nimpl {ident} {{\n    /// Constructs a zero-initialized `{ident}` satisfying `ZERO-PAD-INVARIANT`.\n    #[must_use]\n    pub const fn zeroed() -> Self {{\n        {zero_init}\n    }}\n}}\n"
    );
}

fn emit_host_adapter_trait(
    out: &mut String,
    module: &UpqModule,
    mod_display: &str,
    adapter_name: &str,
    type_map: &[(TypeId, String)],
) {
    let clean_mod = sanitize_doc_inline(mod_display);
    let non_builtin: Vec<&IrFnSig> = module
        .fn_sigs
        .iter()
        .filter(|s| {
            BuiltinIntrinsic::from_name(&s.name).is_none() && !s.name.starts_with("__gift_")
        })
        .collect();
    let _ = writeln!(
        out,
        "/// Typed Zone B/C Rust 2024 host adapter for Gift module `{clean_mod}`.\n/// Exposes {} non-builtin function binding(s) under `GFABI1`.",
        non_builtin.len()
    );
    let mod_contracts: Vec<&ContractDef> = module
        .contracts
        .iter()
        .filter(|c| {
            c.name
                .as_deref()
                .is_none_or(|t| !non_builtin.iter().any(|s| s.name == t))
        })
        .collect();
    if !mod_contracts.is_empty() {
        let _ = writeln!(out, "///\n/// # Module Contracts");
        for contract in mod_contracts {
            emit_contract_doc_line(out, "", contract);
        }
    }

    let _ = writeln!(out, "pub trait {adapter_name} {{");
    let mut used_fns = Vec::with_capacity(non_builtin.len());
    for (idx, sig) in non_builtin.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        let method = unique_ident(
            sanitize_fn_ident(&sig.name),
            format!("_{}", sig.fn_def_id),
            &mut used_fns,
        );
        let (raw_sig, zone, unwind) = (
            sanitize_doc_inline(&sig.name),
            zone_tag_label(sig.zone),
            unwind_tier_label(sig.unwind_tier),
        );
        let effects = format_effects(module, &sig.declared_effects);
        let _ = writeln!(
            out,
            "    /// Host binding for `{raw_sig}` (`fn_def_id = {}`).\n    /// - Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}`\n    /// - Effects: {effects}",
            sig.fn_def_id, sig.forbid_cow_clone
        );
        for c in module
            .contracts
            .iter()
            .filter(|c| c.name.as_deref() == Some(sig.name.as_str()))
        {
            emit_contract_doc_line(out, "    ", c);
        }

        let recv = if sig.zone == ZoneTag::ZoneA && sig.declared_effects.is_empty() {
            "&self"
        } else {
            "&mut self"
        };
        let mut params = Vec::with_capacity(sig.param_types.len() + 1);
        params.push(String::from(recv));
        for (i, &ty) in sig.param_types.iter().enumerate() {
            params.push(format!(
                "arg{i}: {}",
                rust_type_for_id(module, ty, type_map, false)
            ));
        }
        let ret_suffix = match sig.unwind_tier {
            UnwindTier::NoUnwind if sig.ret_type == TY_UNIT => String::new(),
            UnwindTier::NoUnwind => format!(
                " -> {}",
                rust_type_for_id(module, sig.ret_type, type_map, true)
            ),
            UnwindTier::TypedErr | UnwindTier::BoundedAbort | UnwindTier::HostPanic => {
                format!(
                    " -> Result<{}, Outcome4Abi>",
                    rust_type_for_id(module, sig.ret_type, type_map, true)
                )
            }
        };
        let single_line = format!("    fn {method}({}){ret_suffix};", params.join(", "));
        if single_line.len() <= 100 {
            let _ = writeln!(out, "{single_line}");
        } else {
            let _ = writeln!(out, "    fn {method}(");
            for p in &params {
                let _ = writeln!(out, "        {p},");
            }
            let _ = writeln!(out, "    ){ret_suffix};");
        }
    }
    let _ = writeln!(out, "}}");
}

fn emit_contract_doc_line(out: &mut String, indent: &str, c: &ContractDef) {
    let (kind, expr) = (
        sanitize_doc_inline(&c.kind),
        sanitize_doc_inline(&c.expr_src),
    );
    match &c.name {
        Some(t) => {
            let _ = writeln!(
                out,
                "{indent}/// - Contract (`{kind}` on `{}`): `{expr}`",
                sanitize_doc_inline(t)
            );
        }
        None => {
            let _ = writeln!(out, "{indent}/// - Contract (`{kind}`): `{expr}`");
        }
    }
}

fn format_effects(module: &UpqModule, effects: &[u32]) -> String {
    if effects.is_empty() {
        return String::from("`none` (pure)");
    }
    effects
        .iter()
        .map(|&idx| {
            let name = module
                .effect_names
                .get(idx as usize)
                .map(|s| sanitize_doc_inline(s))
                .unwrap_or_else(|| format!("effect_{idx}"));
            format!("`{name}`")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn rust_type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_map: &[(TypeId, String)],
    is_ret: bool,
) -> String {
    if let Some(&(_, p, r)) = PRIMITIVE_TYPES.iter().find(|(id, _, _)| *id == ty_id) {
        return String::from(if is_ret { r } else { p });
    }
    if let Some((_, ident)) = type_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    module.type_by_id(ty_id).map_or_else(
        || String::from("u64"),
        |info| sanitize_type_ident(&info.name),
    )
}

fn derive_list_for_type(info: &IrTypeInfo) -> Vec<&'static str> {
    let mut d = Vec::new();
    if !info.is_secret {
        d.push("Debug");
    }
    if !info.is_linear {
        if info.is_copy {
            d.push("Copy");
        }
        d.push("Clone");
    }
    if !info.is_secret {
        d.extend_from_slice(&["Eq", "PartialEq", "Hash"]);
    }
    d
}

fn unique_ident(base: String, disambig: String, used: &mut Vec<String>) -> String {
    if !used.contains(&base) {
        used.push(base.clone());
        return base;
    }
    let cand = format!("{base}{disambig}");
    if !used.contains(&cand) {
        used.push(cand.clone());
        return cand;
    }
    let mut s = 1u32;
    loop {
        let next = format!("{cand}_{s}");
        if !used.contains(&next) {
            used.push(next.clone());
            return next;
        }
        s += 1;
    }
}

const fn normalize_align(a: u32) -> u32 {
    if a <= 1 {
        1
    } else if a.is_power_of_two() {
        a
    } else if a > (1u32 << 30) {
        1u32 << 30
    } else {
        a.next_power_of_two()
    }
}

const fn align_up_pow2(size: u32, align: u32) -> u32 {
    let mask = align.saturating_sub(1);
    size.saturating_add(mask) & !mask
}

const fn zone_tag_label(z: ZoneTag) -> &'static str {
    match z {
        ZoneTag::ZoneA => "ZoneA",
        ZoneTag::ZoneB => "ZoneB",
        ZoneTag::ZoneC => "ZoneC",
        ZoneTag::PolyZone => "PolyZone",
    }
}

const fn unwind_tier_label(t: UnwindTier) -> &'static str {
    match t {
        UnwindTier::NoUnwind => "NoUnwind",
        UnwindTier::TypedErr => "TypedErr",
        UnwindTier::BoundedAbort => "BoundedAbort",
        UnwindTier::HostPanic => "HostPanic",
    }
}

fn sanitize_doc_inline(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            '`' => '\'',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_type(
        id: u32,
        name: &str,
        (is_copy, is_linear, is_secret): (bool, bool, bool),
        field_count: u32,
        size_bytes: u32,
        align_bytes: u32,
    ) -> IrTypeInfo {
        IrTypeInfo {
            id: TypeId(id),
            name: String::from(name),
            is_copy,
            is_linear,
            is_secret,
            field_count,
            size_bytes,
            align_bytes,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mk_fn(
        fn_def_id: u64,
        name: &str,
        params: &[TypeId],
        ret_type: TypeId,
        zone: ZoneTag,
        forbid_cow_clone: bool,
        effects: &[u32],
        unwind_tier: UnwindTier,
    ) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: u32::try_from(params.len()).unwrap_or(0),
            param_types: params.to_vec(),
            ret_type,
            zone,
            forbid_cow_clone,
            declared_effects: effects.to_vec(),
            unwind_tier,
        }
    }

    fn sample_module() -> UpqModule {
        let mut m = UpqModule::new("ledger_transfer");
        m.intern_default_types();
        m.types.extend([
            mk_type(10, "AccountSnapshot", (true, false, false), 3, 20, 8),
            mk_type(11, "CapabilityToken", (false, true, false), 0, 0, 1),
            mk_type(12, "SessionKey", (false, true, true), 1, 32, 8),
        ]);
        m.effect_names
            .extend([String::from("LedgerWrite"), String::from("AuditLog")]);
        m.fn_sigs.extend([
            mk_fn(
                1,
                "__gift_print_i64",
                &[TY_I64],
                TY_UNIT,
                ZoneTag::ZoneB,
                false,
                &[],
                UnwindTier::NoUnwind,
            ),
            mk_fn(
                2,
                "compute_fee",
                &[TY_U64, TypeId(10)],
                TY_U64,
                ZoneTag::ZoneA,
                true,
                &[],
                UnwindTier::NoUnwind,
            ),
            mk_fn(
                3,
                "post_transfer",
                &[TY_STR, TypeId(10), TypeId(11)],
                TY_BOOL,
                ZoneTag::ZoneB,
                true,
                &[0, 1],
                UnwindTier::TypedErr,
            ),
            mk_fn(
                4,
                "seal_payload",
                &[TypeId(12)],
                TY_UNIT,
                ZoneTag::ZoneC,
                false,
                &[1],
                UnwindTier::HostPanic,
            ),
        ]);
        m.contracts.extend([
            ContractDef {
                kind: String::from("invariant"),
                name: None,
                expr_src: String::from("total_supply == sum(balances)"),
            },
            ContractDef {
                kind: String::from("requires"),
                name: Some(String::from("post_transfer")),
                expr_src: String::from("amount > 0"),
            },
        ]);
        m
    }

    #[test]
    fn emits_forbid_unsafe_repr_c_outcome4_and_balanced_braces() {
        let emitted = emit_rust_2024_interop(&sample_module());
        for expected in [
            "#![forbid(unsafe_code)]",
            "GFABI1",
            "ZERO-PAD-INVARIANT",
            "#[repr(u8)]",
            "pub enum Outcome4Tag",
            "#[repr(C)]",
            "pub struct Outcome4Abi",
            "const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);",
            "pub struct AccountSnapshot",
            "size_of::<AccountSnapshot>() == 24",
            "pub struct CapabilityToken",
            "pub _zst_sentinel: u8,",
            "pub struct SessionKey",
            "Secret taint: `Debug`, `Eq`, `PartialEq`, and `Hash` are intentionally omitted.",
            "pub trait LedgerTransferHostAdapter",
            "fn compute_fee(&self, arg0: u64, arg1: AccountSnapshot) -> u64;",
            "-> Result<bool, Outcome4Abi>;",
            "-> Result<(), Outcome4Abi>;",
            "`LedgerWrite`, `AuditLog`",
            "total_supply == sum(balances)",
            "amount > 0",
        ] {
            assert!(
                emitted.contains(expected),
                "missing expected fragment: {expected}"
            );
        }
        assert!(!emitted.contains("fn gift_print_i64") && !emitted.contains("fn __gift_print_i64"));
        assert!(
            emitted.contains("fn post_transfer(") || emitted.contains("fn post_transfer(&mut self")
        );
        assert!(has_balanced_braces(&emitted));
    }

    #[test]
    fn sanitizes_identifiers_and_rust_2024_keywords() {
        for (raw, want) in [
            ("ledger_transfer", "LedgerTransfer"),
            ("01-core.v2", "Gift01CoreV2"),
            ("", "GiftModule"),
            ("Self", "SelfTy"),
        ] {
            assert_eq!(sanitize_type_ident(raw), want);
        }
        for (raw, want) in [
            ("computeFee", "compute_fee"),
            ("gen", "gen_fn"),
            ("match", "match_fn"),
            ("async", "async_fn"),
            ("99-bottles", "fn_99_bottles"),
            ("", "gift_fn"),
        ] {
            assert_eq!(sanitize_fn_ident(raw), want);
        }
        for (ident, valid) in [
            ("Outcome4Abi", true),
            ("compute_fee", true),
            ("gen", false),
            ("123abc", false),
            ("_", false),
            ("", false),
        ] {
            assert_eq!(is_valid_rust_ident(ident), valid);
        }
    }

    #[test]
    fn emitted_declarations_have_valid_unique_identifiers() {
        let mut module = sample_module();
        module.fn_sigs.extend([
            mk_fn(
                99,
                "gen",
                &[],
                TY_UNIT,
                ZoneTag::ZoneA,
                false,
                &[],
                UnwindTier::NoUnwind,
            ),
            mk_fn(
                100,
                "compute-fee",
                &[],
                TY_I64,
                ZoneTag::ZoneB,
                false,
                &[],
                UnwindTier::BoundedAbort,
            ),
        ]);
        let emitted = emit_rust_2024_interop(&module);
        assert!(has_balanced_braces(&emitted));

        let decl_idents: Vec<String> = emitted
            .lines()
            .filter_map(|l| {
                let t = l.trim();
                ["pub enum ", "pub struct ", "pub trait ", "fn "]
                    .iter()
                    .find_map(|p| t.strip_prefix(p))
                    .and_then(|r| {
                        r.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                            .next()
                    })
            })
            .map(|id| {
                assert!(
                    is_valid_rust_ident(id),
                    "invalid emitted Rust identifier: {id}"
                );
                id.to_string()
            })
            .collect();

        for expected in [
            "Outcome4Tag",
            "Outcome4Abi",
            "LedgerTransferHostAdapter",
            "gen_fn",
            "compute_fee_100",
        ] {
            assert!(decl_idents.contains(&String::from(expected)));
        }
    }

    #[test]
    fn handles_empty_module_cleanly() {
        let emitted = emit_rust_2024_interop(&UpqModule::new(""));
        for expected in [
            "#![forbid(unsafe_code)]",
            "pub struct Outcome4Abi",
            "pub trait GiftModuleHostAdapter",
        ] {
            assert!(emitted.contains(expected));
        }
        assert!(has_balanced_braces(&emitted));
    }

    #[test]
    fn secret_types_encapsulate_bytes_and_reject_secret_returns() {
        let mut module = sample_module();
        let emitted = emit_rust_2024_interop_checked(&module).expect("no secret return");
        assert!(emitted.contains("_redacted_raw_bytes: [u8; 32],"));
        assert!(!emitted.contains("pub raw_bytes: [u8; 32],"));

        module.fn_sigs.push(mk_fn(
            5,
            "leak_session_key",
            &[],
            TypeId(12),
            ZoneTag::ZoneB,
            false,
            &[],
            UnwindTier::NoUnwind,
        ));
        let err = emit_rust_2024_interop_checked(&module).expect_err("must reject secret return");
        assert!(err.contains("secret boundary violation"));
    }
}
