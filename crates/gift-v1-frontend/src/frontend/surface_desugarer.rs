// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Deterministic, zero-loss Surface-to-Canonical Gift v1.0 Source Desugarer.
//!
//! Rewrites ergonomic Gift v1.0 surface constructs into canonical LL(1) Gift v1.0
//! syntax before [`crate::parse`], preserving line numbers and emitting proof-level
//! syntax diagnostics on malformed sugar.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` with strictly deterministic `BTreeMap`/`BTreeSet` (zero `HashMap`/`HashSet`)
//! - Comment- and string-literal-aware lossless tokenization
//! - Already-canonical `.gift` files are returned byte-for-byte untouched
//! - Line numbers are preserved across all rewrites


use std::collections::{BTreeMap, BTreeSet};

#[path = "desugar/desugar_types.rs"]
mod desugar_types;
#[path = "desugar/desugar_generics.rs"]
mod desugar_generics;

pub use desugar_types::{DesugarReport, GuardedArmMeta};

use desugar_generics::{
    collect_generic_record_names,
    desugar_generic_enums,
    desugar_generic_functions,
    desugar_generic_records,
    parse_explicit_type_args,
    rewrite_concrete_generic_record_refs,
};
use desugar_types::{
    DesugarStats,
    FileDecls,
    FnScope,
    RawKind,
    RawTok,
    collect_decls,
    count_token_newlines,
    diag,
    find_matching_delim,
    find_matching_delim_rev,
    find_top_level_ident,
    find_top_level_punct,
    is_binary_op_punct,
    is_expr_prefix_keyword,
    lex_lossless,
    next_sig,
    pad_newlines,
    parse_fn_scope,
    prev_sig,
    record_local_let_var_binding,
    render_tokens,
    render_tokens_single_line,
    render_tokens_trimmed,
    split_top_level_by_punct,
    split_top_level_semis,
    token_pos_or_eof,
};

/// Deterministic surface-to-canonical Gift v1.0 desugarer.
///
/// Leaves already-canonical `.gift` source 100% untouched and rewrites ergonomic
/// surface constructs (pipes, inline pipe closures, or-patterns, guarded match
/// arms, leading-dot enum variants, and record spread updates) into canonical
/// Gift v1.0 syntax accepted by [`crate::parse`].
pub fn desugar_surface_gift(source: &str) -> Result<DesugarReport, String> {
    let (report, _meta) = desugar_surface_gift_with_meta(source)?;
    Ok(report)
}

/// Returns the number of N-ary (`>= 3` terms) `spec conserves` clauses
/// desugared in `source`, or `0` if none or if desugaring returns an error.
pub fn desugar_nary_conserves_count(source: &str) -> usize {
    desugar_surface_gift(source)
        .map(|r| r.nary_conserves_desugared)
        .unwrap_or(0)
}

/// Like [`desugar_surface_gift`], additionally returning recorded guard metadata
/// for downstream exhaustiveness checking.
pub fn desugar_surface_gift_with_meta(
    source: &str,
) -> Result<(DesugarReport, Vec<GuardedArmMeta>), String> {
    let mut stats = DesugarStats::default();
    let mut guard_meta = Vec::new();

    let mut current = source.to_string();
    let mut tokens = lex_lossless(&current)?;

    // Pass 0.5: Generic enum declarations (`type Outcome<T, E> = Ok | Err;`) & type-arg erasure
    let (after_gen_enums, changed_gen_enums) = desugar_generic_enums(&tokens, &mut stats)?;
    if changed_gen_enums {
        current = after_gen_enums;
        tokens = lex_lossless(&current)?;
    }

    // Pass 0.6: Top-level `handle Effect { fn op(...) { ... } }` & standalone top-level `spec` normalization
    let (after_handles, changed_handles) =
        desugar_top_level_handles_and_specs(&tokens, &mut stats)?;
    if changed_handles {
        current = after_handles;
        tokens = lex_lossless(&current)?;
    }

    // Pass 0.7: Gift P-1 22-keyword surface constructs -> canonical Gift v1.0 syntax
    // (leading-pipe / payload / semicolon-less enum `type`, `type Name(...)`, `type Name { ... }`,
    // `port`, `! Effect`, `Outcome<T, E>`, `bind`, `when`/`else`, `within`, `+=`/`-=`, `Ok(...)`, `?`).
    let (after_p1, changed_p1) = desugar_p1_surface_constructs(&tokens)?;
    if changed_p1 {
        current = after_p1;
        tokens = lex_lossless(&current)?;
    }

    let mut decls = collect_all_decls(&tokens);

    // Pass 1: Match arms (or-patterns, `when` guards, leading-dot patterns inside match)
    let (after_matches, changed_matches) =
        desugar_matches(&tokens, &decls, &mut stats, &mut guard_meta)?;
    if changed_matches {
        current = after_matches;
        tokens = lex_lossless(&current)?;
    }

    // Pass 2: Leading-dot enum variants in expressions (`.Variant` -> `EnumName.Variant`)
    let (after_dots, changed_dots) = desugar_dot_variants(&tokens, &decls, &mut stats)?;
    if changed_dots {
        current = after_dots;
        tokens = lex_lossless(&current)?;
    }

    // Collect generic record names before Pass 2.5 erases template decls, so Pass 6
    // monomorphized generic functions referencing `Boxed<Int>` / `Pair<Int, Bool>`
    // have their concrete generic record refs rewritten cleanly to `BoxedMonoInt` etc.
    let known_generic_records = collect_generic_record_names(&tokens);

    // Pass 2.5: Generic record declarations & explicit/inferred construction/annotation monomorphization
    let (after_gen_records, changed_gen_records) = desugar_generic_records(&tokens, &decls)?;
    if changed_gen_records {
        current = after_gen_records;
        tokens = lex_lossless(&current)?;
        decls = collect_all_decls(&tokens);
    }

    // Pass 3: Record spread functional updates (`Type { ..base, f: v }`)
    let (after_spreads, changed_spreads) = desugar_record_spreads(&tokens, &decls, &mut stats)?;
    if changed_spreads {
        current = after_spreads;
        tokens = lex_lossless(&current)?;
    }

    // Pass 4: Pipe operator (`lhs |> f`, `lhs |> f(a, b)`) and inline pipe closures (`lhs |> |x| expr`)
    let (after_pipes, changed_pipes) = desugar_pipes(&tokens, &mut stats)?;
    if changed_pipes {
        current = after_pipes;
        tokens = lex_lossless(&current)?;
    }

    // Pass 5: N-ary conservation (`spec conserves f1 + f2 + f3 [+ ...];`) inside `design` blocks
    let (after_nary, changed_nary) = desugar_nary_conserves(&tokens, &mut stats)?;
    if changed_nary {
        current = after_nary;
        tokens = lex_lossless(&current)?;
    }

    // Pass 6: Generic function & explicit/inferred type-argument call monomorphization
    // (fixed-point loop up to 4 iterations so nested/chained generic bodies fully converge)
    for _ in 0..4 {
        let (after_generics, changed_generics) = desugar_generic_functions(&tokens, &decls)?;
        if !changed_generics {
            break;
        }
        current = after_generics;
        tokens = lex_lossless(&current)?;
        if !known_generic_records.is_empty() {
            let (after_refs, changed_refs) =
                rewrite_concrete_generic_record_refs(&tokens, &known_generic_records);
            if changed_refs {
                current = after_refs;
                tokens = lex_lossless(&current)?;
            }
        }
    }

    Ok((
        DesugarReport {
            canonical_source: current,
            pipes_rewritten: stats.pipes_rewritten,
            closures_inlined: stats.closures_inlined,
            or_patterns_expanded: stats.or_patterns_expanded,
            record_spreads_expanded: stats.record_spreads_expanded,
            dot_variants_resolved: stats.dot_variants_resolved,
            guarded_arms_noted: stats.guarded_arms_noted,
            nary_conserves_desugared: stats.nary_conserves_desugared,
            generic_enums_desugared: stats.generic_enums_desugared,
            top_level_handles_desugared: stats.top_level_handles_desugared,
            top_level_specs_normalized: stats.top_level_specs_normalized,
        },
        guard_meta,
    ))
}


// ============================================================================
// Pass 0 Extension: P-1 Leading-Pipe & Payload Enum Declaration Collection
// ============================================================================

fn collect_all_decls(toks: &[RawTok]) -> FileDecls {
    let mut decls = collect_decls(toks);
    augment_p1_enum_decls(toks, &mut decls);
    decls
}

fn augment_p1_enum_decls(toks: &[RawTok], decls: &mut FileDecls) {
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 && toks[i].is_ident("type") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    let type_name = toks[name_idx].text.clone();
                    let mut eq_scan = next_sig(toks, name_idx + 1);

                    // Skip optional generic parameter list `<T, E>` before `=`
                    if let Some(lt_idx) = eq_scan {
                        if toks[lt_idx].is_punct("<") {
                            let mut angle: usize = 0;
                            let mut cur = lt_idx;
                            let mut after_gt = None;
                            while cur < toks.len() {
                                if toks[cur].is_punct("<") {
                                    angle += 1;
                                } else if toks[cur].is_punct(">") {
                                    angle = angle.saturating_sub(1);
                                    if angle == 0 {
                                        after_gt = next_sig(toks, cur + 1);
                                        break;
                                    }
                                }
                                cur += 1;
                            }
                            eq_scan = after_gt;
                        }
                    }

                    if let Some(eq_idx) = eq_scan {
                        if toks[eq_idx].is_punct("=") {
                            if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                if toks[rhs_idx].is_punct("{") {
                                    if let Some(close_idx) =
                                        find_matching_delim(toks, rhs_idx, "{", "}")
                                    {
                                        i = close_idx + 1;
                                        continue;
                                    }
                                } else if toks[rhs_idx].is_punct("|")
                                    || (toks[rhs_idx].kind == RawKind::Ident
                                        && !toks[rhs_idx].is_keyword())
                                {
                                    let had_leading_pipe = toks[rhs_idx].is_punct("|");
                                    let mut cursor_opt = if had_leading_pipe {
                                        next_sig(toks, rhs_idx + 1)
                                    } else {
                                        Some(rhs_idx)
                                    };
                                    let mut variants: Vec<String> = Vec::new();
                                    let mut had_payload = false;
                                    let mut last_consumed = rhs_idx;

                                    while let Some(v_idx) = cursor_opt {
                                        if toks[v_idx].kind != RawKind::Ident
                                            || toks[v_idx].is_keyword()
                                        {
                                            break;
                                        }
                                        variants.push(toks[v_idx].text.clone());
                                        last_consumed = v_idx;

                                        let mut after_v = next_sig(toks, v_idx + 1);
                                        if let Some(lp) = after_v {
                                            if toks[lp].is_punct("(") {
                                                if let Some(rp) =
                                                    find_matching_delim(toks, lp, "(", ")")
                                                {
                                                    had_payload = true;
                                                    last_consumed = rp;
                                                    after_v = next_sig(toks, rp + 1);
                                                } else {
                                                    break;
                                                }
                                            }
                                        }

                                        if let Some(pipe_idx) = after_v {
                                            if toks[pipe_idx].is_punct("|") {
                                                last_consumed = pipe_idx;
                                                cursor_opt = next_sig(toks, pipe_idx + 1);
                                                continue;
                                            }
                                        }
                                        break;
                                    }

                                    if !variants.is_empty()
                                        && (had_leading_pipe || had_payload || variants.len() > 1)
                                    {
                                        for v in &variants {
                                            decls
                                                .variant_to_enums
                                                .entry(v.clone())
                                                .or_default()
                                                .insert(type_name.clone());
                                        }
                                        decls.enums.insert(type_name, variants);
                                    }
                                    i = last_consumed + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }
}

fn split_match_arms(inner: &[RawTok]) -> (Vec<(usize, usize)>, bool) {
    let comma_ranges = split_top_level_by_punct(inner, ",");
    let mut result: Vec<(usize, usize)> = Vec::with_capacity(comma_ranges.len());
    let mut newline_split = false;

    for (s, e) in comma_ranges {
        let chunk = &inner[s..e];
        let mut arrows: Vec<usize> = Vec::new();
        let mut paren: usize = 0;
        let mut brace: usize = 0;
        let mut bracket: usize = 0;

        for (idx, tok) in chunk.iter().enumerate() {
            if tok.is_punct("(") {
                paren += 1;
            } else if tok.is_punct(")") {
                paren = paren.saturating_sub(1);
            } else if tok.is_punct("{") {
                brace += 1;
            } else if tok.is_punct("}") {
                brace = brace.saturating_sub(1);
            } else if tok.is_punct("[") {
                bracket += 1;
            } else if tok.is_punct("]") {
                bracket = bracket.saturating_sub(1);
            } else if paren == 0 && brace == 0 && bracket == 0 && tok.is_punct("=>") {
                arrows.push(idx);
            }
        }

        if arrows.len() <= 1 {
            result.push((s, e));
            continue;
        }

        let mut cur_start = s;
        for pair in arrows.windows(2) {
            let prev_arrow = pair[0];
            let next_arrow = pair[1];
            // Scan backward from `next_arrow` at delimiter depth 0 to find the
            // newline separating the previous arm's body from the next arm's pattern.
            let mut split_rel: Option<usize> = None;
            let mut p: usize = 0;
            let mut b: usize = 0;
            let mut k: usize = 0;
            let mut rev = next_arrow;
            while rev > prev_arrow + 1 {
                rev -= 1;
                let tok = &chunk[rev];
                if tok.is_punct(")") {
                    p += 1;
                } else if tok.is_punct("(") {
                    p = p.saturating_sub(1);
                } else if tok.is_punct("}") {
                    b += 1;
                } else if tok.is_punct("{") {
                    b = b.saturating_sub(1);
                } else if tok.is_punct("]") {
                    k += 1;
                } else if tok.is_punct("[") {
                    k = k.saturating_sub(1);
                } else if p == 0
                    && b == 0
                    && k == 0
                    && tok.kind == RawKind::Whitespace
                    && tok.text.contains('\n')
                    && next_sig(&chunk[rev + 1..next_arrow], 0).is_some()
                    && next_sig(&chunk[prev_arrow + 1..rev], 0).is_some()
                {
                    split_rel = Some(rev);
                    break;
                }
            }

            if let Some(rel) = split_rel {
                let abs_split = s + rel;
                if abs_split > cur_start {
                    result.push((cur_start, abs_split));
                    cur_start = abs_split;
                    newline_split = true;
                }
            }
        }
        result.push((cur_start, e));
    }

    (result, newline_split)
}

// ============================================================================
// Pass 1: Match Arms (Or-Patterns, `when` Guards, Leading-Dot Patterns)
// ============================================================================

fn desugar_matches(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let default_scope = FnScope::default();
    desugar_matches_in_slice(toks, decls, &default_scope, stats, guard_meta)
}

fn desugar_matches_in_slice(
    toks: &[RawTok],
    decls: &FileDecls,
    outer_scope: &FnScope,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut scope = outer_scope.clone();

    while i < toks.len() {
        // Track function scopes at top level
        if toks[i].is_ident("fn") {
            if let Some((body_lbrace, fn_scope)) = parse_fn_scope(toks, i, decls) {
                if let Some(body_rbrace) = find_matching_delim(toks, body_lbrace, "{", "}") {
                    out.push_str(&render_tokens(&toks[i..=body_lbrace]));
                    let (inner_out, inner_changed) = desugar_matches_in_slice(
                        &toks[body_lbrace + 1..body_rbrace],
                        decls,
                        &fn_scope,
                        stats,
                        guard_meta,
                    )?;
                    if inner_changed {
                        changed = true;
                    }
                    out.push_str(&inner_out);
                    out.push_str(&toks[body_rbrace].text);
                    i = body_rbrace + 1;
                    continue;
                }
            }
        }

        // Track local `let x: Enum = ...;` / `var x: Enum = ...;`
        if toks[i].is_ident("let") || toks[i].is_ident("var") || toks[i].is_ident("bind") {
            let _ = record_local_let_var_binding(toks, i, decls, &mut scope);
        }

        if toks[i].is_ident("match") {
            // Find `{` that opens the match body (at paren depth 0).
            let mut cursor = i + 1;
            let mut paren_depth: usize = 0;
            let mut lbrace_idx = None;
            while cursor < toks.len() {
                if toks[cursor].is_punct("(") {
                    paren_depth += 1;
                } else if toks[cursor].is_punct(")") {
                    paren_depth = paren_depth.saturating_sub(1);
                } else if paren_depth == 0 && toks[cursor].is_punct("{") {
                    lbrace_idx = Some(cursor);
                    break;
                }
                cursor += 1;
            }

            let Some(lb) = lbrace_idx else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "expected `{` after `match` scrutinee",
                    toks[i].line,
                    toks[i].col,
                ));
            };
            let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "unterminated `match` expression block",
                    toks[lb].line,
                    toks[lb].col,
                ));
            };

            // Determine scrutinee enum hint if scrutinee is a known typed local/param.
            let scrutinee_slice = &toks[i + 1..lb];
            let scrutinee_trimmed = render_tokens_trimmed(scrutinee_slice);
            let scrutinee_enum = scope.var_enums.get(&scrutinee_trimmed).cloned();

            // Emit `match <scrutinee> {` (recursively desugaring any nested match inside scrutinee).
            out.push_str(&toks[i].text);
            let (scrut_out, scrut_changed) =
                desugar_matches_in_slice(scrutinee_slice, decls, &scope, stats, guard_meta)?;
            if scrut_changed {
                changed = true;
            }
            out.push_str(&scrut_out);
            out.push_str(&toks[lb].text);

            let inner = &toks[lb + 1..rb];
            let (arms_out, arms_changed) = desugar_match_arms_body(
                inner,
                decls,
                &scope,
                scrutinee_enum.as_deref(),
                stats,
                guard_meta,
            )?;
            if arms_changed {
                changed = true;
            }
            out.push_str(&arms_out);
            out.push_str(&toks[rb].text);
            i = rb + 1;
            continue;
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}


fn desugar_match_arms_body(
    inner: &[RawTok],
    decls: &FileDecls,
    scope: &FnScope,
    scrutinee_enum: Option<&str>,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let (arm_ranges, newline_split) = split_match_arms(inner);

    // Pre-scan arms for any explicit `EnumName.Variant` so sibling `.Variant` arms can infer it.
    let mut sibling_enum: Option<String> = None;
    for &(s, e) in &arm_ranges {
        let arm = &inner[s..e];
        if let Some(arrow) = find_top_level_punct(arm, "=>") {
            let lhs = &arm[..arrow];
            if let Some(first) = next_sig(lhs, 0) {
                if lhs[first].kind == RawKind::Ident && decls.enums.contains_key(&lhs[first].text) {
                    if let Some(sep) = next_sig(lhs, first + 1) {
                        if lhs[sep].is_punct(".") || lhs[sep].is_punct("::") {
                            sibling_enum = Some(lhs[first].text.clone());
                            break;
                        }
                    }
                }
            }
        }
    }

    let mut preferred: Vec<&str> = Vec::new();
    if let Some(en) = scrutinee_enum {
        preferred.push(en);
    }
    if let Some(ref en) = sibling_enum {
        if !preferred.contains(&en.as_str()) {
            preferred.push(en.as_str());
        }
    }

    let mut out = String::new();
    let mut any_changed = newline_split;

    for (arm_idx, &(s, e)) in arm_ranges.iter().enumerate() {
        let arm = &inner[s..e];
        let has_trailing_comma = arm_idx + 1 < arm_ranges.len();

        // Trailing trivia after final comma
        if next_sig(arm, 0).is_none() {
            out.push_str(&render_tokens(arm));
            if has_trailing_comma {
                out.push(',');
            }
            continue;
        }

        let Some(arrow_idx) = find_top_level_punct(arm, "=>") else {
            let first = next_sig(arm, 0).unwrap_or(0);
            let (line, col) = token_pos_or_eof(arm, first);
            return Err(diag(
                "E-DESUGAR-MALFORMED-MATCH-ARM",
                "expected `=>` in match arm",
                line,
                col,
            ));
        };

        let pat_and_guard = &arm[..arrow_idx];
        let body_toks = &arm[arrow_idx + 1..];

        if next_sig(body_toks, 0).is_none() {
            let (line, col) = token_pos_or_eof(arm, arrow_idx);
            return Err(diag(
                "E-DESUGAR-MALFORMED-MATCH-ARM",
                "expected expression body after `=>` in match arm",
                line,
                col,
            ));
        }

        // Check optional `when <guard>`
        let (pat_slice, guard_slice, when_line) =
            if let Some(when_idx) = find_top_level_ident(pat_and_guard, "when") {
                let g = &pat_and_guard[when_idx + 1..];
                if next_sig(g, 0).is_none() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-GUARD",
                        "expected guard condition expression after `when` in match arm",
                        pat_and_guard[when_idx].line,
                        pat_and_guard[when_idx].col,
                    ));
                }
                (
                    &pat_and_guard[..when_idx],
                    Some(g),
                    pat_and_guard[when_idx].line,
                )
            } else {
                (pat_and_guard, None, 0)
            };

        // Parse one or more `|`-separated patterns
        let pat_ranges = split_top_level_by_punct(pat_slice, "|");
        let mut resolved_patterns: Vec<(String, String)> = Vec::new();
        let mut arm_had_dot_variant = false;

        for &(ps, pe) in &pat_ranges {
            let p_toks = &pat_slice[ps..pe];
            let Some(first) = next_sig(p_toks, 0) else {
                let (line, col) = token_pos_or_eof(pat_slice, ps);
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "empty pattern in match arm (check for stray `|`)",
                    line,
                    col,
                ));
            };

            if p_toks[first].is_punct(".") {
                let Some(v_idx) = next_sig(p_toks, first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        "expected variant identifier after `.` in match arm",
                        p_toks[first].line,
                        p_toks[first].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        format!(
                            "expected variant identifier after `.`, found `{}`",
                            p_toks[v_idx].text
                        ),
                        p_toks[v_idx].line,
                        p_toks[v_idx].col,
                    ));
                }
                if let Some(extra) = next_sig(p_toks, v_idx + 1) {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "unexpected token `{}` after `.{}` in match arm pattern",
                            p_toks[extra].text, p_toks[v_idx].text
                        ),
                        p_toks[extra].line,
                        p_toks[extra].col,
                    ));
                }
                let enum_name = decls.resolve_dot_variant(
                    &p_toks[v_idx].text,
                    &preferred,
                    p_toks[first].line,
                    p_toks[first].col,
                )?;
                arm_had_dot_variant = true;
                stats.dot_variants_resolved += 1;
                resolved_patterns.push((enum_name, p_toks[v_idx].text.clone()));
            } else if p_toks[first].kind == RawKind::Ident && !p_toks[first].is_keyword() {
                let Some(sep_idx) = next_sig(p_toks, first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected `.` between enum name `{}` and variant in match arm",
                            p_toks[first].text
                        ),
                        p_toks[first].line,
                        p_toks[first].col,
                    ));
                };
                if !p_toks[sep_idx].is_punct(".") && !p_toks[sep_idx].is_punct("::") {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected `.` between enum name `{}` and variant, found `{}`",
                            p_toks[first].text, p_toks[sep_idx].text
                        ),
                        p_toks[sep_idx].line,
                        p_toks[sep_idx].col,
                    ));
                }
                let Some(v_idx) = next_sig(p_toks, sep_idx + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        "expected variant identifier after `.` in match arm",
                        p_toks[sep_idx].line,
                        p_toks[sep_idx].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected variant identifier in match arm, found `{}`",
                            p_toks[v_idx].text
                        ),
                        p_toks[v_idx].line,
                        p_toks[v_idx].col,
                    ));
                }
                if let Some(extra) = next_sig(p_toks, v_idx + 1) {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "unexpected token `{}` in match arm pattern",
                            p_toks[extra].text
                        ),
                        p_toks[extra].line,
                        p_toks[extra].col,
                    ));
                }
                resolved_patterns.push((p_toks[first].text.clone(), p_toks[v_idx].text.clone()));
            } else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    format!(
                        "unexpected token `{}` in match arm pattern",
                        p_toks[first].text
                    ),
                    p_toks[first].line,
                    p_toks[first].col,
                ));
            }
        }

        // Recursively desugar any nested `match` inside the arm body
        let (desugared_body_str, body_changed) =
            desugar_matches_in_slice(body_toks, decls, scope, stats, guard_meta)?;

        let is_or_pat = resolved_patterns.len() > 1;
        let is_guarded = guard_slice.is_some();

        if !is_or_pat && !is_guarded && !arm_had_dot_variant && !body_changed {
            // Canonical arm: preserve byte-for-byte
            out.push_str(&render_tokens(arm));
            if has_trailing_comma {
                out.push(',');
            }
            continue;
        }

        any_changed = true;
        if is_or_pat {
            stats.or_patterns_expanded += 1;
        }

        // Preserve leading trivia before the first significant token of the arm,
        // and trailing trivia after the last significant token of the arm.
        let first_sig = next_sig(arm, 0).unwrap_or(0);
        let last_sig = prev_sig(arm, arm.len()).unwrap_or(arm.len().saturating_sub(1));
        let leading_trivia = render_tokens(&arm[..first_sig]);
        let trailing_trivia = render_tokens(&arm[last_sig + 1..]);
        let core_orig_newlines = count_token_newlines(&arm[first_sig..=last_sig]);

        let body_toks_for_render = if body_changed {
            lex_lossless(&desugared_body_str)?
        } else {
            body_toks.to_vec()
        };
        let body_primary_raw = render_tokens_trimmed(&body_toks_for_render);
        let body_flat_raw = render_tokens_single_line(&body_toks_for_render);

        let (body_primary, body_flat) = if let Some(guard) = guard_slice {
            stats.guarded_arms_noted += 1;
            let guard_trimmed = render_tokens_trimmed(guard);
            let guard_flat = render_tokens_single_line(guard);
            for (en, var) in &resolved_patterns {
                guard_meta.push(GuardedArmMeta {
                    enum_name: en.clone(),
                    variant: var.clone(),
                    guard_expr: guard_trimmed.clone(),
                    line: when_line,
                });
            }
            (
                format!("if {guard_trimmed} {{ {body_primary_raw} }} else {{ 0 }}"),
                format!("if {guard_flat} {{ {body_flat_raw} }} else {{ 0 }}"),
            )
        } else {
            (body_primary_raw, body_flat_raw)
        };

        let mut expanded = String::new();
        for (idx, (en, var)) in resolved_patterns.iter().enumerate() {
            if idx == 0 {
                expanded.push_str(&format!("{en}.{var} => {body_primary}"));
            } else {
                expanded.push_str(&format!(", {en}.{var} => {body_flat}"));
            }
        }
        let expanded = pad_newlines(expanded, core_orig_newlines);

        out.push_str(&leading_trivia);
        out.push_str(&expanded);
        out.push_str(&trailing_trivia);
        if has_trailing_comma {
            out.push(',');
        }
    }

    Ok((out, any_changed))
}

// ============================================================================
// Pass 2: Leading-Dot Enum Variant Inference in Expressions
// ============================================================================

fn desugar_dot_variants(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;

    // Track current function's return enum and local variable enum annotations
    let mut scope_stack: Vec<(usize, FnScope)> = Vec::new();
    let mut brace_depth: usize = 0;
    let mut pending_let_enum: Option<String> = None;

    while i < toks.len() {
        // Skip `module ...;` and `use ...;` declarations completely
        if brace_depth == 0 && (toks[i].is_ident("module") || toks[i].is_ident("use")) {
            while i < toks.len() {
                out.push_str(&toks[i].text);
                let is_semi = toks[i].is_punct(";");
                i += 1;
                if is_semi {
                    break;
                }
            }
            continue;
        }

        // Track entering a `fn` body scope
        if toks[i].is_ident("fn") {
            if let Some((body_lb, fn_scope)) = parse_fn_scope(toks, i, decls) {
                scope_stack.push((brace_depth + 1, fn_scope));
                out.push_str(&render_tokens(&toks[i..body_lb]));
                i = body_lb;
                continue;
            }
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            if let Some((depth, _)) = scope_stack.last() {
                if *depth == brace_depth {
                    scope_stack.pop();
                }
            }
            brace_depth = brace_depth.saturating_sub(1);
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_punct(";") {
            pending_let_enum = None;
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_ident("let") || toks[i].is_ident("var") || toks[i].is_ident("bind") {
            if let Some((_, cur_scope)) = scope_stack.last_mut() {
                pending_let_enum = record_local_let_var_binding(toks, i, decls, cur_scope);
            }
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_punct(".") {
            let is_leading_dot = match prev_sig(toks, i) {
                None => true,
                Some(p) => match toks[p].kind {
                    RawKind::Number | RawKind::StrLit => false,
                    RawKind::Punct => !toks[p].is_punct(")") && !toks[p].is_punct("}"),
                    RawKind::Ident => {
                        is_expr_prefix_keyword(&toks[p].text)
                            || matches!(toks[p].text.as_str(), "when" | "check" | "bind")
                    }
                    _ => true,
                },
            };

            if is_leading_dot {
                let Some(v_idx) = next_sig(toks, i + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        "expected variant identifier after leading `.`",
                        toks[i].line,
                        toks[i].col,
                    ));
                };
                if toks[v_idx].kind != RawKind::Ident || toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        format!(
                            "expected variant identifier after leading `.`, found `{}`",
                            toks[v_idx].text
                        ),
                        toks[v_idx].line,
                        toks[v_idx].col,
                    ));
                }

                let mut preferred: Vec<&str> = Vec::new();
                if let Some(ref le) = pending_let_enum {
                    preferred.push(le.as_str());
                }
                if let Some((_, cur_scope)) = scope_stack.last() {
                    if let Some(ref re) = cur_scope.ret_enum {
                        if !preferred.contains(&re.as_str()) {
                            preferred.push(re.as_str());
                        }
                    }
                }

                let enum_name = decls.resolve_dot_variant(
                    &toks[v_idx].text,
                    &preferred,
                    toks[i].line,
                    toks[i].col,
                )?;

                let orig_newlines = count_token_newlines(&toks[i..=v_idx]);
                let replacement = pad_newlines(
                    format!("{enum_name}.{}", toks[v_idx].text),
                    orig_newlines,
                );
                out.push_str(&replacement);
                stats.dot_variants_resolved += 1;
                changed = true;
                i = v_idx + 1;
                continue;
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

// ============================================================================
// Pass 3: Record Spread Functional Updates (`TypeName { ..base, field: val }`)
// ============================================================================

fn desugar_record_spreads(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        if toks[i].kind == RawKind::Ident && !toks[i].is_keyword() {
            // Ensure this isn't a declaration header like `design Name {` or `effect Name {`
            let preceded_by_decl_kw = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_ident("design")
                    || toks[p].is_ident("effect")
                    || toks[p].is_ident("fn")
                    || toks[p].is_ident("type")
                    || toks[p].is_ident("in")
                    || toks[p].is_ident("match")
                    || toks[p].is_ident("if")
                    || toks[p].is_ident("while")
                    || toks[p].is_ident("when")
                    || toks[p].is_ident("else")
                    || toks[p].is_ident("on")
                    || toks[p].is_ident("handle")
                    || toks[p].is_ident("spec")
                    || toks[p].is_punct("->")
            });

            if !preceded_by_decl_kw {
                if let Some(lb) = next_sig(toks, i + 1) {
                    if toks[lb].is_punct("{") {
                        let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                            // Only error if there is a `..` inside; otherwise leave for parser
                            if toks[lb + 1..].iter().any(|t| t.is_punct("..")) {
                                return Err(diag(
                                    "E-DESUGAR-MALFORMED-SPREAD",
                                    format!("unterminated record spread literal for `{}`", toks[i].text),
                                    toks[lb].line,
                                    toks[lb].col,
                                ));
                            }
                            out.push_str(&toks[i].text);
                            i += 1;
                            continue;
                        };

                        let inner = &toks[lb + 1..rb];
                        let has_top_level_spread = split_top_level_by_punct(inner, ",")
                            .iter()
                            .any(|&(is, ie)| {
                                next_sig(&inner[is..ie], 0)
                                    .is_some_and(|first| inner[is + first].is_punct(".."))
                            });

                        if has_top_level_spread {
                            let type_name = &toks[i].text;
                            let Some(declared_fields) = decls.records.get(type_name) else {
                                return Err(diag(
                                    "E-DESUGAR-UNKNOWN-RECORD-SPREAD",
                                    format!(
                                        "record spread on unknown record type `{type_name}` (no matching `type {type_name} = {{ ... }}` in file)"
                                    ),
                                    toks[i].line,
                                    toks[i].col,
                                ));
                            };

                            let items = split_top_level_by_punct(inner, ",");
                            let mut base_expr: Option<String> = None;
                            let mut explicit_fields: BTreeMap<String, String> = BTreeMap::new();
                            let mut extra_order: Vec<String> = Vec::new();

                            for &(is, ie) in &items {
                                let item = &inner[is..ie];
                                let Some(first) = next_sig(item, 0) else {
                                    continue;
                                };
                                if item[first].is_punct("..") {
                                    if base_expr.is_some() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "duplicate `..` spread in record literal for `{type_name}`"
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let rest = &item[first + 1..];
                                    if next_sig(rest, 0).is_none() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected base expression after `..` in record spread for `{type_name}`"
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let (base_desugared, _) =
                                        desugar_record_spreads(rest, decls, stats)?;
                                    base_expr = Some(base_desugared.trim().to_string());
                                } else {
                                    if item[first].kind != RawKind::Ident || item[first].is_keyword()
                                    {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected field name in record literal for `{type_name}`, found `{}`",
                                                item[first].text
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let Some(colon_idx) = next_sig(item, first + 1) else {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected `:` after field `{}` in record literal for `{type_name}`",
                                                item[first].text
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    };
                                    if !item[colon_idx].is_punct(":") {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected `:` after field `{}` in record literal for `{type_name}`, found `{}`",
                                                item[first].text, item[colon_idx].text
                                            ),
                                            item[colon_idx].line,
                                            item[colon_idx].col,
                                        ));
                                    }
                                    let val_slice = &item[colon_idx + 1..];
                                    if next_sig(val_slice, 0).is_none() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected value expression for field `{}` in record literal for `{type_name}`",
                                                item[first].text
                                            ),
                                            item[colon_idx].line,
                                            item[colon_idx].col,
                                        ));
                                    }
                                    let (val_desugared, _) =
                                        desugar_record_spreads(val_slice, decls, stats)?;
                                    let fname = item[first].text.clone();
                                    if !declared_fields.contains(&fname)
                                        && !extra_order.contains(&fname)
                                    {
                                        extra_order.push(fname.clone());
                                    }
                                    explicit_fields.insert(fname, val_desugared.trim().to_string());
                                }
                            }

                            let Some(base_str) = base_expr else {
                                return Err(diag(
                                    "E-DESUGAR-MALFORMED-SPREAD",
                                    format!("missing `..base` spread in record literal for `{type_name}`"),
                                    toks[lb].line,
                                    toks[lb].col,
                                ));
                            };

                            let base_access = if is_simple_field_base(&base_str) {
                                base_str
                            } else {
                                format!("({base_str})")
                            };

                            let mut rendered_fields = Vec::new();
                            for fname in declared_fields {
                                if let Some(val) = explicit_fields.get(fname) {
                                    rendered_fields.push(format!("{fname}: {val}"));
                                } else {
                                    rendered_fields.push(format!("{fname}: {base_access}.{fname}"));
                                }
                            }
                            for fname in &extra_order {
                                if let Some(val) = explicit_fields.get(fname) {
                                    rendered_fields.push(format!("{fname}: {val}"));
                                }
                            }

                            let orig_newlines = count_token_newlines(&toks[i..=rb]);
                            let replacement = pad_newlines(
                                format!("{type_name} {{ {} }}", rendered_fields.join(", ")),
                                orig_newlines,
                            );
                            out.push_str(&replacement);
                            stats.record_spreads_expanded += 1;
                            changed = true;
                            i = rb + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn is_simple_field_base(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

// ============================================================================
// Pass 4: Pipe Operator (`|>`) & Inline Pipe Closures (`|> |x| expr`)
// ============================================================================

fn desugar_pipes(toks: &[RawTok], stats: &mut DesugarStats) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_punct("|>")) {
        return Ok((render_tokens(toks), false));
    }

    let mut out_toks: Vec<RawTok> = Vec::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        // Recurse inside `(...)`
        if toks[i].is_punct("(") {
            if let Some(rp) = find_matching_delim(toks, i, "(", ")") {
                let (inner_str, inner_changed) = desugar_pipes(&toks[i + 1..rp], stats)?;
                if inner_changed {
                    changed = true;
                    out_toks.push(toks[i].clone());
                    out_toks.extend(lex_lossless(&inner_str)?);
                    out_toks.push(toks[rp].clone());
                } else {
                    out_toks.extend_from_slice(&toks[i..=rp]);
                }
                i = rp + 1;
                continue;
            }
        }

        // Recurse inside `{...}`
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching_delim(toks, i, "{", "}") {
                let (inner_str, inner_changed) = desugar_pipes(&toks[i + 1..rb], stats)?;
                if inner_changed {
                    changed = true;
                    out_toks.push(toks[i].clone());
                    out_toks.extend(lex_lossless(&inner_str)?);
                    out_toks.push(toks[rb].clone());
                } else {
                    out_toks.extend_from_slice(&toks[i..=rb]);
                }
                i = rb + 1;
                continue;
            }
        }

        if toks[i].is_punct("|>") {
            let pipe_line = toks[i].line;
            let pipe_col = toks[i].col;

            let Some(lhs_start) = find_pipe_lhs_start(&out_toks) else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            let lhs_toks = out_toks.split_off(lhs_start);
            let lhs_str = render_tokens_trimmed(&lhs_toks);
            if lhs_str.is_empty() {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            }

            let Some(rhs_first) = next_sig(toks, i + 1) else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected function name or inline closure `|x| expr` after `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            if toks[rhs_first].is_punct("|") {
                // Inline pipe closure: `lhs |> |x| expr` -> `{ let x = lhs; expr }`
                let Some(param_idx) = next_sig(toks, rhs_first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        "expected parameter identifier after `|` in inline pipe closure",
                        toks[rhs_first].line,
                        toks[rhs_first].col,
                    ));
                };
                if toks[param_idx].kind != RawKind::Ident || toks[param_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected parameter identifier in inline pipe closure, found `{}`",
                            toks[param_idx].text
                        ),
                        toks[param_idx].line,
                        toks[param_idx].col,
                    ));
                }
                let Some(close_pipe) = next_sig(toks, param_idx + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected closing `|` after closure parameter `{}`",
                            toks[param_idx].text
                        ),
                        toks[param_idx].line,
                        toks[param_idx].col,
                    ));
                };
                if !toks[close_pipe].is_punct("|") {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected closing `|` after closure parameter `{}`, found `{}`",
                            toks[param_idx].text, toks[close_pipe].text
                        ),
                        toks[close_pipe].line,
                        toks[close_pipe].col,
                    ));
                }

                // Scan closure body until terminator at depth 0
                let body_start = close_pipe + 1;
                let body_end = scan_closure_body_end(toks, body_start);
                let body_slice = &toks[body_start..body_end];
                if next_sig(body_slice, 0).is_none() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected expression body after `|{}|` in inline pipe closure",
                            toks[param_idx].text
                        ),
                        toks[close_pipe].line,
                        toks[close_pipe].col,
                    ));
                }

                let (body_desugared, _) = desugar_pipes(body_slice, stats)?;
                let body_trimmed = body_desugared.trim();
                let orig_newlines =
                    count_token_newlines(&lhs_toks) + count_token_newlines(&toks[i..body_end]);
                let replacement = pad_newlines(
                    format!(
                        "{{ let {} = {}; {} }}",
                        toks[param_idx].text, lhs_str, body_trimmed
                    ),
                    orig_newlines,
                );
                out_toks.extend(lex_lossless(&replacement)?);
                stats.closures_inlined += 1;
                changed = true;
                i = body_end;
                continue;
            } else if toks[rhs_first].kind == RawKind::Ident && !toks[rhs_first].is_keyword() {
                // Pipe to function call: `lhs |> func`, `lhs |> func(a, b)`,
                // `lhs |> func<T1, ...>`, or `lhs |> func<T1, ...>(a, b)`.
                let func_name = &toks[rhs_first].text;
                let (callee_head, after_head) = if let Some(lt) = next_sig(toks, rhs_first + 1) {
                    if toks[lt].is_punct("<") {
                        if let Some((type_args, gt)) = parse_explicit_type_args(toks, lt) {
                            (format!("{func_name}<{}>", type_args.join(", ")), gt + 1)
                        } else {
                            (func_name.clone(), rhs_first + 1)
                        }
                    } else {
                        (func_name.clone(), rhs_first + 1)
                    }
                } else {
                    (func_name.clone(), rhs_first + 1)
                };

                let (replacement_core, rhs_end) = if let Some(lp) = next_sig(toks, after_head) {
                    if toks[lp].is_punct("(") {
                        let Some(rp) = find_matching_delim(toks, lp, "(", ")") else {
                            return Err(diag(
                                "E-DESUGAR-MALFORMED-PIPE",
                                format!("unterminated `(` in piped call `{callee_head}(...)`"),
                                toks[lp].line,
                                toks[lp].col,
                            ));
                        };
                        let (args_desugared, _) = desugar_pipes(&toks[lp + 1..rp], stats)?;
                        let args_trimmed = args_desugared.trim();
                        let call_str = if args_trimmed.is_empty() {
                            format!("{callee_head}({lhs_str})")
                        } else {
                            format!("{callee_head}({lhs_str}, {args_trimmed})")
                        };
                        (call_str, rp + 1)
                    } else {
                        (format!("{callee_head}({lhs_str})"), after_head)
                    }
                } else {
                    (format!("{callee_head}({lhs_str})"), after_head)
                };

                let orig_newlines =
                    count_token_newlines(&lhs_toks) + count_token_newlines(&toks[i..rhs_end]);
                let replacement = pad_newlines(replacement_core, orig_newlines);
                out_toks.extend(lex_lossless(&replacement)?);
                stats.pipes_rewritten += 1;
                changed = true;
                i = rhs_end;
                continue;
            } else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    format!(
                        "expected function name or inline closure `|x| expr` after `|>`, found `{}`",
                        toks[rhs_first].text
                    ),
                    toks[rhs_first].line,
                    toks[rhs_first].col,
                ));
            }
        }

        out_toks.push(toks[i].clone());
        i += 1;
    }

    Ok((render_tokens(&out_toks), changed))
}

fn scan_closure_body_end(toks: &[RawTok], start: usize) -> usize {
    let mut idx = start;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    while idx < toks.len() {
        let t = &toks[idx];
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            if paren == 0 {
                break;
            }
            paren -= 1;
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            if brace == 0 {
                break;
            }
            brace -= 1;
        } else if paren == 0
            && brace == 0
            && (t.is_punct(";") || t.is_punct(",") || t.is_punct("=>") || t.is_punct("|>"))
        {
            break;
        }
        idx += 1;
    }
    // Trim trailing trivia from the closure body slice so whitespace/newlines stay outside.
    match prev_sig(toks, idx) {
        Some(last_sig) if last_sig >= start => last_sig + 1,
        _ => start,
    }
}

/// Walk backwards over `out_toks` to find the start index of the left-hand expression of `|>`.
fn find_pipe_lhs_start(out_toks: &[RawTok]) -> Option<usize> {
    let mut pos = prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;
    let mut expect_operand = true;

    loop {
        if expect_operand {
            if out_toks[pos].is_punct(")") {
                let open = find_matching_delim_rev(out_toks, pos, "(", ")")?;
                pos = open;
                lhs_start = Some(pos);
                // If preceded by a non-keyword ident (optionally with `<T1, ...>`), it's a call
                if let Some(p) = prev_sig(out_toks, pos) {
                    if out_toks[p].is_punct(">") {
                        if let Some(lt) = find_matching_delim_rev(out_toks, p, "<", ">") {
                            if let Some(fn_p) = prev_sig(out_toks, lt) {
                                if out_toks[fn_p].kind == RawKind::Ident
                                    && !out_toks[fn_p].is_keyword()
                                {
                                    pos = fn_p;
                                    lhs_start = Some(pos);
                                }
                            }
                        }
                    } else if out_toks[p].kind == RawKind::Ident && !out_toks[p].is_keyword() {
                        pos = p;
                        lhs_start = Some(pos);
                    }
                }
                expect_operand = false;
            } else if out_toks[pos].is_punct("}") {
                let open = find_matching_delim_rev(out_toks, pos, "{", "}")?;
                pos = open;
                lhs_start = Some(pos);
                // Handle `if ... { ... } else { ... }`, `match scrut { ... }`, or `Record { ... }`
                if let Some(p) = prev_sig(out_toks, pos) {
                    if out_toks[p].is_ident("else") {
                        if let Some(if_start) = walk_back_if_chain(out_toks, p) {
                            pos = if_start;
                            lhs_start = Some(pos);
                        }
                    } else if out_toks[p].kind == RawKind::Ident && !out_toks[p].is_keyword() {
                        pos = p;
                        lhs_start = Some(pos);
                        if let Some(m) = prev_sig(out_toks, pos) {
                            if out_toks[m].is_ident("match") {
                                pos = m;
                                lhs_start = Some(pos);
                            }
                        }
                    }
                }
                expect_operand = false;
            } else if matches!(
                out_toks[pos].kind,
                RawKind::Number | RawKind::StrLit
            ) || (out_toks[pos].kind == RawKind::Ident
                && !is_expr_prefix_keyword(&out_toks[pos].text))
            {
                lhs_start = Some(pos);
                expect_operand = false;
            } else {
                // Boundary reached (e.g., unary `-` already recorded in `lhs_start`)
                break;
            }
        } else {
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[p].is_punct(".") || out_toks[p].is_punct("::") {
                pos = p;
                lhs_start = Some(pos);
                let Some(before_dot) = prev_sig(out_toks, pos) else {
                    break;
                };
                pos = before_dot;
                expect_operand = true;
            } else if out_toks[p].kind == RawKind::Punct && is_binary_op_punct(&out_toks[p].text) {
                pos = p;
                // Unary `-` can stand at the start of an expression even if no operand precedes it
                if out_toks[p].is_punct("-") {
                    lhs_start = Some(pos);
                }
                let Some(before_op) = prev_sig(out_toks, pos) else {
                    break;
                };
                pos = before_op;
                expect_operand = true;
            } else if out_toks[p].is_ident("perform") {
                pos = p;
                lhs_start = Some(pos);
            } else {
                break;
            }
        }
    }

    lhs_start
}

fn walk_back_if_chain(toks: &[RawTok], mut else_idx: usize) -> Option<usize> {
    loop {
        let then_rb = prev_sig(toks, else_idx)?;
        if !toks[then_rb].is_punct("}") {
            return None;
        }
        let then_lb = find_matching_delim_rev(toks, then_rb, "{", "}")?;
        // Walk backwards across condition tokens until `if` at depth 0
        let mut cursor = then_lb;
        let mut paren: usize = 0;
        let mut brace: usize = 0;
        let mut found_if = None;
        while cursor > 0 {
            cursor -= 1;
            let t = &toks[cursor];
            if t.is_punct(")") {
                paren += 1;
            } else if t.is_punct("(") {
                paren = paren.saturating_sub(1);
            } else if t.is_punct("}") {
                brace += 1;
            } else if t.is_punct("{") {
                brace = brace.saturating_sub(1);
            } else if paren == 0 && brace == 0 && t.is_ident("if") {
                found_if = Some(cursor);
                break;
            }
        }
        let if_idx = found_if?;
        if let Some(prev) = prev_sig(toks, if_idx) {
            if toks[prev].is_ident("else") {
                else_idx = prev;
                continue;
            }
        }
        return Some(if_idx);
    }
}

// ============================================================================
// Pass 5: N-ary Conservation (`spec conserves f1 + f2 + f3 [+ ...];`) in `design`
// ============================================================================

/// Deterministic symbolic linear form `constant + sum(coeff_i * var_i)` using
/// checked `i128` arithmetic and `BTreeMap` ordering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct LinearForm {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl LinearForm {
    fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    fn is_zero(&self) -> bool {
        self.constant == 0 && self.coeffs.is_empty()
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let constant = self.constant.checked_add(other.constant)?;
        let mut coeffs = self.coeffs.clone();
        for (k, &v) in &other.coeffs {
            let next = coeffs.get(k).copied().unwrap_or(0).checked_add(v)?;
            if next == 0 {
                coeffs.remove(k);
            } else {
                coeffs.insert(k.clone(), next);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_neg(&self) -> Option<Self> {
        let constant = self.constant.checked_neg()?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let neg = v.checked_neg()?;
            if neg != 0 {
                coeffs.insert(k.clone(), neg);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    fn checked_scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            return Some(Self::default());
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let scaled = v.checked_mul(factor)?;
            if scaled != 0 {
                coeffs.insert(k.clone(), scaled);
            }
        }
        Some(Self { coeffs, constant })
    }
}

fn parse_numeric_lit_i128(raw: &str) -> Option<i128> {
    if raw.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        let cleaned: String = raw.chars().filter(|&c| c != '_').collect();
        return cleaned.parse::<i128>().ok();
    }
    if raw.contains('.') || raw.ends_with('d') {
        return crate::decimal_units_lowering::parse_decimal_literal(raw)
            .ok()
            .map(|(m, _)| m);
    }
    crate::decimal_units_lowering::parse_duration_literal(raw).ok()
}

struct LinearExprParser<'a> {
    toks: &'a [RawTok],
    pos: usize,
    state_env: &'a BTreeMap<String, LinearForm>,
}

impl<'a> LinearExprParser<'a> {
    fn new(toks: &'a [RawTok], state_env: &'a BTreeMap<String, LinearForm>) -> Self {
        Self {
            toks,
            pos: 0,
            state_env,
        }
    }

    fn skip_trivia(&mut self) {
        while self.pos < self.toks.len() && self.toks[self.pos].is_trivia() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<&'a RawTok> {
        self.skip_trivia();
        self.toks.get(self.pos)
    }

    fn parse_full(&mut self) -> Option<LinearForm> {
        let form = self.parse_add_sub()?;
        if self.peek().is_some() {
            return None;
        }
        Some(form)
    }

    fn parse_add_sub(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("+") || tok.is_punct("+?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_add(&rhs)?;
            } else if tok.is_punct("-") || tok.is_punct("-?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_sub(&rhs)?;
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("*") || tok.is_punct("*?") {
                self.pos += 1;
                let rhs = self.parse_unary()?;
                lhs = if lhs.coeffs.is_empty() {
                    rhs.checked_scale(lhs.constant)?
                } else if rhs.coeffs.is_empty() {
                    lhs.checked_scale(rhs.constant)?
                } else {
                    return None;
                };
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("-") {
            self.pos += 1;
            return self.parse_unary()?.checked_neg();
        }
        if tok.is_punct("+") {
            self.pos += 1;
            return self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("(") {
            self.pos += 1;
            let inner = self.parse_add_sub()?;
            let close = self.peek()?;
            if !close.is_punct(")") {
                return None;
            }
            self.pos += 1;
            return Some(inner);
        }
        if tok.kind == RawKind::Number {
            let val = parse_numeric_lit_i128(&tok.text)?;
            self.pos += 1;
            return Some(LinearForm::constant(val));
        }
        if tok.kind == RawKind::Ident && !tok.is_keyword() {
            let name = tok.text.clone();
            self.pos += 1;
            if let Some(bound) = self.state_env.get(&name) {
                return Some(bound.clone());
            }
            return Some(LinearForm::var(name));
        }
        None
    }
}

struct NaryConservesItem {
    start_idx: usize,
    end_idx_incl: usize,
    fields: Vec<String>,
    sum_field: String,
    sink_field: String,
    line: usize,
    col: usize,
}

fn desugar_nary_conserves(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_ident("design"))
        || !toks.iter().any(|t| t.is_ident("conserves"))
    {
        return Ok((render_tokens(toks), false));
    }

    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if brace_depth == 0 && toks[i].is_ident("design") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    if let Some(lb) = next_sig(toks, name_idx + 1) {
                        if toks[lb].is_punct("{") {
                            if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                let design_name = &toks[name_idx].text;
                                let (rewritten_inner, design_changed) =
                                    desugar_design_nary_conserves(
                                        design_name,
                                        &toks[lb + 1..rb],
                                        stats,
                                    )?;
                                if design_changed {
                                    out.push_str(&render_tokens(&toks[i..=lb]));
                                    out.push_str(&rewritten_inner);
                                    out.push_str(&toks[rb].text);
                                    changed = true;
                                } else {
                                    out.push_str(&render_tokens(&toks[i..=rb]));
                                }
                                i = rb + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn desugar_design_nary_conserves(
    design_name: &str,
    inner: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut state_inits: BTreeMap<String, i128> = BTreeMap::new();
    let mut nary_items: Vec<NaryConservesItem> = Vec::new();
    let mut transition_bodies: Vec<(usize, usize)> = Vec::new();

    let mut k: usize = 0;
    while let Some(idx) = next_sig(inner, k) {
        if inner[idx].is_ident("state") {
            // `state <name>: <Type> = [-]<lit>;`
            let mut next_k = idx + 1;
            if let Some(name_idx) = next_sig(inner, idx + 1) {
                if inner[name_idx].kind == RawKind::Ident && !inner[name_idx].is_keyword() {
                    let field_name = inner[name_idx].text.clone();
                    // Scan to `=` and `;` at depth 0
                    let mut scan = name_idx + 1;
                    let mut eq_idx: Option<usize> = None;
                    let mut semi_idx: Option<usize> = None;
                    let mut angle_depth: usize = 0;
                    while scan < inner.len() {
                        if inner[scan].is_punct("<") {
                            angle_depth += 1;
                        } else if inner[scan].is_punct(">") {
                            angle_depth = angle_depth.saturating_sub(1);
                        } else if angle_depth == 0 && inner[scan].is_punct("=") && eq_idx.is_none()
                        {
                            eq_idx = Some(scan);
                        } else if angle_depth == 0 && inner[scan].is_punct(";") {
                            semi_idx = Some(scan);
                            break;
                        }
                        scan += 1;
                    }
                    if let (Some(eq), Some(semi)) = (eq_idx, semi_idx) {
                        if let Some(mut val_idx) = next_sig(inner, eq + 1) {
                            let mut neg = false;
                            if val_idx < semi && inner[val_idx].is_punct("-") {
                                neg = true;
                                if let Some(after_neg) = next_sig(inner, val_idx + 1) {
                                    val_idx = after_neg;
                                }
                            }
                            if val_idx < semi && inner[val_idx].kind == RawKind::Number {
                                if let Some(v) = parse_numeric_lit_i128(&inner[val_idx].text) {
                                    let init = if neg { v.checked_neg().unwrap_or(0) } else { v };
                                    state_inits.insert(field_name, init);
                                }
                            }
                        }
                        next_k = semi + 1;
                    }
                }
            }
            k = next_k;
            continue;
        }

        if inner[idx].is_ident("on") {
            if let Some((body_lb, body_rb)) = scan_design_on_body(inner, idx) {
                transition_bodies.push((body_lb, body_rb));
                k = body_rb + 1;
                continue;
            }
            k = idx + 1;
            continue;
        }

        if inner[idx].is_ident("spec") {
            let spec_line = inner[idx].line;
            let spec_col = inner[idx].col;
            if let Some(kind_idx) = next_sig(inner, idx + 1) {
                if inner[kind_idx].is_ident("conserves") {
                    if let Some(first_idx) = next_sig(inner, kind_idx + 1) {
                        if inner[first_idx].kind == RawKind::Ident && !inner[first_idx].is_keyword()
                        {
                            let mut fields = vec![inner[first_idx].text.clone()];
                            let mut cursor = first_idx;
                            let mut semi_idx: Option<usize> = None;
                            loop {
                                let Some(sep_idx) = next_sig(inner, cursor + 1) else {
                                    break;
                                };
                                if inner[sep_idx].is_punct("+") || inner[sep_idx].is_punct(",") {
                                    let Some(next_field_idx) = next_sig(inner, sep_idx + 1) else {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-CONSERVES",
                                            format!(
                                                "expected state identifier after `{}` in `spec conserves` inside `design {design_name}`",
                                                inner[sep_idx].text
                                            ),
                                            inner[sep_idx].line,
                                            inner[sep_idx].col,
                                        ));
                                    };
                                    if inner[next_field_idx].kind != RawKind::Ident
                                        || inner[next_field_idx].is_keyword()
                                    {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-CONSERVES",
                                            format!(
                                                "expected state identifier in `spec conserves` inside `design {design_name}`, found `{}`",
                                                inner[next_field_idx].text
                                            ),
                                            inner[next_field_idx].line,
                                            inner[next_field_idx].col,
                                        ));
                                    }
                                    fields.push(inner[next_field_idx].text.clone());
                                    cursor = next_field_idx;
                                    continue;
                                }
                                if inner[sep_idx].is_punct(";") {
                                    semi_idx = Some(sep_idx);
                                    break;
                                }
                                if fields.len() >= 3 {
                                    return Err(diag(
                                        "E-DESUGAR-MALFORMED-CONSERVES",
                                        format!(
                                            "expected `+` or `;` in N-ary `spec conserves` inside `design {design_name}`, found `{}`",
                                            inner[sep_idx].text
                                        ),
                                        inner[sep_idx].line,
                                        inner[sep_idx].col,
                                    ));
                                }
                                break;
                            }

                            if let Some(semi) = semi_idx {
                                // Only desugar N-ary conservation (`k >= 3`); leave 1- and 2-term untouched.
                                if fields.len() >= 3 {
                                    let ordinal = nary_items.len();
                                    let (sum_field, sink_field) = if ordinal == 0 {
                                        (
                                            "__conserved_sum".to_string(),
                                            "__conserved_sink".to_string(),
                                        )
                                    } else {
                                        (
                                            format!("__conserved_sum_{ordinal}"),
                                            format!("__conserved_sink_{ordinal}"),
                                        )
                                    };
                                    nary_items.push(NaryConservesItem {
                                        start_idx: idx,
                                        end_idx_incl: semi,
                                        fields,
                                        sum_field,
                                        sink_field,
                                        line: spec_line,
                                        col: spec_col,
                                    });
                                }
                                k = semi + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            // Skip past `spec must ...;` or any other spec item to its terminating `;`
            let mut scan = idx + 1;
            let mut paren: usize = 0;
            let mut brace: usize = 0;
            while scan < inner.len() {
                if inner[scan].is_punct("(") {
                    paren += 1;
                } else if inner[scan].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if inner[scan].is_punct("{") {
                    brace += 1;
                } else if inner[scan].is_punct("}") {
                    brace = brace.saturating_sub(1);
                } else if paren == 0 && brace == 0 && inner[scan].is_punct(";") {
                    scan += 1;
                    break;
                }
                scan += 1;
            }
            k = scan;
            continue;
        }

        // Skip balanced blocks or advance past unexpected token
        if inner[idx].is_punct("{") {
            if let Some(rb) = find_matching_delim(inner, idx, "{", "}") {
                k = rb + 1;
                continue;
            }
        }
        k = idx + 1;
    }

    if nary_items.is_empty() {
        return Ok((render_tokens(inner), false));
    }

    // Validate all conserved fields exist and build spec replacements
    let mut replacements: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for item in &nary_items {
        let mut init_sum: i128 = 0;
        let mut non_neg_musts: Vec<String> = Vec::new();
        let mut seen_must: BTreeSet<String> = BTreeSet::new();

        for field in &item.fields {
            let Some(&init_val) = state_inits.get(field) else {
                return Err(diag(
                    "E-DESUGAR-UNKNOWN-CONSERVED-STATE",
                    format!(
                        "design `{design_name}` `spec conserves` references undeclared state variable `{field}`"
                    ),
                    item.line,
                    item.col,
                ));
            };
            let Some(next_sum) = init_sum.checked_add(init_val) else {
                return Err(diag(
                    "E-DESUGAR-OVERFLOW-CONSERVES",
                    format!(
                        "initial conserved sum overflow in `design {design_name}` `spec conserves {}`",
                        item.fields.join(" + ")
                    ),
                    item.line,
                    item.col,
                ));
            };
            init_sum = next_sum;
            if init_val >= 0 && seen_must.insert(field.clone()) {
                non_neg_musts.push(format!("spec must {field} >= 0;"));
            }
        }

        let mut replacement_core = format!(
            "state {}: Int = {}; state {}: Int = 0; spec conserves {} + {};",
            item.sum_field, init_sum, item.sink_field, item.sum_field, item.sink_field
        );
        for must_clause in &non_neg_musts {
            replacement_core.push(' ');
            replacement_core.push_str(must_clause);
        }

        let orig_newlines = count_token_newlines(&inner[item.start_idx..=item.end_idx_incl]);
        let replacement = pad_newlines(replacement_core, orig_newlines);
        replacements.insert(item.start_idx, (item.end_idx_incl, replacement));
    }

    // Evaluate each `on` transition symbolically against each N-ary conservation pool.
    // Balanced transitions leave `__conserved_sum` and `__conserved_sink` untouched;
    // any leaking/unbalanced transition updates `__conserved_sum` so Wall 2 GFC1 rejects it.
    let mut injections_before: BTreeMap<usize, String> = BTreeMap::new();
    for &(body_lb, body_rb) in &transition_bodies {
        let (post_env, tainted_fields) =
            evaluate_transition_states(&inner[body_lb + 1..body_rb], &state_inits);

        for item in &nary_items {
            let any_tainted = item.fields.iter().any(|f| tainted_fields.contains(f));
            let net_delta: Option<LinearForm> = if any_tainted {
                None
            } else {
                let mut post_sum = LinearForm::default();
                let mut pre_sum = LinearForm::default();
                let mut ok = true;
                for f in &item.fields {
                    let f_post = post_env
                        .get(f)
                        .cloned()
                        .unwrap_or_else(|| LinearForm::var(f.clone()));
                    let Some(next_post) = post_sum.checked_add(&f_post) else {
                        ok = false;
                        break;
                    };
                    let Some(next_pre) = pre_sum.checked_add(&LinearForm::var(f.clone())) else {
                        ok = false;
                        break;
                    };
                    post_sum = next_post;
                    pre_sum = next_pre;
                }
                if ok {
                    post_sum.checked_sub(&pre_sum)
                } else {
                    None
                }
            };

            let is_balanced = net_delta.as_ref().is_some_and(LinearForm::is_zero);
            if !is_balanced {
                let leak_stmt = match net_delta {
                    Some(d) if d.coeffs.is_empty() && d.constant > 0 => {
                        format!(
                            " {} = {} +? {}; ",
                            item.sum_field, item.sum_field, d.constant
                        )
                    }
                    Some(d) if d.coeffs.is_empty() && d.constant < 0 => {
                        if let Some(pos) = d.constant.checked_neg() {
                            format!(" {} = {} -? {}; ", item.sum_field, item.sum_field, pos)
                        } else {
                            format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                        }
                    }
                    _ => {
                        format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                    }
                };
                injections_before
                    .entry(body_rb)
                    .or_default()
                    .push_str(&leak_stmt);
            }
        }
    }

    // Reconstruct the `design` body preserving all untouched tokens and line numbers.
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < inner.len() {
        if let Some((end_incl, repl)) = replacements.get(&idx) {
            out.push_str(repl);
            idx = end_incl + 1;
            continue;
        }
        if let Some(inj) = injections_before.get(&idx) {
            out.push_str(inj);
        }
        out.push_str(&inner[idx].text);
        idx += 1;
    }

    stats.nary_conserves_desugared += nary_items.len();
    Ok((out, true))
}

/// Locates the `{ ... }` update body of an `on Cmd[(params)] [when guard] { updates }`
/// transition inside a `design` block, correctly skipping `{ ... }` blocks inside
/// `when if ... { ... } else { ... }` guards.
fn scan_design_on_body(inner: &[RawTok], on_idx: usize) -> Option<(usize, usize)> {
    let cmd_idx = next_sig(inner, on_idx + 1)?;
    if inner[cmd_idx].kind != RawKind::Ident || inner[cmd_idx].is_keyword() {
        return None;
    }
    let mut cursor = next_sig(inner, cmd_idx + 1)?;
    if inner[cursor].is_punct("(") {
        let rp = find_matching_delim(inner, cursor, "(", ")")?;
        cursor = next_sig(inner, rp + 1)?;
    }
    if inner[cursor].is_punct("{") {
        let rb = find_matching_delim(inner, cursor, "{", "}")?;
        return Some((cursor, rb));
    }
    if inner[cursor].is_ident("when") {
        let mut pos = cursor + 1;
        while pos < inner.len() {
            if inner[pos].is_punct("(") {
                let rp = find_matching_delim(inner, pos, "(", ")")?;
                pos = rp + 1;
            } else if inner[pos].is_punct("{") {
                let rb = find_matching_delim(inner, pos, "{", "}")?;
                match next_sig(inner, rb + 1) {
                    None => return Some((pos, rb)),
                    Some(next)
                        if inner[next].is_ident("on")
                            || inner[next].is_ident("spec")
                            || inner[next].is_ident("state") =>
                    {
                        return Some((pos, rb));
                    }
                    _ => {
                        pos = rb + 1;
                    }
                }
            } else {
                pos += 1;
            }
        }
    }
    None
}


fn evaluate_transition_states(
    body: &[RawTok],
    state_inits: &BTreeMap<String, i128>,
) -> (BTreeMap<String, LinearForm>, BTreeSet<String>) {
    let mut current_val: BTreeMap<String, LinearForm> = BTreeMap::new();
    for field in state_inits.keys() {
        current_val.insert(field.clone(), LinearForm::var(field.clone()));
    }
    let mut tainted: BTreeSet<String> = BTreeSet::new();

    for stmt in split_top_level_semis(body) {
        let Some(target_idx) = next_sig(stmt, 0) else {
            continue;
        };
        if stmt[target_idx].kind != RawKind::Ident || stmt[target_idx].is_keyword() {
            continue;
        }
        let Some(eq_idx) = next_sig(stmt, target_idx + 1) else {
            continue;
        };
        if !stmt[eq_idx].is_punct("=") {
            continue;
        }
        let target = stmt[target_idx].text.clone();
        let rhs_slice = &stmt[eq_idx + 1..];
        let mut parser = LinearExprParser::new(rhs_slice, &current_val);
        if let Some(form) = parser.parse_full() {
            current_val.insert(target, form);
        } else {
            tainted.insert(target);
        }
    }

    (current_val, tainted)
}

// ============================================================================
// Pass 0.6: Top-Level `handle` Declarations & Standalone Top-Level `spec`
// ============================================================================

struct ParsedHandleFn {
    is_pub: bool,
    mangled_name: String,
    lp_idx: usize,
    body_lb: usize,
    body_rb: usize,
}

struct ParsedHandleBlock {
    decl_end_incl: usize,
    fns: Vec<ParsedHandleFn>,
}

fn mangle_handle_fn_name(effect_name: &str, op_name: &str) -> String {
    let eff_snake: String = effect_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let op_snake: String = op_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("_handle_{eff_snake}_{op_snake}")
}

fn rewrite_performs_in_slice(
    toks: &[RawTok],
    handled_ops: &BTreeMap<(String, String), String>,
) -> String {
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < toks.len() {
        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }
    out
}

fn try_match_handled_perform(
    toks: &[RawTok],
    idx: usize,
    handled_ops: &BTreeMap<(String, String), String>,
) -> Option<(String, usize)> {
    if handled_ops.is_empty() {
        return None;
    }

    // Form 1: `perform EffectName.op` or `perform EffectName::op`
    if toks[idx].is_ident("perform") {
        let eff_idx = next_sig(toks, idx + 1)?;
        if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
            return None;
        }
        let sep_idx = next_sig(toks, eff_idx + 1)?;
        if !toks[sep_idx].is_punct(".") && !toks[sep_idx].is_punct("::") {
            return None;
        }
        let op_idx = next_sig(toks, sep_idx + 1)?;
        if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
            return None;
        }
        let mangled = handled_ops.get(&(toks[eff_idx].text.clone(), toks[op_idx].text.clone()))?;
        let has_parens = next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
        let mut repl = if has_parens {
            mangled.clone()
        } else {
            format!("{mangled}()")
        };
        let nl = count_token_newlines(&toks[idx..=op_idx]);
        if nl > 0 {
            repl = pad_newlines(repl, nl);
        }
        return Some((repl, op_idx + 1));
    }

    // Form 2: `EffectName::op`
    if toks[idx].kind == RawKind::Ident && !toks[idx].is_keyword() {
        let sep_idx = next_sig(toks, idx + 1)?;
        if toks[sep_idx].is_punct("::") {
            let op_idx = next_sig(toks, sep_idx + 1)?;
            if toks[op_idx].kind == RawKind::Ident && !toks[op_idx].is_keyword() {
                if let Some(mangled) =
                    handled_ops.get(&(toks[idx].text.clone(), toks[op_idx].text.clone()))
                {
                    let has_parens =
                        next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
                    let mut repl = if has_parens {
                        mangled.clone()
                    } else {
                        format!("{mangled}()")
                    };
                    let nl = count_token_newlines(&toks[idx..=op_idx]);
                    if nl > 0 {
                        repl = pad_newlines(repl, nl);
                    }
                    return Some((repl, op_idx + 1));
                }
            }
        }
    }

    None
}

fn find_stmt_semi_at_depth0(toks: &[RawTok], start: usize) -> Option<usize> {
    let mut brace: usize = 0;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;
    for (idx, t) in toks.iter().enumerate().skip(start) {
        if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("[") {
            bracket += 1;
        } else if t.is_punct("]") {
            bracket = bracket.saturating_sub(1);
        } else if brace == 0 && paren == 0 && bracket == 0 && t.is_punct(";") {
            return Some(idx);
        }
    }
    None
}

fn desugar_top_level_handles_and_specs(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut handled_ops: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut handle_blocks_by_start: BTreeMap<usize, ParsedHandleBlock> = BTreeMap::new();
    let mut top_spec_spans_by_start: BTreeMap<usize, usize> = BTreeMap::new();

    // Step A: Scan top-level `handle EffectName { fn op(...) { ... } }` and standalone `spec` items
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            // Check for `[pub] handle EffectName { ... } [;]`
            let (handle_start, handle_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_h) = next_sig(toks, i + 1) {
                    if toks[next_h].is_ident("handle") {
                        (i, Some(next_h))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("handle") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(handle_idx) = handle_idx_opt {
                let Some(eff_idx) = next_sig(toks, handle_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, handle_idx);
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        "expected effect name after `handle`",
                        line,
                        col,
                    ));
                };
                if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!(
                            "expected effect name after `handle`, found `{}`",
                            toks[eff_idx].text
                        ),
                        toks[eff_idx].line,
                        toks[eff_idx].col,
                    ));
                }
                let effect_name = toks[eff_idx].text.clone();
                let Some(lb) = next_sig(toks, eff_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, eff_idx);
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!("expected `{{` after `handle {effect_name}`"),
                        line,
                        col,
                    ));
                };
                if !toks[lb].is_punct("{") {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!(
                            "expected `{{` after `handle {effect_name}`, found `{}`",
                            toks[lb].text
                        ),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                }
                let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!("unterminated `handle {effect_name}` block"),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                };
                let decl_end_incl = match next_sig(toks, rb + 1) {
                    Some(semi) if toks[semi].is_punct(";") => semi,
                    _ => rb,
                };

                let mut fns = Vec::new();
                let mut inner = lb + 1;
                while let Some(pos) = next_sig(toks, inner) {
                    if pos >= rb {
                        break;
                    }
                    let (is_fn_pub, fn_idx) = if toks[pos].is_ident("pub") {
                        match next_sig(toks, pos + 1) {
                            Some(n) if n < rb && toks[n].is_ident("fn") => (true, n),
                            _ => {
                                return Err(diag(
                                    "E-DESUGAR-HANDLE-SYNTAX",
                                    format!("expected `fn` after `pub` inside `handle {effect_name}`"),
                                    toks[pos].line,
                                    toks[pos].col,
                                ));
                            }
                        }
                    } else if toks[pos].is_ident("fn") {
                        (false, pos)
                    } else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!(
                                "unexpected token `{}` inside `handle {effect_name}` block; expected `fn`",
                                toks[pos].text
                            ),
                            toks[pos].line,
                            toks[pos].col,
                        ));
                    };

                    let Some(op_idx) = next_sig(toks, fn_idx + 1).filter(|&n| n < rb) else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected operation name after `fn` inside `handle {effect_name}`"),
                            toks[fn_idx].line,
                            toks[fn_idx].col,
                        ));
                    };
                    if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!(
                                "expected operation name inside `handle {effect_name}`, found `{}`",
                                toks[op_idx].text
                            ),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    let op_name = toks[op_idx].text.clone();

                    let Some(lp_idx) = next_sig(toks, op_idx + 1).filter(|&n| n < rb && toks[n].is_punct("("))
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected `(` after `fn {op_name}` in `handle {effect_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    };
                    let Some(rp_idx) = find_matching_delim(toks, lp_idx, "(", ")").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("unterminated parameter list for `fn {op_name}` in `handle {effect_name}`"),
                            toks[lp_idx].line,
                            toks[lp_idx].col,
                        ));
                    };

                    let mut scan = rp_idx + 1;
                    let mut body_lb = None;
                    while scan < rb {
                        if toks[scan].is_punct("{") {
                            body_lb = Some(scan);
                            break;
                        }
                        if toks[scan].is_punct(";") {
                            break;
                        }
                        scan += 1;
                    }
                    let Some(body_lb) = body_lb else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected `{{` body for `fn {op_name}` in `handle {effect_name}`"),
                            toks[rp_idx].line,
                            toks[rp_idx].col,
                        ));
                    };
                    let Some(body_rb) =
                        find_matching_delim(toks, body_lb, "{", "}").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("unterminated body for `fn {op_name}` in `handle {effect_name}`"),
                            toks[body_lb].line,
                            toks[body_lb].col,
                        ));
                    };

                    let mangled_name = mangle_handle_fn_name(&effect_name, &op_name);
                    let key = (effect_name.clone(), op_name.clone());
                    if handled_ops.contains_key(&key) {
                        return Err(diag(
                            "E-EFF-DUPLICATE-HANDLER",
                            format!("duplicate handler for `{effect_name}.{op_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    handled_ops.insert(key, mangled_name.clone());
                    fns.push(ParsedHandleFn {
                        is_pub: is_fn_pub,
                        mangled_name,
                        lp_idx,
                        body_lb,
                        body_rb,
                    });
                    inner = body_rb + 1;
                }

                handle_blocks_by_start.insert(
                    handle_start,
                    ParsedHandleBlock { decl_end_incl, fns },
                );
                stats.top_level_handles_desugared += 1;
                i = decl_end_incl + 1;
                continue;
            }

            // Check for top-level standalone `spec must <expr>;`, `spec forbid <expr>;`,
            // or `spec Name { ... }` (leaving top-level `spec conserves ...;` and all
            // `design`-scoped `spec` blocks 100% untouched).
            let (spec_start, spec_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_s) = next_sig(toks, i + 1) {
                    if toks[next_s].is_ident("spec") {
                        (i, Some(next_s))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("spec") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(spec_idx) = spec_idx_opt {
                if let Some(after_spec) = next_sig(toks, spec_idx + 1) {
                    if toks[after_spec].is_ident("must") || toks[after_spec].is_ident("forbid") {
                        if let Some(semi_idx) = find_stmt_semi_at_depth0(toks, after_spec + 1) {
                            top_spec_spans_by_start.insert(spec_start, semi_idx);
                            stats.top_level_specs_normalized += 1;
                            i = semi_idx + 1;
                            continue;
                        }
                    } else if toks[after_spec].kind == RawKind::Ident
                        && !toks[after_spec].is_keyword()
                    {
                        if let Some(lb) = next_sig(toks, after_spec + 1) {
                            if toks[lb].is_punct("{") {
                                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                    let end_incl = match next_sig(toks, rb + 1) {
                                        Some(semi) if toks[semi].is_punct(";") => semi,
                                        _ => rb,
                                    };
                                    top_spec_spans_by_start.insert(spec_start, end_incl);
                                    stats.top_level_specs_normalized += 1;
                                    i = end_incl + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if handle_blocks_by_start.is_empty() && top_spec_spans_by_start.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Emit canonical helper functions for `handle` blocks, normalize standalone
    // top-level `spec` declarations, and rewrite handled `perform` sites into direct calls.
    let mut out = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;
    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(hblock) = handle_blocks_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=hblock.decl_end_incl]);
                let mut emitted = Vec::with_capacity(hblock.fns.len());
                for hf in &hblock.fns {
                    let vis = if hf.is_pub { "pub " } else { "" };
                    let sig = render_tokens(&toks[hf.lp_idx..=hf.body_lb]);
                    let body = rewrite_performs_in_slice(
                        &toks[hf.body_lb + 1..hf.body_rb],
                        &handled_ops,
                    );
                    emitted.push(format!("{vis}fn {}{sig}{body}}}", hf.mangled_name));
                }
                out.push_str(&pad_newlines(emitted.join("\n"), orig_newlines));
                idx = hblock.decl_end_incl + 1;
                continue;
            }

            if let Some(&spec_end_incl) = top_spec_spans_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=spec_end_incl]);
                let summary = render_tokens_single_line(&toks[idx..=spec_end_incl])
                    .replace("/*", "/ *")
                    .replace("*/", "* /");
                out.push_str(&pad_newlines(format!("/* {summary} */"), orig_newlines));
                idx = spec_end_incl + 1;
                continue;
            }
        }

        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, &handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }

    Ok((out, true))
}



// ============================================================================
// Pass 0.7: Gift P-1 22-Keyword Surface Constructs -> Canonical Gift v1.0
// ============================================================================

fn is_p1_top_level_boundary(toks: &[RawTok], idx_opt: Option<usize>) -> bool {
    match idx_opt {
        None => true,
        Some(idx) => {
            let tok = &toks[idx];
            tok.kind == RawKind::Ident
                && matches!(
                    tok.text.as_str(),
                    "pub"
                        | "type"
                        | "fn"
                        | "port"
                        | "effect"
                        | "design"
                        | "spec"
                        | "handle"
                        | "module"
                        | "use"
                        | "unit"
                        | "decide"
                        | "bind"
                        | "always"
                        | "keep"
                        | "never"
                )
        }
    }
}

fn find_matching_angle_end(toks: &[RawTok], lt_idx: usize) -> Option<usize> {
    if lt_idx >= toks.len() || !toks[lt_idx].is_punct("<") {
        return None;
    }
    let mut depth: usize = 0;
    let mut cur = lt_idx;
    while cur < toks.len() {
        if toks[cur].is_punct("<") {
            depth += 1;
        } else if toks[cur].is_punct(">") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(cur);
            }
        }
        cur += 1;
    }
    None
}

fn to_snake_case_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (idx, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn capitalize_first_ident(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(name.len());
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

fn unwrap_p1_outcome_type(toks: &[RawTok], unwrap_outcome: bool) -> String {
    if !unwrap_outcome {
        return render_tokens_trimmed(toks);
    }
    let Some(first) = next_sig(toks, 0) else {
        return String::new();
    };
    if toks[first].is_ident("Outcome") {
        if let Some(lt) = next_sig(toks, first + 1) {
            if toks[lt].is_punct("<") {
                if let Some(gt) = find_matching_angle_end(toks, lt) {
                    let inner = &toks[lt + 1..gt];
                    // Split first type argument before top-level comma
                    let mut angle: usize = 0;
                    let mut paren: usize = 0;
                    let mut bracket: usize = 0;
                    let mut comma_pos = inner.len();
                    for (idx, t) in inner.iter().enumerate() {
                        if t.is_punct("<") {
                            angle += 1;
                        } else if t.is_punct(">") {
                            angle = angle.saturating_sub(1);
                        } else if t.is_punct("(") {
                            paren += 1;
                        } else if t.is_punct(")") {
                            paren = paren.saturating_sub(1);
                        } else if t.is_punct("[") {
                            bracket += 1;
                        } else if t.is_punct("]") {
                            bracket = bracket.saturating_sub(1);
                        } else if angle == 0
                            && paren == 0
                            && bracket == 0
                            && t.is_punct(",")
                        {
                            comma_pos = idx;
                            break;
                        }
                    }
                    let ok_ty = unwrap_p1_outcome_type(&inner[..comma_pos], unwrap_outcome);
                    let trimmed = ok_ty.trim();
                    if trimmed.is_empty() || trimmed == "()" || trimmed == "Unit" {
                        return "Int".to_string();
                    }
                    return trimmed.to_string();
                }
            }
        }
    }
    render_tokens_trimmed(toks)
}

/// Returns `true` when `toks[q_idx]` is the `?` half of a checked arithmetic
/// operator (`/?`, `%?`, or defensive `+?`/`-?`/`*?`) split by `lex_lossless`.
fn is_checked_op_question(toks: &[RawTok], q_idx: usize) -> bool {
    q_idx > 0
        && toks[q_idx].is_punct("?")
        && toks[q_idx - 1].kind == RawKind::Punct
        && matches!(toks[q_idx - 1].text.as_str(), "/" | "%" | "+" | "-" | "*")
}

/// Returns `true` when `toks[q_idx]` is a Gift P-1 postfix `?` try operator
/// (excluding checked operators `/?`, `%?`, `+?`, `-?`, `*?` and forbidden `?.`).
fn is_p1_postfix_try_question(toks: &[RawTok], q_idx: usize) -> bool {
    toks[q_idx].is_punct("?")
        && !is_checked_op_question(toks, q_idx)
        && !(q_idx + 1 < toks.len() && toks[q_idx + 1].is_punct("."))
}

fn is_p1_continuation_prev(tok: &RawTok) -> bool {
    if tok.kind != RawKind::Punct {
        return false;
    }
    matches!(
        tok.text.as_str(),
        "=" | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "+?"
            | "-?"
            | "*?"
            | "/?"
            | "%?"
            | "=="
            | "!="
            | "<"
            | "<="
            | ">"
            | ">="
            | "&"
            | "|"
            | "|>"
            | ","
            | "."
            | "("
            | "["
            | "{"
            | ":"
            | "->"
            | "=>"
    )
}

fn is_p1_continuation_next(tok: &RawTok) -> bool {
    if tok.is_ident("else") {
        return true;
    }
    if tok.kind != RawKind::Punct {
        return false;
    }
    matches!(
        tok.text.as_str(),
        "." | "|>"
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "+?"
            | "-?"
            | "*?"
            | "/?"
            | "%?"
            | "=="
            | "!="
            | "<"
            | "<="
            | ">"
            | ">="
            | "&"
            | "|"
    )
}

/// Scans from `start` to the end of a P-1 expression (exclusive index), stopping at `;`
/// or a newline at delimiter depth 0 when neither side is a line-continuation token.
/// Returns `(expr_end_excl, consumed_semi_opt)`.
fn scan_p1_expr_end(toks: &[RawTok], start: usize) -> (usize, Option<usize>) {
    let mut i = start;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut bracket: usize = 0;
    let mut last_sig: Option<usize> = None;

    while i < toks.len() {
        let tok = &toks[i];
        if tok.is_punct("(") {
            paren += 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }
        if tok.is_punct(")") {
            if paren == 0 {
                return (i, None);
            }
            paren -= 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }
        if tok.is_punct("{") {
            brace += 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }
        if tok.is_punct("}") {
            if brace == 0 {
                return (i, None);
            }
            brace -= 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }
        if tok.is_punct("[") {
            bracket += 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }
        if tok.is_punct("]") {
            if bracket == 0 {
                return (i, None);
            }
            bracket -= 1;
            last_sig = Some(i);
            i += 1;
            continue;
        }

        if paren == 0 && brace == 0 && bracket == 0 {
            if tok.is_punct(";") {
                return (i, Some(i));
            }
            if tok.kind == RawKind::Whitespace && tok.text.contains('\n') {
                if let Some(prev_idx) = last_sig {
                    if !is_p1_continuation_prev(&toks[prev_idx])
                        && !is_checked_op_question(toks, prev_idx)
                    {
                        match next_sig(toks, i + 1) {
                            None => return (i, None),
                            Some(nxt) => {
                                if !is_p1_continuation_next(&toks[nxt]) {
                                    return (i, None);
                                }
                            }
                        }
                    }
                }
            }
        }

        if !tok.is_trivia() {
            last_sig = Some(i);
        }
        i += 1;
    }

    (toks.len(), None)
}

fn is_p1_when_conditional(toks: &[RawTok], when_idx: usize) -> bool {
    let mut i = when_idx + 1;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("(") {
            paren += 1;
        } else if toks[i].is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if toks[i].is_punct("[") {
            bracket += 1;
        } else if toks[i].is_punct("]") {
            bracket = bracket.saturating_sub(1);
        } else if paren == 0 && bracket == 0 {
            if toks[i].is_punct("{") {
                return true;
            }
            if toks[i].is_punct("=>")
                || toks[i].is_punct(",")
                || toks[i].is_punct(";")
                || toks[i].is_punct("}")
            {
                return false;
            }
        }
        i += 1;
    }
    false
}

fn is_compound_assign_at(toks: &[RawTok], ident_idx: usize) -> Option<(&'static str, usize)> {
    let op_idx = next_sig(toks, ident_idx + 1)?;
    if op_idx + 1 >= toks.len() {
        return None;
    }
    if toks[op_idx].is_punct("+") && toks[op_idx + 1].is_punct("=") {
        return Some(("+?", op_idx + 2));
    }
    if toks[op_idx].is_punct("-") && toks[op_idx + 1].is_punct("=") {
        return Some(("-?", op_idx + 2));
    }
    None
}

fn is_plain_assign_at(toks: &[RawTok], ident_idx: usize) -> Option<usize> {
    let eq_idx = next_sig(toks, ident_idx + 1)?;
    if toks[eq_idx].is_punct("=") {
        return Some(eq_idx + 1);
    }
    None
}

fn collect_p1_mutated_vars(body_toks: &[RawTok]) -> BTreeSet<String> {
    let mut mutated = BTreeSet::new();
    let mut i: usize = 0;
    while i < body_toks.len() {
        if body_toks[i].kind == RawKind::Ident && !body_toks[i].is_keyword() {
            if is_compound_assign_at(body_toks, i).is_some() {
                mutated.insert(body_toks[i].text.clone());
            } else if is_plain_assign_at(body_toks, i).is_some() {
                let prev_is_decl = match prev_sig(body_toks, i) {
                    Some(p) => {
                        body_toks[p].is_ident("bind")
                            || body_toks[p].is_ident("let")
                            || body_toks[p].is_ident("var")
                            || body_toks[p].is_punct(":")
                            || body_toks[p].is_punct(".")
                    }
                    None => false,
                };
                if !prev_is_decl {
                    mutated.insert(body_toks[i].text.clone());
                }
            }
        }
        i += 1;
    }
    mutated
}

fn slice_has_p1_body_markers(
    toks: &[RawTok],
    p1_record_names: &BTreeSet<String>,
    unwrap_outcome: bool,
) -> bool {
    for i in 0..toks.len() {
        if toks[i].is_ident("bind") || toks[i].is_ident("within") {
            return true;
        }
        if toks[i].is_ident("when") && is_p1_when_conditional(toks, i) {
            return true;
        }
        if toks[i].kind == RawKind::Ident
            && !toks[i].is_keyword()
            && is_compound_assign_at(toks, i).is_some()
        {
            return true;
        }
        if unwrap_outcome && toks[i].is_ident("Ok") {
            if let Some(lp) = next_sig(toks, i + 1) {
                if toks[lp].is_punct("(") {
                    return true;
                }
            }
        }
        if is_p1_postfix_try_question(toks, i) {
            return true;
        }
        if toks[i].kind == RawKind::Ident && p1_record_names.contains(&toks[i].text) {
            if let Some(lp) = next_sig(toks, i + 1) {
                if toks[lp].is_punct("(") {
                    return true;
                }
            }
        }
    }
    false
}

fn looks_like_named_record_args(inner: &[RawTok]) -> bool {
    let Some(first) = next_sig(inner, 0) else {
        return false;
    };
    if inner[first].kind != RawKind::Ident || inner[first].is_keyword() {
        return false;
    }
    match next_sig(inner, first + 1) {
        Some(colon) => inner[colon].is_punct(":"),
        None => false,
    }
}

fn rewrite_p1_expr_slice(
    toks: &[RawTok],
    mutated_vars: &BTreeSet<String>,
    p1_record_names: &BTreeSet<String>,
    unwrap_outcome: bool,
) -> String {
    let mut out = String::new();
    let mut i: usize = 0;

    while i < toks.len() {
        // Unwrap `within <dur> { body }` -> rewritten `body`
        if toks[i].is_ident("within") {
            let mut scan = i + 1;
            let mut lb_opt = None;
            while scan < toks.len() {
                if toks[scan].is_punct("{") {
                    lb_opt = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(lb) = lb_opt {
                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                    let orig_nl = count_token_newlines(&toks[i..=rb]);
                    let inner = rewrite_p1_block_inner(
                        &toks[lb + 1..rb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    );
                    out.push_str(&pad_newlines(inner.trim().to_string(), orig_nl));
                    i = rb + 1;
                    continue;
                }
            }
        }

        // Rewrite `when cond { ... }` -> `if cond { ... }`
        if toks[i].is_ident("when") && is_p1_when_conditional(toks, i) {
            out.push_str("if");
            i += 1;
            continue;
        }

        // Rewrite `Ok(expr)` -> `expr` (or `0` for `Ok(())`) when `Outcome` is built-in P-1
        if unwrap_outcome && toks[i].is_ident("Ok") {
            if let Some(lp) = next_sig(toks, i + 1) {
                if toks[lp].is_punct("(") {
                    if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                        let inner = rewrite_p1_expr_slice(
                            &toks[lp + 1..rp],
                            mutated_vars,
                            p1_record_names,
                            unwrap_outcome,
                        );
                        let trimmed = inner.trim();
                        if trimmed.is_empty() || trimmed == "()" {
                            out.push('0');
                        } else {
                            out.push_str(trimmed);
                        }
                        i = rp + 1;
                        continue;
                    }
                }
            }
        }

        // Strip postfix `?` try operator while preserving checked `/?`, `%?` and forbidden `?.`
        if is_p1_postfix_try_question(toks, i) {
            i += 1;
            continue;
        }

        // Rewrite P-1 record constructor `RecName(f: v, ...)` -> `RecName { f: v, ... }`
        if toks[i].kind == RawKind::Ident && p1_record_names.contains(&toks[i].text) {
            if let Some(lp) = next_sig(toks, i + 1) {
                if toks[lp].is_punct("(") {
                    if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                        if looks_like_named_record_args(&toks[lp + 1..rp]) {
                            out.push_str(&toks[i].text);
                            out.push_str(" {");
                            let inner = rewrite_p1_expr_slice(
                                &toks[lp + 1..rp],
                                mutated_vars,
                                p1_record_names,
                                unwrap_outcome,
                            );
                            out.push_str(&inner);
                            out.push('}');
                            i = rp + 1;
                            continue;
                        }
                    }
                }
            }
        }

        // Preserve `match` blocks untouched (Pass 1 handles match arm splitting & dot variants),
        // only rewriting the scrutinee before `{`.
        if toks[i].is_ident("match") {
            let mut cursor = i + 1;
            let mut paren: usize = 0;
            let mut lb_opt = None;
            while cursor < toks.len() {
                if toks[cursor].is_punct("(") {
                    paren += 1;
                } else if toks[cursor].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if paren == 0 && toks[cursor].is_punct("{") {
                    lb_opt = Some(cursor);
                    break;
                }
                cursor += 1;
            }
            if let Some(lb) = lb_opt {
                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                    out.push_str(&toks[i].text);
                    out.push_str(&rewrite_p1_expr_slice(
                        &toks[i + 1..lb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    ));
                    out.push_str(&render_tokens(&toks[lb..=rb]));
                    i = rb + 1;
                    continue;
                }
            }
        }

        // Recursively rewrite `{ ... }` blocks inside expressions (e.g., `if`/`else` branches)
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching_delim(toks, i, "{", "}") {
                let prev_is_rec_name = match prev_sig(toks, i) {
                    Some(p) => {
                        toks[p].kind == RawKind::Ident
                            && toks[p]
                                .text
                                .chars()
                                .next()
                                .is_some_and(|c| c.is_ascii_uppercase())
                    }
                    None => false,
                };
                out.push('{');
                if prev_is_rec_name {
                    out.push_str(&rewrite_p1_expr_slice(
                        &toks[i + 1..rb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    ));
                } else {
                    out.push_str(&rewrite_p1_block_inner(
                        &toks[i + 1..rb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    ));
                }
                out.push('}');
                i = rb + 1;
                continue;
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    out
}

fn rewrite_p1_block_inner(
    toks: &[RawTok],
    mutated_vars: &BTreeSet<String>,
    p1_record_names: &BTreeSet<String>,
    unwrap_outcome: bool,
) -> String {
    let mut out = String::new();
    let mut i: usize = 0;

    while i < toks.len() {
        let Some(stmt_start) = next_sig(toks, i) else {
            out.push_str(&render_tokens(&toks[i..]));
            break;
        };
        out.push_str(&render_tokens(&toks[i..stmt_start]));

        // 1. `bind` / `let` / `var` binding statement
        if toks[stmt_start].is_ident("bind")
            || toks[stmt_start].is_ident("let")
            || toks[stmt_start].is_ident("var")
        {
            let kw_out = if toks[stmt_start].is_ident("bind") {
                match next_sig(toks, stmt_start + 1) {
                    Some(name_idx) if mutated_vars.contains(&toks[name_idx].text) => "var",
                    _ => "let",
                }
            } else {
                toks[stmt_start].text.as_str()
            };
            out.push_str(kw_out);

            // Find `=` at depth 0
            let mut eq_opt = None;
            let mut scan = stmt_start + 1;
            let mut angle: usize = 0;
            while scan < toks.len() {
                if toks[scan].is_punct("<") {
                    angle += 1;
                } else if toks[scan].is_punct(">") {
                    angle = angle.saturating_sub(1);
                } else if angle == 0 && toks[scan].is_punct("=") {
                    eq_opt = Some(scan);
                    break;
                } else if toks[scan].is_punct(";") {
                    break;
                }
                scan += 1;
            }

            if let Some(eq_idx) = eq_opt {
                out.push_str(&render_tokens(&toks[stmt_start + 1..=eq_idx]));
                let (expr_end, semi_opt) = scan_p1_expr_end(toks, eq_idx + 1);
                let rhs = rewrite_p1_expr_slice(
                    &toks[eq_idx + 1..expr_end],
                    mutated_vars,
                    p1_record_names,
                    unwrap_outcome,
                );
                out.push_str(&rhs);
                out.push(';');
                i = match semi_opt {
                    Some(semi_idx) => semi_idx + 1,
                    None => expr_end,
                };
                continue;
            }
        }

        // 2. `for <var> in <start>..<end> { <body> }`
        if toks[stmt_start].is_ident("for") {
            let mut scan = stmt_start + 1;
            let mut paren: usize = 0;
            let mut lb_opt = None;
            while scan < toks.len() {
                if toks[scan].is_punct("(") {
                    paren += 1;
                } else if toks[scan].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if paren == 0 && toks[scan].is_punct("{") {
                    lb_opt = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(lb) = lb_opt {
                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                    out.push_str(&rewrite_p1_expr_slice(
                        &toks[stmt_start..lb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    ));
                    out.push('{');
                    out.push_str(&rewrite_p1_block_inner(
                        &toks[lb + 1..rb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    ));
                    out.push('}');
                    i = rb + 1;
                    continue;
                }
            }
        }

        // 3. `within <dur> { <body> }` unwrapped directly in block position
        if toks[stmt_start].is_ident("within") {
            let mut scan = stmt_start + 1;
            let mut lb_opt = None;
            while scan < toks.len() {
                if toks[scan].is_punct("{") {
                    lb_opt = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(lb) = lb_opt {
                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                    let orig_nl = count_token_newlines(&toks[stmt_start..=rb]);
                    let inner = rewrite_p1_block_inner(
                        &toks[lb + 1..rb],
                        mutated_vars,
                        p1_record_names,
                        unwrap_outcome,
                    );
                    out.push_str(&pad_newlines(inner.trim().to_string(), orig_nl));
                    i = rb + 1;
                    continue;
                }
            }
        }

        // 4. `return <expr>`
        if toks[stmt_start].is_ident("return") {
            let (expr_end, semi_opt) = scan_p1_expr_end(toks, stmt_start + 1);
            out.push_str("return");
            out.push_str(&rewrite_p1_expr_slice(
                &toks[stmt_start + 1..expr_end],
                mutated_vars,
                p1_record_names,
                unwrap_outcome,
            ));
            out.push(';');
            i = match semi_opt {
                Some(semi_idx) => semi_idx + 1,
                None => expr_end,
            };
            continue;
        }

        // 5. Compound assignment (`x += rhs`, `x -= rhs`) or plain assignment (`x = rhs`)
        if toks[stmt_start].kind == RawKind::Ident && !toks[stmt_start].is_keyword() {
            if let Some((op_str, rhs_start)) = is_compound_assign_at(toks, stmt_start) {
                let (expr_end, semi_opt) = scan_p1_expr_end(toks, rhs_start);
                let rhs = rewrite_p1_expr_slice(
                    &toks[rhs_start..expr_end],
                    mutated_vars,
                    p1_record_names,
                    unwrap_outcome,
                );
                let var_name = &toks[stmt_start].text;
                let rhs_trimmed = rhs.trim();
                let single_atom = next_sig(&toks[rhs_start..expr_end], 0)
                    .and_then(|first| next_sig(&toks[rhs_start..expr_end], first + 1))
                    .is_none();
                if single_atom {
                    out.push_str(&format!("{var_name} = {var_name} {op_str} {rhs_trimmed};"));
                } else {
                    out.push_str(&format!("{var_name} = {var_name} {op_str} ({rhs_trimmed});"));
                }
                i = match semi_opt {
                    Some(semi_idx) => semi_idx + 1,
                    None => expr_end,
                };
                continue;
            }
            if let Some(rhs_start) = is_plain_assign_at(toks, stmt_start) {
                let (expr_end, semi_opt) = scan_p1_expr_end(toks, rhs_start);
                let rhs = rewrite_p1_expr_slice(
                    &toks[rhs_start..expr_end],
                    mutated_vars,
                    p1_record_names,
                    unwrap_outcome,
                );
                let var_name = &toks[stmt_start].text;
                out.push_str(&format!("{var_name} = {};", rhs.trim()));
                i = match semi_opt {
                    Some(semi_idx) => semi_idx + 1,
                    None => expr_end,
                };
                continue;
            }
        }

        // 6. General expression statement or tail expression
        let (expr_end, semi_opt) = scan_p1_expr_end(toks, stmt_start);
        let expr_str = rewrite_p1_expr_slice(
            &toks[stmt_start..expr_end],
            mutated_vars,
            p1_record_names,
            unwrap_outcome,
        );
        out.push_str(&expr_str);
        let next_pos = match semi_opt {
            Some(semi_idx) => semi_idx + 1,
            None => expr_end,
        };
        if semi_opt.is_some() || next_sig(toks, next_pos).is_some() {
            out.push(';');
        }
        i = next_pos;
    }

    out
}

fn split_p1_top_level_and_clauses(toks: &[RawTok]) -> Vec<String> {
    let mut clauses = Vec::new();
    let mut start: usize = 0;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut bracket: usize = 0;
    let mut i: usize = 0;

    while i < toks.len() {
        if toks[i].is_punct("(") {
            paren += 1;
        } else if toks[i].is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if toks[i].is_punct("{") {
            brace += 1;
        } else if toks[i].is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if toks[i].is_punct("[") {
            bracket += 1;
        } else if toks[i].is_punct("]") {
            bracket = bracket.saturating_sub(1);
        } else if paren == 0
            && brace == 0
            && bracket == 0
            && i + 1 < toks.len()
            && toks[i].is_punct("&")
            && toks[i + 1].is_punct("&")
        {
            let part = render_tokens_trimmed(&toks[start..i]);
            if !part.is_empty() {
                clauses.push(part);
            }
            start = i + 2;
            i += 2;
            continue;
        }
        i += 1;
    }

    let tail = render_tokens_trimmed(&toks[start..]);
    if !tail.is_empty() {
        clauses.push(tail);
    }
    clauses
}

fn extract_p1_keep_conserved_vars(toks: &[RawTok], state_names: &BTreeSet<String>) -> Vec<String> {
    let mut eq_pos = toks.len();
    let mut paren: usize = 0;
    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if paren == 0 && t.is_punct("==") {
            eq_pos = idx;
            break;
        }
    }
    let mut vars = Vec::new();
    for t in &toks[..eq_pos] {
        if t.kind == RawKind::Ident && state_names.contains(&t.text) && !vars.contains(&t.text) {
            vars.push(t.text.clone());
        }
    }
    vars
}

struct P1EntityMethod {
    name: String,
    params_text: String,
    guards: Vec<String>,
    updates: Vec<String>,
}

fn parse_p1_entity_method_body(body_toks: &[RawTok]) -> (Vec<String>, Vec<String>) {
    let mut guards = Vec::new();
    let mut updates = Vec::new();
    let mut i: usize = 0;

    while let Some(stmt_start) = next_sig(body_toks, i) {
        // `check <cond> else <err_expr_or_block>`
        if body_toks[stmt_start].is_ident("check") {
            let mut else_opt = None;
            let mut scan = stmt_start + 1;
            let mut paren: usize = 0;
            let mut brace: usize = 0;
            while scan < body_toks.len() {
                if body_toks[scan].is_punct("(") {
                    paren += 1;
                } else if body_toks[scan].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if body_toks[scan].is_punct("{") {
                    brace += 1;
                } else if body_toks[scan].is_punct("}") {
                    brace = brace.saturating_sub(1);
                } else if paren == 0 && brace == 0 && body_toks[scan].is_ident("else") {
                    else_opt = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(else_idx) = else_opt {
                let cond = render_tokens_trimmed(&body_toks[stmt_start + 1..else_idx]);
                if !cond.is_empty() {
                    guards.push(cond);
                }
                if let Some(after_else) = next_sig(body_toks, else_idx + 1) {
                    if body_toks[after_else].is_punct("{") {
                        if let Some(rb) = find_matching_delim(body_toks, after_else, "{", "}") {
                            i = rb + 1;
                            continue;
                        }
                    }
                    let (end_idx, semi_opt) = scan_p1_expr_end(body_toks, after_else);
                    i = match semi_opt {
                        Some(semi_idx) => semi_idx + 1,
                        None => end_idx,
                    };
                    continue;
                }
                break;
            }
        }

        // `field -= rhs` / `field += rhs` / `field = rhs`
        if body_toks[stmt_start].kind == RawKind::Ident && !body_toks[stmt_start].is_keyword() {
            if let Some((op_str, rhs_start)) = is_compound_assign_at(body_toks, stmt_start) {
                let (expr_end, semi_opt) = scan_p1_expr_end(body_toks, rhs_start);
                let rhs = render_tokens_trimmed(&body_toks[rhs_start..expr_end]);
                let var_name = &body_toks[stmt_start].text;
                updates.push(format!("{var_name} = {var_name} {op_str} {rhs};"));
                i = match semi_opt {
                    Some(semi_idx) => semi_idx + 1,
                    None => expr_end,
                };
                continue;
            }
            if let Some(rhs_start) = is_plain_assign_at(body_toks, stmt_start) {
                let (expr_end, semi_opt) = scan_p1_expr_end(body_toks, rhs_start);
                let rhs = render_tokens_trimmed(&body_toks[rhs_start..expr_end]);
                let var_name = &body_toks[stmt_start].text;
                updates.push(format!("{var_name} = {rhs};"));
                i = match semi_opt {
                    Some(semi_idx) => semi_idx + 1,
                    None => expr_end,
                };
                continue;
            }
        }

        // Skip trailing `Ok(())` or other non-state expressions
        let (expr_end, semi_opt) = scan_p1_expr_end(body_toks, stmt_start);
        let next_pos = match semi_opt {
            Some(semi_idx) => semi_idx + 1,
            None => expr_end,
        };
        if next_pos <= stmt_start {
            i = stmt_start + 1;
        } else {
            i = next_pos;
        }
    }

    (guards, updates)
}

fn lower_p1_brace_type_decl(
    vis: &str,
    type_name: &str,
    body_toks: &[RawTok],
    orig_newlines: usize,
) -> String {
    let mut state_fields: Vec<(String, String, Option<String>)> = Vec::new();
    let mut state_names: BTreeSet<String> = BTreeSet::new();
    let mut always_clauses: Vec<String> = Vec::new();
    let mut keep_conserves: Vec<Vec<String>> = Vec::new();
    let mut never_exprs: Vec<String> = Vec::new();
    let mut methods: Vec<P1EntityMethod> = Vec::new();

    let mut i: usize = 0;
    while let Some(pos) = next_sig(body_toks, i) {
        if body_toks[pos].is_punct(",") || body_toks[pos].is_punct(";") {
            i = pos + 1;
            continue;
        }

        if body_toks[pos].is_ident("always") {
            let (end_idx, semi_opt) = scan_p1_expr_end(body_toks, pos + 1);
            let clauses = split_p1_top_level_and_clauses(&body_toks[pos + 1..end_idx]);
            always_clauses.extend(clauses);
            i = match semi_opt {
                Some(s) => s + 1,
                None => end_idx,
            };
            continue;
        }

        if body_toks[pos].is_ident("keep") {
            let (end_idx, semi_opt) = scan_p1_expr_end(body_toks, pos + 1);
            let vars = extract_p1_keep_conserved_vars(&body_toks[pos + 1..end_idx], &state_names);
            if !vars.is_empty() {
                keep_conserves.push(vars);
            }
            i = match semi_opt {
                Some(s) => s + 1,
                None => end_idx,
            };
            continue;
        }

        if body_toks[pos].is_ident("never") {
            let (end_idx, semi_opt) = scan_p1_expr_end(body_toks, pos + 1);
            let expr_str = render_tokens_trimmed(&body_toks[pos + 1..end_idx]);
            if !expr_str.is_empty() {
                never_exprs.push(expr_str);
            }
            i = match semi_opt {
                Some(s) => s + 1,
                None => end_idx,
            };
            continue;
        }

        if body_toks[pos].is_ident("fn") {
            if let Some(mname_idx) = next_sig(body_toks, pos + 1) {
                let mname = body_toks[mname_idx].text.clone();
                if let Some(lp) = next_sig(body_toks, mname_idx + 1) {
                    if body_toks[lp].is_punct("(") {
                        if let Some(rp) = find_matching_delim(body_toks, lp, "(", ")") {
                            let params_text = render_tokens_trimmed(&body_toks[lp + 1..rp]);
                            let mut scan = rp + 1;
                            let mut lb_opt = None;
                            while scan < body_toks.len() {
                                if body_toks[scan].is_punct("{") {
                                    lb_opt = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }
                            if let Some(lb) = lb_opt {
                                if let Some(rb) = find_matching_delim(body_toks, lb, "{", "}") {
                                    let (guards, updates) =
                                        parse_p1_entity_method_body(&body_toks[lb + 1..rb]);
                                    methods.push(P1EntityMethod {
                                        name: mname,
                                        params_text,
                                        guards,
                                        updates,
                                    });
                                    i = rb + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            i = pos + 1;
            continue;
        }

        // Field declaration: `name: Type [= init]`
        if body_toks[pos].kind == RawKind::Ident && !body_toks[pos].is_keyword() {
            if let Some(colon) = next_sig(body_toks, pos + 1) {
                if body_toks[colon].is_punct(":") {
                    let fname = body_toks[pos].text.clone();
                    let (line_end, semi_opt) = scan_p1_expr_end(body_toks, colon + 1);
                    let field_slice = &body_toks[colon + 1..line_end];
                    // Stop at trailing comma if present
                    let mut effective_end = field_slice.len();
                    let mut eq_rel = None;
                    let mut paren: usize = 0;
                    let mut angle: usize = 0;
                    for (idx, t) in field_slice.iter().enumerate() {
                        if t.is_punct("(") {
                            paren += 1;
                        } else if t.is_punct(")") {
                            paren = paren.saturating_sub(1);
                        } else if t.is_punct("<") {
                            angle += 1;
                        } else if t.is_punct(">") {
                            angle = angle.saturating_sub(1);
                        } else if paren == 0 && angle == 0 {
                            if t.is_punct(",") {
                                effective_end = idx;
                                break;
                            }
                            if t.is_punct("=") && eq_rel.is_none() {
                                eq_rel = Some(idx);
                            }
                        }
                    }
                    let (ty_str, init_opt) = match eq_rel {
                        Some(eq_idx) => (
                            render_tokens_trimmed(&field_slice[..eq_idx]),
                            Some(render_tokens_trimmed(&field_slice[eq_idx + 1..effective_end])),
                        ),
                        None => (render_tokens_trimmed(&field_slice[..effective_end]), None),
                    };
                    state_names.insert(fname.clone());
                    state_fields.push((fname, ty_str, init_opt));
                    i = match semi_opt {
                        Some(s) => s + 1,
                        None => {
                            if effective_end < field_slice.len() {
                                colon + 1 + effective_end + 1
                            } else {
                                line_end
                            }
                        }
                    };
                    continue;
                }
            }
        }

        i = pos + 1;
    }

    let has_invariants =
        !always_clauses.is_empty() || !keep_conserves.is_empty() || !never_exprs.is_empty();
    let all_have_init = !state_fields.is_empty()
        && state_fields.iter().all(|(_, _, init)| init.is_some());

    let rendered = if !methods.is_empty() && all_have_init {
        let mut lines = Vec::new();
        lines.push(format!("{vis}design {type_name} {{"));
        for (fname, fty, init_opt) in &state_fields {
            if let Some(init) = init_opt {
                lines.push(format!("    state {fname}: {fty} = {init};"));
            }
        }
        for m in &methods {
            let cmd = capitalize_first_ident(&m.name);
            let guard_part = if m.guards.is_empty() {
                String::new()
            } else {
                format!(" when {}", m.guards.join(" && "))
            };
            let updates_part = m.updates.join(" ");
            lines.push(format!(
                "    on {cmd}({}){guard_part} {{ {updates_part} }}",
                m.params_text
            ));
        }
        for vars in &keep_conserves {
            lines.push(format!("    spec conserves {};", vars.join(" + ")));
        }
        for clause in &always_clauses {
            lines.push(format!("    spec must {clause};"));
        }
        for forbid_expr in &never_exprs {
            lines.push(format!("    spec forbid ({forbid_expr});"));
        }
        lines.push("}".to_string());
        lines.join("\n")
    } else if has_invariants && !state_fields.is_empty() {
        let params: Vec<String> = state_fields
            .iter()
            .map(|(n, ty, _)| format!("{n}: {ty}"))
            .collect();
        let snake = to_snake_case_ident(type_name);
        format!("spec conserves {snake}({});", params.join(", "))
    } else {
        let fields_out: Vec<String> = state_fields
            .iter()
            .map(|(n, ty, _)| format!("{n}: {ty}"))
            .collect();
        format!("{vis}type {type_name} = {{ {} }};", fields_out.join(", "))
    };

    pad_newlines(rendered, orig_newlines)
}

fn desugar_p1_surface_constructs(toks: &[RawTok]) -> Result<(String, bool), String> {
    // Pre-scan: collect declared type names, P-1 parenthesized record names, and whether
    // the file contains any P-1 top-level syntax.
    let mut declared_type_names: BTreeSet<String> = BTreeSet::new();
    let mut p1_record_names: BTreeSet<String> = BTreeSet::new();
    let mut file_has_p1 = false;

    {
        let mut i: usize = 0;
        let mut depth: usize = 0;
        while i < toks.len() {
            if toks[i].is_punct("{") {
                depth += 1;
                i += 1;
                continue;
            }
            if toks[i].is_punct("}") {
                depth = depth.saturating_sub(1);
                i += 1;
                continue;
            }
            if depth == 0 && toks[i].is_ident("port") {
                file_has_p1 = true;
            }
            if depth == 0 && toks[i].is_ident("type") {
                if let Some(name_idx) = next_sig(toks, i + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        let tname = toks[name_idx].text.clone();
                        declared_type_names.insert(tname.clone());
                        let mut after_name = next_sig(toks, name_idx + 1);
                        if let Some(lt) = after_name {
                            if toks[lt].is_punct("<") {
                                if let Some(gt) = find_matching_angle_end(toks, lt) {
                                    after_name = next_sig(toks, gt + 1);
                                }
                            }
                        }
                        if let Some(tok_idx) = after_name {
                            if toks[tok_idx].is_punct("(") {
                                p1_record_names.insert(tname);
                                file_has_p1 = true;
                            } else if toks[tok_idx].is_punct("{") {
                                file_has_p1 = true;
                            } else if toks[tok_idx].is_punct("=") {
                                if let Some(rhs) = next_sig(toks, tok_idx + 1) {
                                    if toks[rhs].is_punct("|") {
                                        file_has_p1 = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            i += 1;
        }
    }

    let unwrap_outcome = !declared_type_names.contains("Outcome");

    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if brace_depth == 0 {
            // Optional leading `pub`
            let (decl_start, is_pub, kw_idx) = if toks[i].is_ident("pub") {
                match next_sig(toks, i + 1) {
                    Some(nxt)
                        if toks[nxt].is_ident("type")
                            || toks[nxt].is_ident("port")
                            || toks[nxt].is_ident("fn") =>
                    {
                        (i, true, nxt)
                    }
                    _ => (i, false, i),
                }
            } else {
                (i, false, i)
            };
            let vis = if is_pub { "pub " } else { "" };

            // A. Top-level `type` declarations
            if toks[kw_idx].is_ident("type") {
                if let Some(name_idx) = next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        let type_name = toks[name_idx].text.clone();
                        let mut gen_text = String::new();
                        let mut after_name = next_sig(toks, name_idx + 1);
                        if let Some(lt) = after_name {
                            if toks[lt].is_punct("<") {
                                if let Some(gt) = find_matching_angle_end(toks, lt) {
                                    gen_text = render_tokens(&toks[lt..=gt]);
                                    after_name = next_sig(toks, gt + 1);
                                }
                            }
                        }

                        if let Some(tok_idx) = after_name {
                            // A1. P-1 parenthesized record: `type Name(f: T, ...) [{ always ... }]`
                            if toks[tok_idx].is_punct("(") {
                                if let Some(rp) = find_matching_delim(toks, tok_idx, "(", ")") {
                                    let mut end_incl = rp;
                                    if let Some(after_rp) = next_sig(toks, rp + 1) {
                                        if toks[after_rp].is_punct("{") {
                                            if let Some(rb) =
                                                find_matching_delim(toks, after_rp, "{", "}")
                                            {
                                                end_incl = rb;
                                            }
                                        }
                                    }
                                    let orig_nl = count_token_newlines(&toks[decl_start..=end_incl]);
                                    let fields_inner = render_tokens(&toks[tok_idx + 1..rp]);
                                    let rewritten = format!(
                                        "{vis}type {type_name}{gen_text} = {{{fields_inner}}};"
                                    );
                                    out.push_str(&pad_newlines(rewritten, orig_nl));
                                    changed = true;
                                    i = end_incl + 1;
                                    continue;
                                }
                            }

                            // A2. P-1 brace entity/design/record without `=`: `type Name { ... }`
                            if toks[tok_idx].is_punct("{") {
                                if let Some(rb) = find_matching_delim(toks, tok_idx, "{", "}") {
                                    let orig_nl = count_token_newlines(&toks[decl_start..=rb]);
                                    let rewritten = lower_p1_brace_type_decl(
                                        vis,
                                        &type_name,
                                        &toks[tok_idx + 1..rb],
                                        orig_nl,
                                    );
                                    out.push_str(&rewritten);
                                    changed = true;
                                    i = rb + 1;
                                    continue;
                                }
                            }

                            // A3. P-1 enum: `type Name = | V1 | V2(x: T)` or semicolon-less `type Name = V1 | V2`
                            if toks[tok_idx].is_punct("=") {
                                if let Some(rhs_idx) = next_sig(toks, tok_idx + 1) {
                                    if toks[rhs_idx].is_punct("|")
                                        || (toks[rhs_idx].kind == RawKind::Ident
                                            && !toks[rhs_idx].is_keyword())
                                    {
                                        let had_leading_pipe = toks[rhs_idx].is_punct("|");
                                        let mut cursor_opt = if had_leading_pipe {
                                            next_sig(toks, rhs_idx + 1)
                                        } else {
                                            Some(rhs_idx)
                                        };
                                        let mut variants: Vec<String> = Vec::new();
                                        let mut had_payload = false;
                                        let mut last_consumed = rhs_idx;

                                        while let Some(v_idx) = cursor_opt {
                                            if toks[v_idx].kind != RawKind::Ident
                                                || toks[v_idx].is_keyword()
                                            {
                                                break;
                                            }
                                            variants.push(toks[v_idx].text.clone());
                                            last_consumed = v_idx;

                                            let mut after_v = next_sig(toks, v_idx + 1);
                                            if let Some(lp) = after_v {
                                                if toks[lp].is_punct("(") {
                                                    if let Some(rp) =
                                                        find_matching_delim(toks, lp, "(", ")")
                                                    {
                                                        had_payload = true;
                                                        last_consumed = rp;
                                                        after_v = next_sig(toks, rp + 1);
                                                    } else {
                                                        break;
                                                    }
                                                }
                                            }

                                            if let Some(pipe_idx) = after_v {
                                                if toks[pipe_idx].is_punct("|") {
                                                    last_consumed = pipe_idx;
                                                    cursor_opt = next_sig(toks, pipe_idx + 1);
                                                    continue;
                                                }
                                            }
                                            break;
                                        }

                                        let after_last = next_sig(toks, last_consumed + 1);
                                        let semi_idx_opt = match after_last {
                                            Some(idx) if toks[idx].is_punct(";") => Some(idx),
                                            _ => None,
                                        };
                                        let needs_rewrite = !variants.is_empty()
                                            && (had_leading_pipe
                                                || had_payload
                                                || (semi_idx_opt.is_none()
                                                    && variants.len() >= 2
                                                    && is_p1_top_level_boundary(toks, after_last)));

                                        if needs_rewrite {
                                            let end_incl = semi_idx_opt.unwrap_or(last_consumed);
                                            let orig_nl =
                                                count_token_newlines(&toks[decl_start..=end_incl]);
                                            let rewritten = format!(
                                                "{vis}type {type_name}{gen_text} = {};",
                                                variants.join(" | ")
                                            );
                                            out.push_str(&pad_newlines(rewritten, orig_nl));
                                            changed = true;
                                            i = end_incl + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // B. Top-level `port Name { fn op(...) -> Ret }` -> `effect Name { fn op(...) -> Ret; }`
            if toks[kw_idx].is_ident("port") {
                if let Some(name_idx) = next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        if let Some(lb) = next_sig(toks, name_idx + 1) {
                            if toks[lb].is_punct("{") {
                                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                    let port_name = &toks[name_idx].text;
                                    let orig_nl = count_token_newlines(&toks[decl_start..=rb]);
                                    let inner = &toks[lb + 1..rb];
                                    let mut ops_out = Vec::new();
                                    let mut cur: usize = 0;
                                    while let Some(pos) = next_sig(inner, cur) {
                                        let op_name_idx = if inner[pos].is_ident("fn") {
                                            match next_sig(inner, pos + 1) {
                                                Some(n) => n,
                                                None => break,
                                            }
                                        } else {
                                            pos
                                        };
                                        let op_name = &inner[op_name_idx].text;
                                        if let Some(lp) = next_sig(inner, op_name_idx + 1) {
                                            if inner[lp].is_punct("(") {
                                                if let Some(rp) =
                                                    find_matching_delim(inner, lp, "(", ")")
                                                {
                                                    let params_str =
                                                        render_tokens(&inner[lp..=rp]);
                                                    let mut next_cur = rp + 1;
                                                    let mut ret_str = "Int".to_string();
                                                    if let Some(arrow) = next_sig(inner, rp + 1) {
                                                        if inner[arrow].is_punct("->") {
                                                            let mut t_end = arrow + 1;
                                                            let mut t_angle: usize = 0;
                                                            let mut t_paren: usize = 0;
                                                            let mut semi_opt = None;
                                                            while t_end < inner.len() {
                                                                if inner[t_end].is_punct("<") {
                                                                    t_angle += 1;
                                                                } else if inner[t_end].is_punct(">") {
                                                                    t_angle = t_angle.saturating_sub(1);
                                                                } else if inner[t_end].is_punct("(") {
                                                                    t_paren += 1;
                                                                } else if inner[t_end].is_punct(")") {
                                                                    t_paren = t_paren.saturating_sub(1);
                                                                } else if t_angle == 0 && t_paren == 0 {
                                                                    if inner[t_end].is_punct(";") {
                                                                        semi_opt = Some(t_end);
                                                                        break;
                                                                    }
                                                                    if (inner[t_end].kind == RawKind::Whitespace
                                                                        && inner[t_end].text.contains('\n'))
                                                                        || inner[t_end].is_ident("fn")
                                                                    {
                                                                        break;
                                                                    }
                                                                }
                                                                t_end += 1;
                                                            }
                                                            ret_str = unwrap_p1_outcome_type(
                                                                &inner[arrow + 1..t_end],
                                                                unwrap_outcome,
                                                            );
                                                            next_cur = match semi_opt {
                                                                Some(s) => s + 1,
                                                                None => t_end,
                                                            };
                                                        }
                                                    }
                                                    ops_out.push(format!(
                                                        "    fn {op_name}{params_str} -> {ret_str};"
                                                    ));
                                                    cur = next_cur;
                                                    continue;
                                                }
                                            }
                                        }
                                        cur = pos + 1;
                                    }
                                    let rewritten = format!(
                                        "{vis}effect {port_name} {{\n{}\n}}",
                                        ops_out.join("\n")
                                    );
                                    out.push_str(&pad_newlines(rewritten, orig_nl));
                                    changed = true;
                                    i = rb + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }

            // C. Top-level `fn` with P-1 header (`! Effect` / `Outcome<T, E>`) or P-1 body
            if toks[kw_idx].is_ident("fn") {
                if let Some(name_idx) = next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        let mut lp_scan = next_sig(toks, name_idx + 1);
                        if let Some(lt) = lp_scan {
                            if toks[lt].is_punct("<") {
                                if let Some(gt) = find_matching_angle_end(toks, lt) {
                                    lp_scan = next_sig(toks, gt + 1);
                                }
                            }
                        }
                        if let Some(lp) = lp_scan {
                            if toks[lp].is_punct("(") {
                                if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                                    let mut scan = rp + 1;
                                    let mut lb_opt = None;
                                    while scan < toks.len() {
                                        if toks[scan].is_punct("{") {
                                            lb_opt = Some(scan);
                                            break;
                                        }
                                        if toks[scan].is_punct(";") {
                                            break;
                                        }
                                        scan += 1;
                                    }
                                    if let Some(body_lb) = lb_opt {
                                        if let Some(body_rb) =
                                            find_matching_delim(toks, body_lb, "{", "}")
                                        {
                                            let ret_and_eff = &toks[rp + 1..body_lb];
                                            let bang_rel = ret_and_eff
                                                .iter()
                                                .position(|t| t.is_punct("!"));
                                            let has_outcome_ret = unwrap_outcome
                                                && ret_and_eff
                                                    .iter()
                                                    .any(|t| t.is_ident("Outcome"));
                                            let body_slice = &toks[body_lb + 1..body_rb];
                                            let body_has_p1 = slice_has_p1_body_markers(
                                                body_slice,
                                                &p1_record_names,
                                                unwrap_outcome,
                                            );

                                            if file_has_p1
                                                || bang_rel.is_some()
                                                || has_outcome_ret
                                                || body_has_p1
                                            {
                                                out.push_str(&render_tokens(&toks[decl_start..=rp]));

                                                // Rewrite return type & `! Effect` clause
                                                if let Some(arrow_rel) = ret_and_eff
                                                    .iter()
                                                    .position(|t| t.is_punct("->"))
                                                {
                                                    out.push_str(&render_tokens(
                                                        &ret_and_eff[..=arrow_rel],
                                                    ));
                                                    let ret_end =
                                                        bang_rel.unwrap_or(ret_and_eff.len());
                                                    let ret_ty = unwrap_p1_outcome_type(
                                                        &ret_and_eff[arrow_rel + 1..ret_end],
                                                        unwrap_outcome,
                                                    );
                                                    out.push(' ');
                                                    out.push_str(&ret_ty);
                                                    out.push(' ');
                                                    if let Some(b_rel) = bang_rel {
                                                        let effs = render_tokens_trimmed(
                                                            &ret_and_eff[b_rel + 1..],
                                                        );
                                                        out.push_str("with ");
                                                        out.push_str(&effs);
                                                        out.push(' ');
                                                    }
                                                } else {
                                                    out.push_str(&render_tokens(ret_and_eff));
                                                }

                                                let mutated_vars =
                                                    collect_p1_mutated_vars(body_slice);
                                                out.push('{');
                                                out.push_str(&rewrite_p1_block_inner(
                                                    body_slice,
                                                    &mutated_vars,
                                                    &p1_record_names,
                                                    unwrap_outcome,
                                                ));
                                                out.push('}');
                                                changed = true;
                                                i = body_rb + 1;
                                                continue;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    if !changed {
        return Ok((render_tokens(toks), false));
    }
    Ok((out, true))
}


// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "desugar/desugar_tests.rs"]
mod tests;
