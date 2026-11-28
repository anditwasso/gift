//! @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::fmt::Write as _;

use super::dialect_lifters::split_c_decl_type_and_name;
use super::*;

// ============================================================================
// Shared Brace-Language Body Lifter (Rust, Go, TypeScript, C)
// ============================================================================

fn extract_first_balanced_brace_block(s: &str) -> Option<(&str, &str)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let raw_chars: Vec<char> = chars.iter().map(|&(_, c)| c).collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut open_byte: Option<usize> = None;

    for (idx, &(byte_pos, ch)) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            if in_single {
                in_single = false;
            } else if char_literal_end(&raw_chars, idx).is_some() {
                in_single = true;
            }
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if !in_single && !in_double {
            if ch == '{' {
                if depth == 0 {
                    open_byte = Some(byte_pos);
                }
                depth += 1;
            } else if ch == '}' && depth > 0 {
                depth -= 1;
                if depth == 0 {
                    let start = open_byte?;
                    return Some((&s[start + 1..byte_pos], &s[byte_pos + 1..]));
                }
            }
        }
    }
    None
}

pub(super) fn collect_brace_body_lines(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
) -> Vec<SourceLine> {
    if start_idx > end_idx || start_idx >= lines.len() {
        return Vec::new();
    }
    if start_idx == end_idx {
        if let Some((inner, _)) = extract_first_balanced_brace_block(&lines[start_idx].text) {
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                return vec![SourceLine {
                    number: lines[start_idx].number,
                    indent: lines[start_idx].indent + 4,
                    text: trimmed.to_owned(),
                }];
            }
        }
        return Vec::new();
    }
    let mut out = Vec::new();
    for line in &lines[start_idx + 1..end_idx] {
        out.push(line.clone());
    }
    out
}

pub(super) fn lift_brace_body_statements(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text == "{" || text == "}" {
            i += 1;
            continue;
        }

        // Unsafe block spans multiple lines -> emit one hole for the block
        if text.starts_with("unsafe {") || text == "unsafe {" {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unsafe block requires manual verification",
            ));
            i = block_end + 1;
            continue;
        }

        if let Some(reason) = detect_line_risk(ctx.dialect, text) {
            out.push(ctx.record_hole(line.number, symbol, reason));
            if text.contains('{') && !text.contains('}') {
                let block_end = find_matching_brace_block(lines, i);
                i = block_end + 1;
            } else {
                i += 1;
            }
            continue;
        }

        if let Some((kind, cond)) = extract_invariant_stmt(text) {
            ctx.lifted_invariants += 1;
            out.push(LiftedStmt::Invariant {
                kind,
                condition: sanitize_gift_expr(&cond),
            });
            i += 1;
            continue;
        }

        // Unbounded loops
        if text.starts_with("loop {")
            || text == "for {"
            || text.starts_with("while true")
            || text.starts_with("while (true)")
            || text.starts_with("while (1)")
        {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unbounded loop requires explicit finite bound",
            ));
            i = block_end + 1;
            continue;
        }

        if text.starts_with("while ") || text.starts_with("while(") {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "while loop requires explicit termination bound",
            ));
            i = block_end + 1;
            continue;
        }

        // Bounded `for` loops
        if text.starts_with("for ") || text.starts_with("for(") {
            let block_end = find_matching_brace_block(lines, i);
            let inner_lines = collect_brace_body_lines(lines, i, block_end);
            if let Some((var, iterable)) = parse_bounded_for_header(ctx.dialect, text) {
                let body = lift_brace_body_statements(&inner_lines, symbol, ctx);
                out.push(LiftedStmt::ForBounded {
                    var,
                    iterable,
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    line.number,
                    symbol,
                    "for loop without static bound requires verification",
                ));
            }
            i = block_end + 1;
            continue;
        }

        // `if` / `else if` / `else`
        if text.starts_with("if ") || text.starts_with("if(") {
            let (stmt, next_idx) = lift_brace_if_chain(lines, i, symbol, ctx);
            out.push(stmt);
            i = next_idx;
            continue;
        }

        let trimmed_semi = text.trim_end_matches(';').trim();

        if trimmed_semi == "break" {
            out.push(LiftedStmt::Break);
            i += 1;
            continue;
        }

        if trimmed_semi == "continue" {
            out.push(LiftedStmt::Continue);
            i += 1;
            continue;
        }

        if let Some(ret_expr) = trimmed_semi.strip_prefix("return ") {
            out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            i += 1;
            continue;
        }

        if trimmed_semi == "return" {
            i += 1;
            continue;
        }

        if let Some((var_name, rhs)) = parse_local_binding(ctx.dialect, trimmed_semi) {
            out.push(LiftedStmt::Bind {
                name: sanitize_gift_ident(&var_name),
                value: sanitize_gift_expr(&rhs),
            });
            i += 1;
            continue;
        }

        out.push(LiftedStmt::Expr(sanitize_gift_expr(trimmed_semi)));
        i += 1;
    }

    out
}

fn lift_brace_if_chain(
    lines: &[SourceLine],
    start_idx: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let header = lines[start_idx].text.as_str();
    let cond = extract_if_condition(header);
    let then_end = find_matching_brace_block(lines, start_idx);
    let then_lines = collect_brace_body_lines(lines, start_idx, then_end);
    let then_branch = lift_brace_body_statements(&then_lines, symbol, ctx);

    let mut else_branch = Vec::new();
    let mut next_idx = then_end + 1;

    // Check single-line `if ... { ... } else { ... }`, inline `} else {`, or `else` on `then_end + 1`
    let end_text = lines[then_end].text.as_str();
    let inline_single_line_else = if then_end == start_idx {
        extract_first_balanced_brace_block(header).and_then(|(_, trailing)| {
            let trimmed = trailing.trim();
            trimmed.strip_prefix("else").map(str::trim)
        })
    } else {
        None
    };
    if let Some(after_else) = inline_single_line_else {
        if after_else.starts_with("if ") || after_else.starts_with("if(") {
            let synthetic = vec![SourceLine {
                number: lines[start_idx].number,
                indent: lines[start_idx].indent,
                text: after_else.to_owned(),
            }];
            let nested = lift_synthetic_if_chain(&synthetic, symbol, ctx);
            else_branch.push(nested);
        } else if let Some((else_inner, _)) = extract_first_balanced_brace_block(after_else) {
            let trimmed = else_inner.trim();
            if !trimmed.is_empty() {
                let else_lines = vec![SourceLine {
                    number: lines[start_idx].number,
                    indent: lines[start_idx].indent + 4,
                    text: trimmed.to_owned(),
                }];
                else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            }
        }
    } else if let Some(after_else) = extract_inline_else(end_text) {
        if after_else.starts_with("if ") || after_else.starts_with("if(") {
            let synthetic = make_synthetic_if_lines(lines, then_end, after_else);
            let else_end = find_matching_brace_block(lines, then_end);
            let nested = lift_synthetic_if_chain(&synthetic, symbol, ctx);
            else_branch.push(nested);
            next_idx = else_end + 1;
        } else {
            let else_end = find_brace_after_else(lines, then_end);
            let else_lines = collect_brace_body_lines(lines, then_end, else_end);
            else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            next_idx = else_end + 1;
        }
    } else if next_idx < lines.len() {
        let next_text = lines[next_idx].text.as_str();
        if let Some(after_else) = next_text.strip_prefix("else ") {
            let after_else = after_else.trim();
            if after_else.starts_with("if ") || after_else.starts_with("if(") {
                let (nested, after_nested) =
                    lift_brace_if_chain_with_prefix(lines, next_idx, after_else, symbol, ctx);
                else_branch.push(nested);
                next_idx = after_nested;
            } else {
                let else_end = find_matching_brace_block(lines, next_idx);
                let else_lines = collect_brace_body_lines(lines, next_idx, else_end);
                else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
                next_idx = else_end + 1;
            }
        } else if next_text == "else {" || next_text == "else" {
            let else_end = find_matching_brace_block(lines, next_idx);
            let else_lines = collect_brace_body_lines(lines, next_idx, else_end);
            else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            next_idx = else_end + 1;
        }
    }

    (
        LiftedStmt::When {
            condition: sanitize_gift_expr(&cond),
            then_branch,
            else_branch,
        },
        next_idx,
    )
}

fn lift_brace_if_chain_with_prefix(
    lines: &[SourceLine],
    start_idx: usize,
    if_header: &str,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let mut cloned = lines[start_idx..].to_vec();
    if let Some(first) = cloned.first_mut() {
        first.text = if_header.to_owned();
    }
    let (stmt, rel_next) = lift_brace_if_chain(&cloned, 0, symbol, ctx);
    (stmt, start_idx + rel_next)
}

fn make_synthetic_if_lines(
    lines: &[SourceLine],
    else_line_idx: usize,
    after_else: &str,
) -> Vec<SourceLine> {
    let mut cloned = lines[else_line_idx..].to_vec();
    if let Some(first) = cloned.first_mut() {
        first.text = after_else.to_owned();
    }
    cloned
}

fn lift_synthetic_if_chain(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> LiftedStmt {
    let (stmt, _) = lift_brace_if_chain(lines, 0, symbol, ctx);
    stmt
}

fn find_brace_after_else(lines: &[SourceLine], else_line_idx: usize) -> usize {
    // `else_line_idx` looks like `} else {`, so its net brace delta is 0,
    // meaning the newly opened `{` starts at depth 1.
    let mut depth = 1isize;
    let mut idx = else_line_idx + 1;
    while idx < lines.len() {
        depth += brace_delta(&lines[idx].text);
        if depth <= 0 {
            return idx;
        }
        idx += 1;
    }
    lines.len().saturating_sub(1)
}

fn extract_inline_else(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('}') {
        let rest = rest.trim();
        if let Some(after) = rest.strip_prefix("else") {
            let after = after.trim();
            if after.is_empty() || after.starts_with('{') || after.starts_with("if") {
                return Some(after);
            }
        }
    }
    None
}

fn extract_if_condition(header: &str) -> String {
    let without_if = header.trim().trim_start_matches("if").trim();
    let before_brace = match without_if.split_once('{') {
        Some((left, _)) => left.trim(),
        None => without_if,
    };
    strip_outer_parens(before_brace).to_owned()
}

fn parse_bounded_for_header(dialect: SourceDialect, header: &str) -> Option<(String, String)> {
    let without_for = header.trim().trim_start_matches("for").trim();
    let before_brace = match without_for.split_once('{') {
        Some((left, _)) => left.trim(),
        None => without_for,
    };
    let inner = strip_outer_parens(before_brace).trim();

    // Rust: `for x in 0..n`
    if matches!(dialect, SourceDialect::Rust)
        && let Some((var, iter)) = inner.split_once(" in ")
    {
        return Some((
            sanitize_gift_ident(var.trim()),
            sanitize_gift_expr(iter.trim()),
        ));
    }

    // TypeScript: `for (const x of items)`
    if matches!(dialect, SourceDialect::TypeScript)
        && let Some((lhs, iter)) = inner.split_once(" of ")
    {
        let var = lhs
            .trim()
            .trim_start_matches("const ")
            .trim_start_matches("let ")
            .trim_start_matches("var ")
            .trim();
        return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
    }

    // Go: `for _, x := range items` or `for i := range items`
    if matches!(dialect, SourceDialect::Go)
        && let Some((lhs, iter)) = inner.split_once("range ")
    {
        let lhs_clean = lhs
            .trim()
            .trim_end_matches(":=")
            .trim_end_matches('=')
            .trim();
        let var = match lhs_clean.split_once(',') {
            Some((_, second)) => second.trim(),
            None => lhs_clean,
        };
        return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
    }

    // C-style three-clause `for (int i = 0; i < n; i++)` / Go `for i := 0; i < n; i++` / TS `for (let i = 0; i < n; i++)`
    let clauses: Vec<&str> = inner.split(';').map(str::trim).collect();
    if clauses.len() == 3 {
        let init = clauses[0];
        let cond = clauses[1];

        let (var_raw, start_raw) = if let Some((l, r)) = init.split_once(":=") {
            (l.trim(), r.trim())
        } else if let Some((l, r)) = init.split_once('=') {
            let var_token = l.split_whitespace().last().unwrap_or("i");
            (var_token, r.trim())
        } else {
            return None;
        };

        let upper_raw = if let Some((_, rhs)) = cond.split_once("<=") {
            format!("{} + 1", rhs.trim())
        } else if let Some((_, rhs)) = cond.split_once('<') {
            rhs.trim().to_owned()
        } else {
            return None;
        };

        let var = sanitize_gift_ident(var_raw);
        let iterable = format!(
            "{}..{}",
            sanitize_gift_expr(start_raw),
            sanitize_gift_expr(&upper_raw)
        );
        return Some((var, iterable));
    }

    None
}

pub(super) fn parse_local_binding(dialect: SourceDialect, stmt: &str) -> Option<(String, String)> {
    match dialect {
        SourceDialect::Rust => {
            let after_let = stmt.strip_prefix("let ")?;
            let after_mut = after_let
                .trim()
                .strip_prefix("mut ")
                .unwrap_or(after_let)
                .trim();
            let (lhs, rhs) = split_assignment(after_mut)?;
            let var = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(var) {
                return Some((var.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::Go => {
            if let Some((lhs, rhs)) = stmt.split_once(":=") {
                let var = lhs.trim();
                if is_simple_ident(var) {
                    return Some((var.to_owned(), rhs.trim().to_owned()));
                }
            }
            if let Some(after_var) = stmt.strip_prefix("var ")
                && let Some((lhs, rhs)) = split_assignment(after_var)
            {
                let var = lhs.split_whitespace().next().unwrap_or("");
                if is_simple_ident(var) {
                    return Some((var.to_owned(), rhs.trim().to_owned()));
                }
            }
            None
        }
        SourceDialect::TypeScript => {
            let after_kw = stmt
                .strip_prefix("const ")
                .or_else(|| stmt.strip_prefix("let "))
                .or_else(|| stmt.strip_prefix("var "))?;
            let (lhs, rhs) = split_assignment(after_kw)?;
            let var = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(var) {
                return Some((var.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::C => {
            let (lhs, rhs) = split_assignment(stmt)?;
            let lhs_clean = lhs.trim();
            if lhs_clean.contains(' ') {
                let (_, name) = split_c_decl_type_and_name(lhs_clean)?;
                if is_simple_ident(name) {
                    return Some((name.to_owned(), rhs.trim().to_owned()));
                }
            } else if is_simple_ident(lhs_clean) {
                return Some((lhs_clean.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::Python => None,
    }
}

pub(super) fn extract_invariant_stmt(text: &str) -> Option<(InvariantKind, String)> {
    let trimmed = text.trim().trim_end_matches(';').trim();

    if let Some(arg) = extract_call_arg(trimmed, "assert!")
        .or_else(|| extract_call_arg(trimmed, "debug_assert!"))
        .or_else(|| extract_call_arg(trimmed, "assert"))
        .or_else(|| extract_call_arg(trimmed, "require"))
        .or_else(|| extract_call_arg(trimmed, "console.assert"))
    {
        let cond = arg.split(',').next().unwrap_or(arg).trim();
        return Some((InvariantKind::Always, cond.to_owned()));
    }

    if let Some(arg) = extract_call_arg(trimmed, "invariant") {
        let cond = arg.split(',').next().unwrap_or(arg).trim();
        return Some((InvariantKind::Keep, cond.to_owned()));
    }

    if let Some(arg) = extract_call_arg(trimmed, "assert_eq!") {
        let parts = split_top_level_commas(arg);
        if parts.len() >= 2 {
            return Some((
                InvariantKind::Always,
                format!("{} == {}", parts[0].trim(), parts[1].trim()),
            ));
        }
    }

    if let Some(arg) = extract_call_arg(trimmed, "assert_ne!") {
        let parts = split_top_level_commas(arg);
        if parts.len() >= 2 {
            return Some((
                InvariantKind::Always,
                format!("{} != {}", parts[0].trim(), parts[1].trim()),
            ));
        }
    }

    None
}

// ============================================================================
// Conservative Risk & Impurity Detector
// ============================================================================

pub(super) fn detect_line_risk(dialect: SourceDialect, text: &str) -> Option<&'static str> {
    match dialect {
        SourceDialect::Rust => {
            if text.contains("unsafe ") || text.contains("unsafe{") {
                return Some("unsafe block requires manual verification");
            }
            if text.contains("*mut ")
                || text.contains("*const ")
                || text.contains(".as_ptr(")
                || text.contains(".as_mut_ptr(")
            {
                return Some("raw pointer operation requires manual verification");
            }
            if text.contains("static mut ") {
                return Some("global mutable state requires explicit state passing");
            }
            if text.contains("transmute") || text.contains(" as *") {
                return Some("unchecked cast requires manual verification");
            }
            if text.contains("downcast_ref") || text.contains("downcast_mut") {
                return Some("dynamic reflection requires explicit typed dispatch");
            }
            if text.contains(concat!(".un", "wrap(")) || text.contains(concat!(".ex", "pect(")) {
                return Some("fallible call without error handling requires verification");
            }
            if text.contains(concat!("pan", "ic!("))
                || text.contains(concat!("unreach", "able!("))
                || text.contains(concat!("to", "do!("))
                || text.contains(concat!("unimple", "mented!("))
            {
                return Some("explicit trap call requires total fallback");
            }
        }
        SourceDialect::Go => {
            if text.contains("unsafe.Pointer")
                || text.contains("unsafe.Sizeof")
                || text.contains("unsafe.Offsetof")
            {
                return Some("unsafe pointer operation requires manual verification");
            }
            if text.contains("reflect.") {
                return Some("dynamic reflection requires explicit typed dispatch");
            }
            if text.contains(concat!("pan", "ic(")) {
                return Some("unhandled trap call requires total fallback");
            }
            if text.contains(".(") && !text.contains(", ok") {
                return Some("unchecked type assertion requires checked match");
            }
        }
        SourceDialect::TypeScript => {
            if text.contains(" as any") || text.contains(" as unknown") || text.contains("<any>") {
                return Some("unchecked cast requires explicit type refinement");
            }
            if text.contains("eval(") || text.contains("Reflect.") || text.contains("new Function(")
            {
                return Some("dynamic reflection or eval requires static replacement");
            }
            if text.contains("globalThis.") || text.contains("window.") {
                return Some("global mutable state requires explicit parameter passing");
            }
            if text.starts_with("throw ") || text.contains(" throw ") {
                return Some("unhandled exception throw requires explicit Option or check");
            }
        }
        SourceDialect::Python => {
            if text.starts_with("global ") {
                return Some("global mutable state requires explicit parameter passing");
            }
            if text.contains("eval(")
                || text.contains("exec(")
                || text.contains("getattr(")
                || text.contains("setattr(")
                || text.contains("globals(")
                || text.contains("__import__(")
            {
                return Some("dynamic reflection or eval requires static replacement");
            }
            if text.starts_with("raise ") || text == "raise" {
                return Some("unhandled exception raise requires explicit Option or check");
            }
        }
        SourceDialect::C => {
            if text.contains("asm(") || text.contains("__asm__") || text.contains("volatile ") {
                return Some("low-level inline assembly or volatile access requires verification");
            }
            if text.contains("void*")
                || text.contains("void *")
                || text.contains("malloc(")
                || text.contains("free(")
                || text.contains("memcpy(")
                || text.contains("memmove(")
                || text.contains("strcpy(")
                || text.contains("gets(")
                || text.contains("*(")
            {
                return Some("raw pointer or manual memory operation requires verification");
            }
            if text.contains("(int*)")
                || text.contains("(char*)")
                || text.contains("(void*)")
                || text.contains("(uintptr_t)")
            {
                return Some("unchecked pointer cast requires manual verification");
            }
            if text.contains("abort(") || text.contains("exit(") {
                return Some("process termination call requires total fallback");
            }
        }
    }
    None
}

// ============================================================================
// P-1 22-Keyword Gift Code Emitter
// ============================================================================

pub(super) fn emit_gift_module(ctx: &LiftContext) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Lifted P-1 module: {} (dialect: {})",
        ctx.module_name,
        ctx.dialect.label()
    );

    for inv in &ctx.top_invariants {
        let _ = writeln!(out, "always {inv}");
    }

    for ty in &ctx.types {
        out.push('\n');
        if ty.invariants.is_empty() {
            let mut field_parts = Vec::with_capacity(ty.fields.len());
            for f in &ty.fields {
                field_parts.push(format!("{}: {}", f.name, f.ty));
            }
            let _ = writeln!(out, "type {}({})", ty.name, field_parts.join(", "));
        } else {
            let _ = writeln!(out, "type {} {{", ty.name);
            for f in &ty.fields {
                let _ = writeln!(out, "  {}: {}", f.name, f.ty);
            }
            for inv in &ty.invariants {
                let _ = writeln!(out, "  keep {inv}");
            }
            out.push_str("}\n");
        }
    }

    for func in &ctx.functions {
        out.push('\n');
        let mut param_parts = Vec::with_capacity(func.params.len());
        for p in &func.params {
            param_parts.push(format!("{}: {}", p.name, p.ty));
        }
        match &func.return_type {
            Some(ret) => {
                let _ = writeln!(
                    out,
                    "fn {}({}) -> {ret} {{",
                    func.name,
                    param_parts.join(", ")
                );
            }
            None => {
                let _ = writeln!(out, "fn {}({}) {{", func.name, param_parts.join(", "));
            }
        }

        if func.body.is_empty() {
            let hole_id = compute_hole_id(&ctx.module_name, &func.name, "empty function body");
            let _ = writeln!(
                out,
                "  decide(\"LIFT-HOLE [{}:1]: [{hole_id}] empty function body\")",
                ctx.module_name
            );
        } else {
            emit_stmts(&func.body, 1, &ctx.module_name, &mut out);
        }
        out.push_str("}\n");
    }

    out
}

fn emit_stmts(stmts: &[LiftedStmt], depth: usize, module_name: &str, out: &mut String) {
    let indent = "  ".repeat(depth);
    for stmt in stmts {
        match stmt {
            LiftedStmt::Bind { name, value } => {
                let _ = writeln!(out, "{indent}bind {name} = {value}");
            }
            LiftedStmt::When {
                condition,
                then_branch,
                else_branch,
            } => {
                let _ = writeln!(out, "{indent}when {condition} {{");
                emit_stmts(then_branch, depth + 1, module_name, out);
                if else_branch.is_empty() {
                    let _ = writeln!(out, "{indent}}}");
                } else {
                    let _ = writeln!(out, "{indent}}} else {{");
                    emit_stmts(else_branch, depth + 1, module_name, out);
                    let _ = writeln!(out, "{indent}}}");
                }
            }
            LiftedStmt::ForBounded {
                var,
                iterable,
                body,
            } => {
                let _ = writeln!(out, "{indent}for {var} in {iterable} {{");
                emit_stmts(body, depth + 1, module_name, out);
                let _ = writeln!(out, "{indent}}}");
            }
            LiftedStmt::Invariant { kind, condition } => {
                let kw = match kind {
                    InvariantKind::Always => "always",
                    InvariantKind::Keep => "keep",
                };
                let _ = writeln!(out, "{indent}{kw} {condition}");
            }
            LiftedStmt::Break => {
                let _ = writeln!(out, "{indent}break");
            }
            LiftedStmt::Continue => {
                let _ = writeln!(out, "{indent}continue");
            }
            LiftedStmt::Expr(expr) => {
                if !expr.is_empty() {
                    let _ = writeln!(out, "{indent}{expr}");
                }
            }
            LiftedStmt::DecideHole {
                hole_id,
                source_line,
                reason,
            } => {
                let _ = writeln!(
                    out,
                    "{indent}decide(\"LIFT-HOLE [{module_name}:{source_line}]: [{hole_id}] {reason}\")"
                );
            }
        }
    }
}

// ============================================================================
// Content-Addressed Hole Identity (FNV-1a 64-bit)
// ============================================================================

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

pub(super) fn compute_hole_id(module_name: &str, symbol: &str, reason: &str) -> String {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for part in [module_name.as_bytes(), symbol.as_bytes(), reason.as_bytes()] {
        for &byte in part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV1A_64_PRIME);
        }
        hash ^= 0x1f_u64;
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    format!("H-{hash:016x}")
}

// ============================================================================
// Lexical & Sanitization Helpers
// ============================================================================

fn is_forbidden_p1_keyword(word: &str) -> bool {
    for kw in FORBIDDEN_P1_KEYWORDS {
        if word == kw {
            return true;
        }
    }
    false
}

pub(super) fn sanitize_module_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        return "lifted_module".to_owned();
    }
    if is_forbidden_p1_keyword(&out) {
        out.push_str("_mod");
    }
    out
}

pub(super) fn sanitize_gift_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        return "v".to_owned();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, '_');
    }
    if is_forbidden_p1_keyword(&out) {
        out.push_str("_val");
    }
    out
}

pub(super) fn sanitize_type_name(raw: &str) -> String {
    let ident = sanitize_gift_ident(raw);
    let mut chars = ident.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::new();
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            if is_forbidden_p1_keyword(&out) {
                out.push_str("Type");
            }
            out
        }
        None => "Record".to_owned(),
    }
}

pub(super) fn sanitize_hole_reason(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut word = String::new();

    for ch in raw.chars() {
        if ch == '"' || ch == '\n' || ch == '\r' {
            flush_sanitized_reason_word(&mut word, &mut out);
            out.push('\'');
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else {
            flush_sanitized_reason_word(&mut word, &mut out);
            out.push(ch);
        }
    }
    flush_sanitized_reason_word(&mut word, &mut out);
    out
}

fn flush_sanitized_reason_word(word: &mut String, out: &mut String) {
    if word.is_empty() {
        return;
    }
    if is_forbidden_p1_keyword(word) {
        out.push_str(word);
        out.push_str("_item");
    } else {
        out.push_str(word);
    }
    word.clear();
}

pub(super) fn sanitize_gift_expr(raw: &str) -> String {
    let normalized = raw
        .trim()
        .replace("===", "==")
        .replace("!==", "!=")
        .replace("->", ".");

    let mut out = String::with_capacity(normalized.len());
    let mut token = String::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in normalized.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_string {
            out.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            flush_expr_token(&mut token, &mut out);
            in_string = !in_string;
            out.push(ch);
            continue;
        }
        if in_string {
            out.push(ch);
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            flush_expr_token(&mut token, &mut out);
            out.push(ch);
        }
    }
    flush_expr_token(&mut token, &mut out);
    out.trim().to_owned()
}

fn flush_expr_token(token: &mut String, out: &mut String) {
    if token.is_empty() {
        return;
    }
    match token.as_str() {
        "True" => out.push_str("true"),
        "False" => out.push_str("false"),
        "and" => out.push_str("&&"),
        "or" => out.push_str("||"),
        "not" => out.push('!'),
        "nil" | "null" | "undefined" => out.push_str("None"),
        other if is_forbidden_p1_keyword(other) => {
            out.push_str(other);
            out.push_str("_val");
        }
        other => out.push_str(other),
    }
    token.clear();
}

pub(super) fn strip_type_qualifiers(raw: &str) -> String {
    let mut s = raw.trim();
    loop {
        if let Some(rest) = s.strip_prefix("&mut ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix('&') {
            let trimmed = rest.trim();
            if trimmed.starts_with('\'') {
                if let Some((_, after_lt)) = trimmed.split_once(char::is_whitespace) {
                    s = after_lt.trim();
                } else {
                    break;
                }
            } else {
                s = trimmed;
            }
        } else if let Some(rest) = s.strip_prefix("const ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("struct ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("readonly ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("mut ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("impl ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("dyn ") {
            s = rest.trim();
        } else {
            break;
        }
    }
    s.to_owned()
}

pub(super) fn is_c_string_type(raw: &str) -> bool {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    compact == "char*" || compact == "constchar*"
}

pub(super) fn extract_generic_arg<'a>(text: &'a str, prefix: &str, close: char) -> Option<&'a str> {
    let rest = text.strip_prefix(prefix)?;
    rest.strip_suffix(close).map(str::trim)
}

pub(super) fn extract_leading_ident(s: &str) -> String {
    let mut out = String::new();
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            break;
        }
    }
    out
}

pub(super) fn is_simple_ident(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    for ch in chars {
        if !(ch.is_ascii_alphanumeric() || ch == '_') {
            return false;
        }
    }
    true
}

pub(super) fn extract_paren_group(s: &str) -> Option<&str> {
    let open = s.find('(')?;
    let mut depth = 0usize;
    for (offset, ch) in s[open..].char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(&s[open + 1..open + offset]);
            }
        }
    }
    None
}

pub(super) fn split_leading_paren_group(s: &str) -> Option<(&str, &str)> {
    if !s.starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((&s[1..idx], &s[idx + 1..]));
            }
        }
    }
    None
}

fn extract_call_arg<'a>(stmt: &'a str, callee: &str) -> Option<&'a str> {
    let rest = stmt.strip_prefix(callee)?.trim();
    let (inner, after) = split_leading_paren_group(rest)?;
    if after.trim().is_empty() {
        Some(inner.trim())
    } else {
        None
    }
}

fn strip_outer_parens(s: &str) -> &str {
    let mut cur = s.trim();
    while cur.starts_with('(') && cur.ends_with(')') {
        match split_leading_paren_group(cur) {
            Some((inner, _)) => {
                cur = inner.trim();
            }
            _ => break,
        }
    }
    cur
}

pub(super) fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth_paren = 0usize;
    let mut depth_angle = 0usize;
    let mut depth_bracket = 0usize;
    let mut start = 0usize;

    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ',' if depth_paren == 0 && depth_angle == 0 && depth_bracket == 0 => {
                out.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        out.push(&s[start..]);
    }
    out
}

pub(super) fn split_assignment(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let prev = if i > 0 { bytes[i - 1] } else { 0 };
            let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            if prev != b'='
                && prev != b'!'
                && prev != b'<'
                && prev != b'>'
                && prev != b':'
                && next != b'='
            {
                return Some((&s[..i], &s[i + 1..]));
            }
        }
        i += 1;
    }
    None
}
