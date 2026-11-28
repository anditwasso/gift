//! @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::emit_and_helpers::{
    collect_brace_body_lines, detect_line_risk, extract_leading_ident, extract_paren_group,
    is_simple_ident, lift_brace_body_statements, sanitize_gift_expr, split_assignment,
    split_leading_paren_group, split_top_level_commas,
};
use super::*;

// ============================================================================
// Go Lifter
// ============================================================================

pub(super) fn lift_go(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with("package ") || text.starts_with("import ") {
            if text.contains("unsafe") {
                let _ = ctx.record_hole(
                    line.number,
                    &ctx.module_name.clone(),
                    "unsafe package import requires manual verification",
                );
            }
            i += 1;
            continue;
        }

        if text.starts_with("var ") {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "package-level mutable variable requires explicit state passing",
            );
            i += 1;
            continue;
        }

        if let Some(after_type) = text.strip_prefix("type ")
            && after_type.contains("struct")
        {
            let end_idx = find_matching_brace_block(lines, i);
            parse_go_struct(lines, i, end_idx, after_type, ctx);
            i = end_idx + 1;
            continue;
        }

        if let Some(after_func) = text.strip_prefix("func ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_go_func(lines, i, end_idx, after_func, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn parse_go_struct(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_type: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_type);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line.text.trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        // Strip backtick struct tags
        let without_tag = match trimmed.split_once('`') {
            Some((left, _)) => left.trim(),
            None => trimmed,
        };
        let parts: Vec<&str> = without_tag.split_whitespace().collect();
        if parts.len() >= 2 {
            let raw_ty = parts[parts.len() - 1];
            let names_part = parts[..parts.len() - 1].join(" ");
            for raw_name in names_part.split(',') {
                let fname = sanitize_gift_ident(raw_name.trim());
                if !fname.is_empty() {
                    let ty = ctx.canonicalize_type(raw_ty, line.number, &clean_name);
                    fields.push(LiftedField { name: fname, ty });
                }
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_go_func(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_func: &str,
    ctx: &mut LiftContext,
) {
    let mut params = Vec::new();
    let mut rest = after_func.trim();

    // Optional method receiver `(r *Recv)`
    if rest.starts_with('(')
        && let Some((recv_group, after_recv)) = split_leading_paren_group(rest)
    {
        let recv_parts: Vec<&str> = recv_group.split_whitespace().collect();
        if recv_parts.len() >= 2 {
            let rname = sanitize_gift_ident(recv_parts[0]);
            let rty = ctx.canonicalize_type(recv_parts[1], lines[start_idx].number, &rname);
            params.push(LiftedParam {
                name: rname,
                ty: rty,
            });
        }
        rest = after_recv.trim();
    }

    let fn_name = extract_leading_ident(rest);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);

    let after_name = rest[fn_name.len()..].trim();
    let mut ret_str = "";
    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        let mut parsed_go_params =
            parse_go_param_list(param_group, lines[start_idx].number, &clean_fn_name, ctx);
        params.append(&mut parsed_go_params);
        ret_str = tail.trim().trim_end_matches('{').trim();
    }

    let return_type = if ret_str.is_empty() {
        None
    } else {
        let ret_clean = ret_str.trim_start_matches('(').trim_end_matches(')').trim();
        let first_ret = match ret_clean.split_once(',') {
            Some((left, _)) => left.trim(),
            None => ret_clean,
        };
        if first_ret.is_empty() {
            None
        } else {
            Some(ctx.canonicalize_type(first_ret, lines[start_idx].number, &clean_fn_name))
        }
    };

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let body = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

fn parse_go_param_list(
    param_group: &str,
    source_line: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedParam> {
    let raw_items = split_top_level_commas(param_group);
    let mut pending_names: Vec<String> = Vec::new();
    let mut out = Vec::new();

    for item in raw_items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 {
            let raw_ty = parts[parts.len() - 1];
            let ty = ctx.canonicalize_type(raw_ty, source_line, symbol);
            for prev in pending_names.drain(..) {
                out.push(LiftedParam {
                    name: prev,
                    ty: ty.clone(),
                });
            }
            out.push(LiftedParam {
                name: sanitize_gift_ident(parts[0]),
                ty,
            });
        } else if parts.len() == 1 {
            pending_names.push(sanitize_gift_ident(parts[0]));
        }
    }

    for leftover in pending_names {
        out.push(LiftedParam {
            name: leftover,
            ty: "Int".to_owned(),
        });
    }
    out
}

// ============================================================================
// TypeScript Lifter
// ============================================================================

pub(super) fn lift_typescript(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with("import ") {
            i += 1;
            continue;
        }

        let stripped = text
            .trim_start_matches("export ")
            .trim_start_matches("default ")
            .trim();

        if stripped.starts_with("let ") || stripped.starts_with("var ") {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "top-level mutable binding requires explicit state parameter",
            );
            i += 1;
            continue;
        }

        if let Some(after_iface) = stripped.strip_prefix("interface ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_interface(lines, i, end_idx, after_iface, ctx);
            i = end_idx + 1;
            continue;
        }

        if let Some(after_type) = stripped.strip_prefix("type ")
            && after_type.contains('{')
        {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_interface(lines, i, end_idx, after_type, ctx);
            i = end_idx + 1;
            continue;
        }

        if stripped.starts_with("function ") || stripped.starts_with("async function ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_function(lines, i, end_idx, stripped, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn parse_ts_interface(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_kw: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_kw);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line
            .text
            .trim()
            .trim_end_matches(';')
            .trim_end_matches(',')
            .trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        let cleaned = trimmed.trim_start_matches("readonly ").trim();
        if let Some((fname_raw, fty_raw)) = cleaned.split_once(':') {
            let optional = fname_raw.trim().ends_with('?');
            let fname = sanitize_gift_ident(fname_raw.trim().trim_end_matches('?'));
            let base_ty = ctx.canonicalize_type(fty_raw.trim(), line.number, &clean_name);
            let ty = if optional && !base_ty.starts_with("Option<") {
                format!("Option<{base_ty}>")
            } else {
                base_ty
            };
            if !fname.is_empty() {
                fields.push(LiftedField { name: fname, ty });
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_ts_function(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    header: &str,
    ctx: &mut LiftContext,
) {
    let after_fn = header
        .trim_start_matches("async ")
        .trim_start_matches("function ")
        .trim();
    let fn_name = extract_leading_ident(after_fn);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);
    let after_name = after_fn[fn_name.len()..].trim();

    let mut params = Vec::new();
    let mut return_type = None;

    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        for raw_param in split_top_level_commas(param_group) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((pname_raw, pty_raw)) = trimmed.split_once(':') {
                let optional = pname_raw.trim().ends_with('?');
                let pname = sanitize_gift_ident(pname_raw.trim().trim_end_matches('?'));
                let base_ty = ctx.canonicalize_type(
                    pty_raw.split('=').next().unwrap_or("").trim(),
                    lines[start_idx].number,
                    &clean_fn_name,
                );
                let ty = if optional && !base_ty.starts_with("Option<") {
                    format!("Option<{base_ty}>")
                } else {
                    base_ty
                };
                params.push(LiftedParam { name: pname, ty });
            } else {
                params.push(LiftedParam {
                    name: sanitize_gift_ident(trimmed),
                    ty: "Int".to_owned(),
                });
            }
        }

        let ret_part = tail.trim().trim_end_matches('{').trim();
        if let Some(after_colon) = ret_part.strip_prefix(':') {
            let r = after_colon.trim();
            if !r.is_empty() && r != "void" && r != "undefined" {
                return_type =
                    Some(ctx.canonicalize_type(r, lines[start_idx].number, &clean_fn_name));
            }
        }
    }

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let body = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

// ============================================================================
// Python Lifter
// ============================================================================

pub(super) fn lift_python(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with('@') || text.starts_with("import ") || text.starts_with("from ") {
            i += 1;
            continue;
        }

        if let Some(after_class) = text.strip_prefix("class ") {
            let block_end = find_python_block_end(lines, i);
            parse_python_class(lines, i, block_end, after_class, ctx);
            i = block_end + 1;
            continue;
        }

        if text.starts_with("def ") || text.starts_with("async def ") {
            let block_end = find_python_block_end(lines, i);
            parse_python_def(lines, i, block_end, text, ctx);
            i = block_end + 1;
            continue;
        }

        i += 1;
    }
}

fn find_python_block_end(lines: &[SourceLine], header_idx: usize) -> usize {
    let header_indent = lines[header_idx].indent;
    let mut idx = header_idx + 1;
    while idx < lines.len() {
        if lines[idx].indent <= header_indent {
            return idx - 1;
        }
        idx += 1;
    }
    lines.len().saturating_sub(1)
}

fn parse_python_class(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_class: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_class);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();
    let class_indent = lines[start_idx].indent;

    let mut idx = start_idx + 1;
    while idx <= end_idx {
        let line = &lines[idx];
        let text = line.text.as_str();
        if text.starts_with("def ") || text.starts_with("async def ") {
            let method_end = find_python_block_end(lines, idx);
            parse_python_def(lines, idx, method_end, text, ctx);
            idx = method_end + 1;
            continue;
        }
        if line.indent > class_indent
            && !text.starts_with('@')
            && !text.starts_with("\"\"\"")
            && let Some((fname_raw, rest)) = text.split_once(':')
        {
            let fname = sanitize_gift_ident(fname_raw.trim());
            let fty_raw = match rest.split_once('=') {
                Some((left, _)) => left.trim(),
                None => rest.trim(),
            };
            if !fname.is_empty() && !fty_raw.is_empty() {
                let ty = ctx.canonicalize_type(fty_raw, line.number, &clean_name);
                fields.push(LiftedField { name: fname, ty });
            }
        }
        idx += 1;
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_python_def(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    header: &str,
    ctx: &mut LiftContext,
) {
    let after_def = header
        .trim_start_matches("async ")
        .trim_start_matches("def ")
        .trim();
    let fn_name = extract_leading_ident(after_def);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);
    let after_name = after_def[fn_name.len()..].trim();

    let mut params = Vec::new();
    let mut return_type = None;

    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        for raw_param in split_top_level_commas(param_group) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() || trimmed == "self" || trimmed == "cls" {
                continue;
            }
            if let Some((pname_raw, pty_raw)) = trimmed.split_once(':') {
                let pname = sanitize_gift_ident(pname_raw.trim());
                let ty_clean = match pty_raw.split_once('=') {
                    Some((left, _)) => left.trim(),
                    None => pty_raw.trim(),
                };
                let ty = ctx.canonicalize_type(ty_clean, lines[start_idx].number, &clean_fn_name);
                params.push(LiftedParam { name: pname, ty });
            } else {
                let pname_raw = match trimmed.split_once('=') {
                    Some((left, _)) => left.trim(),
                    None => trimmed,
                };
                params.push(LiftedParam {
                    name: sanitize_gift_ident(pname_raw),
                    ty: "Int".to_owned(),
                });
            }
        }

        let tail_trimmed = tail.trim().trim_end_matches(':').trim();
        if let Some(after_arrow) = tail_trimmed.strip_prefix("->") {
            let r = after_arrow.trim();
            if !r.is_empty() && r != "None" {
                return_type =
                    Some(ctx.canonicalize_type(r, lines[start_idx].number, &clean_fn_name));
            }
        }
    }

    let body_slice = if start_idx < end_idx {
        &lines[start_idx + 1..=end_idx]
    } else {
        &[]
    };
    let body = lift_python_body_statements(body_slice, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

fn lift_python_body_statements(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text == "pass" {
            i += 1;
            continue;
        }

        if let Some(reason) = detect_line_risk(ctx.dialect, text) {
            out.push(ctx.record_hole(line.number, symbol, reason));
            i += 1;
            continue;
        }

        if let Some(cond) = text.strip_prefix("assert ") {
            let clean_cond = sanitize_gift_expr(cond.split(',').next().unwrap_or(cond).trim());
            ctx.lifted_invariants += 1;
            out.push(LiftedStmt::Invariant {
                kind: InvariantKind::Always,
                condition: clean_cond,
            });
            i += 1;
            continue;
        }

        if let Some(cond_raw) = text.strip_prefix("if ") {
            let cond = sanitize_gift_expr(cond_raw.trim_end_matches(':').trim());
            let then_end = find_python_block_end(lines, i);
            let then_slice = if i < then_end {
                &lines[i + 1..=then_end]
            } else {
                &[]
            };
            let then_branch = lift_python_body_statements(then_slice, symbol, ctx);

            let mut next_idx = then_end + 1;
            let mut else_branch = Vec::new();
            if next_idx < lines.len() && lines[next_idx].indent == line.indent {
                let next_text = lines[next_idx].text.as_str();
                if next_text.starts_with("else:") {
                    let else_end = find_python_block_end(lines, next_idx);
                    let else_slice = if next_idx < else_end {
                        &lines[next_idx + 1..=else_end]
                    } else {
                        &[]
                    };
                    else_branch = lift_python_body_statements(else_slice, symbol, ctx);
                    next_idx = else_end + 1;
                } else if let Some(elif_cond_raw) = next_text.strip_prefix("elif ") {
                    let elif_end = find_python_block_end(lines, next_idx);
                    let elif_cond = sanitize_gift_expr(elif_cond_raw.trim_end_matches(':').trim());
                    let elif_slice = if next_idx < elif_end {
                        &lines[next_idx + 1..=elif_end]
                    } else {
                        &[]
                    };
                    let elif_then = lift_python_body_statements(elif_slice, symbol, ctx);
                    let mut after_elif = elif_end + 1;
                    let mut elif_else = Vec::new();
                    if after_elif < lines.len()
                        && lines[after_elif].indent == line.indent
                        && lines[after_elif].text.starts_with("else:")
                    {
                        let final_end = find_python_block_end(lines, after_elif);
                        let final_slice = if after_elif < final_end {
                            &lines[after_elif + 1..=final_end]
                        } else {
                            &[]
                        };
                        elif_else = lift_python_body_statements(final_slice, symbol, ctx);
                        after_elif = final_end + 1;
                    }
                    else_branch.push(LiftedStmt::When {
                        condition: elif_cond,
                        then_branch: elif_then,
                        else_branch: elif_else,
                    });
                    next_idx = after_elif;
                }
            }

            out.push(LiftedStmt::When {
                condition: cond,
                then_branch,
                else_branch,
            });
            i = next_idx;
            continue;
        }

        if let Some(after_for) = text.strip_prefix("for ") {
            let for_end = find_python_block_end(lines, i);
            let header_clean = after_for.trim_end_matches(':').trim();
            if let Some((var_raw, iter_raw)) = header_clean.split_once(" in ") {
                let var = sanitize_gift_ident(var_raw.trim());
                let iterable = lift_python_iterable(iter_raw.trim());
                let body_slice = if i < for_end {
                    &lines[i + 1..=for_end]
                } else {
                    &[]
                };
                let body = lift_python_body_statements(body_slice, symbol, ctx);
                out.push(LiftedStmt::ForBounded {
                    var,
                    iterable,
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    line.number,
                    symbol,
                    "unrecognized loop header requires explicit bound",
                ));
            }
            i = for_end + 1;
            continue;
        }

        if text.starts_with("while ") {
            let while_end = find_python_block_end(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unbounded while loop requires explicit finite bound",
            ));
            i = while_end + 1;
            continue;
        }

        if text == "break" {
            out.push(LiftedStmt::Break);
            i += 1;
            continue;
        }

        if text == "continue" {
            out.push(LiftedStmt::Continue);
            i += 1;
            continue;
        }

        if let Some(ret_expr) = text.strip_prefix("return ") {
            out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            i += 1;
            continue;
        }

        if text == "return" {
            i += 1;
            continue;
        }

        if let Some((lhs, rhs)) = split_assignment(text) {
            let lhs_name = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(lhs_name) {
                out.push(LiftedStmt::Bind {
                    name: sanitize_gift_ident(lhs_name),
                    value: sanitize_gift_expr(rhs.trim()),
                });
                i += 1;
                continue;
            }
        }

        out.push(LiftedStmt::Expr(sanitize_gift_expr(text)));
        i += 1;
    }

    out
}

fn lift_python_iterable(raw: &str) -> String {
    if raw.trim().starts_with("range(")
        && let Some(inner) = extract_paren_group(raw)
    {
        let args = split_top_level_commas(inner);
        if args.len() == 1 {
            return format!("0..{}", sanitize_gift_expr(args[0].trim()));
        }
        if args.len() >= 2 {
            return format!(
                "{}..{}",
                sanitize_gift_expr(args[0].trim()),
                sanitize_gift_expr(args[1].trim())
            );
        }
    }
    sanitize_gift_expr(raw)
}

// ============================================================================
// C Lifter
// ============================================================================

pub(super) fn lift_c(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with('#') {
            i += 1;
            continue;
        }

        if text.starts_with("typedef struct") || text.starts_with("struct ") {
            if text.contains('{') {
                let end_idx = find_matching_brace_block(lines, i);
                parse_c_struct(lines, i, end_idx, ctx);
                i = end_idx + 1;
                continue;
            }
            i += 1;
            continue;
        }

        if text.starts_with("extern ")
            || (!text.contains('(')
                && text.contains('=')
                && text.ends_with(';')
                && !text.starts_with("const "))
        {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "global mutable C variable requires explicit state passing",
            );
            i += 1;
            continue;
        }

        if is_c_fn_header(text) {
            let end_idx = find_matching_brace_block(lines, i);
            parse_c_fn(lines, i, end_idx, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn is_c_fn_header(text: &str) -> bool {
    if !text.contains('(') || !text.contains(')') {
        return false;
    }
    if text.ends_with(';') {
        return false;
    }
    let first = text.split_whitespace().next().unwrap_or("");
    !matches!(
        first,
        "if" | "else" | "for" | "while" | "switch" | "return" | "typedef" | "struct"
    )
}

fn parse_c_struct(lines: &[SourceLine], start_idx: usize, end_idx: usize, ctx: &mut LiftContext) {
    let start_text = lines[start_idx].text.as_str();
    let end_text = lines[end_idx].text.as_str();

    let name = if start_text.starts_with("typedef struct") {
        let after_brace = match end_text.rsplit_once('}') {
            Some((_, right)) => right.trim().trim_end_matches(';').trim(),
            None => "",
        };
        if !after_brace.is_empty() {
            extract_leading_ident(after_brace)
        } else {
            extract_leading_ident(start_text.trim_start_matches("typedef struct").trim())
        }
    } else {
        extract_leading_ident(start_text.trim_start_matches("struct").trim())
    };

    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line.text.trim().trim_end_matches(';').trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        if let Some((raw_ty, raw_name)) = split_c_decl_type_and_name(trimmed) {
            let ty = ctx.canonicalize_type(raw_ty, line.number, &clean_name);
            fields.push(LiftedField {
                name: sanitize_gift_ident(raw_name),
                ty,
            });
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_c_fn(lines: &[SourceLine], start_idx: usize, end_idx: usize, ctx: &mut LiftContext) {
    let header = lines[start_idx].text.as_str();
    let Some((before_paren, rest)) = header.split_once('(') else {
        return;
    };
    let cleaned_before = before_paren
        .trim()
        .trim_start_matches("static ")
        .trim_start_matches("inline ")
        .trim_start_matches("extern ")
        .trim();

    let Some((raw_ret, raw_name)) = split_c_decl_type_and_name(cleaned_before) else {
        return;
    };
    let clean_fn_name = sanitize_gift_ident(raw_name);

    let mut body = Vec::new();
    let return_type = if raw_ret.trim() == "void" {
        None
    } else {
        if raw_ret.contains('*') && !is_c_string_type(raw_ret) {
            body.push(ctx.record_hole(
                lines[start_idx].number,
                &clean_fn_name,
                "raw pointer in C signature requires manual verification",
            ));
        }
        Some(ctx.canonicalize_type(raw_ret, lines[start_idx].number, &clean_fn_name))
    };

    let mut params = Vec::new();
    let param_str = match rest.split_once(')') {
        Some((left, _)) => left.trim(),
        None => "",
    };
    if !param_str.is_empty() && param_str != "void" {
        for raw_param in split_top_level_commas(param_str) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.contains('*') && !is_c_string_type(trimmed) {
                body.push(ctx.record_hole(
                    lines[start_idx].number,
                    &clean_fn_name,
                    "raw pointer parameter requires manual verification",
                ));
            }
            if let Some((pty, pname)) = split_c_decl_type_and_name(trimmed) {
                let ty = ctx.canonicalize_type(pty, lines[start_idx].number, &clean_fn_name);
                params.push(LiftedParam {
                    name: sanitize_gift_ident(pname),
                    ty,
                });
            }
        }
    }

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let mut lifted = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);
    body.append(&mut lifted);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

pub(super) fn split_c_decl_type_and_name(decl: &str) -> Option<(&str, &str)> {
    let trimmed = decl.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut end = bytes.len();
    // Strip array suffix `[N]`
    if let Some(bracket_pos) = trimmed.rfind('[') {
        end = bracket_pos;
    }
    let without_arr = trimmed[..end].trim();
    let mut name_start = without_arr.len();
    for (idx, ch) in without_arr.char_indices().rev() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            name_start = idx;
        } else {
            break;
        }
    }
    if name_start == without_arr.len() {
        return None;
    }
    let name = without_arr[name_start..].trim();
    let ty = without_arr[..name_start].trim();
    if name.is_empty() || ty.is_empty() {
        return None;
    }
    Some((ty, name))
}
