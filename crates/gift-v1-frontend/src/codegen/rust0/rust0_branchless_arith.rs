// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-MASTERPIECE-BRANCHLESS-ARITH)

//! Deterministic Rust-0 Arithmetic Strength Reduction, Branchless Arithmetic &
//! Cold Error-Path Outlining Pass.
//!
//! Operates as a pure, deterministic post-lowering pass over emitted Rust-0 source:
//!
//!   **Strength Reduction** (`reduce_arith_strength`): for variables proven
//!    non-negative by Wall 2 (or typed unsigned), rewrites power-of-two multiply,
//!    divide, and remainder into exact bit-shift and bit-mask operations
//!    (`x * 2^k -> x << k`, `x / 2^k -> x >> k`, `x % 2^k -> x & (2^k - 1)`),
//!    preserving precedence and integer suffixes. Unproven (potentially negative)
//!    signed variables are never strength-reduced.
//!
//!   **Algebraic Identity Simplification**: eliminates neutral-element and
//!    absorbing-element arithmetic (`x + 0 -> x`, `0 + x -> x`, `x - 0 -> x`,
//!    `x * 1 -> x`, `1 * x -> x`, `x * 0 -> 0`, `0 * x -> 0`) on side-effect-free
//!    expressions.
//!
//!   **Branchless Min/Max Lowering**: lowers branchy two-way integer selection
//!    (`if a < b { a } else { b }` -> `a.min(b)`, `if a > b { a } else { b }` -> `a.max(b)`)
//!    so LLVM emits branchless `cmov`/min/max instructions.
//!
//!   **Cold Error-Path Outlining** (`outline_cold_error_helpers`): annotates every
//!    emitted error-constructing helper function with `#[cold]` and `#[inline(never)]`
//!    (replacing any conflicting `#[inline]` / `#[inline(always)]`) so LLVM keeps
//!    the hot execution path compact in L1i cache.

use std::collections::{BTreeMap, BTreeSet};

/// Set of variable names proven non-negative (`x >= 0`) by Wall 2 verification
/// or unsigned type annotations.
pub type ProvenNonNegativeVars = BTreeSet<String>;

/// Kind of deterministic rewrite applied by this pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RewriteKind {
    /// `x * 2^k` -> `x << k` (proven non-negative `x`, `k >= 1`).
    MulPow2ToShiftLeft,
    /// `x / 2^k` -> `x >> k` (proven non-negative `x`, `k >= 1`).
    DivPow2ToShiftRight,
    /// `x % 2^k` -> `x & (2^k - 1)` (proven non-negative `x`, `k >= 1`).
    RemPow2ToBitMask,
    /// `x + 0` or `0 + x` -> `x`.
    AddZeroIdentity,
    /// `x - 0` -> `x`.
    SubZeroIdentity,
    /// `x * 1` or `1 * x` -> `x`.
    MulOneIdentity,
    /// `x * 0` or `0 * x` -> `0` (side-effect-free `x`).
    MulZeroAbsorb,
    /// `if a < b { a } else { b }` -> `a.min(b)` / `a.max(b)`.
    BranchlessMinMax,
}

/// Trace entry describing one deterministic rewrite performed by the pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReductionRecord {
    /// Rewrite rule applied.
    pub kind: RewriteKind,
    /// Original expression before rewriting.
    pub before: String,
    /// Rewritten expression after applying the rule.
    pub after: String,
}

/// Result of running [`reduce_arith_strength`] on a single Rust expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrengthReductionResult {
    /// Rewritten expression (identical to input when no rules fired).
    pub rewritten: String,
    /// Total rewrites applied across all categories.
    pub total_rewrites: usize,
    /// Count of `x * 2^k -> x << k` reductions.
    pub shift_mul_count: usize,
    /// Count of `x / 2^k -> x >> k` reductions.
    pub shift_div_count: usize,
    /// Count of `x % 2^k -> x & (2^k - 1)` reductions.
    pub mask_rem_count: usize,
    /// Count of algebraic identity simplifications (`+ 0`, `- 0`, `* 1`, `* 0`).
    pub algebraic_identity_count: usize,
    /// Ordered trace of applied rewrites.
    pub records: Vec<ReductionRecord>,
}

/// Report produced by [`outline_cold_error_helpers`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColdOutliningReport {
    /// Rust-0 source with `#[cold]` and `#[inline(never)]` enforced on error helpers.
    pub rust_source: String,
    /// Error helper functions that received new or updated cold/inline attributes.
    pub outlined_functions: Vec<String>,
    /// Error helper functions that already carried both `#[cold]` and `#[inline(never)]`.
    pub already_cold_functions: Vec<String>,
    /// Number of `#[cold]` attributes inserted.
    pub cold_attrs_added: usize,
    /// Number of `#[inline(never)]` attributes inserted or substituted.
    pub inline_never_attrs_added: usize,
    /// Number of conflicting `#[inline]` / `#[inline(always)]` attributes replaced.
    pub conflicting_inline_replaced: usize,
    /// Total error-constructing helper functions verified.
    pub total_error_helpers_verified: usize,
}

/// Aggregate report produced by [`apply_branchless_and_strength_pass`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchlessPassReport {
    /// Transformed Rust-0 source code.
    pub rust_source: String,
    /// Total arithmetic strength reductions (`*`, `/`, `%` by power-of-2).
    pub strength_reductions: usize,
    /// Count of `x * 2^k -> x << k` rewrites.
    pub shift_mul_reductions: usize,
    /// Count of `x / 2^k -> x >> k` rewrites.
    pub shift_div_reductions: usize,
    /// Count of `x % 2^k -> x & (2^k - 1)` rewrites.
    pub mask_rem_reductions: usize,
    /// Count of algebraic identity rewrites (`+ 0`, `- 0`, `* 1`, `* 0`).
    pub algebraic_identities_simplified: usize,
    /// Count of branchless `min`/`max` rewrites.
    pub branchless_min_max_rewrites: usize,
    /// Cold error-helper outlining summary.
    pub cold_outlining: ColdOutliningReport,
    /// Deterministic counts keyed by [`RewriteKind`].
    pub counts_by_kind: BTreeMap<RewriteKind, usize>,
    /// Ordered log of all expression rewrites performed.
    pub reduction_log: Vec<ReductionRecord>,
}

/// Reduces arithmetic strength and simplifies algebraic identities in `expr`.
///
/// Semantics-preserving rules:
///
///   For expressions proven non-negative via `non_neg`:
///
///   `x * 2^k` and `2^k * x` (`k >= 1`) -> `x << k`
///
///   `x / 2^k` (`k >= 1`) -> `x >> k`
///
///   `x % 2^k` (`k >= 1`) -> `x & (2^k - 1)`
///
///   For any side-effect-free integer expression:
///
///   `x + 0`, `0 + x`, `x - 0` -> `x`
///
///   `x * 1`, `1 * x` -> `x`
///
///   `x * 0`, `0 * x` -> `0`
#[must_use]
pub fn reduce_arith_strength(expr: &str, non_neg: &BTreeSet<String>) -> StrengthReductionResult {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return empty_reduction_result(expr);
    }

    if let Some(tokens) = tokenize_arith(trimmed)
        && let Some(ast) = parse_arith_expr(&tokens)
    {
        let mut stats = ReductionAccumulator::default();
        let reduced = reduce_ast_fixpoint(ast, non_neg, &mut stats);
        let rewritten = if stats.total_rewrites == 0 {
            trimmed.to_string()
        } else {
            render_arith_expr(&reduced)
        };
        return StrengthReductionResult {
            rewritten,
            total_rewrites: stats.total_rewrites,
            shift_mul_count: stats.shift_mul_count,
            shift_div_count: stats.shift_div_count,
            mask_rem_count: stats.mask_rem_count,
            algebraic_identity_count: stats.algebraic_identity_count,
            records: stats.records,
        };
    }

    // Fallback for expressions containing calls, indexing, or method chains:
    // safely reduce any pure arithmetic subexpressions inside `(...)` or `[...]`.
    reduce_delimited_subexpressions(trimmed, non_neg)
}

/// Ensures every emitted error-constructing helper function in `rust_source` carries
/// both `#[cold]` and `#[inline(never)]`, replacing any conflicting `#[inline]` or
/// `#[inline(always)]` attribute on those helpers.
#[must_use]
pub fn outline_cold_error_helpers(rust_source: &str) -> ColdOutliningReport {
    let had_trailing_newline = rust_source.ends_with('\n');
    let lines: Vec<&str> = rust_source.lines().collect();
    if lines.is_empty() {
        return ColdOutliningReport {
            rust_source: rust_source.to_string(),
            outlined_functions: Vec::new(),
            already_cold_functions: Vec::new(),
            cold_attrs_added: 0,
            inline_never_attrs_added: 0,
            conflicting_inline_replaced: 0,
            total_error_helpers_verified: 0,
        };
    }

    // Map from fn-header line index to planned attribute edit.
    let mut edits: BTreeMap<usize, ColdFnEdit> = BTreeMap::new();
    let mut outlined_functions: Vec<String> = Vec::new();
    let mut already_cold_functions: Vec<String> = Vec::new();
    let mut cold_attrs_added = 0usize;
    let mut inline_never_attrs_added = 0usize;
    let mut conflicting_inline_replaced = 0usize;
    let mut total_error_helpers_verified = 0usize;

    let mut block_comment_depth = 0usize;
    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        let line = lines[line_idx];
        let code_slice = strip_comments_updating_depth(line, &mut block_comment_depth);
        if let Some(fn_name) = extract_fn_decl_name(&code_slice)
            && let Some((body_open_line, body_close_line, sig_text, body_text)) =
                extract_fn_sig_and_body(&lines, line_idx)
        {
            let return_ty = extract_return_type(&sig_text);
            if is_error_constructing_helper(&fn_name, &return_ty, &body_text) {
                total_error_helpers_verified += 1;
                let attr_start = find_preceding_attr_block_start(&lines, line_idx);
                let mut has_cold = false;
                let mut has_inline_never = false;
                let mut conflicting_inline_lines: BTreeSet<usize> = BTreeSet::new();

                let mut k = attr_start;
                while k < line_idx {
                    let attr_trimmed = lines[k].trim();
                    if attr_trimmed == "#[cold]" {
                        has_cold = true;
                    } else if attr_trimmed == "#[inline(never)]" {
                        has_inline_never = true;
                    } else if attr_trimmed == "#[inline]" || attr_trimmed == "#[inline(always)]" {
                        conflicting_inline_lines.insert(k);
                    }
                    k += 1;
                }

                let need_cold = !has_cold;
                let need_inline_never = !has_inline_never;

                if !need_cold && !need_inline_never && conflicting_inline_lines.is_empty() {
                    already_cold_functions.push(fn_name);
                } else {
                    let indent = leading_whitespace(line).to_string();
                    if need_cold {
                        cold_attrs_added += 1;
                    }
                    let replaced_count = conflicting_inline_lines.len();
                    conflicting_inline_replaced += replaced_count;
                    if need_inline_never {
                        inline_never_attrs_added += 1;
                    }
                    outlined_functions.push(fn_name);
                    edits.insert(
                        attr_start,
                        ColdFnEdit {
                            indent,
                            insert_cold: need_cold,
                            insert_inline_never: need_inline_never && replaced_count == 0,
                            already_has_inline_never: has_inline_never,
                            replace_inline_lines: conflicting_inline_lines,
                        },
                    );
                }

                // Advance past header; keep scanning inside impl/mod blocks if nested,
                // but jump to body_open_line + 1 only if body is non-trivial.
                let _ = (body_open_line, body_close_line);
            }
        }
        line_idx += 1;
    }

    // Collect line replacements for conflicting `#[inline]` / `#[inline(always)]`.
    let mut replace_with_inline_never: BTreeMap<usize, String> = BTreeMap::new();
    for edit in edits.values() {
        let mut emitted_replacement = edit.already_has_inline_never;
        for &target_line in &edit.replace_inline_lines {
            if !emitted_replacement {
                replace_with_inline_never
                    .insert(target_line, format!("{}#[inline(never)]", edit.indent));
                emitted_replacement = true;
            } else {
                // Drop duplicate conflicting inline attributes.
                replace_with_inline_never.insert(target_line, String::new());
            }
        }
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + edits.len() * 2);
    for (idx, raw_line) in lines.iter().enumerate() {
        if let Some(edit) = edits.get(&idx) {
            if edit.insert_cold {
                out_lines.push(format!("{}#[cold]", edit.indent));
            }
            if edit.insert_inline_never {
                out_lines.push(format!("{}#[inline(never)]", edit.indent));
            }
        }
        if let Some(replacement) = replace_with_inline_never.get(&idx) {
            if !replacement.is_empty() {
                out_lines.push(replacement.clone());
            }
        } else {
            out_lines.push((*raw_line).to_string());
        }
    }

    let mut out = out_lines.join("\n");
    if had_trailing_newline {
        out.push('\n');
    }

    ColdOutliningReport {
        rust_source: out,
        outlined_functions,
        already_cold_functions,
        cold_attrs_added,
        inline_never_attrs_added,
        conflicting_inline_replaced,
        total_error_helpers_verified,
    }
}

/// Runs the unified Rust-0 strength reduction, branchless `min`/`max` lowering,
/// and cold error-helper outlining pass over `rust_source`.
///
/// Tracks non-negative variables **per-function** (resetting scope on every `fn ` boundary)
/// and never applies `>>`/`&` strength reduction to variables declared with signed integer
/// types (`i8`/`i16`/`i32`/`i64`/`i128`/`isize`) unless explicitly proven `>= 0` in that
/// exact function.
#[must_use]
pub fn apply_branchless_and_strength_pass(
    rust_source: &str,
    non_neg_vars: &BTreeSet<String>,
) -> BranchlessPassReport {
    let had_trailing_newline = rust_source.ends_with('\n');
    let mut rewritten_lines: Vec<String> = Vec::new();
    let mut shift_mul_reductions = 0usize;
    let mut shift_div_reductions = 0usize;
    let mut mask_rem_reductions = 0usize;
    let mut algebraic_identities_simplified = 0usize;
    let mut branchless_min_max_rewrites = 0usize;
    let mut counts_by_kind: BTreeMap<RewriteKind, usize> = BTreeMap::new();
    let mut reduction_log: Vec<ReductionRecord> = Vec::new();

    // Pre-scan module-wide variable declarations across functions to detect cross-function
    // variable-name collisions (e.g., `x: u64` in `fn a` vs `x: i64` in `fn b`).
    let (cross_fn_unsigned_vars, var_decl_fn_count) =
        collect_module_var_signedness_summary(rust_source);

    // Per-function scope state (reset on every `fn ` boundary).
    let mut fn_unsigned_vars: BTreeSet<String> = BTreeSet::new();
    let mut fn_signed_vars: BTreeSet<String> = BTreeSet::new();
    let mut fn_explicit_non_neg_proofs: BTreeSet<String> = BTreeSet::new();
    let mut in_fn_params = false;

    let mut block_comment_depth = 0usize;
    for raw_line in rust_source.lines() {
        if block_comment_depth > 0 {
            let _ = strip_comments_updating_depth(raw_line, &mut block_comment_depth);
            rewritten_lines.push(raw_line.to_string());
            continue;
        }

        let (code_part, comment_part) = split_code_and_line_comment(raw_line);
        let next_depth = update_block_comment_depth_only(code_part, block_comment_depth);
        if next_depth > 0 || code_part.contains("/*") {
            block_comment_depth = next_depth;
            rewritten_lines.push(raw_line.to_string());
            continue;
        }

        let trimmed = code_part.trim();

        // Reset per-function variable scope at every `fn ` declaration boundary.
        if extract_fn_decl_name(trimmed).is_some() {
            fn_unsigned_vars.clear();
            fn_signed_vars.clear();
            fn_explicit_non_neg_proofs.clear();
            in_fn_params =
                record_fn_header_params(trimmed, &mut fn_unsigned_vars, &mut fn_signed_vars);
            rewritten_lines.push(raw_line.to_string());
            continue;
        }

        if in_fn_params {
            in_fn_params =
                record_fn_continuation_params(trimmed, &mut fn_unsigned_vars, &mut fn_signed_vars);
            rewritten_lines.push(raw_line.to_string());
            continue;
        }

        if trimmed.is_empty() || trimmed.starts_with('#') || is_declaration_header(trimmed) {
            rewritten_lines.push(raw_line.to_string());
            continue;
        }

        // Detect explicit in-function non-negative guards (e.g. `assert!(x >= 0)`).
        if let Some(proven_var) = extract_explicit_non_neg_guard(trimmed) {
            fn_explicit_non_neg_proofs.insert(proven_var);
        }

        // Compute the effective non-negative set for this exact function scope.
        let mut active_non_neg = fn_unsigned_vars.clone();
        for proven in &fn_explicit_non_neg_proofs {
            active_non_neg.insert(proven.clone());
        }
        for ext in non_neg_vars {
            if fn_signed_vars.contains(ext) {
                // Only trust a flat external proof for a signed variable when there is no
                // cross-function name collision (i.e. not unsigned in another fn and not
                // declared across multiple functions).
                let decl_count = var_decl_fn_count.get(ext).copied().unwrap_or(0);
                if !cross_fn_unsigned_vars.contains(ext) && decl_count <= 1 {
                    active_non_neg.insert(ext.clone());
                }
            } else {
                active_non_neg.insert(ext.clone());
            }
        }

        let indent = leading_whitespace(code_part);
        let trailing_ws_before_comment =
            trailing_whitespace_before_comment(code_part, comment_part);

        let mut current = trimmed.to_string();

        // Phase A: branchless min/max lowering on simple `if a < b { a } else { b }`.
        if let Some((rewritten_branchless, before_frag, after_frag)) =
            rewrite_branchless_min_max_in_line(&current)
        {
            current = rewritten_branchless;
            branchless_min_max_rewrites += 1;
            *counts_by_kind
                .entry(RewriteKind::BranchlessMinMax)
                .or_insert(0) += 1;
            reduction_log.push(ReductionRecord {
                kind: RewriteKind::BranchlessMinMax,
                before: before_frag,
                after: after_frag,
            });
        }

        // Phase B: arithmetic strength reduction & algebraic identities on the expression RHS.
        if let Some((prefix, expr_slice, suffix)) = split_statement_expression(&current) {
            let res = reduce_arith_strength(expr_slice, &active_non_neg);
            if res.total_rewrites > 0 {
                current = format!("{prefix}{}{suffix}", res.rewritten);
                shift_mul_reductions += res.shift_mul_count;
                shift_div_reductions += res.shift_div_count;
                mask_rem_reductions += res.mask_rem_count;
                algebraic_identities_simplified += res.algebraic_identity_count;
                for rec in res.records {
                    *counts_by_kind.entry(rec.kind).or_insert(0) += 1;
                    reduction_log.push(rec);
                }
            }
        }

        // Update per-function scope AFTER evaluating the current line's RHS (handles shadowing).
        update_local_let_scope(
            trimmed,
            &mut fn_unsigned_vars,
            &mut fn_signed_vars,
            &mut fn_explicit_non_neg_proofs,
        );

        let mut rebuilt = String::with_capacity(raw_line.len() + 16);
        rebuilt.push_str(indent);
        rebuilt.push_str(&current);
        if !comment_part.is_empty() {
            rebuilt.push_str(trailing_ws_before_comment);
            rebuilt.push_str(comment_part);
        }
        rewritten_lines.push(rebuilt);
    }

    let mut after_arith = rewritten_lines.join("\n");
    if had_trailing_newline && !after_arith.is_empty() {
        after_arith.push('\n');
    }

    // Phase C: cold error-helper outlining (`#[cold]` + `#[inline(never)]`).
    let cold_outlining = outline_cold_error_helpers(&after_arith);
    let final_source = cold_outlining.rust_source.clone();
    let strength_reductions = shift_mul_reductions + shift_div_reductions + mask_rem_reductions;

    BranchlessPassReport {
        rust_source: final_source,
        strength_reductions,
        shift_mul_reductions,
        shift_div_reductions,
        mask_rem_reductions,
        algebraic_identities_simplified,
        branchless_min_max_rewrites,
        cold_outlining,
        counts_by_kind,
        reduction_log,
    }
}

/// Extracts variable names declared strictly with unsigned integer types (`u8`, `u16`, `u32`,
/// `u64`, `u128`, `usize`) from Rust-0 signatures and `let` bindings.
///
/// Any variable name that is also declared with a signed integer type (`i8`/`i16`/`i32`/
/// `i64`/`i128`/`isize`) or any non-unsigned type anywhere in `rust_source` is excluded so
/// flat callers can never suffer cross-function variable-name pollution.
#[must_use]
pub fn infer_non_negative_vars_from_source(rust_source: &str) -> ProvenNonNegativeVars {
    let mut unsigned_vars = ProvenNonNegativeVars::new();
    let mut non_unsigned_vars = ProvenNonNegativeVars::new();
    let mut block_comment_depth = 0usize;
    let mut in_fn_params = false;

    for raw_line in rust_source.lines() {
        let code = strip_comments_updating_depth(raw_line, &mut block_comment_depth);
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if extract_fn_decl_name(trimmed).is_some() {
            in_fn_params = collect_params_signedness(
                trimmed,
                true,
                &mut unsigned_vars,
                &mut non_unsigned_vars,
            );
            continue;
        }

        if in_fn_params {
            in_fn_params = collect_params_signedness(
                trimmed,
                false,
                &mut unsigned_vars,
                &mut non_unsigned_vars,
            );
            continue;
        }

        // Check `let [mut] name: <ty> = ...`
        if let Some(after_let) = trimmed.strip_prefix("let ") {
            let after_mut = after_let
                .trim_start()
                .strip_prefix("mut ")
                .unwrap_or(after_let);
            if let Some((lhs, rest)) = after_mut.split_once(':') {
                let var_name = lhs.trim();
                let ty_part = rest
                    .split_once('=')
                    .map_or(rest, |(ty, _)| ty)
                    .trim()
                    .trim_end_matches(';');
                if is_valid_ident(var_name) {
                    if is_unsigned_int_type(ty_part) {
                        unsigned_vars.insert(var_name.to_string());
                    } else {
                        non_unsigned_vars.insert(var_name.to_string());
                    }
                }
            }
        }
    }

    for polluted in &non_unsigned_vars {
        unsigned_vars.remove(polluted);
    }

    unsigned_vars
}

fn collect_module_var_signedness_summary(
    rust_source: &str,
) -> (BTreeSet<String>, BTreeMap<String, usize>) {
    let mut any_unsigned = BTreeSet::new();
    let mut fn_decl_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut cur_fn_declared: BTreeSet<String> = BTreeSet::new();
    let mut block_comment_depth = 0usize;
    let mut in_fn_params = false;

    for raw_line in rust_source.lines() {
        let code = strip_comments_updating_depth(raw_line, &mut block_comment_depth);
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if extract_fn_decl_name(trimmed).is_some() {
            for name in &cur_fn_declared {
                *fn_decl_counts.entry(name.clone()).or_insert(0) += 1;
            }
            cur_fn_declared.clear();
            let mut fn_u = BTreeSet::new();
            let mut fn_s = BTreeSet::new();
            in_fn_params = record_fn_header_params(trimmed, &mut fn_u, &mut fn_s);
            for v in fn_u {
                any_unsigned.insert(v.clone());
                cur_fn_declared.insert(v);
            }
            for v in fn_s {
                cur_fn_declared.insert(v);
            }
            continue;
        }

        if in_fn_params {
            let mut fn_u = BTreeSet::new();
            let mut fn_s = BTreeSet::new();
            in_fn_params = record_fn_continuation_params(trimmed, &mut fn_u, &mut fn_s);
            for v in fn_u {
                any_unsigned.insert(v.clone());
                cur_fn_declared.insert(v);
            }
            for v in fn_s {
                cur_fn_declared.insert(v);
            }
            continue;
        }

        if let Some(after_let) = trimmed.strip_prefix("let ") {
            let after_mut = after_let
                .trim_start()
                .strip_prefix("mut ")
                .unwrap_or(after_let);
            if let Some((lhs, rest)) = after_mut.split_once(':') {
                let var_name = lhs.trim();
                let ty_part = rest
                    .split_once('=')
                    .map_or(rest, |(ty, _)| ty)
                    .trim()
                    .trim_end_matches(';');
                if is_valid_ident(var_name) {
                    if is_unsigned_int_type(ty_part) {
                        any_unsigned.insert(var_name.to_string());
                        cur_fn_declared.insert(var_name.to_string());
                    } else if is_signed_int_type(ty_part) {
                        cur_fn_declared.insert(var_name.to_string());
                    }
                }
            }
        }
    }

    for name in &cur_fn_declared {
        *fn_decl_counts.entry(name.clone()).or_insert(0) += 1;
    }

    (any_unsigned, fn_decl_counts)
}

fn record_fn_header_params(
    trimmed: &str,
    fn_unsigned: &mut BTreeSet<String>,
    fn_signed: &mut BTreeSet<String>,
) -> bool {
    let Some(open_paren) = trimmed.find('(') else {
        return false;
    };
    let after_open = &trimmed[open_paren + 1..];
    if let Some(close_paren) = after_open.find(')') {
        parse_param_list_signedness(&after_open[..close_paren], fn_unsigned, fn_signed);
        false
    } else {
        parse_param_list_signedness(after_open, fn_unsigned, fn_signed);
        true
    }
}

fn record_fn_continuation_params(
    trimmed: &str,
    fn_unsigned: &mut BTreeSet<String>,
    fn_signed: &mut BTreeSet<String>,
) -> bool {
    if let Some(close_paren) = trimmed.find(')') {
        parse_param_list_signedness(&trimmed[..close_paren], fn_unsigned, fn_signed);
        false
    } else {
        parse_param_list_signedness(trimmed, fn_unsigned, fn_signed);
        !trimmed.contains('{')
    }
}

fn parse_param_list_signedness(
    params_slice: &str,
    fn_unsigned: &mut BTreeSet<String>,
    fn_signed: &mut BTreeSet<String>,
) {
    for param in params_slice.split(',') {
        if let Some((name_part, ty_part)) = param.split_once(':') {
            let clean_name = name_part
                .trim()
                .strip_prefix("mut ")
                .unwrap_or(name_part.trim())
                .trim();
            let clean_ty = ty_part.trim();
            if is_valid_ident(clean_name) {
                if is_unsigned_int_type(clean_ty) {
                    fn_unsigned.insert(clean_name.to_string());
                    fn_signed.remove(clean_name);
                } else if is_signed_int_type(clean_ty) {
                    fn_signed.insert(clean_name.to_string());
                    fn_unsigned.remove(clean_name);
                }
            }
        }
    }
}

fn collect_params_signedness(
    trimmed: &str,
    is_header: bool,
    unsigned_vars: &mut BTreeSet<String>,
    non_unsigned_vars: &mut BTreeSet<String>,
) -> bool {
    let slice = if is_header {
        let Some(open_paren) = trimmed.find('(') else {
            return false;
        };
        &trimmed[open_paren + 1..]
    } else {
        trimmed
    };
    let (params_part, continues) = if let Some(close_paren) = slice.find(')') {
        (&slice[..close_paren], false)
    } else {
        (slice, !slice.contains('{'))
    };
    for param in params_part.split(',') {
        if let Some((name_part, ty_part)) = param.split_once(':') {
            let clean_name = name_part
                .trim()
                .strip_prefix("mut ")
                .unwrap_or(name_part.trim())
                .trim();
            let clean_ty = ty_part.trim();
            if is_valid_ident(clean_name) {
                if is_unsigned_int_type(clean_ty) {
                    unsigned_vars.insert(clean_name.to_string());
                } else {
                    non_unsigned_vars.insert(clean_name.to_string());
                }
            }
        }
    }
    continues
}

fn update_local_let_scope(
    trimmed: &str,
    fn_unsigned: &mut BTreeSet<String>,
    fn_signed: &mut BTreeSet<String>,
    fn_explicit_proofs: &mut BTreeSet<String>,
) {
    let Some(after_let) = trimmed.strip_prefix("let ") else {
        return;
    };
    let after_mut = after_let
        .trim_start()
        .strip_prefix("mut ")
        .unwrap_or(after_let)
        .trim_start();
    if let Some((lhs, rest)) = after_mut.split_once(':') {
        let var_name = lhs.trim();
        let ty_part = rest
            .split_once('=')
            .map_or(rest, |(ty, _)| ty)
            .trim()
            .trim_end_matches(';');
        if is_valid_ident(var_name) {
            if is_unsigned_int_type(ty_part) {
                fn_unsigned.insert(var_name.to_string());
                fn_signed.remove(var_name);
            } else if is_signed_int_type(ty_part) {
                fn_signed.insert(var_name.to_string());
                fn_unsigned.remove(var_name);
                fn_explicit_proofs.remove(var_name);
            } else {
                fn_unsigned.remove(var_name);
                fn_explicit_proofs.remove(var_name);
            }
        }
    } else if let Some((lhs, _)) = after_mut.split_once('=') {
        let var_name = lhs.trim();
        if is_valid_ident(var_name) {
            fn_unsigned.remove(var_name);
            fn_explicit_proofs.remove(var_name);
        }
    }
}

fn extract_explicit_non_neg_guard(trimmed: &str) -> Option<String> {
    for macro_prefix in ["assert!(", "debug_assert!("] {
        if let Some(rest) = trimmed.strip_prefix(macro_prefix) {
            let inner = rest.strip_suffix(");").or_else(|| rest.strip_suffix(')'))?;
            if let Some((lhs, rhs)) = inner.split_once(">=") {
                let var = lhs.trim();
                let zero = rhs.trim();
                if is_valid_ident(var) && zero == "0" {
                    return Some(var.to_string());
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Internal AST, Tokenizer, Parser & Reduction Engine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinOp {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
}

impl BinOp {
    fn precedence(self) -> u8 {
        match self {
            Self::BitOr => 1,
            Self::BitXor => 2,
            Self::BitAnd => 3,
            Self::Shl | Self::Shr => 4,
            Self::Add | Self::Sub => 5,
            Self::Mul | Self::Div | Self::Rem => 6,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::BitAnd => "&",
            Self::BitXor => "^",
            Self::BitOr => "|",
        }
    }

    fn is_non_assoc_rhs(self) -> bool {
        matches!(
            self,
            Self::Sub | Self::Div | Self::Rem | Self::Shl | Self::Shr
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ArithToken {
    Ident(String),
    IntLit { value: u128, suffix: String },
    Op(BinOp),
    LParen,
    RParen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ArithExpr {
    Var(String),
    IntLit {
        value: u128,
        suffix: String,
    },
    Grouped(Box<ArithExpr>),
    UnaryNeg(Box<ArithExpr>),
    BinOp {
        op: BinOp,
        lhs: Box<ArithExpr>,
        rhs: Box<ArithExpr>,
    },
}

fn unwrap_grouped(mut expr: &ArithExpr) -> &ArithExpr {
    while let ArithExpr::Grouped(inner) = expr {
        expr = inner;
    }
    expr
}

/// Returns `true` ONLY for simple pure identifiers or integer literals (never parenthesized
/// expressions or compound operations containing `/`, `%`, etc. that could trap or have side effects).
fn is_simple_pure_zero_fold_operand(expr: &ArithExpr) -> bool {
    matches!(expr, ArithExpr::Var(_) | ArithExpr::IntLit { .. })
}

#[derive(Default)]
struct ReductionAccumulator {
    total_rewrites: usize,
    shift_mul_count: usize,
    shift_div_count: usize,
    mask_rem_count: usize,
    algebraic_identity_count: usize,
    records: Vec<ReductionRecord>,
}

impl ReductionAccumulator {
    fn record(&mut self, kind: RewriteKind, before: String, after: String) {
        self.total_rewrites += 1;
        match kind {
            RewriteKind::MulPow2ToShiftLeft => self.shift_mul_count += 1,
            RewriteKind::DivPow2ToShiftRight => self.shift_div_count += 1,
            RewriteKind::RemPow2ToBitMask => self.mask_rem_count += 1,
            RewriteKind::AddZeroIdentity
            | RewriteKind::SubZeroIdentity
            | RewriteKind::MulOneIdentity
            | RewriteKind::MulZeroAbsorb => self.algebraic_identity_count += 1,
            RewriteKind::BranchlessMinMax => {}
        }
        self.records.push(ReductionRecord {
            kind,
            before,
            after,
        });
    }
}

fn empty_reduction_result(expr: &str) -> StrengthReductionResult {
    StrengthReductionResult {
        rewritten: expr.to_string(),
        total_rewrites: 0,
        shift_mul_count: 0,
        shift_div_count: 0,
        mask_rem_count: 0,
        algebraic_identity_count: 0,
        records: Vec::new(),
    }
}

fn tokenize_arith(input: &str) -> Option<Vec<ArithToken>> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'(' {
            tokens.push(ArithToken::LParen);
            i += 1;
            continue;
        }
        if b == b')' {
            tokens.push(ArithToken::RParen);
            i += 1;
            continue;
        }
        if b == b'<' && i + 1 < bytes.len() && bytes[i + 1] == b'<' {
            tokens.push(ArithToken::Op(BinOp::Shl));
            i += 2;
            continue;
        }
        if b == b'>' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
            tokens.push(ArithToken::Op(BinOp::Shr));
            i += 2;
            continue;
        }
        match b {
            b'*' => {
                tokens.push(ArithToken::Op(BinOp::Mul));
                i += 1;
                continue;
            }
            b'/' => {
                if i + 1 < bytes.len() && (bytes[i + 1] == b'/' || bytes[i + 1] == b'*') {
                    return None;
                }
                tokens.push(ArithToken::Op(BinOp::Div));
                i += 1;
                continue;
            }
            b'%' => {
                tokens.push(ArithToken::Op(BinOp::Rem));
                i += 1;
                continue;
            }
            b'+' => {
                tokens.push(ArithToken::Op(BinOp::Add));
                i += 1;
                continue;
            }
            b'-' => {
                tokens.push(ArithToken::Op(BinOp::Sub));
                i += 1;
                continue;
            }
            b'&' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'&' {
                    return None;
                }
                tokens.push(ArithToken::Op(BinOp::BitAnd));
                i += 1;
                continue;
            }
            b'^' => {
                tokens.push(ArithToken::Op(BinOp::BitXor));
                i += 1;
                continue;
            }
            b'|' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                    return None;
                }
                tokens.push(ArithToken::Op(BinOp::BitOr));
                i += 1;
                continue;
            }
            _ => {}
        }

        if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            // Reject decimal points (e.g., numeric dot-access or non-integer literal).
            if i < bytes.len() && bytes[i] == b'.' {
                return None;
            }
            let raw = &input[start..i];
            let (value, suffix) = parse_int_literal(raw)?;
            tokens.push(ArithToken::IntLit { value, suffix });
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            let ident = &input[start..i];
            if ident.ends_with('.') || ident.contains("..") {
                return None;
            }
            // Reject function/method calls like `foo(` or `x.min(`.
            let mut lookahead = i;
            while lookahead < bytes.len() && bytes[lookahead].is_ascii_whitespace() {
                lookahead += 1;
            }
            if lookahead < bytes.len() && (bytes[lookahead] == b'(' || bytes[lookahead] == b'!') {
                return None;
            }
            tokens.push(ArithToken::Ident(ident.to_string()));
            continue;
        }

        return None;
    }

    if tokens.is_empty() {
        return None;
    }
    Some(tokens)
}

fn parse_int_literal(raw: &str) -> Option<(u128, String)> {
    const INT_SUFFIXES: [&str; 12] = [
        "usize", "isize", "u128", "i128", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8",
    ];
    let mut digits_part = raw;
    let mut suffix = String::new();
    for sfx in INT_SUFFIXES {
        if let Some(prefix) = raw.strip_suffix(sfx)
            && !prefix.is_empty()
        {
            digits_part = prefix;
            suffix = sfx.to_string();
            break;
        }
    }

    let cleaned: String = digits_part.chars().filter(|&ch| ch != '_').collect();
    if cleaned.is_empty() {
        return None;
    }

    let value = if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        u128::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        u128::from_str_radix(bin, 2).ok()?
    } else if let Some(oct) = cleaned
        .strip_prefix("0o")
        .or_else(|| cleaned.strip_prefix("0O"))
    {
        u128::from_str_radix(oct, 8).ok()?
    } else {
        cleaned.parse::<u128>().ok()?
    };

    Some((value, suffix))
}

struct ArithParser<'a> {
    tokens: &'a [ArithToken],
    pos: usize,
}

impl<'a> ArithParser<'a> {
    fn peek(&self) -> Option<&'a ArithToken> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&'a ArithToken> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self, min_prec: u8) -> Option<ArithExpr> {
        let mut lhs = self.parse_unary()?;

        while let Some(&ArithToken::Op(op)) = self.peek() {
            let prec = op.precedence();
            if prec < min_prec {
                break;
            }
            self.bump();
            let rhs = self.parse_expr(prec + 1)?;
            lhs = ArithExpr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }

        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<ArithExpr> {
        match self.peek() {
            Some(ArithToken::Op(BinOp::Sub)) => {
                self.bump();
                let inner = self.parse_unary()?;
                Some(ArithExpr::UnaryNeg(Box::new(inner)))
            }
            Some(ArithToken::Op(BinOp::Add)) => {
                self.bump();
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<ArithExpr> {
        match self.bump()? {
            ArithToken::Ident(name) => Some(ArithExpr::Var(name.clone())),
            ArithToken::IntLit { value, suffix } => Some(ArithExpr::IntLit {
                value: *value,
                suffix: suffix.clone(),
            }),
            ArithToken::LParen => {
                let inner = self.parse_expr(1)?;
                match self.bump()? {
                    ArithToken::RParen => Some(ArithExpr::Grouped(Box::new(inner))),
                    _ => None,
                }
            }
            ArithToken::Op(_) | ArithToken::RParen => None,
        }
    }
}

fn parse_arith_expr(tokens: &[ArithToken]) -> Option<ArithExpr> {
    let mut parser = ArithParser { tokens, pos: 0 };
    let expr = parser.parse_expr(1)?;
    if parser.pos != tokens.len() {
        return None;
    }
    Some(expr)
}

fn is_proven_non_negative_expr(expr: &ArithExpr, non_neg: &BTreeSet<String>) -> bool {
    match expr {
        ArithExpr::Var(name) => non_neg.contains(name),
        ArithExpr::IntLit { .. } => true,
        ArithExpr::Grouped(inner) => is_proven_non_negative_expr(inner, non_neg),
        ArithExpr::UnaryNeg(_) => false,
        ArithExpr::BinOp { op, lhs, rhs } => match op {
            BinOp::Div | BinOp::Rem | BinOp::Shr | BinOp::BitAnd => {
                is_proven_non_negative_expr(lhs, non_neg)
                    && is_proven_non_negative_expr(rhs, non_neg)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Shl | BinOp::BitXor | BinOp::BitOr => {
                false
            }
        },
    }
}

fn max_safe_mul_pow2_shift(suffix: &str) -> u32 {
    match suffix {
        "i8" => 7,
        "u8" => 8,
        "i16" => 15,
        "u16" => 16,
        "i32" => 31,
        "u32" => 32,
        "i64" | "isize" | "" => 63,
        "u64" | "usize" => 64,
        "i128" => 127,
        "u128" => 128,
        _ => 0,
    }
}

/// Guards `MulPow2ToShiftLeft` (`x * 2^k -> x << k`) so it only fires when the
/// operand is proven non-negative and the shift width cannot overflow signed bounds.
fn is_proven_non_negative_and_overflow_free_for_shift(
    expr: &ArithExpr,
    shift_bits: u32,
    lit_suffix: &str,
    non_neg: &BTreeSet<String>,
) -> bool {
    let max_shift = max_safe_mul_pow2_shift(lit_suffix);
    if shift_bits == 0 || shift_bits >= max_shift {
        return false;
    }
    match unwrap_grouped(expr) {
        ArithExpr::Var(name) => non_neg.contains(name),
        ArithExpr::IntLit { value, suffix } => {
            let effective_suffix = if !suffix.is_empty() {
                suffix.as_str()
            } else {
                lit_suffix
            };
            let effective_max = max_safe_mul_pow2_shift(effective_suffix);
            if shift_bits >= effective_max {
                return false;
            }
            let max_val: u128 = match effective_suffix {
                "i8" => i8::MAX as u128,
                "u8" => u8::MAX as u128,
                "i16" => i16::MAX as u128,
                "u16" => u16::MAX as u128,
                "i32" => i32::MAX as u128,
                "u32" => u32::MAX as u128,
                "i64" | "isize" | "" => i64::MAX as u128,
                "u64" | "usize" => u64::MAX as u128,
                "i128" => i128::MAX as u128,
                "u128" => u128::MAX,
                _ => return false,
            };
            value
                .checked_shl(shift_bits)
                .is_some_and(|shifted| shifted <= max_val)
        }
        other => is_proven_non_negative_expr(other, non_neg) && is_unsigned_int_type(lit_suffix),
    }
}

fn reduce_ast_fixpoint(
    mut expr: ArithExpr,
    non_neg: &BTreeSet<String>,
    stats: &mut ReductionAccumulator,
) -> ArithExpr {
    // Bounded fixed-point iteration to collapse chained identities such as `(x + 0) * 1`.
    for _ in 0..8 {
        let before_count = stats.total_rewrites;
        expr = reduce_ast_once(expr, non_neg, stats);
        if stats.total_rewrites == before_count {
            break;
        }
    }
    expr
}

fn reduce_ast_once(
    expr: ArithExpr,
    non_neg: &BTreeSet<String>,
    stats: &mut ReductionAccumulator,
) -> ArithExpr {
    match expr {
        ArithExpr::Var(_) | ArithExpr::IntLit { .. } => expr,
        ArithExpr::Grouped(inner) => {
            let reduced_inner = reduce_ast_once(*inner, non_neg, stats);
            ArithExpr::Grouped(Box::new(reduced_inner))
        }
        ArithExpr::UnaryNeg(inner) => {
            let reduced_inner = reduce_ast_once(*inner, non_neg, stats);
            ArithExpr::UnaryNeg(Box::new(reduced_inner))
        }
        ArithExpr::BinOp { op, lhs, rhs } => {
            let lhs = reduce_ast_once(*lhs, non_neg, stats);
            let rhs = reduce_ast_once(*rhs, non_neg, stats);
            let node = ArithExpr::BinOp {
                op,
                lhs: Box::new(lhs.clone()),
                rhs: Box::new(rhs.clone()),
            };

            // 1. Algebraic identities (hold for all pure integer expressions).
            match op {
                BinOp::Add => {
                    if matches!(unwrap_grouped(&rhs), ArithExpr::IntLit { value: 0, .. }) {
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&lhs);
                        stats.record(RewriteKind::AddZeroIdentity, before, after);
                        return lhs;
                    }
                    if matches!(unwrap_grouped(&lhs), ArithExpr::IntLit { value: 0, .. }) {
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&rhs);
                        stats.record(RewriteKind::AddZeroIdentity, before, after);
                        return rhs;
                    }
                }
                BinOp::Sub => {
                    if matches!(unwrap_grouped(&rhs), ArithExpr::IntLit { value: 0, .. }) {
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&lhs);
                        stats.record(RewriteKind::SubZeroIdentity, before, after);
                        return lhs;
                    }
                }
                BinOp::Mul => {
                    // ONLY fold `x * 0 -> 0` / `0 * x -> 0` for simple pure identifiers or literals.
                    // Never fold expressions containing `/`, `%`, or `(` (which could trap or have side effects).
                    if let ArithExpr::IntLit { value: 0, suffix } = &rhs
                        && is_simple_pure_zero_fold_operand(&lhs)
                    {
                        let zero = ArithExpr::IntLit {
                            value: 0,
                            suffix: suffix.clone(),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&zero);
                        stats.record(RewriteKind::MulZeroAbsorb, before, after);
                        return zero;
                    }
                    if let ArithExpr::IntLit { value: 0, suffix } = &lhs
                        && is_simple_pure_zero_fold_operand(&rhs)
                    {
                        let zero = ArithExpr::IntLit {
                            value: 0,
                            suffix: suffix.clone(),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&zero);
                        stats.record(RewriteKind::MulZeroAbsorb, before, after);
                        return zero;
                    }
                    if matches!(unwrap_grouped(&rhs), ArithExpr::IntLit { value: 1, .. }) {
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&lhs);
                        stats.record(RewriteKind::MulOneIdentity, before, after);
                        return lhs;
                    }
                    if matches!(unwrap_grouped(&lhs), ArithExpr::IntLit { value: 1, .. }) {
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&rhs);
                        stats.record(RewriteKind::MulOneIdentity, before, after);
                        return rhs;
                    }
                }
                _ => {}
            }

            // 2. Strength reductions (ONLY when operand is proven non-negative and constant is 2^k, k >= 1).
            match op {
                BinOp::Mul => {
                    if let ArithExpr::IntLit { value, suffix } = unwrap_grouped(&rhs)
                        && *value >= 2
                        && value.is_power_of_two()
                        && is_proven_non_negative_and_overflow_free_for_shift(
                            &lhs,
                            value.trailing_zeros(),
                            suffix,
                            non_neg,
                        )
                    {
                        let shift = u128::from(value.trailing_zeros());
                        let replacement = ArithExpr::BinOp {
                            op: BinOp::Shl,
                            lhs: Box::new(lhs),
                            rhs: Box::new(ArithExpr::IntLit {
                                value: shift,
                                suffix: String::new(),
                            }),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&replacement);
                        stats.record(RewriteKind::MulPow2ToShiftLeft, before, after);
                        return replacement;
                    }
                    if let ArithExpr::IntLit { value, suffix } = unwrap_grouped(&lhs)
                        && *value >= 2
                        && value.is_power_of_two()
                        && is_proven_non_negative_and_overflow_free_for_shift(
                            &rhs,
                            value.trailing_zeros(),
                            suffix,
                            non_neg,
                        )
                    {
                        let shift = u128::from(value.trailing_zeros());
                        let replacement = ArithExpr::BinOp {
                            op: BinOp::Shl,
                            lhs: Box::new(rhs),
                            rhs: Box::new(ArithExpr::IntLit {
                                value: shift,
                                suffix: String::new(),
                            }),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&replacement);
                        stats.record(RewriteKind::MulPow2ToShiftLeft, before, after);
                        return replacement;
                    }
                }
                BinOp::Div => {
                    if let ArithExpr::IntLit { value, .. } = unwrap_grouped(&rhs)
                        && *value >= 2
                        && value.is_power_of_two()
                        && is_proven_non_negative_expr(&lhs, non_neg)
                    {
                        let shift = u128::from(value.trailing_zeros());
                        let replacement = ArithExpr::BinOp {
                            op: BinOp::Shr,
                            lhs: Box::new(lhs),
                            rhs: Box::new(ArithExpr::IntLit {
                                value: shift,
                                suffix: String::new(),
                            }),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&replacement);
                        stats.record(RewriteKind::DivPow2ToShiftRight, before, after);
                        return replacement;
                    }
                }
                BinOp::Rem => {
                    if let ArithExpr::IntLit { value, suffix } = unwrap_grouped(&rhs)
                        && *value >= 2
                        && value.is_power_of_two()
                        && is_proven_non_negative_expr(&lhs, non_neg)
                    {
                        let mask = value - 1;
                        let replacement = ArithExpr::BinOp {
                            op: BinOp::BitAnd,
                            lhs: Box::new(lhs),
                            rhs: Box::new(ArithExpr::IntLit {
                                value: mask,
                                suffix: suffix.clone(),
                            }),
                        };
                        let before = render_arith_expr(&node);
                        let after = render_arith_expr(&replacement);
                        stats.record(RewriteKind::RemPow2ToBitMask, before, after);
                        return replacement;
                    }
                }
                _ => {}
            }

            node
        }
    }
}

fn render_arith_expr(expr: &ArithExpr) -> String {
    match expr {
        ArithExpr::Var(name) => name.clone(),
        ArithExpr::IntLit { value, suffix } => {
            if suffix.is_empty() {
                value.to_string()
            } else {
                format!("{value}{suffix}")
            }
        }
        ArithExpr::Grouped(inner) => render_arith_expr(inner),
        ArithExpr::UnaryNeg(inner) => match unwrap_grouped(inner) {
            ArithExpr::BinOp { .. } => format!("-({})", render_arith_expr(inner)),
            _ => format!("-{}", render_arith_expr(inner)),
        },
        ArithExpr::BinOp { op, lhs, rhs } => {
            let lhs_str = match unwrap_grouped(lhs) {
                ArithExpr::BinOp { op: lop, .. } if lop.precedence() < op.precedence() => {
                    format!("({})", render_arith_expr(lhs))
                }
                _ => render_arith_expr(lhs),
            };
            let rhs_str = match unwrap_grouped(rhs) {
                ArithExpr::BinOp { op: rop, .. }
                    if rop.precedence() < op.precedence()
                        || (rop.precedence() == op.precedence() && op.is_non_assoc_rhs()) =>
                {
                    format!("({})", render_arith_expr(rhs))
                }
                _ => render_arith_expr(rhs),
            };
            format!("{lhs_str} {} {rhs_str}", op.as_str())
        }
    }
}

fn reduce_delimited_subexpressions(
    expr: &str,
    non_neg: &BTreeSet<String>,
) -> StrengthReductionResult {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len());
    let mut stats = ReductionAccumulator::default();
    let mut i = 0usize;
    let mut in_string = false;
    let mut escape = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b as char);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'(' || b == b'[' {
            let close = if b == b'(' { b')' } else { b']' };
            if let Some(end_idx) = find_matching_delim(bytes, i, b, close) {
                let inner = &expr[i + 1..end_idx];
                if let Some(tokens) = tokenize_arith(inner.trim())
                    && let Some(ast) = parse_arith_expr(&tokens)
                {
                    let before_count = stats.total_rewrites;
                    let reduced = reduce_ast_fixpoint(ast, non_neg, &mut stats);
                    out.push(b as char);
                    if stats.total_rewrites > before_count {
                        out.push_str(&render_arith_expr(&reduced));
                    } else {
                        out.push_str(inner);
                    }
                    out.push(close as char);
                    i = end_idx + 1;
                    continue;
                }
            }
        }
        out.push(b as char);
        i += 1;
    }

    StrengthReductionResult {
        rewritten: out,
        total_rewrites: stats.total_rewrites,
        shift_mul_count: stats.shift_mul_count,
        shift_div_count: stats.shift_div_count,
        mask_rem_count: stats.mask_rem_count,
        algebraic_identity_count: stats.algebraic_identity_count,
        records: stats.records,
    }
}

fn find_matching_delim(bytes: &[u8], start: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// Branchless Min/Max Peephole
// ---------------------------------------------------------------------------

/// Rewrites single-line branchy integer min/max selections:
///
///   `if a < b { a } else { b }` / `if a <= b { a } else { b }` -> `a.min(b)`
///
///   `if a < b { b } else { a }` / `if a <= b { b } else { a }` -> `a.max(b)`
///
///   `if a > b { a } else { b }` / `if a >= b { a } else { b }` -> `a.max(b)`
///
///   `if a > b { b } else { a }` / `if a >= b { b } else { a }` -> `a.min(b)`
fn rewrite_branchless_min_max_in_line(line: &str) -> Option<(String, String, String)> {
    let if_pos = line.find("if ")?;
    // Ensure `if` is not part of a longer identifier like `diff `.
    if if_pos > 0 {
        let prev = line.as_bytes()[if_pos - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return None;
        }
    }

    let after_if = &line[if_pos + 3..];
    let open_then = after_if.find('{')?;
    let cond = after_if[..open_then].trim();

    let (op, lhs, rhs) = split_comparison(cond)?;
    if !is_pure_operand(lhs) || !is_pure_operand(rhs) || lhs == rhs {
        return None;
    }

    let rest_after_then_open = &after_if[open_then + 1..];
    let close_then = rest_after_then_open.find('}')?;
    let then_body = rest_after_then_open[..close_then].trim();

    let after_then_close = rest_after_then_open[close_then + 1..].trim_start();
    let after_else = after_then_close.strip_prefix("else")?.trim_start();
    let after_else_open = after_else.strip_prefix('{')?;
    let close_else = after_else_open.find('}')?;
    let else_body = after_else_open[..close_else].trim();
    let trailing = &after_else_open[close_else + 1..];

    let method = match op {
        "<" | "<=" => {
            if then_body == lhs && else_body == rhs {
                "min"
            } else if then_body == rhs && else_body == lhs {
                "max"
            } else {
                return None;
            }
        }
        ">" | ">=" => {
            if then_body == lhs && else_body == rhs {
                "max"
            } else if then_body == rhs && else_body == lhs {
                "min"
            } else {
                return None;
            }
        }
        _ => return None,
    };

    let prefix = &line[..if_pos];
    let consumed_len = line.len() - if_pos - trailing.len();
    let before_frag = line[if_pos..if_pos + consumed_len].to_string();
    let after_frag = format!("{lhs}.{method}({rhs})");
    let rewritten = format!("{prefix}{after_frag}{trailing}");
    Some((rewritten, before_frag, after_frag))
}

fn split_comparison(cond: &str) -> Option<(&'static str, &str, &str)> {
    for op in ["<=", ">=", "<", ">"] {
        if let Some((lhs, rhs)) = cond.split_once(op) {
            // Avoid matching `<<` or `>>` shifts.
            if (op == "<" && (lhs.ends_with('<') || rhs.starts_with('<')))
                || (op == ">" && (lhs.ends_with('>') || rhs.starts_with('>')))
            {
                continue;
            }
            return Some((op, lhs.trim(), rhs.trim()));
        }
    }
    None
}

fn is_pure_operand(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && !s.contains("..")
}

// ---------------------------------------------------------------------------
// Cold Error-Helper Outlining Helpers
// ---------------------------------------------------------------------------

struct ColdFnEdit {
    indent: String,
    insert_cold: bool,
    insert_inline_never: bool,
    already_has_inline_never: bool,
    replace_inline_lines: BTreeSet<usize>,
}

fn extract_fn_decl_name(line: &str) -> Option<String> {
    let mut rest = line.trim();
    if let Some(after_pub) = rest.strip_prefix("pub") {
        if let Some(after_vis) = after_pub.strip_prefix('(') {
            let close = after_vis.find(')')?;
            rest = after_vis[close + 1..].trim_start();
        } else if after_pub.starts_with(char::is_whitespace) {
            rest = after_pub.trim_start();
        }
    }
    for kw in ["default ", "const ", "async "] {
        if let Some(after_kw) = rest.strip_prefix(kw) {
            rest = after_kw.trim_start();
        }
    }
    let after_fn = rest.strip_prefix("fn ")?.trim_start();
    let mut name_end = 0usize;
    for (idx, ch) in after_fn.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            name_end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if name_end == 0 {
        return None;
    }
    Some(after_fn[..name_end].to_string())
}

fn extract_fn_sig_and_body(
    lines: &[&str],
    fn_line_idx: usize,
) -> Option<(usize, usize, String, String)> {
    let mut sig = String::new();
    let mut open_line_idx = None;
    let mut open_col = 0usize;
    let mut i = fn_line_idx;

    while i < lines.len() {
        let (code, _) = split_code_and_line_comment(lines[i]);
        if let Some(brace_pos) = code.find('{') {
            sig.push_str(&code[..brace_pos]);
            open_line_idx = Some(i);
            open_col = brace_pos;
            break;
        }
        if code.contains(';') {
            // Trait method declaration without body.
            return None;
        }
        sig.push_str(code);
        sig.push(' ');
        i += 1;
    }

    let body_open_line = open_line_idx?;
    let mut body = String::new();
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut escape = false;
    let mut j = body_open_line;

    while j < lines.len() {
        let (code, _) = split_code_and_line_comment(lines[j]);
        let slice = if j == body_open_line {
            &code[open_col..]
        } else {
            code
        };
        for ch in slice.chars() {
            if in_string {
                body.push(ch);
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            if ch == '"' {
                in_string = true;
                body.push(ch);
                continue;
            }
            if ch == '{' {
                brace_depth += 1;
                if brace_depth > 1 {
                    body.push(ch);
                }
            } else if ch == '}' {
                brace_depth = brace_depth.saturating_sub(1);
                if brace_depth == 0 {
                    return Some((body_open_line, j, sig, body));
                }
                body.push(ch);
            } else {
                body.push(ch);
            }
        }
        body.push('\n');
        j += 1;
    }

    None
}

fn extract_return_type(sig: &str) -> String {
    if let Some((_, ret)) = sig.split_once("->") {
        let ret_no_where = ret.split_once("where").map_or(ret, |(before, _)| before);
        ret_no_where.trim().to_string()
    } else {
        String::new()
    }
}

fn is_error_constructing_helper(fn_name: &str, return_ty: &str, body: &str) -> bool {
    const ERROR_PREFIXES: [&str; 12] = [
        "err_",
        "error_",
        "make_err",
        "new_err",
        "build_err",
        "construct_err",
        "emit_err",
        "cold_err",
        "fail_",
        "trap_",
        "reject_",
        "invalid_",
    ];
    const ERROR_SUFFIXES: [&str; 6] = [
        "_err",
        "_error",
        "_err_helper",
        "_error_helper",
        "_fail",
        "_trap",
    ];

    for prefix in ERROR_PREFIXES {
        if fn_name.starts_with(prefix) {
            return true;
        }
    }
    for suffix in ERROR_SUFFIXES {
        if fn_name.ends_with(suffix) {
            return true;
        }
    }

    // Concrete error return type (e.g. `AppError`, `LedgerErr`, `crate::Error`).
    let clean_ret = return_ty.trim();
    if !clean_ret.starts_with("Result<")
        && (clean_ret == "Error"
            || clean_ret == "Err"
            || clean_ret.ends_with("Error")
            || clean_ret.ends_with("::Err"))
    {
        return true;
    }

    // Unconditional `Err(...)` constructor returning `Result<...>`.
    if clean_ret.starts_with("Result<") && body.contains("Err(") && !body.contains("Ok(") {
        return true;
    }

    false
}

fn find_preceding_attr_block_start(lines: &[&str], fn_line_idx: usize) -> usize {
    let mut idx = fn_line_idx;
    while idx > 0 {
        let prev = lines[idx - 1].trim();
        if prev.starts_with("#[") || prev.starts_with("///") {
            idx -= 1;
        } else {
            break;
        }
    }
    idx
}

// ---------------------------------------------------------------------------
// Statement & Source Scanning Helpers
// ---------------------------------------------------------------------------

fn split_statement_expression(trimmed: &str) -> Option<(&str, &str, &str)> {
    // `let [mut] pat[: ty] = <expr>;`
    if trimmed.starts_with("let ") {
        let eq_pos = find_assignment_eq(trimmed)?;
        let after_eq = &trimmed[eq_pos + 1..];
        let ws_len = after_eq.len() - after_eq.trim_start().len();
        let prefix_with_ws = &trimmed[..eq_pos + 1 + ws_len];
        let rhs = &after_eq[ws_len..];
        if let Some(expr) = rhs.strip_suffix(';') {
            return Some((prefix_with_ws, expr.trim(), ";"));
        }
        return Some((prefix_with_ws, rhs.trim(), ""));
    }

    // `return <expr>;`
    if let Some(after_ret) = trimmed.strip_prefix("return ") {
        let ws_len = after_ret.len() - after_ret.trim_start().len();
        let prefix = &trimmed[..7 + ws_len];
        let rest = &after_ret[ws_len..];
        if let Some(expr) = rest.strip_suffix(';') {
            return Some((prefix, expr.trim(), ";"));
        }
        return Some((prefix, rest.trim(), ""));
    }

    // Simple assignment `<lhs> = <expr>;`
    if !trimmed.starts_with("if ")
        && !trimmed.starts_with("while ")
        && !trimmed.starts_with("for ")
        && !trimmed.starts_with("match ")
        && let Some(eq_pos) = find_assignment_eq(trimmed)
    {
        let after_eq = &trimmed[eq_pos + 1..];
        let ws_len = after_eq.len() - after_eq.trim_start().len();
        let prefix = &trimmed[..eq_pos + 1 + ws_len];
        let rhs = &after_eq[ws_len..];
        if let Some(expr) = rhs.strip_suffix(';') {
            return Some((prefix, expr.trim(), ";"));
        }
        return Some((prefix, rhs.trim(), ""));
    }

    // Tail expression or expression statement.
    if !trimmed.starts_with("if ")
        && !trimmed.starts_with("else")
        && !trimmed.starts_with("match ")
        && !trimmed.starts_with("for ")
        && !trimmed.starts_with("while ")
        && !trimmed.starts_with("loop")
        && !trimmed.starts_with('{')
        && !trimmed.starts_with('}')
    {
        if let Some(expr) = trimmed.strip_suffix(';') {
            return Some(("", expr.trim(), ";"));
        }
        return Some(("", trimmed, ""));
    }

    None
}

fn find_assignment_eq(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_string = false;
    let mut escape = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'=' {
            let prev = if i > 0 { bytes[i - 1] } else { 0 };
            let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            if next != b'='
                && next != b'>'
                && prev != b'='
                && prev != b'!'
                && prev != b'<'
                && prev != b'>'
                && prev != b'+'
                && prev != b'-'
                && prev != b'*'
                && prev != b'/'
                && prev != b'%'
                && prev != b'&'
                && prev != b'|'
                && prev != b'^'
            {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn is_declaration_header(trimmed: &str) -> bool {
    const PREFIXES: [&str; 13] = [
        "use ",
        "mod ",
        "pub mod ",
        "struct ",
        "pub struct ",
        "enum ",
        "pub enum ",
        "trait ",
        "pub trait ",
        "impl ",
        "impl<",
        "type ",
        "pub type ",
    ];
    for p in PREFIXES {
        if trimmed.starts_with(p) {
            return true;
        }
    }
    extract_fn_decl_name(trimmed).is_some()
}

fn split_code_and_line_comment(line: &str) -> (&str, &str) {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut escape = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return (&line[..i], &line[i..]);
        }
        i += 1;
    }
    (line, "")
}

fn strip_comments_updating_depth(line: &str, block_depth: &mut usize) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut in_string = false;
    let mut escape = false;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if *block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                *block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                *block_depth -= 1;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_string {
            out.push(b as char);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            break;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            *block_depth += 1;
            i += 2;
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn update_block_comment_depth_only(code_slice: &str, mut depth: usize) -> usize {
    let _ = strip_comments_updating_depth(code_slice, &mut depth);
    depth
}

fn leading_whitespace(s: &str) -> &str {
    let non_ws = s.len() - s.trim_start().len();
    &s[..non_ws]
}

fn trailing_whitespace_before_comment<'a>(code_part: &'a str, comment_part: &str) -> &'a str {
    if comment_part.is_empty() {
        return "";
    }
    let trimmed_len = code_part.trim_end().len();
    let ws = &code_part[trimmed_len..];
    if ws.is_empty() { " " } else { ws }
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn is_unsigned_int_type(ty: &str) -> bool {
    matches!(ty, "u8" | "u16" | "u32" | "u64" | "u128" | "usize")
}

fn is_signed_int_type(ty: &str) -> bool {
    matches!(ty, "i8" | "i16" | "i32" | "i64" | "i128" | "isize")
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn non_neg_set(names: &[&str]) -> ProvenNonNegativeVars {
        let mut set = ProvenNonNegativeVars::new();
        for &name in names {
            set.insert(name.to_string());
        }
        set
    }

    #[test]
    fn test_strength_reduction_proven_non_negative_pow2() {
        let non_neg = non_neg_set(&["x", "idx"]);

        let mul = reduce_arith_strength("x * 8", &non_neg);
        assert_eq!(mul.rewritten, "x << 3");
        assert_eq!(mul.shift_mul_count, 1);

        let mul_comm = reduce_arith_strength("32 * idx", &non_neg);
        assert_eq!(mul_comm.rewritten, "idx << 5");
        assert_eq!(mul_comm.shift_mul_count, 1);

        let div = reduce_arith_strength("x / 16", &non_neg);
        assert_eq!(div.rewritten, "x >> 4");
        assert_eq!(div.shift_div_count, 1);

        let rem = reduce_arith_strength("x % 8", &non_neg);
        assert_eq!(rem.rewritten, "x & 7");
        assert_eq!(rem.mask_rem_count, 1);
    }

    #[test]
    fn test_unproven_signed_and_non_pow2_are_never_reduced() {
        let non_neg = non_neg_set(&["x"]);

        // `y` is NOT proven non-negative: must preserve exact signed semantics.
        let signed_mul = reduce_arith_strength("y * 8", &non_neg);
        assert_eq!(signed_mul.rewritten, "y * 8");
        assert_eq!(signed_mul.total_rewrites, 0);

        let signed_div = reduce_arith_strength("y / 4", &non_neg);
        assert_eq!(signed_div.rewritten, "y / 4");
        assert_eq!(signed_div.total_rewrites, 0);

        let signed_rem = reduce_arith_strength("y % 8", &non_neg);
        assert_eq!(signed_rem.rewritten, "y % 8");
        assert_eq!(signed_rem.total_rewrites, 0);

        // Non-power-of-2 constants on proven non-negative `x` must not reduce.
        let non_pow2_mul = reduce_arith_strength("x * 6", &non_neg);
        assert_eq!(non_pow2_mul.rewritten, "x * 6");
        assert_eq!(non_pow2_mul.total_rewrites, 0);

        let non_pow2_rem = reduce_arith_strength("x % 10", &non_neg);
        assert_eq!(non_pow2_rem.rewritten, "x % 10");
        assert_eq!(non_pow2_rem.total_rewrites, 0);
    }

    #[test]
    fn test_algebraic_identities_and_fixpoint_chaining() {
        let empty = ProvenNonNegativeVars::new();

        assert_eq!(reduce_arith_strength("x + 0", &empty).rewritten, "x");
        assert_eq!(reduce_arith_strength("0 + x", &empty).rewritten, "x");
        assert_eq!(reduce_arith_strength("x - 0", &empty).rewritten, "x");
        assert_eq!(reduce_arith_strength("x * 1", &empty).rewritten, "x");
        assert_eq!(reduce_arith_strength("1 * x", &empty).rewritten, "x");
        assert_eq!(reduce_arith_strength("x * 0", &empty).rewritten, "0");
        assert_eq!(reduce_arith_strength("0 * x", &empty).rewritten, "0");

        let chained = reduce_arith_strength("(x + 0) * 1 - 0", &empty);
        assert_eq!(chained.rewritten, "x");
        assert_eq!(chained.algebraic_identity_count, 3);
    }

    #[test]
    fn test_precedence_preservation_and_suffix_handling() {
        let non_neg = non_neg_set(&["x"]);

        // `+` binds tighter than `<<` and `&` in Rust, so parentheses are required.
        let add_mul = reduce_arith_strength("a + x * 8", &non_neg);
        assert_eq!(add_mul.rewritten, "a + (x << 3)");

        let combined = reduce_arith_strength("(x * 4) + (x % 8)", &non_neg);
        assert_eq!(combined.rewritten, "(x << 2) + (x & 7)");
        assert_eq!(combined.shift_mul_count, 1);
        assert_eq!(combined.mask_rem_count, 1);

        // Preserve integer type suffixes on bit masks and zero absorption.
        let suffixed_rem = reduce_arith_strength("x % 16u64", &non_neg);
        assert_eq!(suffixed_rem.rewritten, "x & 15u64");

        let suffixed_zero = reduce_arith_strength("x * 0usize", &non_neg);
        assert_eq!(suffixed_zero.rewritten, "0usize");
    }

    #[test]
    fn test_cold_error_helper_outlining_and_hot_path_preservation() {
        let src = "\
#![forbid(unsafe_code)]

#[inline(always)]
pub fn hot_step(x: i64) -> i64 {
    x + 1
}

fn err_overflow(code: u32) -> &'static str {
    let _ = code;
    \"overflow\"
}

pub fn build_ledger_error(msg: &str) -> LedgerError {
    LedgerError::new(msg)
}

fn fail_balance_check(v: i64) -> Result<i64, AppError> {
    let _ = v;
    Err(AppError::Negative)
}

pub fn checked_deposit(x: i64) -> Result<i64, AppError> {
    if x < 0 {
        return fail_balance_check(x);
    }
    Ok(x)
}
";
        let report = outline_cold_error_helpers(src);
        assert_eq!(report.total_error_helpers_verified, 3);
        assert_eq!(
            report.outlined_functions,
            vec![
                "err_overflow".to_string(),
                "build_ledger_error".to_string(),
                "fail_balance_check".to_string(),
            ]
        );
        assert_eq!(report.cold_attrs_added, 3);
        assert_eq!(report.inline_never_attrs_added, 3);
        assert!(
            report
                .rust_source
                .contains("#[cold]\n#[inline(never)]\nfn err_overflow")
        );
        assert!(
            report
                .rust_source
                .contains("#[cold]\n#[inline(never)]\npub fn build_ledger_error")
        );
        // Hot path functions must never receive `#[cold]`.
        assert!(
            !report
                .rust_source
                .contains("#[cold]\n#[inline(always)]\npub fn hot_step")
        );
        assert!(
            !report
                .rust_source
                .contains("#[cold]\n#[inline(never)]\npub fn checked_deposit")
        );
    }

    #[test]
    fn test_cold_outlining_replaces_conflicting_inline_and_is_idempotent() {
        let src = "\
#[inline(always)]
fn err_capacity_exceeded() -> &'static str {
    \"cap\"
}

#[cold]
#[inline(never)]
fn err_already_cold() -> &'static str {
    \"ok\"
}
";
        let first = outline_cold_error_helpers(src);
        assert_eq!(first.total_error_helpers_verified, 2);
        assert_eq!(
            first.outlined_functions,
            vec!["err_capacity_exceeded".to_string()]
        );
        assert_eq!(
            first.already_cold_functions,
            vec!["err_already_cold".to_string()]
        );
        assert_eq!(first.cold_attrs_added, 1);
        assert_eq!(first.conflicting_inline_replaced, 1);
        assert!(!first.rust_source.contains("#[inline(always)]"));
        assert!(
            first
                .rust_source
                .contains("#[cold]\n#[inline(never)]\nfn err_capacity_exceeded")
        );

        // Second pass must be a strict no-op.
        let second = outline_cold_error_helpers(&first.rust_source);
        assert_eq!(second.rust_source, first.rust_source);
        assert_eq!(second.cold_attrs_added, 0);
        assert_eq!(second.inline_never_attrs_added, 0);
        assert_eq!(second.already_cold_functions.len(), 2);
    }

    #[test]
    fn test_branchless_min_max_and_full_pass_end_to_end() {
        let src = "\
#![forbid(unsafe_code)]

// Comment should remain intact: x * 8 and y / 4
pub fn kernel_step(x: i64, y: i64, limit: i64) -> i64 {
    let stride = x * 8;
    let bucket = x / 16;
    let lane = x % 8;
    let identity = (y + 0) * 1;
    let clamped = if stride < limit { stride } else { limit };
    let upper = if bucket > lane { bucket } else { lane };
    clamped + upper + identity
}

fn err_out_of_bounds() -> &'static str {
    \"oob\"
}
";
        let non_neg = non_neg_set(&["x"]);
        let report = apply_branchless_and_strength_pass(src, &non_neg);

        assert_eq!(report.strength_reductions, 3);
        assert_eq!(report.shift_mul_reductions, 1);
        assert_eq!(report.shift_div_reductions, 1);
        assert_eq!(report.mask_rem_reductions, 1);
        assert_eq!(report.algebraic_identities_simplified, 2);
        assert_eq!(report.branchless_min_max_rewrites, 2);
        assert_eq!(report.cold_outlining.cold_attrs_added, 1);

        assert!(
            report
                .rust_source
                .contains("// Comment should remain intact: x * 8 and y / 4")
        );
        assert!(report.rust_source.contains("let stride = x << 3;"));
        assert!(report.rust_source.contains("let bucket = x >> 4;"));
        assert!(report.rust_source.contains("let lane = x & 7;"));
        assert!(report.rust_source.contains("let identity = y;"));
        assert!(
            report
                .rust_source
                .contains("let clamped = stride.min(limit);")
        );
        assert!(report.rust_source.contains("let upper = bucket.max(lane);"));
        assert!(
            report
                .rust_source
                .contains("#[cold]\n#[inline(never)]\nfn err_out_of_bounds")
        );

        // Full pass must be idempotent.
        let second = apply_branchless_and_strength_pass(&report.rust_source, &non_neg);
        assert_eq!(second.rust_source, report.rust_source);
        assert_eq!(second.strength_reductions, 0);
        assert_eq!(second.algebraic_identities_simplified, 0);
        assert_eq!(second.branchless_min_max_rewrites, 0);
        assert_eq!(second.cold_outlining.cold_attrs_added, 0);
    }

    #[test]
    fn test_infer_non_negative_vars_extracts_unsigned_only() {
        let src = "\
pub fn index_math(idx: usize, count: u64, delta: i64) -> usize {
    let mask: u32 = 8;
    let signed: isize = -1;
    idx + (count as usize) + (mask as usize) + (delta as usize) + (signed as usize)
}
";
        let inferred = infer_non_negative_vars_from_source(src);
        assert!(inferred.contains("idx"));
        assert!(inferred.contains("count"));
        assert!(inferred.contains("mask"));
        assert!(!inferred.contains("delta"));
        assert!(!inferred.contains("signed"));
    }

    #[test]
    fn test_cross_function_variable_name_isolation_no_pollution() {
        let src = "\
pub fn unsigned_fn(x: u64) -> u64 {
    let q = x / 8;
    let r = x % 4;
    q + r
}

pub fn signed_fn(x: i64) -> i64 {
    let q = x / 8;
    let r = x % 4;
    q + r
}
";
        // `x` is unsigned in `unsigned_fn` and signed in `signed_fn`: flat inference must NOT pollute `x`.
        let inferred = infer_non_negative_vars_from_source(src);
        assert!(!inferred.contains("x"));

        // Per-function scoping reduces `unsigned_fn` while preserving exact signed semantics in `signed_fn`.
        let report = apply_branchless_and_strength_pass(src, &inferred);
        assert_eq!(report.shift_div_reductions, 1);
        assert_eq!(report.mask_rem_reductions, 1);
        assert!(report.rust_source.contains(
            "pub fn unsigned_fn(x: u64) -> u64 {\n    let q = x >> 3;\n    let r = x & 3;"
        ));
        assert!(
            report.rust_source.contains(
                "pub fn signed_fn(x: i64) -> i64 {\n    let q = x / 8;\n    let r = x % 4;"
            )
        );

        // Even if a caller manually passes `non_neg = {"x"}`, signed_fn must NOT be polluted.
        let manual_non_neg = non_neg_set(&["x"]);
        let report2 = apply_branchless_and_strength_pass(src, &manual_non_neg);
        assert!(
            report2.rust_source.contains(
                "pub fn signed_fn(x: i64) -> i64 {\n    let q = x / 8;\n    let r = x % 4;"
            )
        );
    }

    #[test]
    fn test_mul_zero_only_folds_simple_pure_atoms() {
        let empty = ProvenNonNegativeVars::new();

        // Simple pure identifiers and literals fold cleanly.
        assert_eq!(reduce_arith_strength("x * 0", &empty).rewritten, "0");
        assert_eq!(reduce_arith_strength("0 * x", &empty).rewritten, "0");
        assert_eq!(reduce_arith_strength("42 * 0", &empty).rewritten, "0");

        // Expressions containing `/`, `%`, or `(` must NEVER fold `* 0` to `0`.
        for unsafe_expr in [
            "(a / b) * 0",
            "a / b * 0",
            "(a % b) * 0",
            "a % b * 0",
            "0 * (a / b)",
            "0 * (a % b)",
            "(x) * 0",
            "(a + b) * 0",
            "foo() * 0",
        ] {
            let res = reduce_arith_strength(unsafe_expr, &empty);
            assert_eq!(
                res.rewritten, unsafe_expr,
                "must not fold potentially trapping/parenthesized expression: {unsafe_expr}"
            );
            assert_eq!(res.total_rewrites, 0);
        }
    }

    #[test]
    fn test_signed_mul_pow2_overflow_and_unproven_guards() {
        let non_neg = non_neg_set(&["x"]);

        // Overflowing signed shifts must never be strength-reduced to `<<`.
        for overflowing in [
            "x * 128i8",
            "x * 32768i16",
            "x * 2147483648i32",
            "x * 9223372036854775808",
            "9223372036854775807 * 2",
        ] {
            let res = reduce_arith_strength(overflowing, &non_neg);
            assert_eq!(res.rewritten, overflowing);
            assert_eq!(res.shift_mul_count, 0);
        }

        // Unproven signed operand must never be reduced.
        let unproven = reduce_arith_strength("y * 8i64", &non_neg);
        assert_eq!(unproven.rewritten, "y * 8i64");
        assert_eq!(unproven.shift_mul_count, 0);
    }
}
