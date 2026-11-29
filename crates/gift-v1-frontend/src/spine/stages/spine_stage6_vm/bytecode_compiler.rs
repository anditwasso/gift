//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! P-1 bytecode VM compiler (strongly-typed IR and surface-source lowering)
//! and static worst-case fuel budget analyzer (Track 9).

use crate::{BinOp, Block, Expr, Stmt};

use super::p1_executor::{P1VmOp, P1VmProgram};
use super::p1_lexer::{
    count_p1_line_braces, extract_p1_int_consts, extract_p1_loop_bound, line_contains_p1_word,
    strip_leading_p1_keyword, strip_p1_line_comment,
};

/// Computes the deterministic worst-case fuel budget for a P-1 bytecode instruction sequence (saturating arithmetic).
fn compute_p1_fuel_budget(ops: &[P1VmOp]) -> u64 {
    let mut total_fuel: u64 = 0;
    let mut loop_costs: Vec<(u64, u64)> = Vec::new();

    for op in ops {
        match op {
            P1VmOp::LoopEnter(bound) => {
                if let Some(parent) = loop_costs.last_mut() {
                    parent.1 = parent.1.saturating_add(1);
                } else {
                    total_fuel = total_fuel.saturating_add(1);
                }
                loop_costs.push((u64::from(*bound).max(1), 0));
            }
            P1VmOp::LoopContinue => {
                if let Some((iters, body_cost)) = loop_costs.pop() {
                    let loop_total = iters.saturating_mul(body_cost.saturating_add(1));
                    if let Some(parent) = loop_costs.last_mut() {
                        parent.1 = parent.1.saturating_add(loop_total);
                    } else {
                        total_fuel = total_fuel.saturating_add(loop_total);
                    }
                } else {
                    total_fuel = total_fuel.saturating_add(1);
                }
            }
            P1VmOp::LoadConst(_)
            | P1VmOp::CheckInvariant(_)
            | P1VmOp::LoopBreak
            | P1VmOp::ReturnVal
            | P1VmOp::Halt => {
                if let Some(parent) = loop_costs.last_mut() {
                    parent.1 = parent.1.saturating_add(1);
                } else {
                    total_fuel = total_fuel.saturating_add(1);
                }
            }
        }
    }

    while let Some((iters, body_cost)) = loop_costs.pop() {
        let loop_total = iters.saturating_mul(body_cost);
        if let Some(parent) = loop_costs.last_mut() {
            parent.1 = parent.1.saturating_add(loop_total);
        } else {
            total_fuel = total_fuel.saturating_add(loop_total);
        }
    }

    total_fuel.max(ops.len() as u64)
}

fn p1_vm_program_is_empty(program: &crate::Program) -> bool {
    program.records.is_empty()
        && program.enums.is_empty()
        && program.effects.is_empty()
        && program.designs.is_empty()
        && program.functions.is_empty()
        && program.specs.is_empty()
}

fn format_p1_vm_ir_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { raw, .. } => raw.clone(),
        Expr::DurationLit { raw, .. } => raw.clone(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("-({})", format_p1_vm_ir_expr(inner)),
        Expr::UnaryNot(inner) => format!("!({})", format_p1_vm_ir_expr(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "{} {sym} {}",
                format_p1_vm_ir_expr(lhs),
                format_p1_vm_ir_expr(rhs)
            )
        }
        Expr::If { cond, .. } => format!("if {}", format_p1_vm_ir_expr(cond)),
        Expr::Call { name, .. } => format!("{name}(...)"),
        Expr::Perform {
            effect_name, op, ..
        } => format!("{effect_name}.{op}(...)"),
        Expr::RecordLit { type_name, .. } => format!("{type_name}{{...}}"),
        Expr::FieldAccess { target, field } => {
            format!("{}.{field}", format_p1_vm_ir_expr(target))
        }
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}.{variant}"),
        Expr::Match { scrutinee, .. } => format!("match {}", format_p1_vm_ir_expr(scrutinee)),
        Expr::Block(_) => "{...}".to_owned(),
    }
}

fn compile_p1_ir_expr_to_vm(expr: &Expr, ops: &mut Vec<P1VmOp>, errors: &mut Vec<String>) {
    match expr {
        Expr::IntLit(v) => {
            ops.push(P1VmOp::LoadConst(i64::try_from(*v).unwrap_or(i64::MAX)));
        }
        Expr::DecimalLit { mantissa, .. } => {
            ops.push(P1VmOp::LoadConst(
                i64::try_from(*mantissa).unwrap_or(i64::MAX),
            ));
        }
        Expr::DurationLit { millis, .. } => {
            ops.push(P1VmOp::LoadConst(
                i64::try_from(*millis).unwrap_or(i64::MAX),
            ));
        }
        Expr::BoolLit(b) => {
            ops.push(P1VmOp::LoadConst(if *b { 1 } else { 0 }));
        }
        Expr::StrLit(_) | Expr::Var(_) | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            compile_p1_ir_expr_to_vm(inner, ops, errors);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            compile_p1_ir_expr_to_vm(lhs, ops, errors);
            compile_p1_ir_expr_to_vm(rhs, ops, errors);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            compile_p1_ir_expr_to_vm(cond, ops, errors);
            compile_p1_ir_expr_to_vm(then_expr, ops, errors);
            compile_p1_ir_expr_to_vm(else_expr, ops, errors);
        }
        Expr::Call { name, args } => {
            if matches!(name.as_str(), "check" | "always" | "keep" | "never") {
                let clause = args
                    .first()
                    .map(format_p1_vm_ir_expr)
                    .unwrap_or_else(|| "true".to_owned());
                ops.push(P1VmOp::CheckInvariant(format!("{name} {clause}")));
            } else if name == "break" {
                ops.push(P1VmOp::LoopBreak);
            } else if name == "continue" {
                ops.push(P1VmOp::LoopContinue);
            } else {
                for arg in args {
                    compile_p1_ir_expr_to_vm(arg, ops, errors);
                }
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                compile_p1_ir_expr_to_vm(arg, ops, errors);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                compile_p1_ir_expr_to_vm(fexpr, ops, errors);
            }
        }
        Expr::Match { scrutinee, arms } => {
            compile_p1_ir_expr_to_vm(scrutinee, ops, errors);
            for arm in arms {
                compile_p1_ir_expr_to_vm(&arm.body, ops, errors);
            }
        }
        Expr::Block(block) => {
            compile_p1_ir_block_to_vm(block, ops, errors);
        }
    }
}

fn compile_p1_ir_block_to_vm(block: &Block, ops: &mut Vec<P1VmOp>, errors: &mut Vec<String>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } => {
                compile_p1_ir_expr_to_vm(value, ops, errors);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                let bound = match (start, end) {
                    (Expr::IntLit(lo), Expr::IntLit(hi)) => {
                        if hi <= lo {
                            0u32
                        } else {
                            let diff = hi.saturating_sub(*lo);
                            match u32::try_from(diff) {
                                Ok(b) => b,
                                Err(_) => {
                                    errors.push(format!(
                                        "E-VM-P1-LOOP-BOUND-OVERFLOW: IR loop range `{lo}..{hi}` exceeds u32 bound"
                                    ));
                                    0u32
                                }
                            }
                        }
                    }
                    _ => 1u32,
                };
                ops.push(P1VmOp::LoopEnter(bound));
                compile_p1_ir_block_to_vm(body, ops, errors);
                ops.push(P1VmOp::LoopContinue);
            }
            Stmt::Return { value, .. } => {
                compile_p1_ir_expr_to_vm(value, ops, errors);
                ops.push(P1VmOp::ReturnVal);
            }
            Stmt::Expr { expr, .. } => {
                compile_p1_ir_expr_to_vm(expr, ops, errors);
            }
        }
    }
    if let Some(tail) = &block.tail {
        compile_p1_ir_expr_to_vm(tail, ops, errors);
    }
}

/// Directly compiles strongly typed [`crate::Program`] IR into deterministic, fuel-budgeted [`P1VmProgram`] bytecode.
///
/// When `program` contains real IR declarations, walks `specs`, `designs`, `functions`, and
/// `Block`/`Stmt`/`Expr` nodes to emit [`P1VmOp`] instructions without re-parsing `source`;
/// when `program` is empty and `source` is non-empty, falls back to the P-1 surface compiler for compatibility.
pub fn compile_p1_program_to_vm(
    program: &crate::Program,
    source: &str,
) -> Result<P1VmProgram, Vec<String>> {
    if !source.trim().is_empty() {
        crate::unified_cst::validate_p1_zero_overload_surface(source)?;
    }

    if p1_vm_program_is_empty(program) {
        if !source.trim().is_empty() {
            return compile_p1_surface_source_to_vm(source);
        }
        return Err(vec![
            "E-VM-P1-EMPTY-SOURCE: input P-1 program contains no executable code".to_string(),
        ]);
    }

    let mut ops: Vec<P1VmOp> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for spec in &program.specs {
        ops.push(P1VmOp::CheckInvariant(format!("conserves {}", spec.name)));
    }

    for design in &program.designs {
        for st in &design.states {
            ops.push(P1VmOp::LoadConst(
                i64::try_from(st.init).unwrap_or(i64::MAX),
            ));
        }
        for spec in &design.specs {
            match spec {
                crate::DesignSpecItem::Must(expr) => {
                    ops.push(P1VmOp::CheckInvariant(format!(
                        "always {}",
                        format_p1_vm_ir_expr(expr)
                    )));
                }
                crate::DesignSpecItem::ConservesSingle(field) => {
                    ops.push(P1VmOp::CheckInvariant(format!("keep conserves({field})")));
                }
                crate::DesignSpecItem::ConservesPair(a, b) => {
                    ops.push(P1VmOp::CheckInvariant(format!("keep conserves({a}, {b})")));
                }
            }
        }
        for tr in &design.transitions {
            if let Some(guard) = &tr.guard {
                compile_p1_ir_expr_to_vm(guard, &mut ops, &mut errors);
            }
            for (_, expr) in &tr.updates {
                compile_p1_ir_expr_to_vm(expr, &mut ops, &mut errors);
            }
            ops.push(P1VmOp::ReturnVal);
        }
    }

    for func in &program.functions {
        compile_p1_ir_block_to_vm(&func.body, &mut ops, &mut errors);
        if !matches!(ops.last(), Some(P1VmOp::ReturnVal)) {
            ops.push(P1VmOp::ReturnVal);
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    if !matches!(ops.last(), Some(P1VmOp::Halt)) {
        ops.push(P1VmOp::Halt);
    }

    let fuel_budget = compute_p1_fuel_budget(&ops);
    Ok(P1VmProgram { ops, fuel_budget })
}

/// Compiles P-1 source code into a deterministic, statically fuel-budgeted [`P1VmProgram`]
/// (compatibility wrapper delegating to [`compile_p1_program_to_vm`]).
pub fn compile_p1_source_to_vm(source: &str) -> Result<P1VmProgram, Vec<String>> {
    let parsed = crate::parse(source).unwrap_or(crate::Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    compile_p1_program_to_vm(&parsed, source)
}

fn compile_p1_surface_source_to_vm(source: &str) -> Result<P1VmProgram, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();

    if let Err(mut surface_errs) = crate::unified_cst::validate_p1_zero_overload_surface(source) {
        errors.append(&mut surface_errs);
    }

    let mut ops: Vec<P1VmOp> = Vec::new();
    let mut brace_depth: usize = 0;
    let mut loop_brace_depths: Vec<usize> = Vec::new();
    let mut fn_brace_depths: Vec<usize> = Vec::new();
    let mut has_code = false;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_p1_line_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        has_code = true;

        let (opens, closes) = count_p1_line_braces(line);

        // Handle leading closing braces first (e.g., `}`)
        let starts_with_close = line.starts_with('}');
        if starts_with_close {
            if closes > brace_depth {
                errors.push(format!(
                    "E-VM-P1-UNBALANCED-BRACES:{line_no}: unexpected closing brace `}}`"
                ));
                brace_depth = 0;
            } else {
                brace_depth -= closes;
            }

            while loop_brace_depths.last().is_some_and(|&d| brace_depth < d) {
                loop_brace_depths.pop();
                ops.push(P1VmOp::LoopContinue);
            }
            while fn_brace_depths.last().is_some_and(|&d| brace_depth < d) {
                fn_brace_depths.pop();
                ops.push(P1VmOp::ReturnVal);
            }

            let remainder = line.trim_start_matches('}').trim();
            if remainder.is_empty() {
                brace_depth += opens;
                continue;
            }
        }

        // 1. Function / decision entry declaration (`fn` / `decide`)
        if strip_leading_p1_keyword(line, "fn").is_some()
            || strip_leading_p1_keyword(line, "decide").is_some()
        {
            if opens > 0 && closes == 0 {
                brace_depth += opens;
                fn_brace_depths.push(brace_depth);
            } else if opens > 0 && opens == closes {
                // Single-line function body: extract constants inside the body and emit ReturnVal
                if let (Some(l), Some(r)) = (line.find('{'), line.rfind('}'))
                    && r > l
                {
                    let body = line[l + 1..r].trim();
                    for c in extract_p1_int_consts(body) {
                        ops.push(P1VmOp::LoadConst(c));
                    }
                }
                ops.push(P1VmOp::ReturnVal);
            }
            continue;
        }

        // 2. Invariant / contract checks (`always` / `keep` / `never` / `check`)
        let invariant_kw = ["always", "keep", "never", "check"]
            .into_iter()
            .find_map(|kw| strip_leading_p1_keyword(line, kw).map(|rest| (kw, rest)));
        if let Some((kw, rest)) = invariant_kw {
            let clause = rest.trim().trim_end_matches('{').trim();
            if clause.is_empty() {
                errors.push(format!(
                    "E-VM-P1-EMPTY-INVARIANT:{line_no}: `{kw}` assertion missing predicate expression"
                ));
            } else {
                ops.push(P1VmOp::CheckInvariant(format!("{kw} {clause}")));
            }
            if !starts_with_close {
                brace_depth = brace_depth.saturating_add(opens);
                if closes > brace_depth {
                    errors.push(format!(
                        "E-VM-P1-UNBALANCED-BRACES:{line_no}: unexpected closing brace `}}`"
                    ));
                    brace_depth = 0;
                } else {
                    brace_depth -= closes;
                }
            }
            continue;
        }

        // 3. Bounded loop entry (`for ...`)
        if strip_leading_p1_keyword(line, "for").is_some() {
            match extract_p1_loop_bound(line, line_no) {
                Ok(bound) => {
                    ops.push(P1VmOp::LoopEnter(bound));
                    if opens > 0 && closes == 0 {
                        brace_depth += opens;
                        loop_brace_depths.push(brace_depth);
                    } else if opens > 0 && opens == closes {
                        // Single-line loop body
                        if let (Some(l), Some(r)) = (line.find('{'), line.rfind('}'))
                            && r > l
                        {
                            let body = line[l + 1..r].trim();
                            for c in extract_p1_int_consts(body) {
                                ops.push(P1VmOp::LoadConst(c));
                            }
                            if line_contains_p1_word(body, "break") {
                                ops.push(P1VmOp::LoopBreak);
                            }
                        }
                        ops.push(P1VmOp::LoopContinue);
                    } else {
                        loop_brace_depths.push(brace_depth.saturating_add(1));
                    }
                }
                Err(e) => errors.push(e),
            }
            continue;
        }

        // 4. Loop control flow (`break` / `continue`)
        if strip_leading_p1_keyword(line, "break").is_some() || line_contains_p1_word(line, "break")
        {
            if loop_brace_depths.is_empty() {
                errors.push(format!(
                    "E-VM-P1-BREAK-OUTSIDE-LOOP:{line_no}: `break` is only permitted inside a `for` loop"
                ));
            } else {
                ops.push(P1VmOp::LoopBreak);
            }
        } else if strip_leading_p1_keyword(line, "continue").is_some()
            || line_contains_p1_word(line, "continue")
        {
            if loop_brace_depths.is_empty() {
                errors.push(format!(
                    "E-VM-P1-CONTINUE-OUTSIDE-LOOP:{line_no}: `continue` is only permitted inside a `for` loop"
                ));
            } else {
                ops.push(P1VmOp::LoopContinue);
            }
        } else {
            // 5. Ordinary expressions and `bind` statements: extract integer constants
            for c in extract_p1_int_consts(line) {
                ops.push(P1VmOp::LoadConst(c));
            }
        }

        if !starts_with_close {
            brace_depth = brace_depth.saturating_add(opens);
            if closes > brace_depth {
                errors.push(format!(
                    "E-VM-P1-UNBALANCED-BRACES:{line_no}: unexpected closing brace `}}`"
                ));
                brace_depth = 0;
            } else {
                brace_depth -= closes;
            }
            while loop_brace_depths.last().is_some_and(|&d| brace_depth < d) {
                loop_brace_depths.pop();
                ops.push(P1VmOp::LoopContinue);
            }
            while fn_brace_depths.last().is_some_and(|&d| brace_depth < d) {
                fn_brace_depths.pop();
                ops.push(P1VmOp::ReturnVal);
            }
        }
    }

    if !has_code {
        errors
            .push("E-VM-P1-EMPTY-SOURCE: input P-1 source contains no executable code".to_string());
    }

    if brace_depth != 0 {
        errors.push(format!(
            "E-VM-P1-UNBALANCED-BRACES: {brace_depth} unclosed `{{` block(s)"
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    if !matches!(ops.last(), Some(P1VmOp::Halt)) {
        ops.push(P1VmOp::Halt);
    }

    let fuel_budget = compute_p1_fuel_budget(&ops);
    Ok(P1VmProgram { ops, fuel_budget })
}
