// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-MASTERPIECE-ERROR-ERGONOMICS)

//! Wave Omega-Rust Track 8 — Zero-Allocation Typed Error Enums for Gift v1 Rust-0 Codegen.
//!
//! Emits idiomatic, zero-allocation Rust 2024 error enums with:
//!
//!   Automatic `Copy` derivation when every variant payload type is `Copy` (falling back to
//!   `Clone`-only when any field is non-`Copy`).
//!
//!   Automatic `#[repr(u8)]` discriminant packing for non-empty fieldless enums with at most
//!   256 variants.
//!
//!   Optional `#[non_exhaustive]` forward-compatibility marker.
//!
//!   Zero-allocation `impl core::fmt::Display` using `f.write_str(...)` for unit variants and
//!   `core::write!(...)` for fielded variants (zero `String` heap allocation).
//!
//!   Native Rust 2024 `#![no_std]`-compatible `impl core::error::Error`.
//!
//!   `pub const fn code(&self) -> &'static str` stable diagnostic code lookup.
//!
//!   `#[cold] #[inline(never)]` constructor helpers to keep hot paths compact and branch-friendly.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Maximum number of fieldless variants eligible for `#[repr(u8)]` discriminant packing.
pub const MAX_REPR_U8_VARIANTS: usize = 256;

// Centralized error-union validation diagnostic codes.
const ERR_UNION_IDENT: &str = "E-ERR-UNION-IDENT";
const ERR_UNION_VARIANT: &str = "E-ERR-UNION-VARIANT";
const ERR_UNION_DUP_VARIANT: &str = "E-ERR-UNION-DUP-VARIANT";
const ERR_UNION_TYPE: &str = "E-ERR-UNION-TYPE";
const ERR_UNION_NOSTD: &str = "E-ERR-UNION-NOSTD";
const ERR_UNION_DUP_LIFT: &str = "E-ERR-UNION-DUP-LIFT";

/// Specification of a single typed error enum variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorVariantSpec {
    /// PascalCase Rust enum variant identifier (e.g. `InvalidAmount`).
    pub name: String,
    /// Stable diagnostic or wire error code (e.g. `E-LEDGER-001`).
    pub code: String,
    /// Static human-readable message template. May reference variant fields via `{field_name}`.
    pub message: String,
    /// Ordered named payload fields as `(field_name, rust_type)` pairs.
    pub fields: Vec<(String, String)>,
}

impl ErrorVariantSpec {
    /// Creates a fieldless (unit) error variant specification.
    #[must_use]
    pub fn unit(
        name: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            code: code.into(),
            message: message.into(),
            fields: Vec::new(),
        }
    }

    /// Creates a fielded error variant specification.
    #[must_use]
    pub fn with_fields(
        name: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
        fields: Vec<(String, String)>,
    ) -> Self {
        Self {
            name: name.into(),
            code: code.into(),
            message: message.into(),
            fields,
        }
    }
}

/// Specification of a zero-allocation Rust 2024 typed error enum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEnumSpec {
    /// PascalCase Rust enum identifier (e.g. `LedgerError`).
    pub enum_name: String,
    /// Whether to annotate the enum with `#[non_exhaustive]`.
    pub non_exhaustive: bool,
    /// Whether the emitted enum must remain strictly `#![no_std]`-compatible.
    pub no_std_compatible: bool,
    /// Ordered list of error variants.
    pub variants: Vec<ErrorVariantSpec>,
}

/// Deterministic structural audit of an [`ErrorEnumSpec`] prior to or alongside codegen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorErgonomicsAudit {
    pub enum_name: String,
    pub variant_count: usize,
    pub is_copy: bool,
    pub is_repr_u8: bool,
    pub is_no_std_clean: bool,
    pub uses_core_error: bool,
    pub cold_constructor_count: usize,
    pub non_copy_fields: Vec<String>,
    pub duplicate_codes: Vec<String>,
    pub duplicate_variants: Vec<String>,
}

/// Splits `input` by `delim` at nesting depth 0 across `<...>`, `(...)`, and `[...]`.
fn split_top_level(input: &str, delim: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut start: usize = 0;

    for (idx, ch) in input.char_indices() {
        match ch {
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            c if c == delim && angle_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                parts.push(input[start..idx].trim());
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(input[start..].trim());
    parts
}

/// Returns `true` when `ty` is conservatively known to implement `core::marker::Copy`
/// without requiring heap allocation.
#[must_use]
pub fn is_copy_field_type(ty: &str) -> bool {
    let t = ty.trim();
    if t.is_empty() {
        return false;
    }
    if t == "()" {
        return true;
    }

    // Shared references `&T` and `&'a T` are always `Copy`; `&mut T` is never `Copy`.
    if let Some(rest) = t.strip_prefix('&') {
        let mut after_ref = rest.trim_start();
        if let Some(after_quote) = after_ref.strip_prefix('\'') {
            let mut end_idx = after_quote.len();
            for (idx, ch) in after_quote.char_indices() {
                if !ch.is_ascii_alphanumeric() && ch != '_' {
                    end_idx = idx;
                    break;
                }
            }
            after_ref = after_quote[end_idx..].trim_start();
        }
        return !(after_ref == "mut" || after_ref.starts_with("mut "));
    }

    // Integer, boolean, and character primitives.
    if matches!(
        t,
        "bool"
            | "char"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
    ) {
        return true;
    }

    // `NonZero*` integer wrappers.
    let stripped_num = t
        .strip_prefix("core::num::")
        .or_else(|| t.strip_prefix("std::num::"))
        .unwrap_or(t);
    if matches!(
        stripped_num,
        "NonZeroU8"
            | "NonZeroU16"
            | "NonZeroU32"
            | "NonZeroU64"
            | "NonZeroU128"
            | "NonZeroUsize"
            | "NonZeroI8"
            | "NonZeroI16"
            | "NonZeroI32"
            | "NonZeroI64"
            | "NonZeroI128"
            | "NonZeroIsize"
    ) {
        return true;
    }

    // `PhantomData<T>` is always `Copy`.
    let stripped_marker = t
        .strip_prefix("core::marker::")
        .or_else(|| t.strip_prefix("std::marker::"))
        .unwrap_or(t);
    if stripped_marker.starts_with("PhantomData<") && stripped_marker.ends_with('>') {
        return true;
    }

    // `Option<T>` is `Copy` when `T` is `Copy`.
    let stripped_opt = t
        .strip_prefix("core::option::")
        .or_else(|| t.strip_prefix("std::option::"))
        .unwrap_or(t);
    if let Some(inner) = stripped_opt
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return is_copy_field_type(inner);
    }

    // `Result<T, E>` is `Copy` when both `T` and `E` are `Copy`.
    let stripped_res = t
        .strip_prefix("core::result::")
        .or_else(|| t.strip_prefix("std::result::"))
        .unwrap_or(t);
    if let Some(inner) = stripped_res
        .strip_prefix("Result<")
        .and_then(|s| s.strip_suffix('>'))
    {
        let parts = split_top_level(inner, ',');
        return parts.len() == 2 && is_copy_field_type(parts[0]) && is_copy_field_type(parts[1]);
    }

    // Fixed-size arrays `[T; N]` are `Copy` when `T` is `Copy`.
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let parts = split_top_level(inner, ';');
        return parts.len() == 2 && !parts[1].is_empty() && is_copy_field_type(parts[0]);
    }

    // Tuples `(T1, T2, ...)` are `Copy` when every element is `Copy`.
    if let Some(inner) = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let parts = split_top_level(inner, ',');
        let mut saw_elem = false;
        for part in parts {
            if part.is_empty() {
                continue;
            }
            saw_elem = true;
            if !is_copy_field_type(part) {
                return false;
            }
        }
        return saw_elem;
    }

    false
}

/// Returns `true` when `ty` references a known heap-allocating or `std`-only type.
fn is_alloc_or_std_type(ty: &str) -> bool {
    let t = ty.trim();
    t.contains("std::")
        || t.contains("alloc::")
        || t == "String"
        || t.starts_with("Vec<")
        || t.starts_with("Box<")
        || t.starts_with("BTreeMap<")
        || t.starts_with("BTreeSet<")
        || t.starts_with("Arc<")
        || t.starts_with("Rc<")
        || t.starts_with("Cow<")
}

/// Returns `true` when `ident` is a Rust 2024 keyword or collides with `code`.
fn is_reserved_constructor_ident(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "code"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

/// Converts a PascalCase enum variant name into a valid Rust 2024 `snake_case` constructor name.
#[must_use]
pub fn variant_constructor_name(variant_name: &str) -> String {
    let chars: Vec<char> = variant_name.chars().collect();
    let mut out = String::with_capacity(variant_name.len() + 4);

    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                let prev = chars[idx - 1];
                let next_is_lower = chars
                    .get(idx + 1)
                    .map(|c| c.is_ascii_lowercase())
                    .unwrap_or(false);
                if (prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next_is_lower))
                    && !out.ends_with('_')
                {
                    out.push('_');
                }
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }

    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        return "err_variant".to_string();
    }
    let starts_with_digit = trimmed
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    if starts_with_digit || is_reserved_constructor_ident(&trimmed) {
        format!("err_{trimmed}")
    } else {
        trimmed
    }
}

/// Escapes a string for safe inclusion inside a Rust double-quoted string literal.
fn escape_rust_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Escapes a single character for inclusion inside a Rust `write!` format string literal.
fn push_escaped_fmt_char(out: &mut String, ch: char) {
    match ch {
        '\\' => out.push_str("\\\\"),
        '"' => out.push_str("\\\""),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '{' => out.push_str("{{"),
        '}' => out.push_str("}}"),
        c => out.push(c),
    }
}

/// Builds a `core::write!` format literal and ordered argument list for a fielded variant.
fn build_fielded_format<'a>(
    variant: &'a ErrorVariantSpec,
) -> (String, Vec<&'a str>, BTreeSet<&'a str>) {
    let mut field_names: BTreeSet<&'a str> = BTreeSet::new();
    for (name, _) in &variant.fields {
        field_names.insert(name.as_str());
    }

    let bytes = variant.message.as_bytes();
    let mut fmt_str = String::with_capacity(variant.message.len() + 32);
    let mut args: Vec<&'a str> = Vec::new();
    let mut used_set: BTreeSet<&'a str> = BTreeSet::new();

    let mut idx: usize = 0;
    while idx < bytes.len() {
        let rest = &variant.message[idx..];
        if rest.starts_with("{{") {
            fmt_str.push_str("{{");
            idx += 2;
            continue;
        }
        if rest.starts_with("}}") {
            fmt_str.push_str("}}");
            idx += 2;
            continue;
        }
        if let Some(close_rel) = rest.strip_prefix('{').and_then(|after| after.find('}')) {
            let candidate = &rest[1..1 + close_rel];
            if !candidate.contains('{')
                && field_names.contains(candidate)
                && let Some(&canonical) = field_names.get(candidate)
            {
                fmt_str.push_str("{}");
                args.push(canonical);
                used_set.insert(canonical);
                idx += 2 + close_rel;
                continue;
            }
        }
        if rest.starts_with('{') {
            fmt_str.push_str("{{");
            idx += 1;
            continue;
        }
        if rest.starts_with('}') {
            fmt_str.push_str("}}");
            idx += 1;
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            push_escaped_fmt_char(&mut fmt_str, ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    if args.is_empty() {
        fmt_str.push_str(" (");
        for (pos, (name, _)) in variant.fields.iter().enumerate() {
            if pos > 0 {
                fmt_str.push_str(", ");
            }
            fmt_str.push_str(name);
            fmt_str.push_str("={}");
            args.push(name.as_str());
            used_set.insert(name.as_str());
        }
        fmt_str.push(')');
    }

    (fmt_str, args, used_set)
}

/// Audits an [`ErrorEnumSpec`] for `Copy` eligibility, `#[repr(u8)]` eligibility,
/// `#![no_std]` cleanliness, and duplicate codes/variants.
#[must_use]
pub fn audit_error_enum_spec(spec: &ErrorEnumSpec) -> ErrorErgonomicsAudit {
    let mut all_copy = true;
    let mut all_fieldless = true;
    let mut is_no_std_clean = true;
    let mut non_copy_fields = Vec::new();
    let mut code_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut variant_counts: BTreeMap<&str, usize> = BTreeMap::new();

    for variant in &spec.variants {
        *code_counts.entry(variant.code.as_str()).or_insert(0) += 1;
        *variant_counts.entry(variant.name.as_str()).or_insert(0) += 1;

        if !variant.fields.is_empty() {
            all_fieldless = false;
        }
        for (field_name, field_ty) in &variant.fields {
            if !is_copy_field_type(field_ty) {
                all_copy = false;
                non_copy_fields.push(format!("{}::{}: {}", variant.name, field_name, field_ty));
            }
            if is_alloc_or_std_type(field_ty) {
                is_no_std_clean = false;
            }
        }
    }

    let mut duplicate_codes = Vec::new();
    for (code, count) in code_counts {
        if count > 1 {
            duplicate_codes.push(code.to_string());
        }
    }

    let mut duplicate_variants = Vec::new();
    for (name, count) in variant_counts {
        if count > 1 {
            duplicate_variants.push(name.to_string());
        }
    }

    let is_repr_u8 =
        all_fieldless && !spec.variants.is_empty() && spec.variants.len() <= MAX_REPR_U8_VARIANTS;

    ErrorErgonomicsAudit {
        enum_name: spec.enum_name.clone(),
        variant_count: spec.variants.len(),
        is_copy: all_copy,
        is_repr_u8,
        is_no_std_clean,
        uses_core_error: true,
        cold_constructor_count: spec.variants.len(),
        non_copy_fields,
        duplicate_codes,
        duplicate_variants,
    }
}

/// Emits a zero-allocation Rust 2024 typed error enum with `Display`, `core::error::Error`,
/// `pub const fn code(&self) -> &'static str`, and `#[cold] #[inline(never)]` constructors.
#[must_use]
pub fn emit_zero_alloc_error_enum(spec: &ErrorEnumSpec) -> String {
    let audit = audit_error_enum_spec(spec);
    let mut out = String::new();

    // 1. Enum header & attributes.
    if spec.no_std_compatible {
        let _ = writeln!(
            out,
            "/// Zero-allocation `#![no_std]`-compatible typed error enum."
        );
    } else {
        let _ = writeln!(out, "/// Zero-allocation typed error enum.");
    }

    if audit.is_copy {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    } else {
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    }

    if spec.non_exhaustive {
        let _ = writeln!(out, "#[non_exhaustive]");
    }

    if audit.is_repr_u8 {
        let _ = writeln!(out, "#[repr(u8)]");
    }

    // 2. Enum definition.
    if spec.variants.is_empty() {
        let _ = writeln!(out, "pub enum {} {{}}", spec.enum_name);
    } else {
        let _ = writeln!(out, "pub enum {} {{", spec.enum_name);
        for variant in &spec.variants {
            if variant.fields.is_empty() {
                let _ = writeln!(out, "    {},", variant.name);
            } else {
                let _ = writeln!(out, "    {} {{", variant.name);
                for (field_name, field_ty) in &variant.fields {
                    let _ = writeln!(out, "        {}: {},", field_name, field_ty.trim());
                }
                let _ = writeln!(out, "    }},");
            }
        }
        let _ = writeln!(out, "}}");
    }
    let _ = writeln!(out);

    // 3. `impl core::fmt::Display` (zero `String` heap allocation).
    let _ = writeln!(out, "impl core::fmt::Display for {} {{", spec.enum_name);
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    if spec.variants.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for variant in &spec.variants {
            if variant.fields.is_empty() {
                let escaped_msg = escape_rust_str(&variant.message);
                let _ = writeln!(
                    out,
                    "            Self::{} => f.write_str(\"{}\"),",
                    variant.name, escaped_msg
                );
            } else {
                let (fmt_str, args, used_set) = build_fielded_format(variant);
                let mut pattern_parts = Vec::new();
                for (field_name, _) in &variant.fields {
                    if used_set.contains(field_name.as_str()) {
                        pattern_parts.push(field_name.as_str());
                    }
                }
                let pattern_suffix = if used_set.len() < variant.fields.len() {
                    if pattern_parts.is_empty() {
                        ".."
                    } else {
                        ", .."
                    }
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "            Self::{} {{ {}{} }} => {{",
                    variant.name,
                    pattern_parts.join(", "),
                    pattern_suffix
                );
                let _ = writeln!(
                    out,
                    "                core::write!(f, \"{}\", {})",
                    fmt_str,
                    args.join(", ")
                );
                let _ = writeln!(out, "            }}");
            }
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // 4. Native Rust 2024 `#![no_std]`-compatible `core::error::Error`.
    let _ = writeln!(out, "impl core::error::Error for {} {{}}", spec.enum_name);
    let _ = writeln!(out);

    // 5. `pub const fn code(&self) -> &'static str` + `#[cold] #[inline(never)]` constructors.
    let _ = writeln!(out, "impl {} {{", spec.enum_name);
    let _ = writeln!(
        out,
        "    /// Returns the stable static error code without heap allocation."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn code(&self) -> &'static str {{");
    if spec.variants.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for variant in &spec.variants {
            let escaped_code = escape_rust_str(&variant.code);
            if variant.fields.is_empty() {
                let _ = writeln!(
                    out,
                    "            Self::{} => \"{}\",",
                    variant.name, escaped_code
                );
            } else {
                let _ = writeln!(
                    out,
                    "            Self::{} {{ .. }} => \"{}\",",
                    variant.name, escaped_code
                );
            }
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");

    let mut used_ctor_names: BTreeSet<String> = BTreeSet::new();
    used_ctor_names.insert("code".to_string());

    for variant in &spec.variants {
        let base_name = variant_constructor_name(&variant.name);
        let mut ctor_name = base_name.clone();
        let mut suffix: usize = 2;
        while !used_ctor_names.insert(ctor_name.clone()) {
            ctor_name = format!("{base_name}_{suffix}");
            suffix += 1;
        }

        let _ = writeln!(out);
        let _ = writeln!(out, "    #[cold]");
        let _ = writeln!(out, "    #[inline(never)]");
        let _ = writeln!(out, "    #[must_use]");
        if variant.fields.is_empty() {
            let _ = writeln!(out, "    pub const fn {}() -> Self {{", ctor_name);
            let _ = writeln!(out, "        Self::{}", variant.name);
            let _ = writeln!(out, "    }}");
        } else {
            let mut params = Vec::with_capacity(variant.fields.len());
            let mut field_inits = Vec::with_capacity(variant.fields.len());
            for (field_name, field_ty) in &variant.fields {
                params.push(format!("{}: {}", field_name, field_ty.trim()));
                field_inits.push(field_name.as_str());
            }
            let _ = writeln!(
                out,
                "    pub const fn {}({}) -> Self {{",
                ctor_name,
                params.join(", ")
            );
            let _ = writeln!(
                out,
                "        Self::{} {{ {} }}",
                variant.name,
                field_inits.join(", ")
            );
            let _ = writeln!(out, "    }}");
        }
    }

    let _ = writeln!(out, "}}");
    out
}

/// Emits a self-contained Rust 2024 source block containing multiple zero-allocation error enums.
#[must_use]
pub fn emit_zero_alloc_error_module(specs: &[ErrorEnumSpec]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated by Gift v1 Rust-0 Error Ergonomics Emitter"
    );
    let _ = writeln!(out, "// @spec(RUST0-MASTERPIECE-ERROR-ERGONOMICS)");
    for (idx, spec) in specs.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out);
        }
        out.push_str(&emit_zero_alloc_error_enum(spec));
    }
    out
}

/// A single internal callee error member merged into a closed internal error union.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalErrorUnionMember {
    /// PascalCase variant identifier on the synthesized union enum (e.g. `Storage`).
    pub variant_name: String,
    /// Lowercase callee/subsystem suffix used to emit `lift_<callee_key>` (e.g. `storage`).
    pub callee_key: String,
    /// Concrete Rust error type wrapped by this variant (e.g. `StorageError`).
    pub error_type: String,
    /// Stable diagnostic code returned by `code(&self)` for this member variant.
    pub code: String,
    /// Static display prefix prepended before the inner error's `Display` output.
    pub message: String,
    /// Whether `error_type` is statically known to implement `Copy`.
    pub is_copy: bool,
    /// Whether `error_type` is `#![no_std]`-clean.
    pub is_no_std_clean: bool,
}

/// Specification of a closed, zero-allocation internal error union enum.
///
/// Auto-mechanizes internal error composition without handwritten `impl From<...>` glue:
/// emits a closed Rust 2024 enum plus direct `#[cold] #[inline(never)] pub const fn lift_<callee>`
/// constructors for each internal callee error type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalErrorUnionSpec {
    /// PascalCase Rust enum identifier (e.g. `TransferInternalError`).
    pub union_name: String,
    /// Whether the emitted union must remain strictly `#![no_std]`-compatible.
    pub no_std_compatible: bool,
    /// Ordered internal callee error members merged into this closed union.
    pub members: Vec<InternalErrorUnionMember>,
}

fn is_valid_rust_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Emits a closed, zero-allocation internal error union enum with direct
/// `#[cold] #[inline(never)] pub const fn lift_<callee>(err: ...) -> Self` helpers
/// and strictly zero `impl From<...>` glue.
pub fn emit_internal_error_union(spec: &InternalErrorUnionSpec) -> Result<String, String> {
    let union_name = spec.union_name.trim();
    if !is_valid_rust_ident(union_name) {
        return Err(format!(
            "{ERR_UNION_IDENT}: invalid internal error union name `{}`",
            spec.union_name
        ));
    }

    let mut seen_variants: BTreeSet<&str> = BTreeSet::new();
    let mut seen_lift_names: BTreeSet<String> = BTreeSet::new();
    let mut all_copy = true;
    let mut normalized_lifts: Vec<String> = Vec::with_capacity(spec.members.len());

    for member in &spec.members {
        let variant_name = member.variant_name.trim();
        if !is_valid_rust_ident(variant_name) {
            return Err(format!(
                "{ERR_UNION_VARIANT}: invalid union variant name `{}` in `{union_name}`",
                member.variant_name
            ));
        }
        if !seen_variants.insert(variant_name) {
            return Err(format!(
                "{ERR_UNION_DUP_VARIANT}: duplicate union variant `{variant_name}` in `{union_name}`"
            ));
        }

        let err_ty = member.error_type.trim();
        if err_ty.is_empty() {
            return Err(format!(
                "{ERR_UNION_TYPE}: empty error type for variant `{variant_name}` in `{union_name}`"
            ));
        }
        if spec.no_std_compatible && (!member.is_no_std_clean || is_alloc_or_std_type(err_ty)) {
            return Err(format!(
                "{ERR_UNION_NOSTD}: member `{variant_name}` (`{err_ty}`) violates `#![no_std]` in `{union_name}`"
            ));
        }

        if !(member.is_copy || is_copy_field_type(err_ty)) {
            all_copy = false;
        }

        let raw_key = if member.callee_key.trim().is_empty() {
            variant_name
        } else {
            member.callee_key.trim()
        };
        let suffix = variant_constructor_name(raw_key);
        let lift_name = format!("lift_{suffix}");
        if !seen_lift_names.insert(lift_name.clone()) {
            return Err(format!(
                "{ERR_UNION_DUP_LIFT}: duplicate lift helper `{lift_name}` in `{union_name}`"
            ));
        }
        normalized_lifts.push(lift_name);
    }

    let mut out = String::new();
    if spec.no_std_compatible {
        let _ = writeln!(
            out,
            "/// Closed zero-allocation `#![no_std]` internal error union (zero `From` glue)."
        );
    } else {
        let _ = writeln!(
            out,
            "/// Closed zero-allocation internal error union (zero `From` glue)."
        );
    }

    if all_copy {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    } else {
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    }

    if spec.members.is_empty() {
        let _ = writeln!(out, "pub enum {union_name} {{}}");
    } else {
        let _ = writeln!(out, "pub enum {union_name} {{");
        for member in &spec.members {
            let _ = writeln!(
                out,
                "    {}({}),",
                member.variant_name.trim(),
                member.error_type.trim()
            );
        }
        let _ = writeln!(out, "}}");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "impl core::fmt::Display for {union_name} {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    if spec.members.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for member in &spec.members {
            let vname = member.variant_name.trim();
            if member.message.trim().is_empty() {
                let _ = writeln!(
                    out,
                    "            Self::{vname}(err) => core::fmt::Display::fmt(err, f),"
                );
            } else {
                let mut escaped_prefix = String::with_capacity(member.message.len());
                for ch in member.message.chars() {
                    push_escaped_fmt_char(&mut escaped_prefix, ch);
                }
                let _ = writeln!(
                    out,
                    "            Self::{vname}(err) => core::write!(f, \"{escaped_prefix}: {{}}\", err),"
                );
            }
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl core::error::Error for {union_name} {{}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl {union_name} {{");
    let _ = writeln!(
        out,
        "    /// Returns the stable static error code without heap allocation."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn code(&self) -> &'static str {{");
    if spec.members.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for member in &spec.members {
            let escaped_code = escape_rust_str(&member.code);
            let _ = writeln!(
                out,
                "            Self::{}(_) => \"{escaped_code}\",",
                member.variant_name.trim()
            );
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");

    for (member, lift_name) in spec.members.iter().zip(normalized_lifts.iter()) {
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[cold]");
        let _ = writeln!(out, "    #[inline(never)]");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(
            out,
            "    pub const fn {lift_name}(err: {}) -> Self {{",
            member.error_type.trim()
        );
        let _ = writeln!(out, "        Self::{}(err)", member.variant_name.trim());
        let _ = writeln!(out, "    }}");
    }

    let _ = writeln!(out, "}}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR_FIXTURE_LEDGER_001: &str = "E-LEDGER-001";
    const ERR_FIXTURE_LEDGER_002: &str = "E-LEDGER-002";
    const ERR_FIXTURE_LEDGER_003: &str = "E-LEDGER-003";
    const ERR_FIXTURE_IO_001: &str = "E-IO-001";
    const ERR_FIXTURE_IO_002: &str = "E-IO-002";
    const ERR_FIXTURE_BOUNDS_001: &str = "E-BOUNDS-001";
    const ERR_FIXTURE_BOUND_256: &str = "E-BOUND-256";
    const ERR_FIXTURE_PARSE_001: &str = "E-PARSE-001";
    const ERR_FIXTURE_KW_1: &str = "E-KW-1";
    const ERR_FIXTURE_KW_2: &str = "E-KW-2";
    const ERR_FIXTURE_KW_3: &str = "E-KW-3";
    const ERR_FIXTURE_AUTH_1: &str = "E-AUTH-1";
    const ERR_FIXTURE_CLK_1: &str = "E-CLK-1";
    const ERR_FIXTURE_XFER_STORAGE: &str = "E-XFER-STORAGE";
    const ERR_FIXTURE_XFER_LEDGER: &str = "E-XFER-LEDGER";
    const ERR_FIXTURE_GW_PAYLOAD: &str = "E-GW-PAYLOAD";
    const ERR_FIXTURE_1: &str = "E-1";
    const ERR_FIXTURE_2: &str = "E-2";
    const ERR_FIXTURE_BOUND_PREFIX: &str = "E-BOUND-";

    #[test]
    fn test_fieldless_copy_repr_u8_enum() {
        let spec = ErrorEnumSpec {
            enum_name: "LedgerError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: vec![
                ErrorVariantSpec::unit(
                    "InsufficientFunds",
                    ERR_FIXTURE_LEDGER_001,
                    "account balance is insufficient",
                ),
                ErrorVariantSpec::unit(
                    "AccountFrozen",
                    ERR_FIXTURE_LEDGER_002,
                    "account is frozen",
                ),
                ErrorVariantSpec::unit(
                    "DuplicateTx",
                    ERR_FIXTURE_LEDGER_003,
                    "duplicate transaction",
                ),
            ],
        };

        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
        assert!(emitted.contains("#[repr(u8)]"));
        assert!(!emitted.contains("#[non_exhaustive]"));
        assert!(emitted.contains("pub enum LedgerError {"));
        assert!(emitted.contains("impl core::fmt::Display for LedgerError {"));
        assert!(emitted.contains(
            "Self::InsufficientFunds => f.write_str(\"account balance is insufficient\"),"
        ));
        assert!(emitted.contains("impl core::error::Error for LedgerError {}"));
        assert!(emitted.contains("pub const fn code(&self) -> &'static str {"));
        assert!(emitted.contains(&format!(
            "Self::AccountFrozen => \"{ERR_FIXTURE_LEDGER_002}\","
        )));
        assert!(emitted.contains("#[cold]\n    #[inline(never)]\n    #[must_use]\n    pub const fn insufficient_funds() -> Self {"));
        assert!(!emitted.contains("std::"));
        assert!(!emitted.contains("String"));
    }

    #[test]
    fn test_non_copy_fields_drops_copy_and_repr_u8() {
        let spec = ErrorEnumSpec {
            enum_name: "IoGatewayError".to_string(),
            non_exhaustive: true,
            no_std_compatible: false,
            variants: vec![
                ErrorVariantSpec::unit("Disconnected", ERR_FIXTURE_IO_001, "peer disconnected"),
                ErrorVariantSpec::with_fields(
                    "InvalidPayload",
                    ERR_FIXTURE_IO_002,
                    "invalid payload received",
                    vec![
                        ("offset".to_string(), "usize".to_string()),
                        ("detail".to_string(), "String".to_string()),
                    ],
                ),
            ],
        };

        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("#[derive(Debug, Clone, PartialEq, Eq)]"));
        assert!(!emitted.contains("Copy"));
        assert!(emitted.contains("#[non_exhaustive]"));
        assert!(!emitted.contains("#[repr(u8)]"));
        assert!(emitted.contains("impl core::error::Error for IoGatewayError {}"));
        assert!(emitted.contains(
            "core::write!(f, \"invalid payload received (offset={}, detail={})\", offset, detail)"
        ));
        assert!(emitted.contains(&format!(
            "Self::InvalidPayload {{ .. }} => \"{ERR_FIXTURE_IO_002}\","
        )));
        assert!(
            emitted
                .contains("pub const fn invalid_payload(offset: usize, detail: String) -> Self {")
        );
    }

    #[test]
    fn test_copy_fields_retains_copy_without_repr_u8() {
        let spec = ErrorEnumSpec {
            enum_name: "BoundsError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: vec![ErrorVariantSpec::with_fields(
                "OutOfRange",
                ERR_FIXTURE_BOUNDS_001,
                "value {actual} exceeds max {limit} (tag={tag})",
                vec![
                    ("actual".to_string(), "u64".to_string()),
                    ("limit".to_string(), "u64".to_string()),
                    ("tag".to_string(), "&'static str".to_string()),
                    ("hint".to_string(), "Option<u32>".to_string()),
                    ("sig".to_string(), "[u8; 4]".to_string()),
                ],
            )],
        };

        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
        assert!(!emitted.contains("#[repr(u8)]"));
        assert!(emitted.contains("Self::OutOfRange { actual, limit, tag, .. } => {"));
        assert!(
            emitted.contains(
                "core::write!(f, \"value {} exceeds max {} (tag={})\", actual, limit, tag)"
            )
        );
        assert!(emitted.contains("impl core::error::Error for BoundsError {}"));
    }

    #[test]
    fn test_repr_u8_boundary_256_vs_257_variants() {
        let mut variants_256 = Vec::with_capacity(256);
        for i in 0..256 {
            variants_256.push(ErrorVariantSpec::unit(
                format!("Err{i}"),
                format!("{ERR_FIXTURE_BOUND_PREFIX}{i:03}"),
                format!("error number {i}"),
            ));
        }
        let spec_256 = ErrorEnumSpec {
            enum_name: "MaxPackedError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: variants_256.clone(),
        };
        let emitted_256 = emit_zero_alloc_error_enum(&spec_256);
        assert!(emitted_256.contains("#[repr(u8)]"));
        assert!(emitted_256.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));

        let mut variants_257 = variants_256;
        variants_257.push(ErrorVariantSpec::unit(
            "Err256",
            ERR_FIXTURE_BOUND_256,
            "error number 256",
        ));
        let spec_257 = ErrorEnumSpec {
            enum_name: "OverflowPackedError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: variants_257,
        };
        let emitted_257 = emit_zero_alloc_error_enum(&spec_257);
        assert!(!emitted_257.contains("#[repr(u8)]"));
        assert!(emitted_257.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
    }

    #[test]
    fn test_display_placeholder_interpolation_and_escaping() {
        let spec = ErrorEnumSpec {
            enum_name: "ParseError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: vec![ErrorVariantSpec::with_fields(
                "BadToken",
                ERR_FIXTURE_PARSE_001,
                "unexpected \"token\" at {line}:{col} (line {line}) with {literal}",
                vec![
                    ("line".to_string(), "u32".to_string()),
                    ("col".to_string(), "u32".to_string()),
                ],
            )],
        };

        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("Self::BadToken { line, col } => {"));
        assert!(emitted.contains(
            "core::write!(f, \"unexpected \\\"token\\\" at {}:{} (line {}) with {{literal}}\", line, col, line)"
        ));
    }

    #[test]
    fn test_cold_constructor_naming_and_keyword_collision() {
        assert_eq!(variant_constructor_name("IOError"), "io_error");
        assert_eq!(
            variant_constructor_name("HTTPServerTimeout"),
            "http_server_timeout"
        );
        assert_eq!(variant_constructor_name("Match"), "err_match");
        assert_eq!(variant_constructor_name("Type"), "err_type");
        assert_eq!(variant_constructor_name("Gen"), "err_gen");
        assert_eq!(variant_constructor_name("Code"), "err_code");

        let spec = ErrorEnumSpec {
            enum_name: "KeywordError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: vec![
                ErrorVariantSpec::unit("Match", ERR_FIXTURE_KW_1, "match failure"),
                ErrorVariantSpec::unit("Code", ERR_FIXTURE_KW_2, "code failure"),
                ErrorVariantSpec::unit("IOError", ERR_FIXTURE_KW_3, "io failure"),
            ],
        };
        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("pub const fn err_match() -> Self {"));
        assert!(emitted.contains("pub const fn err_code() -> Self {"));
        assert!(emitted.contains("pub const fn io_error() -> Self {"));
    }

    #[test]
    fn test_empty_enum_emits_valid_uninhabited_impls() {
        let spec = ErrorEnumSpec {
            enum_name: "InfallibleDomainError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: Vec::new(),
        };

        let emitted = emit_zero_alloc_error_enum(&spec);
        assert!(emitted.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
        assert!(!emitted.contains("#[repr(u8)]"));
        assert!(emitted.contains("pub enum InfallibleDomainError {}"));
        assert!(emitted.contains("match *self {}"));
        assert!(emitted.contains("impl core::error::Error for InfallibleDomainError {}"));
    }

    #[test]
    fn test_audit_error_enum_spec_and_multi_enum_module() {
        let spec_a = ErrorEnumSpec {
            enum_name: "AuthError".to_string(),
            non_exhaustive: true,
            no_std_compatible: true,
            variants: vec![
                ErrorVariantSpec::unit("Expired", ERR_FIXTURE_AUTH_1, "token expired"),
                ErrorVariantSpec::with_fields(
                    "InvalidScope",
                    ERR_FIXTURE_AUTH_1,
                    "scope rejected",
                    vec![("scope".to_string(), "String".to_string())],
                ),
            ],
        };
        let spec_b = ErrorEnumSpec {
            enum_name: "ClockError".to_string(),
            non_exhaustive: false,
            no_std_compatible: true,
            variants: vec![ErrorVariantSpec::with_fields(
                "Skewed",
                ERR_FIXTURE_CLK_1,
                "clock skewed by {delta_ms}ms",
                vec![("delta_ms".to_string(), "i64".to_string())],
            )],
        };

        let audit_a = audit_error_enum_spec(&spec_a);
        assert!(!audit_a.is_copy);
        assert!(!audit_a.is_repr_u8);
        assert!(!audit_a.is_no_std_clean);
        assert!(audit_a.uses_core_error);
        assert_eq!(audit_a.cold_constructor_count, 2);
        assert_eq!(audit_a.non_copy_fields, vec!["InvalidScope::scope: String"]);
        assert_eq!(audit_a.duplicate_codes, vec![ERR_FIXTURE_AUTH_1]);
        assert!(audit_a.duplicate_variants.is_empty());

        let audit_b = audit_error_enum_spec(&spec_b);
        assert!(audit_b.is_copy);
        assert!(!audit_b.is_repr_u8);
        assert!(audit_b.is_no_std_clean);
        assert!(audit_b.non_copy_fields.is_empty());

        let module_src = emit_zero_alloc_error_module(&[spec_a, spec_b]);
        assert!(module_src.contains("@spec(RUST0-MASTERPIECE-ERROR-ERGONOMICS)"));
        assert!(module_src.contains("pub enum AuthError {"));
        assert!(module_src.contains("pub enum ClockError {"));
        assert!(module_src.contains("impl core::error::Error for AuthError {}"));
        assert!(module_src.contains("impl core::error::Error for ClockError {}"));
    }

    #[test]
    fn test_is_copy_field_type_matrix() {
        assert!(is_copy_field_type("u64"));
        assert!(is_copy_field_type("i128"));
        assert!(is_copy_field_type("bool"));
        assert!(is_copy_field_type("()"));
        assert!(is_copy_field_type("&'static str"));
        assert!(is_copy_field_type("&[u8]"));
        assert!(is_copy_field_type("Option<u32>"));
        assert!(is_copy_field_type("Result<u32, u8>"));
        assert!(is_copy_field_type("[u8; 32]"));
        assert!(is_copy_field_type("(u32, bool)"));
        assert!(is_copy_field_type("core::num::NonZeroU64"));
        assert!(is_copy_field_type("core::marker::PhantomData<u8>"));

        assert!(!is_copy_field_type("String"));
        assert!(!is_copy_field_type("Vec<u8>"));
        assert!(!is_copy_field_type("&mut u64"));
        assert!(!is_copy_field_type("&'a mut [u8]"));
        assert!(!is_copy_field_type("Option<String>"));
        assert!(!is_copy_field_type("Result<u32, String>"));
        assert!(!is_copy_field_type("(u32, String)"));
        assert!(!is_copy_field_type("CustomOwnedError"));
    }

    #[test]
    fn test_internal_error_union_copy_and_cold_lift_zero_from() {
        let spec = InternalErrorUnionSpec {
            union_name: "TransferInternalError".to_string(),
            no_std_compatible: true,
            members: vec![
                InternalErrorUnionMember {
                    variant_name: "Storage".to_string(),
                    callee_key: "storage".to_string(),
                    error_type: "StorageError".to_string(),
                    code: ERR_FIXTURE_XFER_STORAGE.to_string(),
                    message: "storage failure".to_string(),
                    is_copy: true,
                    is_no_std_clean: true,
                },
                InternalErrorUnionMember {
                    variant_name: "Ledger".to_string(),
                    callee_key: "LedgerPost".to_string(),
                    error_type: "LedgerError".to_string(),
                    code: ERR_FIXTURE_XFER_LEDGER.to_string(),
                    message: String::new(),
                    is_copy: true,
                    is_no_std_clean: true,
                },
            ],
        };

        let emitted = emit_internal_error_union(&spec).expect("valid internal error union");
        assert!(emitted.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
        assert!(!emitted.contains("#[non_exhaustive]"));
        assert!(!emitted.contains("impl From<"));
        assert!(!emitted.contains("core::convert::From"));
        assert!(emitted.contains("pub enum TransferInternalError {"));
        assert!(emitted.contains("    Storage(StorageError),"));
        assert!(emitted.contains("    Ledger(LedgerError),"));
        assert!(
            emitted
                .contains("Self::Storage(err) => core::write!(f, \"storage failure: {}\", err),")
        );
        assert!(emitted.contains("Self::Ledger(err) => core::fmt::Display::fmt(err, f),"));
        assert!(emitted.contains("impl core::error::Error for TransferInternalError {}"));
        assert!(emitted.contains(&format!(
            "Self::Storage(_) => \"{ERR_FIXTURE_XFER_STORAGE}\","
        )));
        assert!(emitted.contains(
            "#[cold]
    #[inline(never)]
    #[must_use]
    pub const fn lift_storage(err: StorageError) -> Self {"
        ));
        assert!(emitted.contains(
            "#[cold]
    #[inline(never)]
    #[must_use]
    pub const fn lift_ledger_post(err: LedgerError) -> Self {"
        ));
        assert!(!emitted.contains("std::"));
        assert!(!emitted.contains("String"));
    }

    #[test]
    fn test_internal_error_union_non_copy_and_validation_errors() {
        let non_copy_spec = InternalErrorUnionSpec {
            union_name: "GatewayInternalError".to_string(),
            no_std_compatible: false,
            members: vec![InternalErrorUnionMember {
                variant_name: "Payload".to_string(),
                callee_key: "payload".to_string(),
                error_type: "String".to_string(),
                code: ERR_FIXTURE_GW_PAYLOAD.to_string(),
                message: "payload error".to_string(),
                is_copy: false,
                is_no_std_clean: false,
            }],
        };
        let emitted = emit_internal_error_union(&non_copy_spec).expect("non-copy union");
        assert!(emitted.contains("#[derive(Debug, Clone, PartialEq, Eq)]"));
        assert!(!emitted.contains("Copy"));
        assert!(!emitted.contains("impl From<"));

        let nostd_violation = InternalErrorUnionSpec {
            no_std_compatible: true,
            ..non_copy_spec
        };
        assert!(
            emit_internal_error_union(&nostd_violation)
                .expect_err("must reject std type in no_std union")
                .contains(ERR_UNION_NOSTD)
        );

        let dup_variant = InternalErrorUnionSpec {
            union_name: "DupError".to_string(),
            no_std_compatible: true,
            members: vec![
                InternalErrorUnionMember {
                    variant_name: "Auth".to_string(),
                    callee_key: "auth_a".to_string(),
                    error_type: "u8".to_string(),
                    code: ERR_FIXTURE_1.to_string(),
                    message: "a".to_string(),
                    is_copy: true,
                    is_no_std_clean: true,
                },
                InternalErrorUnionMember {
                    variant_name: "Auth".to_string(),
                    callee_key: "auth_b".to_string(),
                    error_type: "u8".to_string(),
                    code: ERR_FIXTURE_2.to_string(),
                    message: "b".to_string(),
                    is_copy: true,
                    is_no_std_clean: true,
                },
            ],
        };
        assert!(
            emit_internal_error_union(&dup_variant)
                .expect_err("must reject duplicate variant")
                .contains(ERR_UNION_DUP_VARIANT)
        );
    }
}
