//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP;

const ERR_E_OWN_STACK_OVERFLOW_BOUND: &str = "E-OWN-STACK-OVERFLOW-BOUND";
const ERR_E_VER_TERMINATION_UNPROVEN: &str = "E-VER-TERMINATION-UNPROVEN";

use std::collections::{BTreeMap, BTreeSet};

use crate::{Block, Expr, Program, Stmt};

use super::MAX_STATIC_STACK_FRAMES;
use super::collector::FindingCollector;
use super::masking::{is_ident_continue, is_ident_start};

// ============================================================================
// Pass 5: Stack-Depth & Unbounded-Loop Guard
// ============================================================================

fn line_has_termination_bound(raw_lines: &[&str], one_based_line: usize) -> bool {
    let idx = one_based_line.saturating_sub(1);
    let check_line = |text: &str| {
        let lower = text.to_ascii_lowercase();
        lower.contains("max_iters") || lower.contains("decreases")
    };
    if let Some(curr) = raw_lines.get(idx)
        && check_line(curr)
    {
        return true;
    }
    if idx > 0
        && let Some(prev) = raw_lines.get(idx - 1)
        && check_line(prev)
    {
        return true;
    }
    if let Some(next) = raw_lines.get(idx + 1)
        && check_line(next)
    {
        return true;
    }
    false
}

pub(super) fn scan_unbounded_loops(src: &str, masked: &str, collector: &mut FindingCollector) {
    let raw_lines: Vec<&str> = src.lines().collect();

    for (line_idx, line_text) in masked.lines().enumerate() {
        let one_based_line = line_idx + 1;
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;

        while i < len {
            if is_ident_start(chars[i]) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();

                if word == "while" {
                    // Check if the condition is `true` or `(true)`
                    let mut j = i;
                    while j < len && chars[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let mut saw_lparen = false;
                    if j < len && chars[j] == '(' {
                        saw_lparen = true;
                        j += 1;
                        while j < len && chars[j].is_ascii_whitespace() {
                            j += 1;
                        }
                    }
                    if j < len && is_ident_start(chars[j]) {
                        let cond_start = j;
                        while j < len && is_ident_continue(chars[j]) {
                            j += 1;
                        }
                        let cond: String = chars[cond_start..j].iter().collect();
                        if cond == "true" {
                            while j < len && chars[j].is_ascii_whitespace() {
                                j += 1;
                            }
                            let closed_ok = !saw_lparen || (j < len && chars[j] == ')');
                            if closed_ok && !line_has_termination_bound(&raw_lines, one_based_line)
                            {
                                collector.push(
                                    ERR_E_VER_TERMINATION_UNPROVEN,
                                    one_based_line,
                                    start + 1,
                                    "unbounded `while true` loop requires a `max_iters` or `decreases` termination bound",
                                );
                            }
                        }
                    }
                } else if word == "loop" {
                    let mut j = i;
                    while j < len && chars[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < len
                        && chars[j] == '{'
                        && !line_has_termination_bound(&raw_lines, one_based_line)
                    {
                        collector.push(
                            ERR_E_VER_TERMINATION_UNPROVEN,
                            one_based_line,
                            start + 1,
                            "unbounded `loop` requires a `max_iters` or `decreases` termination bound",
                        );
                    }
                }
            } else {
                i += 1;
            }
        }
    }
}

pub(super) fn check_static_stack_depth(prog: &Program, collector: &mut FindingCollector) {
    let mut fn_spans: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut call_graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for func in &prog.functions {
        fn_spans.insert(
            func.name.clone(),
            (func.span.line.max(1), func.span.col.max(1)),
        );
        let mut callees = BTreeSet::new();
        collect_calls_in_block(&func.body, &mut callees);
        call_graph.insert(func.name.clone(), callees);

        // Detect unconditional direct self-recursion (guaranteed stack overflow).
        if block_has_unconditional_call_to(&func.body, &func.name) {
            collector.push(
                ERR_E_OWN_STACK_OVERFLOW_BOUND,
                func.span.line.max(1),
                func.span.col.max(1),
                format!(
                    "function `{}` performs unconditional self-recursion without a terminating base case",
                    func.name
                ),
            );
        }
    }

    // Detect mutual recursion cycles and call chains exceeding MAX_STATIC_STACK_FRAMES.
    for func in &prog.functions {
        let mut active = BTreeSet::new();
        let depth = compute_call_depth(&func.name, &call_graph, &mut active);
        match depth {
            CallDepthOutcome::Cycle(target) => {
                let (line, col) = fn_spans
                    .get(&func.name)
                    .copied()
                    .unwrap_or((func.span.line.max(1), func.span.col.max(1)));
                collector.push(
                    ERR_E_OWN_STACK_OVERFLOW_BOUND,
                    line,
                    col,
                    format!(
                        "recursive call cycle `{}` -> `{}` has no statically provable stack bound",
                        func.name, target
                    ),
                );
            }
            CallDepthOutcome::Depth(d) if d > MAX_STATIC_STACK_FRAMES => {
                let (line, col) = fn_spans
                    .get(&func.name)
                    .copied()
                    .unwrap_or((func.span.line.max(1), func.span.col.max(1)));
                collector.push(
                    ERR_E_OWN_STACK_OVERFLOW_BOUND,
                    line,
                    col,
                    format!(
                        "static call depth {} from `{}` exceeds maximum safe stack bound ({})",
                        d, func.name, MAX_STATIC_STACK_FRAMES
                    ),
                );
            }
            CallDepthOutcome::Depth(_) => {}
        }
    }
}

enum CallDepthOutcome {
    Depth(usize),
    Cycle(String),
}

fn compute_call_depth(
    current: &str,
    graph: &BTreeMap<String, BTreeSet<String>>,
    active: &mut BTreeSet<String>,
) -> CallDepthOutcome {
    if !active.insert(current.to_string()) {
        return CallDepthOutcome::Cycle(current.to_string());
    }
    let mut max_child = 0usize;
    if let Some(callees) = graph.get(current) {
        for callee in callees {
            if !graph.contains_key(callee) {
                continue;
            }
            match compute_call_depth(callee, graph, active) {
                CallDepthOutcome::Cycle(c) => {
                    active.remove(current);
                    return CallDepthOutcome::Cycle(c);
                }
                CallDepthOutcome::Depth(d) => {
                    if d > max_child {
                        max_child = d;
                    }
                }
            }
        }
    }
    active.remove(current);
    CallDepthOutcome::Depth(1 + max_child)
}

fn collect_calls_in_block(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        collect_calls_in_stmt(stmt, out);
    }
    if let Some(ref tail) = block.tail {
        collect_calls_in_expr(tail, out);
    }
}

fn collect_calls_in_stmt(stmt: &Stmt, out: &mut BTreeSet<String>) {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } => {
            collect_calls_in_expr(value, out);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_calls_in_expr(start, out);
            collect_calls_in_expr(end, out);
            collect_calls_in_block(body, out);
        }
        Stmt::Return { value, .. } => collect_calls_in_expr(value, out),
        Stmt::Expr { expr, .. } => collect_calls_in_expr(expr, out),
    }
}

fn collect_calls_in_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_calls_in_expr(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_calls_in_expr(lhs, out);
            collect_calls_in_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_calls_in_expr(cond, out);
            collect_calls_in_expr(then_expr, out);
            collect_calls_in_expr(else_expr, out);
        }
        Expr::Call { name, args } => {
            out.insert(name.clone());
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                collect_calls_in_expr(val, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_calls_in_expr(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_calls_in_expr(scrutinee, out);
            for arm in arms {
                collect_calls_in_expr(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_calls_in_block(block, out),
    }
}

fn block_has_unconditional_call_to(block: &Block, fn_name: &str) -> bool {
    for stmt in &block.stmts {
        let hit = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => expr_has_unconditional_call_to(value, fn_name),
            Stmt::Expr { expr, .. } => expr_has_unconditional_call_to(expr, fn_name),
            Stmt::For { start, end, .. } => {
                expr_has_unconditional_call_to(start, fn_name)
                    || expr_has_unconditional_call_to(end, fn_name)
            }
        };
        if hit {
            return true;
        }
    }
    if let Some(ref tail) = block.tail {
        return expr_has_unconditional_call_to(tail, fn_name);
    }
    false
}

fn expr_has_unconditional_call_to(expr: &Expr, fn_name: &str) -> bool {
    match expr {
        Expr::Call { name, args } => {
            name == fn_name
                || args
                    .iter()
                    .any(|arg| expr_has_unconditional_call_to(arg, fn_name))
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            expr_has_unconditional_call_to(inner, fn_name)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            expr_has_unconditional_call_to(lhs, fn_name)
                || expr_has_unconditional_call_to(rhs, fn_name)
        }
        Expr::Block(block) => block_has_unconditional_call_to(block, fn_name),
        Expr::FieldAccess { target, .. } => expr_has_unconditional_call_to(target, fn_name),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, val)| expr_has_unconditional_call_to(val, fn_name)),
        Expr::Perform { args, .. } => args
            .iter()
            .any(|arg| expr_has_unconditional_call_to(arg, fn_name)),
        // Branching expressions (`if`, `match`) can carry a base case.
        Expr::If { cond, .. } => expr_has_unconditional_call_to(cond, fn_name),
        Expr::Match { scrutinee, .. } => expr_has_unconditional_call_to(scrutinee, fn_name),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
    }
}

pub(super) fn scan_loop_control_outside_loop(masked: &str, collector: &mut FindingCollector) {
    let mut brace_depth: usize = 0;
    let mut pending_loop_header = false;
    let mut loop_brace_depths: Vec<usize> = Vec::new();

    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            let ch = chars[i];
            if is_ident_start(ch) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.as_str() {
                    "for" | "while" | "loop" => {
                        pending_loop_header = true;
                    }
                    "break" | "continue" if loop_brace_depths.is_empty() => {
                        collector.push(
                            ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
                            line_idx + 1,
                            start + 1,
                            format!(
                                "loop control `{word}` is not permitted outside an enclosing loop"
                            ),
                        );
                    }
                    _ => {}
                }
            } else {
                match ch {
                    '{' => {
                        brace_depth += 1;
                        if pending_loop_header {
                            loop_brace_depths.push(brace_depth);
                            pending_loop_header = false;
                        }
                    }
                    '}' => {
                        if loop_brace_depths.last() == Some(&brace_depth) {
                            loop_brace_depths.pop();
                        }
                        brace_depth = brace_depth.saturating_sub(1);
                    }
                    ';' => {
                        pending_loop_header = false;
                    }
                    _ => {}
                }
                i += 1;
            }
        }
    }
}
