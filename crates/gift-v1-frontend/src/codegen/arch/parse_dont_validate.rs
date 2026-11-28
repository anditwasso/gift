//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Parse-Don't-Validate Struct Emitter for Gift P-1 Rust-0.
//!
//! When a public struct declares `always` invariants and
//! `limits.auto_privatize_invariant_fields` is enabled, emits private fields,
//! a fallible `pub fn try_new(...) -> Result<Self, E>` constructor enforcing
//! every `always` predicate, and `#[must_use]` read-only getters (by value for
//! `Copy` fields, by shared reference `&T` otherwise). Otherwise emits a plain
//! struct with `pub` fields.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::workspace_manifest::Rust0ArchitectureLimits;

/// Field specification for [`InvariantStructSpec`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantFieldSpec {
    pub name: String,
    pub rust_ty: String,
    pub is_copy: bool,
}

/// Public or internal struct specification with optional `always` invariant predicates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantStructSpec {
    pub name: String,
    pub is_public: bool,
    pub error_ty: String,
    pub fields: Vec<InvariantFieldSpec>,
    pub always_predicates: Vec<String>,
}

fn is_unsigned_rust_int(rust_ty: &str) -> bool {
    matches!(
        rust_ty.trim(),
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize"
    )
}

fn is_zero_int_literal(expr: &str) -> bool {
    let t = expr.trim();
    if t == "0" {
        return true;
    }
    for suffix in [
        "u8", "u16", "u32", "u64", "u128", "usize", "_u8", "_u16", "_u32", "_u64", "_u128",
        "_usize",
    ] {
        if let Some(prefix) = t.strip_suffix(suffix)
            && !prefix.is_empty()
            && prefix.chars().all(|c| c == '0' || c == '_')
            && prefix.contains('0')
        {
            return true;
        }
    }
    false
}

fn strip_outer_parens(mut s: &str) -> &str {
    loop {
        let t = s.trim();
        if let Some(inner) = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            let mut depth: i32 = 0;
            let mut wraps_all = true;
            for ch in inner.chars() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth < 0 {
                            wraps_all = false;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if wraps_all && depth == 0 {
                s = inner;
                continue;
            }
        }
        return t;
    }
}

/// Prunes tautological `always` predicates guaranteed by Rust's type system —
/// including literal `true` and redundant unsigned lower-bound checks (`field >= 0`
/// or `0 <= field`) on `u8`/`u16`/`u32`/`u64`/`u128`/`usize` fields — returning
/// only the remaining non-trivial runtime preconditions for `try_new`.
#[must_use]
pub fn prune_tautological_predicates(spec: &InvariantStructSpec) -> Vec<String> {
    let field_types: BTreeMap<&str, &str> = spec
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.rust_ty.as_str()))
        .collect();

    let mut kept = Vec::with_capacity(spec.always_predicates.len());
    for raw_pred in &spec.always_predicates {
        let trimmed = strip_outer_parens(raw_pred);
        if trimmed.is_empty() || trimmed == "true" {
            continue;
        }
        let is_tautology = if let Some((lhs, rhs)) = trimmed.split_once(">=") {
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            let lhs_field = lhs.strip_prefix("self.").unwrap_or(lhs);
            field_types
                .get(lhs_field)
                .is_some_and(|ty| is_unsigned_rust_int(ty))
                && is_zero_int_literal(rhs)
        } else if let Some((lhs, rhs)) = trimmed.split_once("<=") {
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            let rhs_field = rhs.strip_prefix("self.").unwrap_or(rhs);
            is_zero_int_literal(lhs)
                && field_types
                    .get(rhs_field)
                    .is_some_and(|ty| is_unsigned_rust_int(ty))
        } else {
            false
        };
        if !is_tautology {
            kept.push(raw_pred.trim().to_owned());
        }
    }
    kept
}

/// Returns `true` when `spec` must privatize its fields behind a validating
/// `try_new` constructor and read-only getters (after pruning tautologies).
#[must_use]
pub fn should_privatize_fields(
    spec: &InvariantStructSpec,
    limits: &Rust0ArchitectureLimits,
) -> bool {
    spec.is_public
        && !prune_tautological_predicates(spec).is_empty()
        && limits.auto_privatize_invariant_fields
}

/// Emits a Rust 2024 struct definition obeying the Parse-Don't-Validate rule.
///
/// - When [`should_privatize_fields`] returns `true`: emits private fields,
///   `pub fn try_new(...) -> Result<Self, <error_ty>>` checking every predicate
///   in `spec.always_predicates`, and `#[must_use]` read-only getters returning
///   `T` for `is_copy` fields or `&T` otherwise.
/// - Otherwise: emits a plain struct with `pub` fields.
#[must_use]
pub fn emit_parse_dont_validate_struct(
    spec: &InvariantStructSpec,
    limits: &Rust0ArchitectureLimits,
) -> String {
    let privatize = should_privatize_fields(spec, limits);
    let all_copy = spec.fields.iter().all(|f| f.is_copy);
    let struct_vis = if spec.is_public { "pub " } else { "" };

    let mut out = String::with_capacity(512);
    if all_copy {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    } else {
        let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    }
    let _ = writeln!(out, "{struct_vis}struct {} {{", spec.name);
    for field in &spec.fields {
        if privatize {
            let _ = writeln!(out, "    {}: {},", field.name, field.rust_ty);
        } else {
            let _ = writeln!(out, "    pub {}: {},", field.name, field.rust_ty);
        }
    }
    let _ = writeln!(out, "}}");

    if !privatize {
        return out;
    }

    let error_ty = if spec.error_ty.trim().is_empty() {
        "&'static str"
    } else {
        spec.error_ty.trim()
    };

    let _ = writeln!(out);
    let _ = writeln!(out, "impl {} {{", spec.name);

    let effective_predicates = prune_tautological_predicates(spec);

    // Validating constructor `try_new`.
    let _ = writeln!(out, "    #[must_use]");
    let _ = write!(out, "    pub fn try_new(");
    for (idx, field) in spec.fields.iter().enumerate() {
        if idx > 0 {
            let _ = write!(out, ", ");
        }
        let _ = write!(out, "{}: {}", field.name, field.rust_ty);
    }
    let _ = writeln!(out, ") -> Result<Self, {error_ty}> {{");
    for pred in &effective_predicates {
        let trimmed = pred.trim();
        if trimmed.is_empty() {
            continue;
        }
        let escaped = escape_rust_str_literal(trimmed);
        let _ = writeln!(
            out,
            "        if !({trimmed}) {{ return Err(\"invariant violated: {escaped}\".into()); }}"
        );
    }
    let _ = writeln!(out, "        Ok(Self {{");
    for field in &spec.fields {
        let _ = writeln!(out, "            {},", field.name);
    }
    let _ = writeln!(out, "        }})");
    let _ = writeln!(out, "    }}");

    // Read-only `#[must_use]` getters.
    for field in &spec.fields {
        let _ = writeln!(out);
        let _ = writeln!(out, "    #[must_use]");
        if field.is_copy {
            let _ = writeln!(
                out,
                "    pub fn {}(&self) -> {} {{",
                field.name, field.rust_ty
            );
            let _ = writeln!(out, "        self.{}", field.name);
        } else {
            let _ = writeln!(
                out,
                "    pub fn {}(&self) -> &{} {{",
                field.name, field.rust_ty
            );
            let _ = writeln!(out, "        &self.{}", field.name);
        }
        let _ = writeln!(out, "    }}");
    }

    let _ = writeln!(out, "}}");
    out
}

fn escape_rust_str_literal(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_unsigned_ge_zero_tautologies_and_keeps_nontrivial_checks() {
        let spec = InvariantStructSpec {
            name: "Transfer".to_owned(),
            is_public: true,
            error_ty: "&'static str".to_owned(),
            fields: vec![
                InvariantFieldSpec {
                    name: "amount".to_owned(),
                    rust_ty: "u64".to_owned(),
                    is_copy: true,
                },
                InvariantFieldSpec {
                    name: "nonce".to_owned(),
                    rust_ty: "usize".to_owned(),
                    is_copy: true,
                },
            ],
            always_predicates: vec![
                "amount >= 0".to_owned(),
                "0 <= nonce".to_owned(),
                "amount > 0".to_owned(),
                "true".to_owned(),
            ],
        };
        let pruned = prune_tautological_predicates(&spec);
        assert_eq!(pruned, vec!["amount > 0".to_owned()]);

        let emitted = emit_parse_dont_validate_struct(&spec, &Rust0ArchitectureLimits::default());
        assert!(emitted.contains("pub fn try_new("));
        assert!(emitted.contains("if !(amount > 0)"));
        assert!(!emitted.contains("amount >= 0"));
        assert!(!emitted.contains("0 <= nonce"));
    }

    #[test]
    fn all_tautological_unsigned_struct_is_not_privatized() {
        let spec = InvariantStructSpec {
            name: "Counter".to_owned(),
            is_public: true,
            error_ty: "&'static str".to_owned(),
            fields: vec![InvariantFieldSpec {
                name: "ticks".to_owned(),
                rust_ty: "u64".to_owned(),
                is_copy: true,
            }],
            always_predicates: vec!["ticks >= 0".to_owned()],
        };
        let limits = Rust0ArchitectureLimits::default();
        assert!(!should_privatize_fields(&spec, &limits));
        let emitted = emit_parse_dont_validate_struct(&spec, &limits);
        assert!(emitted.contains("pub ticks: u64,"));
        assert!(!emitted.contains("try_new"));
    }
}
