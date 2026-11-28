// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Shared generic type-argument parsing, substitution, pattern binding, and
//! signature-scanning helpers for [`crate::surface_desugarer`].

use std::collections::BTreeMap;

use super::super::desugar_types::{
    RawKind, RawTok, find_matching_delim, next_sig, render_tokens, render_tokens_trimmed,
};

pub(super) fn resolve_field_access_chain(
    slice: &[RawTok],
    mut cursor: usize,
    base_ty: &str,
    record_field_types: &BTreeMap<(String, String), String>,
) -> Option<String> {
    let mut cur_ty = base_ty.to_string();
    while let Some(dot_idx) = next_sig(slice, cursor + 1) {
        if !slice[dot_idx].is_punct(".") {
            break;
        }
        let Some(field_idx) = next_sig(slice, dot_idx + 1) else {
            break;
        };
        if slice[field_idx].kind != RawKind::Ident {
            break;
        }
        {
            let fty = record_field_types.get(&(cur_ty.clone(), slice[field_idx].text.clone()))?;
            cur_ty = fty.clone();
            cursor = field_idx;
        }
    }
    Some(cur_ty)
}

/// Parses a `<Ty1, Ty2, ...>` type-argument or type-parameter list starting at `lt_idx`.
/// Returns `None` if any non-type token (such as a numeric literal, keyword, or operator)
/// appears before the matching `>`, preventing false positives on `<` comparisons.
pub(in crate::surface_desugarer) fn parse_explicit_type_args(
    toks: &[RawTok],
    lt_idx: usize,
) -> Option<(Vec<String>, usize)> {
    if !toks.get(lt_idx)?.is_punct("<") {
        return None;
    }
    let mut depth: usize = 0;
    let mut gt_idx: Option<usize> = None;
    for (idx, t) in toks.iter().enumerate().skip(lt_idx) {
        if t.is_trivia() {
            continue;
        }
        if t.is_punct("<") {
            depth += 1;
        } else if t.is_punct(">") {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                gt_idx = Some(idx);
                break;
            }
        } else if t.is_punct(",") || (t.kind == RawKind::Ident && !t.is_keyword()) {
            // Valid inside a type argument list
        } else {
            return None;
        }
    }

    let gt = gt_idx?;
    let inner = &toks[lt_idx + 1..gt];
    let mut args = Vec::new();
    let mut start: usize = 0;
    let mut angle: usize = 0;
    for (idx, t) in inner.iter().enumerate() {
        if t.is_punct("<") {
            angle += 1;
        } else if t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if angle == 0 && t.is_punct(",") {
            let piece = render_tokens_trimmed(&inner[start..idx]);
            if piece.is_empty() {
                return None;
            }
            args.push(piece);
            start = idx + 1;
        }
    }
    let last_piece = render_tokens_trimmed(&inner[start..]);
    if last_piece.is_empty() {
        return None;
    }
    args.push(last_piece);
    if args.is_empty() {
        return None;
    }
    Some((args, gt))
}

/// Replaces whole-identifier occurrences of type parameters in a type string.
pub(super) fn substitute_type_str(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(ty.len());
    let mut i: usize = 0;
    while i < len {
        let ch = bytes[i];
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &ty[start..i];
            if let Some(repl) = subst.get(ident) {
                out.push_str(repl);
            } else {
                out.push_str(ident);
            }
        } else {
            let c = ty[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

pub(super) fn split_type_args_str(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut angle: usize = 0;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                parts.push(inner[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    parts
}

/// Binds type parameters by matching a parameter type pattern against an inferred
/// argument type. Preserves the first binding of any type parameter so conflicting
/// calls like `same(10, true)` instantiate `T = Int` and let Stage 3 THIR report
/// `E-TYP-MISMATCH` on the second argument.
pub(super) fn bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    inferred: &mut BTreeMap<String, String>,
) {
    let p = param_ty.trim();
    let a = arg_ty.trim();
    if p.is_empty() || a.is_empty() {
        return;
    }
    if type_params.iter().any(|tp| tp == p) {
        inferred
            .entry(p.to_string())
            .or_insert_with(|| a.to_string());
        return;
    }
    if let (Some(p_lt), Some(a_lt)) = (p.find('<'), a.find('<'))
        && p.ends_with('>')
        && a.ends_with('>')
    {
        let p_head = p[..p_lt].trim();
        let a_head = a[..a_lt].trim();
        if p_head == a_head {
            let p_args = split_type_args_str(&p[p_lt + 1..p.len() - 1]);
            let a_args = split_type_args_str(&a[a_lt + 1..a.len() - 1]);
            for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                bind_type_pattern(pa, aa, type_params, inferred);
            }
        }
    }
}

pub(super) fn collect_record_field_types(toks: &[RawTok]) -> BTreeMap<(String, String), String> {
    let mut field_types = BTreeMap::new();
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
            let rec_name = toks[name_idx].text.clone();
            if let Some(eq_idx) = next_sig(toks, name_idx + 1)
                && toks[eq_idx].is_punct("=")
                && let Some(lb) = next_sig(toks, eq_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
                let inner = &toks[lb + 1..rb];
                for (pname, pty) in parse_fn_params(inner) {
                    field_types.insert((rec_name.clone(), pname), pty);
                }
                i = rb + 1;
                continue;
            }
        }
        i += 1;
    }
    field_types
}

pub(super) fn parse_fn_params(param_slice: &[RawTok]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    let mut i: usize = 0;
    while let Some(pname_idx) = next_sig(param_slice, i) {
        if param_slice[pname_idx].kind != RawKind::Ident || param_slice[pname_idx].is_keyword() {
            i = pname_idx + 1;
            continue;
        }
        let Some(colon_idx) = next_sig(param_slice, pname_idx + 1) else {
            break;
        };
        if !param_slice[colon_idx].is_punct(":") {
            i = colon_idx + 1;
            continue;
        }
        let mut cursor = colon_idx + 1;
        let mut angle: usize = 0;
        while cursor < param_slice.len() {
            if param_slice[cursor].is_punct("<") {
                angle += 1;
            } else if param_slice[cursor].is_punct(">") {
                angle = angle.saturating_sub(1);
            } else if angle == 0 && param_slice[cursor].is_punct(",") {
                break;
            }
            cursor += 1;
        }
        let ty_str = render_tokens_trimmed(&param_slice[colon_idx + 1..cursor]);
        params.push((param_slice[pname_idx].text.clone(), ty_str));
        i = if cursor < param_slice.len() {
            cursor + 1
        } else {
            cursor
        };
    }
    params
}

pub(super) fn extract_ret_ty_str(after_params: &[RawTok]) -> String {
    let Some(arrow_idx) = next_sig(after_params, 0) else {
        return String::new();
    };
    if !after_params[arrow_idx].is_punct("->") {
        return String::new();
    }
    let mut end = after_params.len();
    let mut angle: usize = 0;
    for (idx, t) in after_params.iter().enumerate().skip(arrow_idx + 1) {
        if t.is_punct("<") {
            angle += 1;
        } else if t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if angle == 0 && t.is_ident("with") {
            end = idx;
            break;
        }
    }
    render_tokens_trimmed(&after_params[arrow_idx + 1..end])
}

pub(super) fn substitute_params_tokens(
    params_toks: &[RawTok],
    subst: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    let mut in_type = false;
    let mut angle: usize = 0;
    for t in params_toks {
        if t.is_punct(":") && !in_type {
            in_type = true;
            out.push_str(&t.text);
        } else if in_type && t.is_punct("<") {
            angle += 1;
            out.push_str(&t.text);
        } else if in_type && t.is_punct(">") {
            angle = angle.saturating_sub(1);
            out.push_str(&t.text);
        } else if in_type && angle == 0 && t.is_punct(",") {
            in_type = false;
            out.push_str(&t.text);
        } else if in_type && t.kind == RawKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
            } else {
                out.push_str(&t.text);
            }
        } else {
            out.push_str(&t.text);
        }
    }
    out
}

pub(super) fn substitute_after_params_tokens(
    toks: &[RawTok],
    subst: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    let mut in_with = false;
    for t in toks {
        if t.is_ident("with") {
            in_with = true;
            out.push_str(&t.text);
        } else if !in_with && t.kind == RawKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
            } else {
                out.push_str(&t.text);
            }
        } else {
            out.push_str(&t.text);
        }
    }
    out
}

/// Substitutes type parameters inside `: Type` annotations of `let`/`var` bindings
/// and inside explicit `<TypeArgs>` of nested generic calls within a function body.
pub(super) fn substitute_body_type_annotations(
    body_toks: &[RawTok],
    subst: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    let mut i: usize = 0;
    while i < body_toks.len() {
        // `let x: T = ...;` or `var x: T = ...;`
        if (body_toks[i].is_ident("let") || body_toks[i].is_ident("var"))
            && let Some(name_idx) = next_sig(body_toks, i + 1)
            && let Some(colon_idx) = next_sig(body_toks, name_idx + 1)
            && body_toks[colon_idx].is_punct(":")
        {
            out.push_str(&render_tokens(&body_toks[i..=colon_idx]));
            let mut k = colon_idx + 1;
            let mut angle: usize = 0;
            while k < body_toks.len() {
                if body_toks[k].is_punct("<") {
                    angle += 1;
                    out.push_str(&body_toks[k].text);
                } else if body_toks[k].is_punct(">") {
                    angle = angle.saturating_sub(1);
                    out.push_str(&body_toks[k].text);
                } else if angle == 0 && (body_toks[k].is_punct("=") || body_toks[k].is_punct(";")) {
                    break;
                } else if body_toks[k].kind == RawKind::Ident {
                    if let Some(repl) = subst.get(&body_toks[k].text) {
                        out.push_str(repl);
                    } else {
                        out.push_str(&body_toks[k].text);
                    }
                } else {
                    out.push_str(&body_toks[k].text);
                }
                k += 1;
            }
            i = k;
            continue;
        }

        // Explicit type arguments on nested calls: `callee<T, U>(...)`
        if body_toks[i].kind == RawKind::Ident
            && !body_toks[i].is_keyword()
            && let Some(lt) = next_sig(body_toks, i + 1)
            && body_toks[lt].is_punct("<")
            && let Some((type_args, gt)) = parse_explicit_type_args(body_toks, lt)
            && let Some(lp) = next_sig(body_toks, gt + 1)
            && body_toks[lp].is_punct("(")
        {
            let sub_args: Vec<String> = type_args
                .iter()
                .map(|a| substitute_type_str(a, subst))
                .collect();
            out.push_str(&body_toks[i].text);
            out.push('<');
            out.push_str(&sub_args.join(", "));
            out.push('>');
            i = gt + 1;
            continue;
        }

        out.push_str(&body_toks[i].text);
        i += 1;
    }
    out
}

pub(super) fn find_stmt_eq_and_semi(toks: &[RawTok], start: usize) -> Option<(usize, usize)> {
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut angle: usize = 0;
    let mut eq_idx: Option<usize> = None;
    for (idx, t) in toks.iter().enumerate().skip(start) {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if eq_idx.is_none() && t.is_punct("<") {
            angle += 1;
        } else if eq_idx.is_none() && t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if paren == 0 && brace == 0 && angle == 0 && t.is_punct("=") && eq_idx.is_none() {
            eq_idx = Some(idx);
        } else if paren == 0 && brace == 0 && t.is_punct(";") {
            return eq_idx.map(|eq| (eq, idx));
        }
    }
    None
}
