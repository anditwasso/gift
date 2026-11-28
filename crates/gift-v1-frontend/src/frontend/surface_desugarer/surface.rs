//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

//! Gift P-1 22-keyword surface construct desugaring pass (Pass 0.7).

use super::*;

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
    if toks[first].is_ident("Outcome")
        && let Some(lt) = next_sig(toks, first + 1)
        && toks[lt].is_punct("<")
        && let Some(gt) = find_matching_angle_end(toks, lt)
    {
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
            } else if angle == 0 && paren == 0 && bracket == 0 && t.is_punct(",") {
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
/// (excluding checked operators `/?`, `%?`, `+?`, `-?`, `*?`, doubled `?` after
/// checked/binary operators such as `+??`/`-??`/`*??`, and forbidden `?.`).
fn is_p1_postfix_try_question(toks: &[RawTok], q_idx: usize) -> bool {
    if !toks[q_idx].is_punct("?")
        || is_checked_op_question(toks, q_idx)
        || (q_idx + 1 < toks.len() && toks[q_idx + 1].is_punct("."))
    {
        return false;
    }
    let mut back = q_idx;
    while back > 0 {
        back -= 1;
        let prev = &toks[back];
        if prev.is_trivia() {
            continue;
        }
        return match prev.kind {
            RawKind::Number | RawKind::StrLit => true,
            RawKind::Ident => !prev.is_keyword() || prev.is_ident("true") || prev.is_ident("false"),
            RawKind::Punct => matches!(prev.text.as_str(), ")" | "]" | "}"),
            RawKind::Whitespace | RawKind::LineComment | RawKind::BlockComment => false,
        };
    }
    false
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
            if tok.kind == RawKind::Whitespace
                && tok.text.contains('\n')
                && let Some(prev_idx) = last_sig
                && !is_p1_continuation_prev(&toks[prev_idx])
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
        if unwrap_outcome
            && toks[i].is_ident("Ok")
            && let Some(lp) = next_sig(toks, i + 1)
            && toks[lp].is_punct("(")
        {
            return true;
        }
        if is_p1_postfix_try_question(toks, i) {
            return true;
        }
        if toks[i].kind == RawKind::Ident
            && p1_record_names.contains(&toks[i].text)
            && let Some(lp) = next_sig(toks, i + 1)
            && toks[lp].is_punct("(")
        {
            return true;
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
            if let Some(lb) = lb_opt
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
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

        // Rewrite `when cond { ... }` -> `if cond { ... }`
        if toks[i].is_ident("when") && is_p1_when_conditional(toks, i) {
            out.push_str("if");
            i += 1;
            continue;
        }

        // Rewrite `Ok(expr)` -> `expr` (or `0` for `Ok(())`) when `Outcome` is built-in P-1
        if unwrap_outcome
            && toks[i].is_ident("Ok")
            && let Some(lp) = next_sig(toks, i + 1)
            && toks[lp].is_punct("(")
            && let Some(rp) = find_matching_delim(toks, lp, "(", ")")
        {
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

        // Strip postfix `?` try operator while preserving checked `/?`, `%?` and forbidden `?.`
        if is_p1_postfix_try_question(toks, i) {
            i += 1;
            continue;
        }

        // Rewrite P-1 record constructor `RecName(f: v, ...)` -> `RecName { f: v, ... }`
        if toks[i].kind == RawKind::Ident
            && p1_record_names.contains(&toks[i].text)
            && let Some(lp) = next_sig(toks, i + 1)
            && toks[lp].is_punct("(")
            && let Some(rp) = find_matching_delim(toks, lp, "(", ")")
            && looks_like_named_record_args(&toks[lp + 1..rp])
        {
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
            if let Some(lb) = lb_opt
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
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

        // Recursively rewrite `{ ... }` blocks inside expressions (e.g., `if`/`else` branches)
        if toks[i].is_punct("{")
            && let Some(rb) = find_matching_delim(toks, i, "{", "}")
        {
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
            if let Some(lb) = lb_opt
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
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
            if let Some(lb) = lb_opt
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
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
                    out.push_str(&format!(
                        "{var_name} = {var_name} {op_str} ({rhs_trimmed});"
                    ));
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
                    if body_toks[after_else].is_punct("{")
                        && let Some(rb) = find_matching_delim(body_toks, after_else, "{", "}")
                    {
                        i = rb + 1;
                        continue;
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
                if let Some(lp) = next_sig(body_toks, mname_idx + 1)
                    && body_toks[lp].is_punct("(")
                    && let Some(rp) = find_matching_delim(body_toks, lp, "(", ")")
                {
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
                    if let Some(lb) = lb_opt
                        && let Some(rb) = find_matching_delim(body_toks, lb, "{", "}")
                    {
                        let (guards, updates) = parse_p1_entity_method_body(&body_toks[lb + 1..rb]);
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
            i = pos + 1;
            continue;
        }

        // Field declaration: `name: Type [= init]`
        if body_toks[pos].kind == RawKind::Ident
            && !body_toks[pos].is_keyword()
            && let Some(colon) = next_sig(body_toks, pos + 1)
            && body_toks[colon].is_punct(":")
        {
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
                    Some(render_tokens_trimmed(
                        &field_slice[eq_idx + 1..effective_end],
                    )),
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

        i = pos + 1;
    }

    let has_invariants =
        !always_clauses.is_empty() || !keep_conserves.is_empty() || !never_exprs.is_empty();
    let all_have_init =
        !state_fields.is_empty() && state_fields.iter().all(|(_, _, init)| init.is_some());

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

pub(super) fn desugar_p1_surface_constructs(toks: &[RawTok]) -> Result<(String, bool), String> {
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
            if depth == 0
                && toks[i].is_ident("type")
                && let Some(name_idx) = next_sig(toks, i + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
            {
                let tname = toks[name_idx].text.clone();
                declared_type_names.insert(tname.clone());
                let mut after_name = next_sig(toks, name_idx + 1);
                if let Some(lt) = after_name
                    && toks[lt].is_punct("<")
                    && let Some(gt) = find_matching_angle_end(toks, lt)
                {
                    after_name = next_sig(toks, gt + 1);
                }
                if let Some(tok_idx) = after_name {
                    if toks[tok_idx].is_punct("(") {
                        p1_record_names.insert(tname);
                        file_has_p1 = true;
                    } else if toks[tok_idx].is_punct("{") {
                        file_has_p1 = true;
                    } else if toks[tok_idx].is_punct("=")
                        && let Some(rhs) = next_sig(toks, tok_idx + 1)
                        && toks[rhs].is_punct("|")
                    {
                        file_has_p1 = true;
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
            if toks[kw_idx].is_ident("type")
                && let Some(name_idx) = next_sig(toks, kw_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
            {
                let type_name = toks[name_idx].text.clone();
                let mut gen_text = String::new();
                let mut after_name = next_sig(toks, name_idx + 1);
                if let Some(lt) = after_name
                    && toks[lt].is_punct("<")
                    && let Some(gt) = find_matching_angle_end(toks, lt)
                {
                    gen_text = render_tokens(&toks[lt..=gt]);
                    after_name = next_sig(toks, gt + 1);
                }

                if let Some(tok_idx) = after_name {
                    // A1. P-1 parenthesized record: `type Name(f: T, ...) [{ always ... }]`
                    if toks[tok_idx].is_punct("(")
                        && let Some(rp) = find_matching_delim(toks, tok_idx, "(", ")")
                    {
                        let mut end_incl = rp;
                        if let Some(after_rp) = next_sig(toks, rp + 1)
                            && toks[after_rp].is_punct("{")
                            && let Some(rb) = find_matching_delim(toks, after_rp, "{", "}")
                        {
                            end_incl = rb;
                        }
                        let orig_nl = count_token_newlines(&toks[decl_start..=end_incl]);
                        let fields_inner = render_tokens(&toks[tok_idx + 1..rp]);
                        let rewritten =
                            format!("{vis}type {type_name}{gen_text} = {{{fields_inner}}};");
                        out.push_str(&pad_newlines(rewritten, orig_nl));
                        changed = true;
                        i = end_incl + 1;
                        continue;
                    }

                    // A2. P-1 brace entity/design/record without `=`: `type Name { ... }`
                    if toks[tok_idx].is_punct("{")
                        && let Some(rb) = find_matching_delim(toks, tok_idx, "{", "}")
                    {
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

                    // A3. P-1 enum: `type Name = | V1 | V2(x: T)` or semicolon-less `type Name = V1 | V2`
                    if toks[tok_idx].is_punct("=")
                        && let Some(rhs_idx) = next_sig(toks, tok_idx + 1)
                        && (toks[rhs_idx].is_punct("|")
                            || (toks[rhs_idx].kind == RawKind::Ident
                                && !toks[rhs_idx].is_keyword()))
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
                            let orig_nl = count_token_newlines(&toks[decl_start..=end_incl]);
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

            // B. Top-level `port Name { fn op(...) -> Ret }` -> `effect Name { fn op(...) -> Ret; }`
            if toks[kw_idx].is_ident("port")
                && let Some(name_idx) = next_sig(toks, kw_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
                && let Some(lb) = next_sig(toks, name_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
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
                    if let Some(lp) = next_sig(inner, op_name_idx + 1)
                        && inner[lp].is_punct("(")
                        && let Some(rp) = find_matching_delim(inner, lp, "(", ")")
                    {
                        let params_str = render_tokens(&inner[lp..=rp]);
                        let mut next_cur = rp + 1;
                        let mut ret_str = "Int".to_string();
                        if let Some(arrow) = next_sig(inner, rp + 1)
                            && inner[arrow].is_punct("->")
                        {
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
                            ret_str =
                                unwrap_p1_outcome_type(&inner[arrow + 1..t_end], unwrap_outcome);
                            next_cur = match semi_opt {
                                Some(s) => s + 1,
                                None => t_end,
                            };
                        }
                        ops_out.push(format!("    fn {op_name}{params_str} -> {ret_str};"));
                        cur = next_cur;
                        continue;
                    }
                    cur = pos + 1;
                }
                let rewritten = format!("{vis}effect {port_name} {{\n{}\n}}", ops_out.join("\n"));
                out.push_str(&pad_newlines(rewritten, orig_nl));
                changed = true;
                i = rb + 1;
                continue;
            }

            // C. Top-level `fn` with P-1 header (`! Effect` / `Outcome<T, E>`) or P-1 body
            if toks[kw_idx].is_ident("fn")
                && let Some(name_idx) = next_sig(toks, kw_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
            {
                let mut lp_scan = next_sig(toks, name_idx + 1);
                if let Some(lt) = lp_scan
                    && toks[lt].is_punct("<")
                    && let Some(gt) = find_matching_angle_end(toks, lt)
                {
                    lp_scan = next_sig(toks, gt + 1);
                }
                if let Some(lp) = lp_scan
                    && toks[lp].is_punct("(")
                    && let Some(rp) = find_matching_delim(toks, lp, "(", ")")
                {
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
                    if let Some(body_lb) = lb_opt
                        && let Some(body_rb) = find_matching_delim(toks, body_lb, "{", "}")
                    {
                        let ret_and_eff = &toks[rp + 1..body_lb];
                        let bang_rel = ret_and_eff.iter().position(|t| t.is_punct("!"));
                        let has_outcome_ret =
                            unwrap_outcome && ret_and_eff.iter().any(|t| t.is_ident("Outcome"));
                        let body_slice = &toks[body_lb + 1..body_rb];
                        let body_has_p1 =
                            slice_has_p1_body_markers(body_slice, &p1_record_names, unwrap_outcome);

                        if file_has_p1 || bang_rel.is_some() || has_outcome_ret || body_has_p1 {
                            out.push_str(&render_tokens(&toks[decl_start..=rp]));

                            // Rewrite return type & `! Effect` clause
                            if let Some(arrow_rel) =
                                ret_and_eff.iter().position(|t| t.is_punct("->"))
                            {
                                out.push_str(&render_tokens(&ret_and_eff[..=arrow_rel]));
                                let ret_end = bang_rel.unwrap_or(ret_and_eff.len());
                                let ret_ty = unwrap_p1_outcome_type(
                                    &ret_and_eff[arrow_rel + 1..ret_end],
                                    unwrap_outcome,
                                );
                                out.push(' ');
                                out.push_str(&ret_ty);
                                out.push(' ');
                                if let Some(b_rel) = bang_rel {
                                    let effs = render_tokens_trimmed(&ret_and_eff[b_rel + 1..]);
                                    out.push_str("with ");
                                    out.push_str(&effs);
                                    out.push(' ');
                                }
                            } else {
                                out.push_str(&render_tokens(ret_and_eff));
                            }

                            let mutated_vars = collect_p1_mutated_vars(body_slice);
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
