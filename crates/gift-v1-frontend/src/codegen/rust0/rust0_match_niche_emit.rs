// SPDX-License-Identifier: MPL-2.0
// @spec(RUST0-MASTERPIECE-NICHE-MATCH)
//! Niche-optimized scalar selection (`core::num::NonZero*`), compact enum
//! discriminant `#[repr(...)]` synthesis, and idiomatic `matches!` emitter
//! for Rust-0 codegen.
//!
//! When Wall 2 proves a scalar interval excludes zero (for example `min_val >= 1`),
//! this pass selects the tightest `core::num::NonZero*` type so `Option<T>` incurs
//! zero discriminant tag overhead. It also attaches compact `#[repr(u8)]` /
//! `#[repr(u16)]` attributes to eligible enums and collapses verbose boolean or
//! two-arm `match` expressions into idiomatic `matches!(...)` expressions.

#![forbid(unsafe_code)]

const BUF_CAP_64K: usize = 65_536;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Maximum single-line character budget for collapsing a two-arm `match` into
/// `if matches!(scrutinee, pat) { expr } else { default }`.
const MAX_IF_MATCHES_LINE_LEN: usize = 100;

/// Visibility / ABI boundary classification for niche scalar optimization.
///
/// `NonZero*` niche optimization is `GATED_MECHANIZE`: permitted only on
/// private/internal types and never silently applied across wire, FFI, or `port` boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TypeBoundary {
    /// Private/internal type where `core::num::NonZero*` niche optimization is allowed.
    PrivateInternal,
    /// Wire, FFI, or `port` boundary type where silent `NonZero*` substitution is forbidden.
    WireOrFfiOrPort,
}

/// Selected Rust scalar type and its `Option<T>` niche layout properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NicheScalarChoice {
    /// Canonical Rust scalar type path or primitive name.
    pub rust_type: &'static str,
    /// Size of the bare scalar type in bytes.
    pub size_bytes: usize,
    /// Size of `Option<T>` in bytes (`size_bytes` when niche-optimized).
    pub option_size_bytes: usize,
    /// Whether a `core::num::NonZero*` niche type was selected.
    pub is_niche_optimized: bool,
    /// Whether the underlying scalar representation is signed.
    pub is_signed: bool,
    /// Tag bytes saved per `Option<T>` relative to the non-niche primitive.
    pub option_tag_bytes_saved: usize,
}

/// Summary report and rewritten Rust-0 source produced by [`optimize_rust0_matches`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchNicheReport {
    /// Rewritten Rust-0 source code.
    pub optimized_source: String,
    /// Number of `match` expressions collapsed into `matches!(...)` or `!matches!(...)`.
    pub matches_macros_emitted: usize,
    /// Number of two-arm `match` expressions collapsed into `if matches!(...) { ... } else { ... }`.
    pub if_matches_emitted: usize,
    /// Number of `enum` declarations annotated with compact `#[repr(u8)]` or `#[repr(u16)]`.
    pub compact_enum_reprs_added: usize,
    /// Deterministic map of annotated enum names to their chosen `#[repr(...)]` attribute.
    pub enum_repr_map: BTreeMap<String, &'static str>,
    /// Total `match` expressions inspected during the pass.
    pub total_matches_inspected: usize,
}

/// Selects the tightest Rust scalar type for a Wall 2 proven closed integer interval
/// `[min_val, max_val]` under an explicit [`TypeBoundary`] gate.
///
///   When `boundary == TypeBoundary::PrivateInternal` and zero is uninhabited (`min_val >= 1`
///   or `max_val <= -1`), selects `core::num::NonZero*` so `Option<T>` has zero tag overhead.
///
///   When `boundary == TypeBoundary::WireOrFfiOrPort`, never silently substitutes
///   `core::num::NonZero*`; always selects the tightest plain primitive (`u8`..`u64`, `i8`..`i128`).
#[must_use]
pub fn select_niche_scalar_type_gated(
    min_val: i128,
    max_val: i128,
    boundary: TypeBoundary,
) -> NicheScalarChoice {
    let (lo, hi) = if min_val <= max_val {
        (min_val, max_val)
    } else {
        (max_val, min_val)
    };

    if boundary == TypeBoundary::PrivateInternal {
        if lo >= 1 {
            return select_positive_nonzero(hi);
        }

        if hi <= -1 {
            return select_negative_nonzero(lo);
        }
    }

    if lo >= 0 {
        return select_unsigned_primitive(hi);
    }

    select_signed_primitive(lo, hi)
}

/// Selects the tightest Rust scalar type for a Wall 2 proven closed integer interval
/// `[min_val, max_val]` on private/internal types (delegating to
/// [`select_niche_scalar_type_gated`] with [`TypeBoundary::PrivateInternal`]).
#[must_use]
pub fn select_niche_scalar_type(min_val: i128, max_val: i128) -> NicheScalarChoice {
    select_niche_scalar_type_gated(min_val, max_val, TypeBoundary::PrivateInternal)
}

const fn select_positive_nonzero(hi: i128) -> NicheScalarChoice {
    if hi <= u8::MAX as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroU8",
            size_bytes: 1,
            option_size_bytes: 1,
            is_niche_optimized: true,
            is_signed: false,
            option_tag_bytes_saved: 1,
        }
    } else if hi <= u16::MAX as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroU16",
            size_bytes: 2,
            option_size_bytes: 2,
            is_niche_optimized: true,
            is_signed: false,
            option_tag_bytes_saved: 2,
        }
    } else if hi <= u32::MAX as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroU32",
            size_bytes: 4,
            option_size_bytes: 4,
            is_niche_optimized: true,
            is_signed: false,
            option_tag_bytes_saved: 4,
        }
    } else if hi <= u64::MAX as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroU64",
            size_bytes: 8,
            option_size_bytes: 8,
            is_niche_optimized: true,
            is_signed: false,
            option_tag_bytes_saved: 8,
        }
    } else {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI128",
            size_bytes: 16,
            option_size_bytes: 16,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 16,
        }
    }
}

const fn select_negative_nonzero(lo: i128) -> NicheScalarChoice {
    if lo >= i8::MIN as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI8",
            size_bytes: 1,
            option_size_bytes: 1,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 1,
        }
    } else if lo >= i16::MIN as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI16",
            size_bytes: 2,
            option_size_bytes: 2,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 2,
        }
    } else if lo >= i32::MIN as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI32",
            size_bytes: 4,
            option_size_bytes: 4,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 4,
        }
    } else if lo >= i64::MIN as i128 {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI64",
            size_bytes: 8,
            option_size_bytes: 8,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 8,
        }
    } else {
        NicheScalarChoice {
            rust_type: "core::num::NonZeroI128",
            size_bytes: 16,
            option_size_bytes: 16,
            is_niche_optimized: true,
            is_signed: true,
            option_tag_bytes_saved: 16,
        }
    }
}

const fn select_unsigned_primitive(hi: i128) -> NicheScalarChoice {
    if hi <= u8::MAX as i128 {
        NicheScalarChoice {
            rust_type: "u8",
            size_bytes: 1,
            option_size_bytes: 2,
            is_niche_optimized: false,
            is_signed: false,
            option_tag_bytes_saved: 0,
        }
    } else if hi <= u16::MAX as i128 {
        NicheScalarChoice {
            rust_type: "u16",
            size_bytes: 2,
            option_size_bytes: 4,
            is_niche_optimized: false,
            is_signed: false,
            option_tag_bytes_saved: 0,
        }
    } else if hi <= u32::MAX as i128 {
        NicheScalarChoice {
            rust_type: "u32",
            size_bytes: 4,
            option_size_bytes: 8,
            is_niche_optimized: false,
            is_signed: false,
            option_tag_bytes_saved: 0,
        }
    } else if hi <= u64::MAX as i128 {
        NicheScalarChoice {
            rust_type: "u64",
            size_bytes: 8,
            option_size_bytes: 16,
            is_niche_optimized: false,
            is_signed: false,
            option_tag_bytes_saved: 0,
        }
    } else {
        NicheScalarChoice {
            rust_type: "i128",
            size_bytes: 16,
            option_size_bytes: 32,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    }
}

const fn select_signed_primitive(lo: i128, hi: i128) -> NicheScalarChoice {
    if lo >= i8::MIN as i128 && hi <= i8::MAX as i128 {
        NicheScalarChoice {
            rust_type: "i8",
            size_bytes: 1,
            option_size_bytes: 2,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    } else if lo >= i16::MIN as i128 && hi <= i16::MAX as i128 {
        NicheScalarChoice {
            rust_type: "i16",
            size_bytes: 2,
            option_size_bytes: 4,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    } else if lo >= i32::MIN as i128 && hi <= i32::MAX as i128 {
        NicheScalarChoice {
            rust_type: "i32",
            size_bytes: 4,
            option_size_bytes: 8,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    } else if lo >= i64::MIN as i128 && hi <= i64::MAX as i128 {
        NicheScalarChoice {
            rust_type: "i64",
            size_bytes: 8,
            option_size_bytes: 16,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    } else {
        NicheScalarChoice {
            rust_type: "i128",
            size_bytes: 16,
            option_size_bytes: 32,
            is_niche_optimized: false,
            is_signed: true,
            option_tag_bytes_saved: 0,
        }
    }
}

/// Selects the tightest compact enum discriminant attribute for `variant_count`:
///
///   `1..=256` -> `Some("#[repr(u8)]")`
///
///   `257..=65536` -> `Some("#[repr(u16)]")`
///
///   `0` or `> 65536` -> `None`
#[must_use]
pub const fn select_compact_enum_repr(variant_count: usize) -> Option<&'static str> {
    match variant_count {
        1..=256 => Some("#[repr(u8)]"),
        257..=BUF_CAP_64K => Some("#[repr(u16)]"),
        _ => None,
    }
}

/// Emits either an idiomatic `matches!(...)`, a concise `if matches!(...) { ... } else { ... }`,
/// or a formatted `match` expression for the given `scrutinee` and `(pattern, body)` arms.
///
/// Transformations performed:
///
///   Boolean-returning `match x { A | B => true, _ => false }` (or multiple `true` arms
///    followed by `_ => false`) collapses into `matches!(x, A | B)`.
///
///   Negated boolean `match x { A | B => false, _ => true }` collapses into `!matches!(x, A | B)`.
///
///   Binding-free two-arm `match x { A => expr, _ => default }` collapses into
///    `if matches!(x, A) { expr } else { default }` when single-line and concise.
#[must_use]
pub fn emit_idiomatic_match_or_matches_macro(scrutinee: &str, arms: &[(String, String)]) -> String {
    let scrutinee = scrutinee.trim();
    if arms.is_empty() {
        return format!("match {scrutinee} {{}}");
    }

    let trimmed: Vec<(&str, &str)> = arms
        .iter()
        .map(|(pat, body)| (pat.trim(), body.trim()))
        .collect();

    if let Some(collapsed) = try_collapse_boolean_match(scrutinee, &trimmed) {
        return collapsed;
    }

    if let Some(collapsed) = try_collapse_two_arm_if_matches(scrutinee, &trimmed) {
        return collapsed;
    }

    format_standard_match(scrutinee, &trimmed)
}

/// Optimizes emitted Rust-0 source in a single deterministic pass:
///
///   Annotates `enum` declarations lacking `#[repr(...)]` with `#[repr(u8)]` or `#[repr(u16)]`
///    via [`select_compact_enum_repr`].
///
///   Collapses eligible `match` expressions into `matches!(...)` or
///    `if matches!(...) { ... } else { ... }` via [`emit_idiomatic_match_or_matches_macro`].
#[must_use]
pub fn optimize_rust0_matches(rust_source: &str) -> MatchNicheReport {
    let mut enum_repr_map: BTreeMap<String, &'static str> = BTreeMap::new();
    let (with_reprs, compact_enum_reprs_added) =
        annotate_compact_enum_reprs(rust_source, &mut enum_repr_map);

    let mut matches_macros_emitted = 0usize;
    let mut if_matches_emitted = 0usize;
    let mut total_matches_inspected = 0usize;

    let optimized_source = rewrite_match_expressions(
        &with_reprs,
        &mut matches_macros_emitted,
        &mut if_matches_emitted,
        &mut total_matches_inspected,
    );

    MatchNicheReport {
        optimized_source,
        matches_macros_emitted,
        if_matches_emitted,
        compact_enum_reprs_added,
        enum_repr_map,
        total_matches_inspected,
    }
}

fn try_collapse_boolean_match(scrutinee: &str, arms: &[(&str, &str)]) -> Option<String> {
    if arms.len() < 2 {
        return None;
    }

    let (last_pat, last_body) = *arms.last()?;
    if last_pat != "_" {
        return None;
    }

    let (target_body, prefix) = match last_body {
        "false" => ("true", ""),
        "true" => ("false", "!"),
        _ => return None,
    };

    let head = &arms[..arms.len() - 1];
    let mut joined_patterns = String::new();
    for (idx, &(pat, body)) in head.iter().enumerate() {
        if body != target_body || pat.is_empty() || pat == "_" {
            return None;
        }
        if head.len() > 1 && contains_top_level_if_guard(pat) {
            return None;
        }
        if idx > 0 {
            joined_patterns.push_str(" | ");
        }
        joined_patterns.push_str(pat);
    }

    Some(format!("{prefix}matches!({scrutinee}, {joined_patterns})"))
}

fn try_collapse_two_arm_if_matches(scrutinee: &str, arms: &[(&str, &str)]) -> Option<String> {
    if arms.len() != 2 {
        return None;
    }

    let (pat, expr) = arms[0];
    let (default_pat, default_expr) = arms[1];

    if default_pat != "_" || pat.is_empty() || pat == "_" {
        return None;
    }
    if expr.is_empty() || default_expr.is_empty() {
        return None;
    }
    if pat.contains('\n') || expr.contains('\n') || default_expr.contains('\n') {
        return None;
    }
    if pattern_binds_variables(pat) {
        return None;
    }

    let candidate =
        format!("if matches!({scrutinee}, {pat}) {{ {expr} }} else {{ {default_expr} }}");
    if candidate.len() <= MAX_IF_MATCHES_LINE_LEN {
        Some(candidate)
    } else {
        None
    }
}

fn format_standard_match(scrutinee: &str, arms: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "match {scrutinee} {{");
    for &(pat, body) in arms {
        let _ = writeln!(out, "    {pat} => {body},");
    }
    out.push('}');
    out
}

fn contains_top_level_if_guard(pat: &str) -> bool {
    let bytes = pat.as_bytes();
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = skip_string_literal(bytes, i);
                continue;
            }
            b'\'' => {
                i = skip_char_or_lifetime(bytes, i);
                continue;
            }
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b'i' if paren == 0
                && bracket == 0
                && brace == 0
                && i + 2 <= bytes.len()
                && bytes[i + 1] == b'f'
                && is_ident_boundary_before(bytes, i)
                && is_ident_boundary_after(bytes, i + 2) =>
            {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Conservatively checks whether a Rust pattern introduces any local variable bindings.
///
/// Returns `false` only for patterns composed exclusively of path/variant constructors
/// (identifiers starting with an uppercase ASCII letter), literals, `_`, `..`, and
/// grouping/alternation punctuation. Any lowercase identifier outside a path prefix
/// (or any `@` binding) returns `true`.
fn pattern_binds_variables(pat: &str) -> bool {
    if contains_top_level_if_guard(pat) {
        return true;
    }

    let bytes = pat.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'"' => {
                i = skip_string_literal(bytes, i);
                continue;
            }
            b'\'' => {
                i = skip_char_or_lifetime(bytes, i);
                continue;
            }
            b'@' => return true,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                while i < bytes.len() && is_ident_continue(bytes[i]) {
                    i += 1;
                }
                let ident = &pat[start..i];
                if ident == "_" || ident == "true" || ident == "false" || ident == "ref" {
                    continue;
                }
                let starts_upper = bytes[start].is_ascii_uppercase();
                let followed_by_path_sep =
                    i + 1 < bytes.len() && bytes[i] == b':' && bytes[i + 1] == b':';
                let followed_by_field_colon = i < bytes.len()
                    && bytes[i] == b':'
                    && !(i + 1 < bytes.len() && bytes[i + 1] == b':');
                if starts_upper || followed_by_path_sep || followed_by_field_colon {
                    continue;
                }
                return true;
            }
            _ => {
                i += 1;
            }
        }
    }
    false
}

fn annotate_compact_enum_reprs(
    source: &str,
    enum_repr_map: &mut BTreeMap<String, &'static str>,
) -> (String, usize) {
    let lines: Vec<&str> = source.lines().collect();
    let has_trailing_newline = source.ends_with('\n');
    let mut insertions: BTreeMap<usize, String> = BTreeMap::new();
    let mut added = 0usize;

    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        let trimmed = lines[line_idx].trim();
        if let Some(enum_name) = parse_enum_decl_name(trimmed)
            && !has_preceding_repr_attr(&lines, line_idx)
            && let Some(variant_count) = count_enum_variants(&lines, line_idx)
            && let Some(repr_attr) = select_compact_enum_repr(variant_count)
        {
            let indent_len = lines[line_idx].len() - lines[line_idx].trim_start().len();
            let indent = &lines[line_idx][..indent_len];
            insertions.insert(line_idx, format!("{indent}{repr_attr}"));
            enum_repr_map.insert(enum_name, repr_attr);
            added += 1;
        }
        line_idx += 1;
    }

    if insertions.is_empty() {
        return (source.to_string(), 0);
    }

    let mut out = String::with_capacity(source.len() + added * 16);
    for (idx, line) in lines.iter().enumerate() {
        if let Some(repr_line) = insertions.get(&idx) {
            out.push_str(repr_line);
            out.push('\n');
        }
        out.push_str(line);
        if idx + 1 < lines.len() || has_trailing_newline {
            out.push('\n');
        }
    }

    (out, added)
}

fn parse_enum_decl_name(trimmed_line: &str) -> Option<String> {
    if trimmed_line.starts_with("//") || trimmed_line.starts_with("/*") {
        return None;
    }

    // Never silently inject `#[repr(u8)]`/`#[repr(u16)]` onto public `pub enum` ABI/wire types.
    if trimmed_line.starts_with("pub enum ") {
        return None;
    }

    let rest = if let Some(after) = trimmed_line.strip_prefix("pub(crate) enum ") {
        after
    } else if let Some(after) = trimmed_line.strip_prefix("pub(super) enum ") {
        after
    } else {
        trimmed_line.strip_prefix("enum ")?
    };

    let mut end = 0usize;
    for (idx, ch) in rest.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    if !trimmed_line.contains('{') {
        return None;
    }

    Some(rest[..end].to_string())
}

fn has_preceding_repr_attr(lines: &[&str], enum_line_idx: usize) -> bool {
    let mut idx = enum_line_idx;
    while idx > 0 {
        idx -= 1;
        let trimmed = lines[idx].trim();
        if trimmed.is_empty() || trimmed.starts_with("///") || trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#[") {
            if trimmed.contains("repr(") {
                return true;
            }
            continue;
        }
        break;
    }
    false
}

fn count_enum_variants(lines: &[&str], start_line: usize) -> Option<usize> {
    let mut body = String::new();
    let mut started = false;
    let mut depth = 0usize;

    for &line in &lines[start_line..] {
        let code_part = strip_line_comment(line);
        for ch in code_part.chars() {
            if ch == '{' {
                if !started {
                    started = true;
                    depth = 1;
                    continue;
                }
                depth += 1;
                body.push(ch);
            } else if ch == '}' {
                if started {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(count_top_level_variants(&body));
                    }
                    body.push(ch);
                }
            } else if started {
                body.push(ch);
            }
        }
        if started {
            body.push('\n');
        }
    }

    None
}

fn count_top_level_variants(body: &str) -> usize {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut count = 0usize;
    let mut token_seen_in_item = false;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                token_seen_in_item = true;
                i = skip_string_literal(bytes, i);
                continue;
            }
            b'\'' => {
                token_seen_in_item = true;
                i = skip_char_or_lifetime(bytes, i);
                continue;
            }
            b'(' => {
                paren += 1;
                token_seen_in_item = true;
            }
            b')' => paren = paren.saturating_sub(1),
            b'[' => {
                bracket += 1;
                token_seen_in_item = true;
            }
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => {
                brace += 1;
                token_seen_in_item = true;
            }
            b'}' => brace = brace.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 && brace == 0 => {
                if token_seen_in_item {
                    count += 1;
                    token_seen_in_item = false;
                }
            }
            b'#' if paren == 0 && bracket == 0 && brace == 0 => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                    i += 2;
                    let mut attr_depth = 1usize;
                    while i < bytes.len() && attr_depth > 0 {
                        if bytes[i] == b'[' {
                            attr_depth += 1;
                        } else if bytes[i] == b']' {
                            attr_depth -= 1;
                        }
                        i += 1;
                    }
                    continue;
                }
            }
            b if !b.is_ascii_whitespace() => {
                token_seen_in_item = true;
            }
            _ => {}
        }
        i += 1;
    }

    if token_seen_in_item {
        count += 1;
    }

    count
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = skip_string_literal(bytes, i);
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                return &line[..i];
            }
            _ => i += 1,
        }
    }
    line
}

fn rewrite_match_expressions(
    source: &str,
    matches_macros_emitted: &mut usize,
    if_matches_emitted: &mut usize,
    total_matches_inspected: &mut usize,
) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0usize;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let end = skip_string_literal(bytes, i);
                out.push_str(&source[i..end]);
                i = end;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                let start = i;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                out.push_str(&source[start..i]);
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                let end = skip_block_comment(bytes, i);
                out.push_str(&source[i..end]);
                i = end;
            }
            b'm' if starts_with_keyword(bytes, i, b"match") => {
                if let Some((scrutinee, body_start, block_end)) = parse_match_span(source, i) {
                    *total_matches_inspected += 1;
                    let inner = &source[body_start..block_end - 1];
                    let followed_by_dot = next_non_ws_byte(bytes, block_end) == Some(b'.');

                    if !followed_by_dot && let Some(arms) = parse_match_arms(inner) {
                        let rewritten = emit_idiomatic_match_or_matches_macro(scrutinee, &arms);
                        if rewritten.starts_with("matches!(") || rewritten.starts_with("!matches!(")
                        {
                            *matches_macros_emitted += 1;
                            out.push_str(&rewritten);
                            i = block_end;
                            continue;
                        }
                        if rewritten.starts_with("if matches!(") {
                            *if_matches_emitted += 1;
                            out.push_str(&rewritten);
                            i = block_end;
                            continue;
                        }
                    }
                }
                out.push('m');
                i += 1;
            }
            _ => {
                let ch_len = utf8_char_len(bytes[i]);
                let end = (i + ch_len).min(bytes.len());
                out.push_str(&source[i..end]);
                i = end;
            }
        }
    }

    out
}

fn parse_match_span(source: &str, match_pos: usize) -> Option<(&str, usize, usize)> {
    let bytes = source.as_bytes();
    let scrutinee_start = match_pos + "match".len();
    if scrutinee_start >= bytes.len() || !bytes[scrutinee_start].is_ascii_whitespace() {
        return None;
    }

    let mut i = scrutinee_start;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut open_brace = None;

    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = skip_string_literal(bytes, i);
                continue;
            }
            b'\'' => {
                i = skip_char_or_lifetime(bytes, i);
                continue;
            }
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' if paren == 0 && bracket == 0 => {
                open_brace = Some(i);
                break;
            }
            b';' if paren == 0 && bracket == 0 => return None,
            _ => {}
        }
        i += 1;
    }

    let brace_pos = open_brace?;
    let scrutinee = source[scrutinee_start..brace_pos].trim();
    if scrutinee.is_empty() || scrutinee.contains('\n') {
        return None;
    }

    let mut depth = 1usize;
    let mut j = brace_pos + 1;
    while j < bytes.len() && depth > 0 {
        match bytes[j] {
            b'"' => {
                j = skip_string_literal(bytes, j);
                continue;
            }
            b'/' if j + 1 < bytes.len() && bytes[j + 1] == b'/' => {
                while j < bytes.len() && bytes[j] != b'\n' {
                    j += 1;
                }
                continue;
            }
            b'/' if j + 1 < bytes.len() && bytes[j + 1] == b'*' => {
                j = skip_block_comment(bytes, j);
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        j += 1;
    }

    if depth != 0 {
        return None;
    }

    Some((scrutinee, brace_pos + 1, j))
}

fn parse_match_arms(inner: &str) -> Option<Vec<(String, String)>> {
    if inner.contains("//") || inner.contains("/*") {
        return None;
    }

    let bytes = inner.as_bytes();
    let mut arms = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let pat_start = i;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        let mut arrow_pos = None;

        while i < bytes.len() {
            match bytes[i] {
                b'"' => {
                    i = skip_string_literal(bytes, i);
                    continue;
                }
                b'\'' => {
                    i = skip_char_or_lifetime(bytes, i);
                    continue;
                }
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b'{' => brace += 1,
                b'}' => brace = brace.saturating_sub(1),
                b'=' if paren == 0
                    && bracket == 0
                    && brace == 0
                    && i + 1 < bytes.len()
                    && bytes[i + 1] == b'>' =>
                {
                    arrow_pos = Some(i);
                    break;
                }
                _ => {}
            }
            i += 1;
        }

        let arrow = arrow_pos?;
        let pat = inner[pat_start..arrow].trim();
        if pat.is_empty() {
            return None;
        }

        i = arrow + 2;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let expr_start = i;
        paren = 0;
        bracket = 0;
        brace = 0;

        while i < bytes.len() {
            match bytes[i] {
                b'"' => {
                    i = skip_string_literal(bytes, i);
                    continue;
                }
                b'\'' => {
                    i = skip_char_or_lifetime(bytes, i);
                    continue;
                }
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b'{' => brace += 1,
                b'}' => brace = brace.saturating_sub(1),
                b',' if paren == 0 && bracket == 0 && brace == 0 => {
                    break;
                }
                _ => {}
            }
            i += 1;
        }

        let expr = inner[expr_start..i].trim();
        if expr.is_empty() {
            return None;
        }

        arms.push((pat.to_string(), expr.to_string()));

        if i < bytes.len() && bytes[i] == b',' {
            i += 1;
        }
    }

    if arms.is_empty() { None } else { Some(arms) }
}

fn starts_with_keyword(bytes: &[u8], pos: usize, kw: &[u8]) -> bool {
    if pos + kw.len() > bytes.len() {
        return false;
    }
    if &bytes[pos..pos + kw.len()] != kw {
        return false;
    }
    is_ident_boundary_before(bytes, pos) && is_ident_boundary_after(bytes, pos + kw.len())
}

fn is_ident_boundary_before(bytes: &[u8], pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let prev = bytes[pos - 1];
    !is_ident_continue(prev) && prev != b'.' && prev != b':'
}

fn is_ident_boundary_after(bytes: &[u8], pos: usize) -> bool {
    if pos >= bytes.len() {
        return true;
    }
    !is_ident_continue(bytes[pos])
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn next_non_ws_byte(bytes: &[u8], mut pos: usize) -> Option<u8> {
    while pos < bytes.len() {
        if !bytes[pos].is_ascii_whitespace() {
            return Some(bytes[pos]);
        }
        pos += 1;
    }
    None
}

fn skip_string_literal(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn skip_char_or_lifetime(bytes: &[u8], start: usize) -> usize {
    if start + 2 < bytes.len() && bytes[start + 1] == b'\\' {
        let mut i = start + 3;
        while i < bytes.len() && i <= start + 6 {
            if bytes[i] == b'\'' {
                return i + 1;
            }
            i += 1;
        }
        return start + 1;
    }
    if start + 2 < bytes.len() && bytes[start + 2] == b'\'' {
        return start + 3;
    }
    start + 1
}

fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 2;
    let mut depth = 1usize;
    while i + 1 < bytes.len() && depth > 0 {
        if bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
            continue;
        }
        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            continue;
        }
        i += 1;
    }
    i
}

const fn utf8_char_len(first_byte: u8) -> usize {
    if first_byte < 0x80 {
        1
    } else if first_byte < 0xE0 {
        2
    } else if first_byte < 0xF0 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_niche_scalar_positive_nonzero_tiers() {
        let u8_choice = select_niche_scalar_type(1, 255);
        assert_eq!(u8_choice.rust_type, "core::num::NonZeroU8");
        assert_eq!(u8_choice.size_bytes, 1);
        assert_eq!(u8_choice.option_size_bytes, 1);
        assert!(u8_choice.is_niche_optimized);
        assert_eq!(u8_choice.option_tag_bytes_saved, 1);

        let u16_choice = select_niche_scalar_type(1, 65_535);
        assert_eq!(u16_choice.rust_type, "core::num::NonZeroU16");
        assert_eq!(u16_choice.option_size_bytes, 2);

        let u32_choice = select_niche_scalar_type(1, u32::MAX as i128);
        assert_eq!(u32_choice.rust_type, "core::num::NonZeroU32");
        assert_eq!(u32_choice.option_size_bytes, 4);

        let u64_choice = select_niche_scalar_type(1, u64::MAX as i128);
        assert_eq!(u64_choice.rust_type, "core::num::NonZeroU64");
        assert_eq!(u64_choice.option_size_bytes, 8);

        let neg_i64_choice = select_niche_scalar_type(-10_000_000_000, -1);
        assert_eq!(neg_i64_choice.rust_type, "core::num::NonZeroI64");
        assert_eq!(neg_i64_choice.option_size_bytes, 8);
        assert!(neg_i64_choice.is_niche_optimized);
        assert!(neg_i64_choice.is_signed);
    }

    #[test]
    fn test_niche_scalar_zero_inclusive_primitives() {
        assert_eq!(select_niche_scalar_type(0, 255).rust_type, "u8");
        assert!(!select_niche_scalar_type(0, 255).is_niche_optimized);
        assert_eq!(select_niche_scalar_type(-128, 127).rust_type, "i8");
        assert_eq!(select_niche_scalar_type(0, 65_535).rust_type, "u16");
        assert_eq!(select_niche_scalar_type(-32_768, 32_767).rust_type, "i16");
        assert_eq!(
            select_niche_scalar_type(0, u32::MAX as i128).rust_type,
            "u32"
        );
        assert_eq!(
            select_niche_scalar_type(i32::MIN as i128, i32::MAX as i128).rust_type,
            "i32"
        );
        assert_eq!(
            select_niche_scalar_type(0, u64::MAX as i128).rust_type,
            "u64"
        );
        assert_eq!(
            select_niche_scalar_type(i64::MIN as i128, i64::MAX as i128).rust_type,
            "i64"
        );
        assert_eq!(
            select_niche_scalar_type(i128::MIN, i128::MAX).rust_type,
            "i128"
        );
    }

    #[test]
    fn test_niche_scalar_swapped_bounds_normalized() {
        let choice = select_niche_scalar_type(200, 1);
        assert_eq!(choice.rust_type, "core::num::NonZeroU8");
        assert!(choice.is_niche_optimized);
    }

    #[test]
    fn test_compact_enum_repr_boundaries() {
        assert_eq!(select_compact_enum_repr(0), None);
        assert_eq!(select_compact_enum_repr(1), Some("#[repr(u8)]"));
        assert_eq!(select_compact_enum_repr(256), Some("#[repr(u8)]"));
        assert_eq!(select_compact_enum_repr(257), Some("#[repr(u16)]"));
        assert_eq!(select_compact_enum_repr(65_536), Some("#[repr(u16)]"));
        assert_eq!(select_compact_enum_repr(65_537), None);
    }

    #[test]
    fn test_emit_matches_macro_boolean_collapse() {
        let arms = vec![
            (
                "State::Ready | State::Running".to_string(),
                "true".to_string(),
            ),
            ("_".to_string(), "false".to_string()),
        ];
        assert_eq!(
            emit_idiomatic_match_or_matches_macro("state", &arms),
            "matches!(state, State::Ready | State::Running)"
        );

        let multi_arms = vec![
            ("Kind::A".to_string(), "true".to_string()),
            ("Kind::B".to_string(), "true".to_string()),
            ("_".to_string(), "false".to_string()),
        ];
        assert_eq!(
            emit_idiomatic_match_or_matches_macro("kind", &multi_arms),
            "matches!(kind, Kind::A | Kind::B)"
        );

        let negated_arms = vec![
            ("Kind::Error".to_string(), "false".to_string()),
            ("_".to_string(), "true".to_string()),
        ];
        assert_eq!(
            emit_idiomatic_match_or_matches_macro("kind", &negated_arms),
            "!matches!(kind, Kind::Error)"
        );
    }

    #[test]
    fn test_emit_if_matches_and_binding_safety() {
        let simple_arms = vec![
            ("Mode::Fast".to_string(), "1".to_string()),
            ("_".to_string(), "0".to_string()),
        ];
        assert_eq!(
            emit_idiomatic_match_or_matches_macro("mode", &simple_arms),
            "if matches!(mode, Mode::Fast) { 1 } else { 0 }"
        );

        let binding_arms = vec![
            ("Some(v)".to_string(), "v + 1".to_string()),
            ("_".to_string(), "0".to_string()),
        ];
        let emitted = emit_idiomatic_match_or_matches_macro("opt", &binding_arms);
        assert!(emitted.starts_with("match opt {"));
        assert!(emitted.contains("Some(v) => v + 1,"));
    }

    #[test]
    fn test_niche_scalar_gated_blocks_nonzero_on_wire_ffi_port_boundary() {
        let priv_pos = select_niche_scalar_type_gated(1, 255, TypeBoundary::PrivateInternal);
        assert_eq!(priv_pos.rust_type, "core::num::NonZeroU8");
        assert!(priv_pos.is_niche_optimized);

        let wire_pos = select_niche_scalar_type_gated(1, 255, TypeBoundary::WireOrFfiOrPort);
        assert_eq!(wire_pos.rust_type, "u8");
        assert!(!wire_pos.is_niche_optimized);
        assert_eq!(wire_pos.option_tag_bytes_saved, 0);

        let priv_neg = select_niche_scalar_type_gated(-100, -1, TypeBoundary::PrivateInternal);
        assert_eq!(priv_neg.rust_type, "core::num::NonZeroI8");
        assert!(priv_neg.is_niche_optimized);

        let wire_neg = select_niche_scalar_type_gated(-100, -1, TypeBoundary::WireOrFfiOrPort);
        assert_eq!(wire_neg.rust_type, "i8");
        assert!(!wire_neg.is_niche_optimized);
        assert_eq!(wire_neg.option_tag_bytes_saved, 0);
    }

    #[test]
    fn test_optimize_rust0_matches_end_to_end() {
        let src = "\
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Init,
    Active,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicWirePhase {
    Init,
    Active,
    Done,
}

#[repr(u8)]
enum AlreadyTagged {
    One,
    Two,
}

pub fn is_live(phase: Phase) -> bool {
    match phase {
        Phase::Init | Phase::Active => true,
        _ => false,
    }
}

pub fn priority(phase: Phase) -> u8 {
    match phase {
        Phase::Active => 10,
        _ => 1,
    }
}

pub fn unwrap_plus(opt: Option<u32>) -> u32 {
    match opt {
        Some(v) => v + 1,
        _ => 0,
    }
}
";

        let report = optimize_rust0_matches(src);
        assert_eq!(report.compact_enum_reprs_added, 1);
        assert_eq!(report.enum_repr_map.get("Phase"), Some(&"#[repr(u8)]"));
        assert!(!report.enum_repr_map.contains_key("PublicWirePhase"));
        assert!(!report.enum_repr_map.contains_key("AlreadyTagged"));
        assert_eq!(report.matches_macros_emitted, 1);
        assert_eq!(report.if_matches_emitted, 1);
        assert_eq!(report.total_matches_inspected, 3);
        assert!(
            report
                .optimized_source
                .contains("#[repr(u8)]\nenum Phase {")
        );
        assert!(
            !report
                .optimized_source
                .contains("#[repr(u8)]\npub enum PublicWirePhase {")
        );
        assert!(
            report
                .optimized_source
                .contains("matches!(phase, Phase::Init | Phase::Active)")
        );
        assert!(
            report
                .optimized_source
                .contains("if matches!(phase, Phase::Active) { 10 } else { 1 }")
        );
        assert!(report.optimized_source.contains("Some(v) => v + 1,"));
    }

    #[test]
    fn test_optimize_rust0_matches_ignores_strings_and_comments() {
        let src = "\
// match x { A => true, _ => false }
pub fn note() -> &'static str {
    \"match x { A => true, _ => false }\"
}
";
        let report = optimize_rust0_matches(src);
        assert_eq!(report.total_matches_inspected, 0);
        assert_eq!(report.matches_macros_emitted, 0);
        assert_eq!(report.if_matches_emitted, 0);
        assert_eq!(report.optimized_source, src);
    }
}
