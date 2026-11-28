//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

//! Expression and pattern surface desugaring passes (Pass 0 extension, Pass 1
//! match arms, Pass 2 leading-dot variants, Pass 3 record spreads, Pass 4 pipes).

use super::*;

const ERR_E_DESUGAR_MALFORMED_MATCH_ARM: &str = "E-DESUGAR-MALFORMED-MATCH-ARM";
const ERR_E_DESUGAR_MALFORMED_GUARD: &str = "E-DESUGAR-MALFORMED-GUARD";
const ERR_E_DESUGAR_MALFORMED_DOT_VARIANT: &str = "E-DESUGAR-MALFORMED-DOT-VARIANT";
const ERR_E_DESUGAR_MALFORMED_SPREAD: &str = "E-DESUGAR-MALFORMED-SPREAD";
const ERR_E_DESUGAR_UNKNOWN_RECORD_SPREAD: &str = "E-DESUGAR-UNKNOWN-RECORD-SPREAD";
const ERR_E_DESUGAR_MALFORMED_PIPE: &str = "E-DESUGAR-MALFORMED-PIPE";
const ERR_E_DESUGAR_MALFORMED_CLOSURE: &str = "E-DESUGAR-MALFORMED-CLOSURE";

// ============================================================================
// Pass 0 Extension: P-1 Leading-Pipe & Payload Enum Declaration Collection
// ============================================================================

pub(super) fn collect_all_decls(toks: &[RawTok]) -> FileDecls {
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

        if brace_depth == 0
            && toks[i].is_ident("type")
            && let Some(name_idx) = next_sig(toks, i + 1)
            && toks[name_idx].kind == RawKind::Ident
            && !toks[name_idx].is_keyword()
        {
            let type_name = toks[name_idx].text.clone();
            let mut eq_scan = next_sig(toks, name_idx + 1);

            // Skip optional generic parameter list `<T, E>` before `=`
            if let Some(lt_idx) = eq_scan
                && toks[lt_idx].is_punct("<")
            {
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

            if let Some(eq_idx) = eq_scan
                && toks[eq_idx].is_punct("=")
                && let Some(rhs_idx) = next_sig(toks, eq_idx + 1)
            {
                if toks[rhs_idx].is_punct("{") {
                    if let Some(close_idx) = find_matching_delim(toks, rhs_idx, "{", "}") {
                        i = close_idx + 1;
                        continue;
                    }
                } else if toks[rhs_idx].is_punct("|")
                    || (toks[rhs_idx].kind == RawKind::Ident && !toks[rhs_idx].is_keyword())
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
                        if toks[v_idx].kind != RawKind::Ident || toks[v_idx].is_keyword() {
                            break;
                        }
                        variants.push(toks[v_idx].text.clone());
                        last_consumed = v_idx;

                        let mut after_v = next_sig(toks, v_idx + 1);
                        if let Some(lp) = after_v
                            && toks[lp].is_punct("(")
                        {
                            if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                                had_payload = true;
                                last_consumed = rp;
                                after_v = next_sig(toks, rp + 1);
                            } else {
                                break;
                            }
                        }

                        if let Some(pipe_idx) = after_v
                            && toks[pipe_idx].is_punct("|")
                        {
                            last_consumed = pipe_idx;
                            cursor_opt = next_sig(toks, pipe_idx + 1);
                            continue;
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

pub(super) fn desugar_matches(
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
        if toks[i].is_ident("fn")
            && let Some((body_lbrace, fn_scope)) = parse_fn_scope(toks, i, decls)
            && let Some(body_rbrace) = find_matching_delim(toks, body_lbrace, "{", "}")
        {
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
                    ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
                    "expected `{` after `match` scrutinee",
                    toks[i].line,
                    toks[i].col,
                ));
            };
            let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                return Err(diag(
                    ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
            if let Some(first) = next_sig(lhs, 0)
                && lhs[first].kind == RawKind::Ident
                && decls.enums.contains_key(&lhs[first].text)
                && let Some(sep) = next_sig(lhs, first + 1)
                && (lhs[sep].is_punct(".") || lhs[sep].is_punct("::"))
            {
                sibling_enum = Some(lhs[first].text.clone());
                break;
            }
        }
    }

    let mut preferred: Vec<&str> = Vec::new();
    if let Some(en) = scrutinee_enum {
        preferred.push(en);
    }
    if let Some(ref en) = sibling_enum
        && !preferred.contains(&en.as_str())
    {
        preferred.push(en.as_str());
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
                ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                        ERR_E_DESUGAR_MALFORMED_GUARD,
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
                    ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
                    "empty pattern in match arm (check for stray `|`)",
                    line,
                    col,
                ));
            };

            if p_toks[first].is_punct(".") {
                let Some(v_idx) = next_sig(p_toks, first + 1) else {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_DOT_VARIANT,
                        "expected variant identifier after `.` in match arm",
                        p_toks[first].line,
                        p_toks[first].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_DOT_VARIANT,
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
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
                        "expected variant identifier after `.` in match arm",
                        p_toks[sep_idx].line,
                        p_toks[sep_idx].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                        ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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
                    ERR_E_DESUGAR_MALFORMED_MATCH_ARM,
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

pub(super) fn desugar_dot_variants(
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
        if toks[i].is_ident("fn")
            && let Some((body_lb, fn_scope)) = parse_fn_scope(toks, i, decls)
        {
            scope_stack.push((brace_depth + 1, fn_scope));
            out.push_str(&render_tokens(&toks[i..body_lb]));
            i = body_lb;
            continue;
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            if let Some((depth, _)) = scope_stack.last()
                && *depth == brace_depth
            {
                scope_stack.pop();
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
                        ERR_E_DESUGAR_MALFORMED_DOT_VARIANT,
                        "expected variant identifier after leading `.`",
                        toks[i].line,
                        toks[i].col,
                    ));
                };
                if toks[v_idx].kind != RawKind::Ident || toks[v_idx].is_keyword() {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_DOT_VARIANT,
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
                if let Some((_, cur_scope)) = scope_stack.last()
                    && let Some(ref re) = cur_scope.ret_enum
                    && !preferred.contains(&re.as_str())
                {
                    preferred.push(re.as_str());
                }

                let enum_name = decls.resolve_dot_variant(
                    &toks[v_idx].text,
                    &preferred,
                    toks[i].line,
                    toks[i].col,
                )?;

                let orig_newlines = count_token_newlines(&toks[i..=v_idx]);
                let replacement =
                    pad_newlines(format!("{enum_name}.{}", toks[v_idx].text), orig_newlines);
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

pub(super) fn desugar_record_spreads(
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

            if !preceded_by_decl_kw
                && let Some(lb) = next_sig(toks, i + 1)
                && toks[lb].is_punct("{")
            {
                let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                    // Only error if there is a `..` inside; otherwise leave for parser
                    if toks[lb + 1..].iter().any(|t| t.is_punct("..")) {
                        return Err(diag(
                            ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                let has_top_level_spread =
                    split_top_level_by_punct(inner, ",")
                        .iter()
                        .any(|&(is, ie)| {
                            next_sig(&inner[is..ie], 0)
                                .is_some_and(|first| inner[is + first].is_punct(".."))
                        });

                if has_top_level_spread {
                    let type_name = &toks[i].text;
                    let Some(declared_fields) = decls.records.get(type_name) else {
                        return Err(diag(
                            ERR_E_DESUGAR_UNKNOWN_RECORD_SPREAD,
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
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
                                    format!(
                                        "expected base expression after `..` in record spread for `{type_name}`"
                                    ),
                                    item[first].line,
                                    item[first].col,
                                ));
                            }
                            let (base_desugared, _) = desugar_record_spreads(rest, decls, stats)?;
                            base_expr = Some(base_desugared.trim().to_string());
                        } else {
                            if item[first].kind != RawKind::Ident || item[first].is_keyword() {
                                return Err(diag(
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                                    ERR_E_DESUGAR_MALFORMED_SPREAD,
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
                            if !declared_fields.contains(&fname) && !extra_order.contains(&fname) {
                                extra_order.push(fname.clone());
                            }
                            explicit_fields.insert(fname, val_desugared.trim().to_string());
                        }
                    }

                    let Some(base_str) = base_expr else {
                        return Err(diag(
                            ERR_E_DESUGAR_MALFORMED_SPREAD,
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

pub(super) fn desugar_pipes(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_punct("|>")) {
        return Ok((render_tokens(toks), false));
    }

    let mut out_toks: Vec<RawTok> = Vec::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        // Recurse inside `(...)`
        if toks[i].is_punct("(")
            && let Some(rp) = find_matching_delim(toks, i, "(", ")")
        {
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

        // Recurse inside `{...}`
        if toks[i].is_punct("{")
            && let Some(rb) = find_matching_delim(toks, i, "{", "}")
        {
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

        if toks[i].is_punct("|>") {
            let pipe_line = toks[i].line;
            let pipe_col = toks[i].col;

            let Some(lhs_start) = find_pipe_lhs_start(&out_toks) else {
                return Err(diag(
                    ERR_E_DESUGAR_MALFORMED_PIPE,
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            let lhs_toks = out_toks.split_off(lhs_start);
            let lhs_str = render_tokens_trimmed(&lhs_toks);
            if lhs_str.is_empty() {
                return Err(diag(
                    ERR_E_DESUGAR_MALFORMED_PIPE,
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            }

            let Some(rhs_first) = next_sig(toks, i + 1) else {
                return Err(diag(
                    ERR_E_DESUGAR_MALFORMED_PIPE,
                    "expected function name or inline closure `|x| expr` after `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            if toks[rhs_first].is_punct("|") {
                // Inline pipe closure: `lhs |> |x| expr` -> `{ let x = lhs; expr }`
                let Some(param_idx) = next_sig(toks, rhs_first + 1) else {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_CLOSURE,
                        "expected parameter identifier after `|` in inline pipe closure",
                        toks[rhs_first].line,
                        toks[rhs_first].col,
                    ));
                };
                if toks[param_idx].kind != RawKind::Ident || toks[param_idx].is_keyword() {
                    return Err(diag(
                        ERR_E_DESUGAR_MALFORMED_CLOSURE,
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
                        ERR_E_DESUGAR_MALFORMED_CLOSURE,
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
                        ERR_E_DESUGAR_MALFORMED_CLOSURE,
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
                        ERR_E_DESUGAR_MALFORMED_CLOSURE,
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
                                ERR_E_DESUGAR_MALFORMED_PIPE,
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
                    ERR_E_DESUGAR_MALFORMED_PIPE,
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
                        if let Some(lt) = find_matching_delim_rev(out_toks, p, "<", ">")
                            && let Some(fn_p) = prev_sig(out_toks, lt)
                            && out_toks[fn_p].kind == RawKind::Ident
                            && !out_toks[fn_p].is_keyword()
                        {
                            pos = fn_p;
                            lhs_start = Some(pos);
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
                        if let Some(m) = prev_sig(out_toks, pos)
                            && out_toks[m].is_ident("match")
                        {
                            pos = m;
                            lhs_start = Some(pos);
                        }
                    }
                }
                expect_operand = false;
            } else if matches!(out_toks[pos].kind, RawKind::Number | RawKind::StrLit)
                || (out_toks[pos].kind == RawKind::Ident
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
        if let Some(prev) = prev_sig(toks, if_idx)
            && toks[prev].is_ident("else")
        {
            else_idx = prev;
            continue;
        }
        return Some(if_idx);
    }
}
