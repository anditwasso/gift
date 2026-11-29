// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift Ω Stage 6 Bit-Width Synthesis & Live `rustc` Layout Proof Bridge.
//!
//! Bridges [`crate::bitwidth_synth`] (`ValueInterval`, `OptimalRustInt`,
//! `synthesize_entity_layout`) to real Stage 6 Rust 2024 code generation:
//!
//!   Parses Gift Ω entity field declarations, `always` range bounds (both
//!   conjunctive `0 <= r && r < 256` and chained `0 <= r < 256`), `keep`
//!   conservation invariants, and state transitions.
//!
//!   Infers exact `ValueInterval` bounds for every field via lattice
//!   intersection (`ValueInterval::intersect`).
//!
//!   Emits a complete `#![forbid(unsafe_code)]`, `#![no_std]`-compatible
//!   Rust 2024 `#[repr(C)]` struct with optimal primitive integer types
//!   (`u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64`, `i128`) sorted in
//!   padding-optimal descending alignment order, checked constructors,
//!   invariant checks, and `step_in_place` transition methods.
//!
//!   Verifies the emitted optimal struct against a naive `i128` baseline by
//!   compiling BOTH with live `rustc --edition 2024 -C opt-level=3 -D warnings`,
//!   executing the native binary, and reading back actual machine-code
//!   `core::mem::size_of`, `core::mem::align_of`, and `core::mem::offset_of!`.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Zero warnings under `rustc --edition 2024 -C opt-level=3 -D warnings`
//!
//!   Guaranteed RAII cleanup of all temporary build directories

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::bitwidth_synth::{
    EntityLayoutReport, OptimalRustInt, ValueInterval, synthesize_entity_layout,
};
use crate::rust0_match_niche_emit::{
    NicheScalarChoice, TypeBoundary, select_niche_scalar_type_gated,
};

static LIVE_PROOF_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Data Structures
// ============================================================================

/// Parsed Gift Ω entity field definition with optional initial value and
/// inferred exact integer interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedOmegaField {
    pub name: String,
    pub init_value: i128,
    pub has_explicit_init: bool,
    pub interval: ValueInterval,
}

/// Parsed transition assignment inside a Gift Ω entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmegaTransitionOp {
    Assign { field: String, expr: String },
    AddAssign { field: String, expr: String },
    SubAssign { field: String, expr: String },
}

/// Parsed causal transition inside a Gift Ω entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedOmegaTransition {
    pub name: String,
    pub params: Vec<String>,
    pub guard: Option<String>,
    pub ops: Vec<OmegaTransitionOp>,
}

const fn default_type_boundary() -> TypeBoundary {
    TypeBoundary::PrivateInternal
}

/// Parsed Gift Ω entity ready for bit-width layout synthesis and Stage 6 codegen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedOmegaEntity {
    pub entity_name: String,
    /// Visibility / ABI boundary governing gated `NonZero*` niche selection.
    #[serde(skip, default = "default_type_boundary")]
    pub boundary: TypeBoundary,
    pub fields: Vec<ParsedOmegaField>,
    pub transitions: Vec<ParsedOmegaTransition>,
}

/// Stage 6 Rust 2024 bit-width code generation artifact and static layout metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage6BitwidthCodegen {
    pub entity_name: String,
    pub layout: EntityLayoutReport,
    pub naive_i128_bytes: usize,
    pub optimal_packed_bytes: usize,
    pub optimal_align: usize,
    pub memory_saved_vs_i128_bps: u32,
    pub memory_saved_vs_i64_bps: u32,
    pub rust_no_std_lib_rs: String,
}

/// Live `rustc` machine-code proof report comparing the emitted optimal
/// `#[repr(C)]` struct against a naive `i128` baseline struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveBitwidthProofReport {
    pub entity_name: String,
    pub field_types: Vec<(String, OptimalRustInt)>,
    pub field_offsets_bytes: BTreeMap<String, usize>,
    pub predicted_optimal_bytes: usize,
    pub live_optimal_size_bytes: usize,
    pub live_optimal_align_bytes: usize,
    pub live_naive_i128_size_bytes: usize,
    pub live_naive_i128_align_bytes: usize,
    pub live_memory_saved_vs_i128_bps: u32,
    pub live_memory_saved_vs_i64_bps: u32,
    pub nostd_lib_compiled_clean: bool,
    pub native_bin_compiled_clean: bool,
    pub step_in_place_verified: bool,
    pub emitted_rust_source: String,
    pub layout_report: EntityLayoutReport,
}

// ============================================================================
// Gift Ω Entity & `always` Range Bound Parser
// ============================================================================

#[derive(Debug, Clone)]
struct RawFieldDecl {
    name: String,
    init_value: i128,
    has_explicit_init: bool,
}

/// Parses a Gift Ω entity definition and infers exact [`ValueInterval`] bounds
/// for every declared field from `always` range laws and `keep` conservation laws.
pub fn parse_omega_entity_intervals(omega_entity_src: &str) -> Result<ParsedOmegaEntity, String> {
    let normalized = omega_entity_src.replace("\r\n", "\n").replace('\r', "\n");
    let raw_lines: Vec<&str> = normalized.lines().collect();

    let mut entity_name: Option<String> = None;
    let mut boundary = TypeBoundary::PrivateInternal;
    let mut header_idx: usize = 0;
    let mut is_brace_entity = false;

    for (idx, raw) in raw_lines.iter().enumerate() {
        let stripped = strip_line_comment(raw).trim();
        if stripped.is_empty() {
            continue;
        }
        if matches!(
            stripped,
            "@port" | "@wire" | "@ffi" | "#[port]" | "#[wire]" | "#[ffi]"
        ) {
            boundary = TypeBoundary::WireOrFfiOrPort;
            continue;
        }
        let header_body = if let Some(rest) = stripped
            .strip_prefix("port ")
            .or_else(|| stripped.strip_prefix("wire "))
            .or_else(|| stripped.strip_prefix("ffi "))
        {
            boundary = TypeBoundary::WireOrFfiOrPort;
            rest.trim()
        } else {
            stripped
        };
        if let Some(name) = header_body.strip_suffix('{') {
            let trimmed_name = name.trim();
            if is_valid_type_ident(trimmed_name) {
                entity_name = Some(trimmed_name.to_string());
                header_idx = idx;
                is_brace_entity = true;
                break;
            }
        }
        if let Some(name) = header_body.strip_suffix(':') {
            let trimmed_name = name.trim();
            if is_valid_type_ident(trimmed_name) {
                entity_name = Some(trimmed_name.to_string());
                header_idx = idx;
                is_brace_entity = false;
                break;
            }
        }
        return Err(format!(
            "expected Gift entity header `EntityName {{` or `EntityName:` on line {}, found `{stripped}`",
            idx + 1
        ));
    }

    let entity_name = entity_name.ok_or_else(|| {
        "no Gift entity header (`EntityName {` or `EntityName:`) found in source".to_string()
    })?;

    let mut field_order: Vec<String> = Vec::new();
    let mut fields_by_name: BTreeMap<String, RawFieldDecl> = BTreeMap::new();
    let mut intervals: BTreeMap<String, ValueInterval> = BTreeMap::new();
    let mut keep_laws: Vec<(Vec<String>, Option<i128>)> = Vec::new();
    let mut transitions: Vec<ParsedOmegaTransition> = Vec::new();

    let mut idx = header_idx + 1;
    while idx < raw_lines.len() {
        let raw = raw_lines[idx];
        let without_comment = strip_line_comment(raw);
        let trimmed = without_comment.trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }

        if is_brace_entity && trimmed == "}" {
            break;
        }
        let indent = count_leading_spaces(without_comment);
        if !is_brace_entity && indent == 0 {
            break;
        }

        if let Some(rest) = trimmed.strip_prefix("always ") {
            apply_always_clause(rest.trim(), &mut intervals)?;
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("never ") {
            apply_never_clause(rest.trim(), &mut intervals)?;
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("keep ") {
            let (sum_terms, explicit_bound) = parse_keep_sum_and_bound(rest.trim());
            if sum_terms.len() >= 2 {
                keep_laws.push((sum_terms, explicit_bound));
            }
            idx += 1;
            continue;
        }

        if (trimmed.ends_with(':') || trimmed.ends_with('{')) && trimmed.contains('(') {
            let (transition, next_idx) = parse_transition_block(&raw_lines, idx, indent)?;
            transitions.push(transition);
            idx = next_idx;
            continue;
        }

        // Otherwise, parse one or more comma-separated field declarations:
        //   `r = 0, g = 0, b = 0, a = 255`
        //   `buyer: Int = 1_000_000, seller: Int = 0`
        //   `temp: Int`
        for part in trimmed.split(',') {
            let decl = part.trim();
            if decl.is_empty() {
                continue;
            }
            let parsed = parse_field_decl(decl)?;
            if !fields_by_name.contains_key(&parsed.name) {
                field_order.push(parsed.name.clone());
                intervals
                    .entry(parsed.name.clone())
                    .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
            }
            fields_by_name.insert(parsed.name.clone(), parsed);
        }

        idx += 1;
    }

    if field_order.is_empty() {
        return Err(format!("entity `{entity_name}` declares no integer fields"));
    }

    // Apply N-ary (n >= 2, incl. 3-party / 4-party+) Karr Affine (== M) & Template Polyhedra (<= M)
    // conservation upper bounds when all participating fields are proven non-negative (`lo >= 0`).
    for (terms, explicit_cap) in &keep_laws {
        if terms
            .iter()
            .all(|t| intervals.get(t).map(|iv| iv.lo >= 0).unwrap_or(false))
        {
            let mut derived_cap = *explicit_cap;
            if derived_cap.is_none()
                && terms.iter().all(|t| {
                    fields_by_name
                        .get(t)
                        .map(|f| f.has_explicit_init)
                        .unwrap_or(false)
                })
            {
                let mut total: i128 = 0;
                let mut overflowed = false;
                for t in terms {
                    if let Some(f) = fields_by_name.get(t) {
                        if let Some(next) = total.checked_add(f.init_value) {
                            total = next;
                        } else {
                            overflowed = true;
                            break;
                        }
                    }
                }
                if !overflowed && total >= 0 {
                    derived_cap = Some(total);
                }
            }
            if let Some(cap) = derived_cap
                && cap >= 0
            {
                for t in terms {
                    if let Some(iv) = intervals.get_mut(t) {
                        *iv = iv.intersect(ValueInterval::new(0, cap));
                    }
                }
            }
        }
    }

    // Validate every declared field's interval and initializer consistency.
    let mut fields: Vec<ParsedOmegaField> = Vec::with_capacity(field_order.len());
    for name in &field_order {
        let decl = fields_by_name
            .get(name)
            .ok_or_else(|| format!("internal error: missing field `{name}`"))?;
        let interval = *intervals
            .get(name)
            .unwrap_or(&ValueInterval::new(i128::MIN, i128::MAX));

        if interval.is_empty() {
            return Err(format!(
                "unsatisfiable `always` range bounds for `{entity_name}.{name}`: empty interval [{}, {}]",
                interval.lo, interval.hi
            ));
        }

        let init_value = if decl.has_explicit_init {
            if !interval.contains(decl.init_value) {
                return Err(format!(
                    "initial value `{}` for `{entity_name}.{name}` violates inferred interval [{}..={}]",
                    decl.init_value, interval.lo, interval.hi
                ));
            }
            decl.init_value
        } else if interval.contains(0) {
            0
        } else {
            interval.lo
        };

        fields.push(ParsedOmegaField {
            name: decl.name.clone(),
            init_value,
            has_explicit_init: decl.has_explicit_init,
            interval,
        });
    }

    Ok(ParsedOmegaEntity {
        entity_name,
        boundary,
        fields,
        transitions,
    })
}

fn parse_field_decl(decl: &str) -> Result<RawFieldDecl, String> {
    // Supported forms:
    //   `name = 123`
    //   `name: Int = 123`
    //   `name: Int`
    //   `name`
    let (lhs, rhs_opt) = match decl.split_once('=') {
        Some((l, r)) => (l.trim(), Some(r.trim())),
        None => (decl.trim(), None),
    };

    let field_name = match lhs.split_once(':') {
        Some((n, _ty)) => n.trim(),
        None => lhs.trim(),
    };

    if !is_valid_value_ident(field_name) {
        return Err(format!(
            "invalid field identifier `{field_name}` in `{decl}`"
        ));
    }

    match rhs_opt {
        Some(rhs) => {
            let val = parse_i128_literal(rhs).ok_or_else(|| {
                format!("invalid integer initializer `{rhs}` for field `{field_name}`")
            })?;
            Ok(RawFieldDecl {
                name: field_name.to_string(),
                init_value: val,
                has_explicit_init: true,
            })
        }
        None => Ok(RawFieldDecl {
            name: field_name.to_string(),
            init_value: 0,
            has_explicit_init: false,
        }),
    }
}

fn apply_always_clause(
    clause: &str,
    intervals: &mut BTreeMap<String, ValueInterval>,
) -> Result<(), String> {
    for conjunct in split_logical_and(clause) {
        let piece = conjunct.trim();
        if piece.is_empty() {
            continue;
        }
        apply_comparison_chain(piece, intervals)?;
    }
    Ok(())
}

fn apply_never_clause(
    clause: &str,
    intervals: &mut BTreeMap<String, ValueInterval>,
) -> Result<(), String> {
    let trimmed = clause.trim();
    if trimmed.contains("&&") || trimmed.contains("||") {
        return Ok(());
    }
    let tokens = tokenize_comparison_chain(trimmed)?;
    if tokens.len() == 3 {
        let lhs = &tokens[0];
        let op = &tokens[1];
        let rhs = &tokens[2];
        let negated_op = match op.as_str() {
            "<" => ">=",
            "<=" => ">",
            ">" => "<=",
            ">=" => "<",
            _ => return Ok(()),
        };
        apply_single_comparison(lhs, negated_op, rhs, intervals)?;
    }
    Ok(())
}

fn apply_comparison_chain(
    expr: &str,
    intervals: &mut BTreeMap<String, ValueInterval>,
) -> Result<(), String> {
    let tokens = tokenize_comparison_chain(expr)?;
    if tokens.len() < 3 || tokens.len() % 2 == 0 {
        return Ok(());
    }
    // Handles both single comparisons (`a <= 255`) and chained inequalities
    // (`0 <= r < 256` -> `0 <= r` AND `r < 256`).
    let mut i = 0;
    while i + 2 < tokens.len() {
        apply_single_comparison(&tokens[i], &tokens[i + 1], &tokens[i + 2], intervals)?;
        i += 2;
    }
    Ok(())
}

fn apply_single_comparison(
    lhs: &str,
    op: &str,
    rhs: &str,
    intervals: &mut BTreeMap<String, ValueInterval>,
) -> Result<(), String> {
    let lhs_num = parse_i128_literal(lhs);
    let rhs_num = parse_i128_literal(rhs);

    match (lhs_num, rhs_num) {
        (None, Some(bound)) if is_valid_value_ident(lhs) => {
            let constraint = interval_for_ident_op_const(op, bound)?;
            let entry = intervals
                .entry(lhs.to_string())
                .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
            *entry = entry.intersect(constraint);
        }
        (Some(bound), None) if is_valid_value_ident(rhs) => {
            let flipped = flip_comparison_op(op)?;
            let constraint = interval_for_ident_op_const(flipped, bound)?;
            let entry = intervals
                .entry(rhs.to_string())
                .or_insert(ValueInterval::new(i128::MIN, i128::MAX));
            *entry = entry.intersect(constraint);
        }
        _ => {
            // Relational constraints between two identifiers (e.g. `a <= b`) are
            // preserved without narrowing a constant bound here.
        }
    }
    Ok(())
}

fn interval_for_ident_op_const(op: &str, bound: i128) -> Result<ValueInterval, String> {
    match op {
        ">=" => Ok(ValueInterval::new(bound, i128::MAX)),
        ">" => {
            if bound == i128::MAX {
                Ok(ValueInterval::EMPTY)
            } else {
                Ok(ValueInterval::new(bound + 1, i128::MAX))
            }
        }
        "<=" => Ok(ValueInterval::new(i128::MIN, bound)),
        "<" => {
            if bound == i128::MIN {
                Ok(ValueInterval::EMPTY)
            } else {
                Ok(ValueInterval::new(i128::MIN, bound - 1))
            }
        }
        "==" => Ok(ValueInterval::point(bound)),
        _ => Err(format!("unsupported comparison operator `{op}`")),
    }
}

fn flip_comparison_op(op: &str) -> Result<&'static str, String> {
    match op {
        "<" => Ok(">"),
        "<=" => Ok(">="),
        ">" => Ok("<"),
        ">=" => Ok("<="),
        "==" => Ok("=="),
        _ => Err(format!("unsupported comparison operator `{op}`")),
    }
}

fn tokenize_comparison_chain(expr: &str) -> Result<Vec<String>, String> {
    let bytes = expr.as_bytes();
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        let two_char = if i + 1 < bytes.len() {
            Some(&expr[i..i + 2])
        } else {
            None
        };

        if matches!(two_char, Some("<=" | ">=" | "==" | "!=")) {
            let operand = current.trim();
            if !operand.is_empty() {
                tokens.push(operand.to_string());
                current.clear();
            }
            tokens.push(two_char.unwrap_or("").to_string());
            i += 2;
            continue;
        }

        if ch == '<' || ch == '>' {
            let operand = current.trim();
            if !operand.is_empty() {
                tokens.push(operand.to_string());
                current.clear();
            }
            tokens.push(ch.to_string());
            i += 1;
            continue;
        }

        current.push(ch);
        i += 1;
    }

    let tail = current.trim();
    if !tail.is_empty() {
        tokens.push(tail.to_string());
    }

    Ok(tokens)
}

fn split_logical_and(clause: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for part in clause.split("&&") {
        for sub in part.split(" and ") {
            out.push(sub.trim());
        }
    }
    out
}

fn parse_keep_sum_and_bound(expr: &str) -> (Vec<String>, Option<i128>) {
    let (lhs, bound_opt) = if let Some((l, r)) = expr.split_once("<=") {
        (l.trim(), parse_i128_literal(r.trim()))
    } else if let Some((l, r)) = expr.split_once("==") {
        (l.trim(), parse_i128_literal(r.trim()))
    } else {
        (expr.trim(), None)
    };
    let mut terms = Vec::new();
    for part in lhs.split('+') {
        let trimmed = part.trim();
        if is_valid_value_ident(trimmed) {
            terms.push(trimmed.to_string());
        } else {
            return (Vec::new(), None);
        }
    }
    (terms, bound_opt)
}

/// Checks whether any entity field exceeds a narrower locked `port` boundary interval,
/// failing closed with canonical `E-RANGE-PORT-OVERFLOW`.
pub fn check_port_range_overflow(
    entity: &ParsedOmegaEntity,
    port_name: &str,
    port_limits: &BTreeMap<String, ValueInterval>,
) -> Result<(), String> {
    for f in &entity.fields {
        if let Some(&limit) = port_limits.get(&f.name)
            && (f.interval.lo < limit.lo || f.interval.hi > limit.hi)
        {
            return Err(format!(
                "{}: `{}.{}` interval [{}..={}] overflows `port {port_name}` contract [{}..={}]",
                crate::diagnostic_catalog_ssot::ERR_E_RANGE_PORT_OVERFLOW,
                entity.entity_name,
                f.name,
                f.interval.lo,
                f.interval.hi,
                limit.lo,
                limit.hi
            ));
        }
    }
    Ok(())
}

fn parse_transition_block(
    raw_lines: &[&str],
    header_idx: usize,
    header_indent: usize,
) -> Result<(ParsedOmegaTransition, usize), String> {
    let header_clean = strip_line_comment(raw_lines[header_idx]).trim();
    let is_brace = header_clean.ends_with('{');
    let without_opener = header_clean
        .strip_suffix('{')
        .or_else(|| header_clean.strip_suffix(':'))
        .ok_or_else(|| format!("transition header missing `{{` or `:`: `{header_clean}`"))?
        .trim();

    let (sig_part, guard) = match without_opener.split_once(" when ") {
        Some((s, g)) => (s.trim(), Some(desugar_guard_expr(g.trim())?)),
        None => (without_opener, None),
    };

    let open_paren = sig_part
        .find('(')
        .ok_or_else(|| format!("transition signature missing `(`: `{sig_part}`"))?;
    let close_paren = sig_part
        .rfind(')')
        .ok_or_else(|| format!("transition signature missing `)`: `{sig_part}`"))?;

    let name = sig_part[..open_paren].trim();
    if !is_valid_value_ident(name) {
        return Err(format!("invalid transition name `{name}`"));
    }

    let params_str = sig_part[open_paren + 1..close_paren].trim();
    let mut params = Vec::new();
    if !params_str.is_empty() {
        for raw_p in params_str.split(',') {
            let p_name = match raw_p.split_once(':') {
                Some((n, _ty)) => n.trim(),
                None => raw_p.trim(),
            };
            if !is_valid_value_ident(p_name) {
                return Err(format!(
                    "invalid transition parameter `{p_name}` in `{sig_part}`"
                ));
            }
            params.push(p_name.to_string());
        }
    }

    let mut ops = Vec::new();
    let mut idx = header_idx + 1;
    while idx < raw_lines.len() {
        let line_clean = strip_line_comment(raw_lines[idx]);
        let trimmed = line_clean.trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }
        let indent = count_leading_spaces(line_clean);
        if is_brace {
            if trimmed == "}" {
                idx += 1;
                break;
            }
        } else if indent <= header_indent {
            break;
        }
        if let Some((lhs, rhs)) = trimmed.split_once("+=") {
            ops.push(OmegaTransitionOp::AddAssign {
                field: lhs.trim().to_string(),
                expr: rhs.trim().to_string(),
            });
        } else if let Some((lhs, rhs)) = trimmed.split_once("-=") {
            ops.push(OmegaTransitionOp::SubAssign {
                field: lhs.trim().to_string(),
                expr: rhs.trim().to_string(),
            });
        } else if let Some((lhs, rhs)) = trimmed.split_once('=') {
            ops.push(OmegaTransitionOp::Assign {
                field: lhs.trim().to_string(),
                expr: rhs.trim().to_string(),
            });
        }
        idx += 1;
    }

    Ok((
        ParsedOmegaTransition {
            name: name.to_string(),
            params,
            guard,
            ops,
        },
        idx,
    ))
}

fn desugar_guard_expr(guard: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    for conjunct in split_logical_and(guard) {
        let tokens = tokenize_comparison_chain(conjunct)?;
        if tokens.len() >= 3 && tokens.len() % 2 == 1 {
            let mut i = 0;
            while i + 2 < tokens.len() {
                parts.push(format!(
                    "({} {} {})",
                    tokens[i],
                    tokens[i + 1],
                    tokens[i + 2]
                ));
                i += 2;
            }
        } else if !conjunct.is_empty() {
            parts.push(format!("({conjunct})"));
        }
    }
    Ok(parts.join(" && "))
}

// ============================================================================
// Stage 6 Rust 2024 Bit-Width Code Generator
// ============================================================================

/// Synthesizes a padding-optimal `#[repr(C)]` Rust 2024 `#![no_std]` module
/// directly from Gift Ω entity source code via [`crate::bitwidth_synth`].
///
/// Emits `pub fn` (never implicit `pub const fn`) by default to uphold Rust SemVer
/// const-stability; use [`emit_stage6_bitwidth_rust_with_const_opt_in`] for explicit opt-in.
pub fn emit_stage6_bitwidth_rust(omega_entity_src: &str) -> Result<Stage6BitwidthCodegen, String> {
    emit_stage6_bitwidth_rust_with_const_opt_in(omega_entity_src, false)
}

/// Synthesizes a padding-optimal `#[repr(C)]` Rust 2024 `#![no_std]` module with
/// explicit opt-in for `pub const fn default_init()`.
pub fn emit_stage6_bitwidth_rust_with_const_opt_in(
    omega_entity_src: &str,
    explicit_pub_const: bool,
) -> Result<Stage6BitwidthCodegen, String> {
    let entity = parse_omega_entity_intervals(omega_entity_src)?;
    emit_parsed_entity_rust(&entity, explicit_pub_const)
}

/// Synthesizes a padding-optimal `#[repr(C)]` Rust 2024 `#![no_std]` module under an
/// explicit [`TypeBoundary`] override (`PrivateInternal` vs `WireOrFfiOrPort`).
pub fn emit_stage6_bitwidth_rust_with_boundary(
    omega_entity_src: &str,
    boundary: TypeBoundary,
    explicit_pub_const: bool,
) -> Result<Stage6BitwidthCodegen, String> {
    let mut entity = parse_omega_entity_intervals(omega_entity_src)?;
    entity.boundary = boundary;
    emit_parsed_entity_rust(&entity, explicit_pub_const)
}

fn emit_parsed_entity_rust(
    entity: &ParsedOmegaEntity,
    explicit_pub_const: bool,
) -> Result<Stage6BitwidthCodegen, String> {
    let field_intervals: Vec<(String, ValueInterval)> = entity
        .fields
        .iter()
        .map(|f| (f.name.clone(), f.interval))
        .collect();

    let layout = synthesize_entity_layout(&entity.entity_name, &field_intervals, None);
    let optimal_align = layout.fields.iter().map(|f| f.align).max().unwrap_or(1);
    let naive_i128_bytes = entity.fields.len().saturating_mul(16);
    let memory_saved_vs_i128_bps = compute_saved_bps(naive_i128_bytes, layout.optimal_packed_bytes);

    let rust_no_std_lib_rs = render_stage6_nostd_module(entity, &layout, explicit_pub_const);

    Ok(Stage6BitwidthCodegen {
        entity_name: entity.entity_name.clone(),
        optimal_packed_bytes: layout.optimal_packed_bytes,
        memory_saved_vs_i64_bps: layout.memory_saved_bps,
        layout,
        naive_i128_bytes,
        optimal_align,
        memory_saved_vs_i128_bps,
        rust_no_std_lib_rs,
    })
}

fn render_stage6_nostd_module(
    entity: &ParsedOmegaEntity,
    layout: &EntityLayoutReport,
    explicit_pub_const: bool,
) -> String {
    let mut out = String::new();
    let name = &entity.entity_name;
    let cmd_enum = format!("{name}Command");
    let naive_struct = format!("{name}NaiveI128");

    let init_by_name: BTreeMap<&str, i128> = entity
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.init_value))
        .collect();

    let niche_by_name: BTreeMap<&str, NicheScalarChoice> = layout
        .fields
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                select_niche_scalar_type_gated(f.interval.lo, f.interval.hi, entity.boundary),
            )
        })
        .collect();

    let field_set: BTreeSet<&str> = entity.fields.iter().map(|f| f.name.as_str()).collect();
    let mut mutated_fields: BTreeSet<&str> = BTreeSet::new();
    for tr in &entity.transitions {
        for op in &tr.ops {
            let target = match op {
                OmegaTransitionOp::Assign { field, .. }
                | OmegaTransitionOp::AddAssign { field, .. }
                | OmegaTransitionOp::SubAssign { field, .. } => field.as_str(),
            };
            if field_set.contains(target) {
                mutated_fields.insert(target);
            }
        }
    }

    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-generated Gift Omega Stage 6 bit-width-optimal Rust 2024 module for `{name}`."
    );
    let _ = writeln!(
        out,
        "//! Packed `#[repr(C)]` size: {} bytes (naive i128: {} bytes, naive i64: {} bytes).",
        layout.optimal_packed_bytes,
        entity.fields.len().saturating_mul(16),
        layout.naive_i64_bytes
    );
    let _ = writeln!(out);

    // 1. Padding-optimal #[repr(C)] struct (fields sorted by descending alignment).
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name} {{");
    for f in &layout.fields {
        let field_ty_name = niche_by_name
            .get(f.name.as_str())
            .map_or(f.rust_ty.rust_type_name(), |c| c.rust_type);
        let _ = writeln!(
            out,
            "    pub {}: {}, // proven [{}..={}] (size={}B, align={}B)",
            f.name, field_ty_name, f.interval.lo, f.interval.hi, f.byte_size, f.align
        );
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // 2. Naive i128 baseline #[repr(C)] struct for live machine-code comparison.
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {naive_struct} {{");
    for f in &entity.fields {
        let _ = writeln!(out, "    pub {}: i128,", f.name);
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // 3. Command enum for `step_in_place`.
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {cmd_enum} {{");
    let _ = writeln!(out, "    Reset,");
    if entity.transitions.is_empty() {
        let _ = write!(out, "    SetAll {{ ");
        for (idx, f) in entity.fields.iter().enumerate() {
            if idx > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{}: i128", f.name);
        }
        let _ = writeln!(out, " }},");
    } else {
        for tr in &entity.transitions {
            let variant = to_pascal_case(&tr.name);
            if tr.params.is_empty() {
                let _ = writeln!(out, "    {variant},");
            } else {
                let _ = write!(out, "    {variant} {{ ");
                for (idx, p) in tr.params.iter().enumerate() {
                    if idx > 0 {
                        let _ = write!(out, ", ");
                    }
                    let _ = write!(out, "{p}: i128");
                }
                let _ = writeln!(out, " }},");
            }
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // 4. Inherent impl: `default_init`, `new_checked`, `check_invariants`, `step_in_place`.
    let _ = writeln!(out, "impl {name} {{");

    // `default_init` (`pub const fn` strictly via explicit opt-in)
    let default_init_sig = if explicit_pub_const {
        "    pub const fn default_init() -> Self {"
    } else {
        "    pub fn default_init() -> Self {"
    };
    let _ = writeln!(out, "{default_init_sig}");
    let _ = writeln!(out, "        Self {{");
    for f in &layout.fields {
        let init_val = *init_by_name.get(f.name.as_str()).unwrap_or(&0);
        let lit = format_typed_int_literal(init_val, f.rust_ty);
        if let Some(choice) = niche_by_name.get(f.name.as_str())
            && choice.is_niche_optimized
        {
            let _ = writeln!(
                out,
                "            {}: match {}::new({lit}) {{ Some(v) => v, None => {}::MIN }},",
                f.name, choice.rust_type, choice.rust_type
            );
        } else {
            let _ = writeln!(out, "            {}: {lit},", f.name);
        }
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `new_checked` (parameters in canonical declaration order; safe `<T>::try_from` narrowing)
    let _ = write!(out, "    pub fn new_checked(");
    for (idx, f) in entity.fields.iter().enumerate() {
        if idx > 0 {
            let _ = write!(out, ", ");
        }
        let _ = write!(out, "{}: i128", f.name);
    }
    let _ = writeln!(out, ") -> Result<Self, &'static str> {{");
    for f in &layout.fields {
        if f.interval.lo > i128::MIN {
            let lo_lit = format_i128_expr(f.interval.lo);
            let _ = writeln!(
                out,
                "        if {} < {lo_lit} {{ return Err(\"invariant lower bound violated: {}\"); }}",
                f.name, f.name
            );
        }
        if f.interval.hi < i128::MAX {
            let hi_lit = format_i128_expr(f.interval.hi);
            let _ = writeln!(
                out,
                "        if {} > {hi_lit} {{ return Err(\"invariant upper bound violated: {}\"); }}",
                f.name, f.name
            );
        }
    }
    let _ = writeln!(out, "        Ok(Self {{");
    for f in &layout.fields {
        let is_niche = niche_by_name
            .get(f.name.as_str())
            .is_some_and(|c| c.is_niche_optimized);
        if is_niche && let Some(choice) = niche_by_name.get(f.name.as_str()) {
            if f.rust_ty == OptimalRustInt::I128 {
                let _ = writeln!(
                    out,
                    "            {}: {}::new({}).ok_or(\"nonzero invariant violated: {}\")?,",
                    f.name, choice.rust_type, f.name, f.name
                );
            } else {
                let _ = writeln!(
                    out,
                    "            {}: {}::new({}::try_from({}).map_err(|_| \"narrowing cast out of range: {}\")?).ok_or(\"nonzero invariant violated: {}\")?,",
                    f.name,
                    choice.rust_type,
                    f.rust_ty.rust_type_name(),
                    f.name,
                    f.name,
                    f.name
                );
            }
        } else if f.rust_ty == OptimalRustInt::I128 {
            let _ = writeln!(out, "            {},", f.name);
        } else {
            let _ = writeln!(
                out,
                "            {}: {}::try_from({}).map_err(|_| \"narrowing cast out of range: {}\")?,",
                f.name,
                f.rust_ty.rust_type_name(),
                f.name,
                f.name
            );
        }
    }
    let _ = writeln!(out, "        }})");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `check_invariants` (lossless `i128::from` widening; no implicit `pub const fn`)
    let _ = writeln!(out, "    pub fn check_invariants(&self) -> bool {{");
    for f in &layout.fields {
        let needs_lo = f.interval.lo > i128::MIN;
        let needs_hi = f.interval.hi < i128::MAX;
        if !needs_lo && !needs_hi {
            continue;
        }
        let is_niche = niche_by_name
            .get(f.name.as_str())
            .is_some_and(|c| c.is_niche_optimized);
        let val_expr = match (f.rust_ty == OptimalRustInt::I128, is_niche) {
            (true, true) => format!("self.{}.get()", f.name),
            (true, false) => format!("self.{}", f.name),
            (false, true) => format!("i128::from(self.{}.get())", f.name),
            (false, false) => format!("i128::from(self.{})", f.name),
        };
        let _ = writeln!(out, "        let v_{} = {val_expr};", f.name);
        if needs_lo {
            let lo_lit = format_i128_expr(f.interval.lo);
            let _ = writeln!(
                out,
                "        if v_{} < {lo_lit} {{ return false; }}",
                f.name
            );
        }
        if needs_hi {
            let hi_lit = format_i128_expr(f.interval.hi);
            let _ = writeln!(
                out,
                "        if v_{} > {hi_lit} {{ return false; }}",
                f.name
            );
        }
    }
    let _ = writeln!(out, "        true");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `step_in_place`
    let _ = writeln!(
        out,
        "    pub fn step_in_place(&mut self, cmd: {cmd_enum}) -> Result<(), &'static str> {{"
    );
    let _ = writeln!(out, "        match cmd {{");
    let _ = writeln!(out, "            {cmd_enum}::Reset => {{");
    let _ = writeln!(out, "                *self = Self::default_init();");
    let _ = writeln!(out, "                Ok(())");
    let _ = writeln!(out, "            }}");

    if entity.transitions.is_empty() {
        let _ = write!(out, "            {cmd_enum}::SetAll {{ ");
        for (idx, f) in entity.fields.iter().enumerate() {
            if idx > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{}", f.name);
        }
        let _ = writeln!(out, " }} => {{");
        let _ = write!(out, "                *self = Self::new_checked(");
        for (idx, f) in entity.fields.iter().enumerate() {
            if idx > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{}", f.name);
        }
        let _ = writeln!(out, ")?;");
        let _ = writeln!(out, "                Ok(())");
        let _ = writeln!(out, "            }}");
    } else {
        for tr in &entity.transitions {
            let variant = to_pascal_case(&tr.name);
            if tr.params.is_empty() {
                let _ = writeln!(out, "            {cmd_enum}::{variant} => {{");
            } else {
                let _ = write!(out, "            {cmd_enum}::{variant} {{ ");
                for (idx, p) in tr.params.iter().enumerate() {
                    if idx > 0 {
                        let _ = write!(out, ", ");
                    }
                    let _ = write!(out, "{p}");
                }
                let _ = writeln!(out, " }} => {{");
            }

            // Load current fields into local `i128` bindings.
            for f in &entity.fields {
                let mut_kw = if mutated_fields.contains(f.name.as_str()) {
                    "mut "
                } else {
                    ""
                };
                let layout_field = layout.fields.iter().find(|lf| lf.name == f.name);
                let is_niche = niche_by_name
                    .get(f.name.as_str())
                    .is_some_and(|c| c.is_niche_optimized);
                let rhs = match (layout_field.map(|lf| lf.rust_ty), is_niche) {
                    (Some(OptimalRustInt::I128), true) => format!("self.{}.get()", f.name),
                    (Some(OptimalRustInt::I128), false) => format!("self.{}", f.name),
                    (_, true) => format!("i128::from(self.{}.get())", f.name),
                    (_, false) => format!("i128::from(self.{})", f.name),
                };
                let _ = writeln!(
                    out,
                    "                let {mut_kw}f_{}: i128 = {rhs};",
                    f.name
                );
            }

            if let Some(guard) = &tr.guard {
                let rewritten = rewrite_expr_field_refs(guard, &field_set);
                let _ = writeln!(
                    out,
                    "                if !({rewritten}) {{ return Err(\"transition guard rejected: {}\"); }}",
                    tr.name
                );
            }

            for op in &tr.ops {
                match op {
                    OmegaTransitionOp::Assign { field, expr } => {
                        let rhs = rewrite_expr_field_refs(expr, &field_set);
                        let _ = writeln!(out, "                f_{field} = {rhs};");
                    }
                    OmegaTransitionOp::AddAssign { field, expr } => {
                        let rhs = rewrite_expr_field_refs(expr, &field_set);
                        let _ = writeln!(
                            out,
                            "                f_{field} = f_{field}.checked_add({rhs}).ok_or(\"checked_add overflow\")?;"
                        );
                    }
                    OmegaTransitionOp::SubAssign { field, expr } => {
                        let rhs = rewrite_expr_field_refs(expr, &field_set);
                        let _ = writeln!(
                            out,
                            "                f_{field} = f_{field}.checked_sub({rhs}).ok_or(\"checked_sub underflow\")?;"
                        );
                    }
                }
            }

            let _ = write!(out, "                let next = Self::new_checked(");
            for (idx, f) in entity.fields.iter().enumerate() {
                if idx > 0 {
                    let _ = write!(out, ", ");
                }
                let _ = write!(out, "f_{}", f.name);
            }
            let _ = writeln!(out, ")?;");
            let _ = writeln!(out, "                *self = next;");
            let _ = writeln!(out, "                Ok(())");
            let _ = writeln!(out, "            }}");
        }
    }

    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// Live `rustc` Compilation & Native Binary Layout Verification
// ============================================================================

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn create(prefix: &str) -> Result<Self, String> {
        let seq = LIVE_PROOF_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("{prefix}_{pid}_{seq}"));
        fs::create_dir_all(&path)
            .map_err(|err| format!("failed to create temp dir `{}`: {err}", path.display()))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Compiles the emitted optimal Rust 2024 struct AND a naive `i128` baseline
/// struct with **live `rustc --edition 2024 -C opt-level=3 -D warnings`**,
/// executes the compiled native binary, and reads back actual machine-code
/// `core::mem::size_of`, `core::mem::align_of`, and `core::mem::offset_of!`.
pub fn verify_bitwidth_layout_live_rustc(
    omega_entity_src: &str,
) -> Result<LiveBitwidthProofReport, String> {
    let codegen = emit_stage6_bitwidth_rust(omega_entity_src)?;
    let temp_guard = TempDirGuard::create("gift_omega_stage6_bitwidth")?;

    let lib_rs_path = temp_guard.path().join("omega_optimal_lib.rs");
    let rlib_out_path = temp_guard.path().join("libomega_optimal_lib.rlib");
    let probe_rs_path = temp_guard.path().join("omega_layout_probe.rs");
    let probe_bin_path = temp_guard.path().join("omega_layout_probe_bin");

    // Step 1: Compile the emitted `#![no_std]` `#![forbid(unsafe_code)]` library
    // with live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings`.
    fs::write(&lib_rs_path, &codegen.rust_no_std_lib_rs)
        .map_err(|err| format!("failed to write `{}`: {err}", lib_rs_path.display()))?;

    let lib_output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg("omega_optimal_lib")
        .arg("-C")
        .arg("opt-level=3")
        .arg("-D")
        .arg("warnings")
        .arg(&lib_rs_path)
        .arg("-o")
        .arg(&rlib_out_path)
        .output()
        .map_err(|err| format!("failed to invoke live `rustc` for no_std lib: {err}"))?;

    if !lib_output.status.success() {
        let stderr = String::from_utf8_lossy(&lib_output.stderr);
        return Err(format!(
            "live `rustc --edition 2024 -C opt-level=3 -D warnings` failed on emitted #![no_std] lib for `{}`:\n{stderr}",
            codegen.entity_name
        ));
    }

    // Step 2: Emit a `#![forbid(unsafe_code)]` native probe binary linking the
    // compiled `.rlib` to read real `size_of`, `align_of`, `offset_of!`, and
    // execute `default_init` + `check_invariants` + `step_in_place`.
    let probe_src = render_live_probe_main(&codegen);
    fs::write(&probe_rs_path, &probe_src)
        .map_err(|err| format!("failed to write `{}`: {err}", probe_rs_path.display()))?;

    let bin_output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("-C")
        .arg("opt-level=3")
        .arg("-D")
        .arg("warnings")
        .arg("--extern")
        .arg(format!("omega_optimal_lib={}", rlib_out_path.display()))
        .arg(&probe_rs_path)
        .arg("-o")
        .arg(&probe_bin_path)
        .output()
        .map_err(|err| format!("failed to invoke live `rustc` for native probe binary: {err}"))?;

    if !bin_output.status.success() {
        let stderr = String::from_utf8_lossy(&bin_output.stderr);
        return Err(format!(
            "live `rustc --edition 2024 -C opt-level=3 -D warnings` failed on native probe binary for `{}`:\n{stderr}",
            codegen.entity_name
        ));
    }

    // Step 3: Execute the native binary and parse machine-code layout facts.
    let run_output = Command::new(&probe_bin_path)
        .output()
        .map_err(|err| format!("failed to execute live native probe binary: {err}"))?;

    if !run_output.status.success() {
        let stderr = String::from_utf8_lossy(&run_output.stderr);
        return Err(format!(
            "live native probe binary exited with non-zero status for `{}`:\n{stderr}",
            codegen.entity_name
        ));
    }

    let stdout = String::from_utf8_lossy(&run_output.stdout);
    let mut live_opt_size: Option<usize> = None;
    let mut live_opt_align: Option<usize> = None;
    let mut live_naive_size: Option<usize> = None;
    let mut live_naive_align: Option<usize> = None;
    let mut step_ok = false;
    let mut field_offsets_bytes: BTreeMap<String, usize> = BTreeMap::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("SIZE_OPT=") {
            live_opt_size = v.parse::<usize>().ok();
        } else if let Some(v) = trimmed.strip_prefix("ALIGN_OPT=") {
            live_opt_align = v.parse::<usize>().ok();
        } else if let Some(v) = trimmed.strip_prefix("SIZE_NAIVE=") {
            live_naive_size = v.parse::<usize>().ok();
        } else if let Some(v) = trimmed.strip_prefix("ALIGN_NAIVE=") {
            live_naive_align = v.parse::<usize>().ok();
        } else if let Some(v) = trimmed.strip_prefix("STEP_OK=") {
            step_ok = v == "true";
        } else if let Some(rest) = trimmed.strip_prefix("OFFSET:")
            && let Some((fname, off_str)) = rest.split_once('=')
            && let Ok(off) = off_str.parse::<usize>()
        {
            field_offsets_bytes.insert(fname.to_string(), off);
        }
    }

    let live_optimal_size_bytes =
        live_opt_size.ok_or_else(|| format!("missing SIZE_OPT in probe output:\n{stdout}"))?;
    let live_optimal_align_bytes =
        live_opt_align.ok_or_else(|| format!("missing ALIGN_OPT in probe output:\n{stdout}"))?;
    let live_naive_i128_size_bytes =
        live_naive_size.ok_or_else(|| format!("missing SIZE_NAIVE in probe output:\n{stdout}"))?;
    let live_naive_i128_align_bytes = live_naive_align
        .ok_or_else(|| format!("missing ALIGN_NAIVE in probe output:\n{stdout}"))?;

    if live_optimal_size_bytes != codegen.optimal_packed_bytes {
        return Err(format!(
            "predicted packed size {}B != live rustc size_of::<{}>() = {}B",
            codegen.optimal_packed_bytes, codegen.entity_name, live_optimal_size_bytes
        ));
    }

    if live_optimal_align_bytes != codegen.optimal_align {
        return Err(format!(
            "predicted align {}B != live rustc align_of::<{}>() = {}B",
            codegen.optimal_align, codegen.entity_name, live_optimal_align_bytes
        ));
    }

    let live_memory_saved_vs_i128_bps =
        compute_saved_bps(live_naive_i128_size_bytes, live_optimal_size_bytes);
    let live_memory_saved_vs_i64_bps =
        compute_saved_bps(codegen.layout.naive_i64_bytes, live_optimal_size_bytes);

    let field_types: Vec<(String, OptimalRustInt)> = codegen
        .layout
        .fields
        .iter()
        .map(|f| (f.name.clone(), f.rust_ty))
        .collect();

    Ok(LiveBitwidthProofReport {
        entity_name: codegen.entity_name,
        field_types,
        field_offsets_bytes,
        predicted_optimal_bytes: codegen.optimal_packed_bytes,
        live_optimal_size_bytes,
        live_optimal_align_bytes,
        live_naive_i128_size_bytes,
        live_naive_i128_align_bytes,
        live_memory_saved_vs_i128_bps,
        live_memory_saved_vs_i64_bps,
        nostd_lib_compiled_clean: true,
        native_bin_compiled_clean: true,
        step_in_place_verified: step_ok,
        emitted_rust_source: codegen.rust_no_std_lib_rs,
        layout_report: codegen.layout,
    })
}

fn render_live_probe_main(codegen: &Stage6BitwidthCodegen) -> String {
    let name = &codegen.entity_name;
    let naive_name = format!("{name}NaiveI128");
    let cmd_name = format!("{name}Command");

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "use omega_optimal_lib::{{{name}, {cmd_name}, {naive_name}}};"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "fn main() {{");
    let _ = writeln!(out, "    let mut state = {name}::default_init();");
    let _ = writeln!(out, "    let inv_before = state.check_invariants();");
    let _ = writeln!(
        out,
        "    let step_res = state.step_in_place({cmd_name}::Reset).is_ok();"
    );
    let _ = writeln!(out, "    let inv_after = state.check_invariants();");
    let _ = writeln!(
        out,
        "    println!(\"SIZE_OPT={{}}\", core::mem::size_of::<{name}>());"
    );
    let _ = writeln!(
        out,
        "    println!(\"ALIGN_OPT={{}}\", core::mem::align_of::<{name}>());"
    );
    let _ = writeln!(
        out,
        "    println!(\"SIZE_NAIVE={{}}\", core::mem::size_of::<{naive_name}>());"
    );
    let _ = writeln!(
        out,
        "    println!(\"ALIGN_NAIVE={{}}\", core::mem::align_of::<{naive_name}>());"
    );
    let _ = writeln!(
        out,
        "    println!(\"STEP_OK={{}}\", inv_before && step_res && inv_after);"
    );
    for f in &codegen.layout.fields {
        let _ = writeln!(
            out,
            "    println!(\"OFFSET:{}={{}}\", core::mem::offset_of!({name}, {}));",
            f.name, f.name
        );
    }
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// Deterministic Helpers
// ============================================================================

fn compute_saved_bps(naive_bytes: usize, optimal_bytes: usize) -> u32 {
    if naive_bytes == 0 || optimal_bytes >= naive_bytes {
        return 0;
    }
    let saved = (naive_bytes - optimal_bytes) as u128;
    ((saved * 10_000) / (naive_bytes as u128)) as u32
}

fn strip_line_comment(line: &str) -> &str {
    if let Some((before, _)) = line.split_once("//") {
        before
    } else if let Some((before, _)) = line.split_once('#') {
        before
    } else {
        line
    }
}

fn count_leading_spaces(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn is_valid_type_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_valid_value_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_i128_literal(s: &str) -> Option<i128> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned: String = trimmed.chars().filter(|&c| c != '_').collect();
    cleaned.parse::<i128>().ok()
}

fn format_i128_expr(val: i128) -> String {
    if val == i128::MIN {
        "i128::MIN".to_string()
    } else if val == i128::MAX {
        "i128::MAX".to_string()
    } else {
        format!("{val}i128")
    }
}

fn format_typed_int_literal(val: i128, ty: OptimalRustInt) -> String {
    if ty == OptimalRustInt::I128 {
        format_i128_expr(val)
    } else if ty == OptimalRustInt::I64 && val == i128::from(i64::MIN) {
        "i64::MIN".to_string()
    } else if ty == OptimalRustInt::I32 && val == i128::from(i32::MIN) {
        "i32::MIN".to_string()
    } else if ty == OptimalRustInt::I16 && val == i128::from(i16::MIN) {
        "i16::MIN".to_string()
    } else if ty == OptimalRustInt::I8 && val == i128::from(i8::MIN) {
        "i8::MIN".to_string()
    } else {
        format!("{val}{}", ty.rust_type_name())
    }
}

fn to_pascal_case(snake: &str) -> String {
    let mut out = String::new();
    for segment in snake.split('_') {
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() {
        "Step".to_string()
    } else {
        out
    }
}

fn rewrite_expr_field_refs(expr: &str, field_set: &BTreeSet<&str>) -> String {
    let mut out = String::with_capacity(expr.len() + 16);
    let mut ident = String::new();

    for ch in expr.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ident.push(ch);
        } else {
            flush_ident(&mut ident, field_set, &mut out);
            out.push(ch);
        }
    }
    flush_ident(&mut ident, field_set, &mut out);
    out
}

fn flush_ident(ident: &mut String, field_set: &BTreeSet<&str>, out: &mut String) {
    if ident.is_empty() {
        return;
    }
    if field_set.contains(ident.as_str()) {
        out.push_str("f_");
        out.push_str(ident);
    } else {
        out.push_str(ident);
    }
    ident.clear();
}

// ============================================================================
// Unit Tests (Live `rustc --edition 2024 -C opt-level=3 -D warnings`)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_rgba_live_rustc_4_bytes_vs_64_bytes_9375_bps() {
        let omega = r#"
RGBA:
  r = 0, g = 0, b = 0, a = 255
  always 0 <= r && r < 256
  always 0 <= g && g < 256
  always 0 <= b && b < 256
  always 0 <= a && a < 256
"#;
        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("RGBA must compile cleanly with live rustc -O3 -D warnings");

        assert_eq!(report.entity_name, "RGBA");
        assert!(report.nostd_lib_compiled_clean);
        assert!(report.native_bin_compiled_clean);
        assert!(report.step_in_place_verified);
        assert_eq!(report.live_optimal_size_bytes, 4);
        assert_eq!(report.live_optimal_align_bytes, 1);
        assert_eq!(report.live_naive_i128_size_bytes, 64);
        assert_eq!(report.live_memory_saved_vs_i128_bps, 9375);
        assert_eq!(report.live_memory_saved_vs_i64_bps, 8750);
        assert_eq!(
            report.field_types,
            vec![
                ("a".to_string(), OptimalRustInt::U8),
                ("b".to_string(), OptimalRustInt::U8),
                ("g".to_string(), OptimalRustInt::U8),
                ("r".to_string(), OptimalRustInt::U8),
            ]
        );
        assert!(
            report
                .emitted_rust_source
                .contains("#![forbid(unsafe_code)]")
        );
        assert!(report.emitted_rust_source.contains("#![no_std]"));
        assert!(report.emitted_rust_source.contains("#[repr(C)]"));
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_vault_live_rustc_u32_8_bytes_vs_32_bytes_7500_bps() {
        let omega = r#"
Vault:
  buyer = 1_000_000, seller = 0
  always 0 <= buyer && buyer <= 1_000_000
  always 0 <= seller && seller <= 1_000_000

  pay(amt) when 0 < amt && amt <= buyer:
    buyer -= amt
    seller += amt
"#;
        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("Vault must compile cleanly with live rustc -O3 -D warnings");

        assert_eq!(report.entity_name, "Vault");
        assert!(report.nostd_lib_compiled_clean);
        assert!(report.native_bin_compiled_clean);
        assert!(report.step_in_place_verified);
        assert_eq!(report.live_optimal_size_bytes, 8);
        assert_eq!(report.live_optimal_align_bytes, 4);
        assert_eq!(report.live_naive_i128_size_bytes, 32);
        assert_eq!(report.live_memory_saved_vs_i128_bps, 7500);
        assert_eq!(
            report.field_types,
            vec![
                ("buyer".to_string(), OptimalRustInt::U32),
                ("seller".to_string(), OptimalRustInt::U32),
            ]
        );
        assert!(report.emitted_rust_source.contains("pub enum VaultCommand"));
        assert!(report.emitted_rust_source.contains("Pay { amt: i128 }"));
        assert!(report.emitted_rust_source.contains("pub fn step_in_place"));
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_mixed_alignment_reordering_zero_internal_padding_live_rustc() {
        // Declared in worst-case C padding order: u8, u32, u16, u8 (would be 12B un-reordered).
        let omega = r#"
PacketHeader:
  tag = 1, seq = 1000, port = 443, flags = 0
  always 0 <= tag && tag < 256
  always 0 <= seq && seq <= 1_000_000
  always 0 <= port && port < 65_536
  always 0 <= flags && flags < 16
"#;
        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("PacketHeader must compile cleanly with live rustc -O3 -D warnings");

        assert_eq!(report.live_optimal_size_bytes, 8);
        assert_eq!(report.live_optimal_align_bytes, 4);
        assert_eq!(report.live_naive_i128_size_bytes, 64);
        assert_eq!(report.live_memory_saved_vs_i128_bps, 8750);

        // Descending alignment order: seq (u32 @ 0), port (u16 @ 4), flags (u8 @ 6), tag (u8 @ 7).
        assert_eq!(
            report.field_types,
            vec![
                ("seq".to_string(), OptimalRustInt::U32),
                ("port".to_string(), OptimalRustInt::U16),
                ("flags".to_string(), OptimalRustInt::U8),
                ("tag".to_string(), OptimalRustInt::U8),
            ]
        );
        assert_eq!(report.field_offsets_bytes.get("seq"), Some(&0));
        assert_eq!(report.field_offsets_bytes.get("port"), Some(&4));
        assert_eq!(report.field_offsets_bytes.get("flags"), Some(&6));
        assert_eq!(report.field_offsets_bytes.get("tag"), Some(&7));
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_signed_negative_intervals_live_rustc_i8_i16_i32() {
        let omega = r#"
SensorFrame:
  temp = -25, alt = -1200, pressure = -500_000, ok = 1
  always -100 <= temp && temp <= 100
  always -30_000 <= alt && alt <= 30_000
  always -1_000_000 <= pressure && pressure <= 1_000_000
  always 0 <= ok && ok <= 1
"#;
        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("SensorFrame must compile cleanly with live rustc -O3 -D warnings");

        assert_eq!(report.live_optimal_size_bytes, 8);
        assert_eq!(report.live_optimal_align_bytes, 4);
        assert_eq!(report.live_naive_i128_size_bytes, 64);
        assert_eq!(report.live_memory_saved_vs_i128_bps, 8750);
        assert_eq!(
            report.field_types,
            vec![
                ("pressure".to_string(), OptimalRustInt::I32),
                ("alt".to_string(), OptimalRustInt::I16),
                ("ok".to_string(), OptimalRustInt::U8),
                ("temp".to_string(), OptimalRustInt::I8),
            ]
        );
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_chained_inequalities_and_conservation_bound_inference() {
        let omega = r#"
Escrow:
  buyer = 500, seller = 0
  always buyer >= 0
  always seller >= 0
  keep buyer + seller

  transfer(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt
"#;
        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("Escrow with conservation law must compile cleanly");

        // Conservation `keep buyer + seller` with initial sum 500 and >= 0 bounds -> [0, 500] -> u16!
        assert_eq!(report.live_optimal_size_bytes, 4);
        assert_eq!(report.live_optimal_align_bytes, 2);
        assert_eq!(report.live_naive_i128_size_bytes, 32);
        assert_eq!(report.live_memory_saved_vs_i128_bps, 8750);
        assert_eq!(
            report.field_types,
            vec![
                ("buyer".to_string(), OptimalRustInt::U16),
                ("seller".to_string(), OptimalRustInt::U16),
            ]
        );
    }

    #[test]
    fn test_unsatisfiable_bounds_and_invalid_initializer_rejected() {
        let unsatisfiable = r#"
Broken:
  x = 10
  always 100 <= x && x <= 50
"#;
        let err = parse_omega_entity_intervals(unsatisfiable)
            .expect_err("contradictory bounds must be rejected");
        assert!(err.contains("unsatisfiable"));

        let bad_init = r#"
BadInit:
  r = 300
  always 0 <= r && r < 256
"#;
        let err2 = parse_omega_entity_intervals(bad_init)
            .expect_err("out-of-range initializer must be rejected");
        assert!(err2.contains("violates inferred interval"));
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_wide_u64_i64_i128_fallback_and_deterministic_codegen() {
        let omega = r#"
LedgerCursor:
  epoch = 0, delta = -10, raw_id = 0
  always 0 <= epoch && epoch <= 10_000_000_000
  always -10_000_000_000 <= delta && delta <= 10_000_000_000
"#;
        let gen_a = emit_stage6_bitwidth_rust(omega).expect("first emission must succeed");
        let gen_b = emit_stage6_bitwidth_rust(omega).expect("second emission must succeed");
        assert_eq!(gen_a.rust_no_std_lib_rs, gen_b.rust_no_std_lib_rs);

        let report = verify_bitwidth_layout_live_rustc(omega)
            .expect("LedgerCursor with u64/i64/i128 must compile cleanly with live rustc");
        assert_eq!(report.live_optimal_size_bytes, 32);
        assert_eq!(report.live_optimal_align_bytes, 16);
        assert_eq!(report.live_naive_i128_size_bytes, 48);
        assert_eq!(
            report.field_types,
            vec![
                ("raw_id".to_string(), OptimalRustInt::I128),
                ("delta".to_string(), OptimalRustInt::I64),
                ("epoch".to_string(), OptimalRustInt::U64),
            ]
        );
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn test_dual_mode_brace_3party_u8_and_4party_u16_live_compression() {
        let escrow3_brace = r#"
Escrow3 {
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}
"#;
        let rep3 = verify_bitwidth_layout_live_rustc(escrow3_brace).expect(
            "Escrow3 N-ary u8 brace layout must compile cleanly under rustc -O3 -D warnings",
        );
        assert_eq!(rep3.live_optimal_size_bytes, 3);
        assert_eq!(rep3.live_naive_i128_size_bytes, 48);
        assert_eq!(rep3.live_memory_saved_vs_i128_bps, 9375);

        let clearing4_colon = r#"
Clearing4:
  p1 = 20_000
  p2 = 20_000
  p3 = 15_000
  p4 = 10_535
  always p1 >= 0 && p2 >= 0 && p3 >= 0 && p4 >= 0
  keep p1 + p2 + p3 + p4 == 65_535
  settle(amt) when 0 < amt <= p1:
    p1 -= amt
    p4 += amt
"#;
        let rep4 = verify_bitwidth_layout_live_rustc(clearing4_colon)
            .expect("Clearing4 4-party u16 conservation layout must compile cleanly under rustc");
        assert_eq!(rep4.live_optimal_size_bytes, 8);
        assert_eq!(
            rep4.field_types,
            vec![
                ("p1".to_string(), OptimalRustInt::U16),
                ("p2".to_string(), OptimalRustInt::U16),
                ("p3".to_string(), OptimalRustInt::U16),
                ("p4".to_string(), OptimalRustInt::U16),
            ]
        );

        let parsed = parse_omega_entity_intervals(escrow3_brace).unwrap();
        let mut limits = BTreeMap::new();
        limits.insert("fee".to_string(), ValueInterval::new(0, 100));
        let err = check_port_range_overflow(&parsed, "LedgerPort", &limits).unwrap_err();
        assert!(err.contains(crate::diagnostic_catalog_ssot::ERR_E_RANGE_PORT_OVERFLOW));
    }

    #[test]
    fn test_safe_casts_and_no_implicit_pub_const_fn_by_default() {
        let omega = r#"
RGBA:
  r = 0, g = 0, b = 0, a = 255
  always 0 <= r && r < 256
  always 0 <= g && g < 256
  always 0 <= b && b < 256
  always 0 <= a && a < 256
"#;
        let generated = emit_stage6_bitwidth_rust(omega).expect("default emission must succeed");
        assert!(!generated.rust_no_std_lib_rs.contains("pub const fn "));
        assert!(
            generated
                .rust_no_std_lib_rs
                .contains("pub fn default_init() -> Self")
        );
        assert!(generated.rust_no_std_lib_rs.contains("pub fn new_checked("));
        assert!(
            generated
                .rust_no_std_lib_rs
                .contains("pub fn check_invariants(&self) -> bool")
        );
        assert!(generated.rust_no_std_lib_rs.contains("u8::try_from(r)"));
        assert!(generated.rust_no_std_lib_rs.contains("i128::from(self.r)"));
        assert!(!generated.rust_no_std_lib_rs.contains(" as i128"));
        assert!(!generated.rust_no_std_lib_rs.contains(" as u8"));

        let opt_in = emit_stage6_bitwidth_rust_with_const_opt_in(omega, true)
            .expect("explicit const opt-in emission must succeed");
        assert!(
            opt_in
                .rust_no_std_lib_rs
                .contains("pub const fn default_init() -> Self")
        );
    }

    #[test]
    fn test_gated_nonzero_niche_private_vs_wire_ffi_port_boundary() {
        let private_omega = r#"
InternalSlot:
  slot_id = 1, neg_offset = -1
  always 1 <= slot_id && slot_id <= 255
  always -100 <= neg_offset && neg_offset <= -1
"#;
        let parsed_priv =
            parse_omega_entity_intervals(private_omega).expect("private entity must parse");
        assert_eq!(parsed_priv.boundary, TypeBoundary::PrivateInternal);

        let priv_gen =
            emit_stage6_bitwidth_rust(private_omega).expect("private niche emission must succeed");
        assert!(
            priv_gen
                .rust_no_std_lib_rs
                .contains("pub slot_id: core::num::NonZeroU8,")
        );
        assert!(
            priv_gen
                .rust_no_std_lib_rs
                .contains("pub neg_offset: core::num::NonZeroI8,")
        );
        assert!(
            priv_gen
                .rust_no_std_lib_rs
                .contains("core::num::NonZeroU8::new(")
        );
        assert!(
            priv_gen
                .rust_no_std_lib_rs
                .contains("i128::from(self.slot_id.get())")
        );

        let wire_gen = emit_stage6_bitwidth_rust_with_boundary(
            private_omega,
            TypeBoundary::WireOrFfiOrPort,
            false,
        )
        .expect("wire boundary emission must succeed");
        assert!(wire_gen.rust_no_std_lib_rs.contains("pub slot_id: u8,"));
        assert!(wire_gen.rust_no_std_lib_rs.contains("pub neg_offset: i8,"));
        assert!(!wire_gen.rust_no_std_lib_rs.contains("NonZero"));

        let port_marked_omega = r#"
@port
WireSlot:
  slot_id = 1, neg_offset = -1
  always 1 <= slot_id && slot_id <= 255
  always -100 <= neg_offset && neg_offset <= -1
"#;
        let parsed_port =
            parse_omega_entity_intervals(port_marked_omega).expect("@port entity must parse");
        assert_eq!(parsed_port.boundary, TypeBoundary::WireOrFfiOrPort);

        let port_gen =
            emit_stage6_bitwidth_rust(port_marked_omega).expect("@port emission must succeed");
        assert!(port_gen.rust_no_std_lib_rs.contains("pub slot_id: u8,"));
        assert!(port_gen.rust_no_std_lib_rs.contains("pub neg_offset: i8,"));
        assert!(!port_gen.rust_no_std_lib_rs.contains("NonZero"));
    }
}
