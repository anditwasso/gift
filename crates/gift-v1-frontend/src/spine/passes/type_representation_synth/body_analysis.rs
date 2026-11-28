//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Design transition and function body interval, guard, and literal analysis.

use super::ast_analysis::{classify_and_record_type, parse_const_usize_type_arg};
use super::family_synth::{
    synthesize_decimal_repr, synthesize_int_repr, synthesize_text_repr, synthesize_time_repr,
};
use super::types::{MemoryZone, TextUsage, TimeKind, TypeReprPlan};
use crate::omega_bitwidth_synth::ValueInterval;
use crate::{BinOp, Block, DesignDecl, Expr, FnDecl, Stmt, Type};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Design & Function Body Analysis
// ============================================================================

pub(super) fn analyze_design(
    design: &DesignDecl,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    for st in &design.states {
        let sym = format!("{}.{}", design.name, st.name);
        let iv = ValueInterval::point(st.init);
        intervals.insert(sym.clone(), iv);
        let _ = classify_and_record_type(
            &sym,
            &st.ty,
            Some(iv),
            MemoryZone::ZoneA,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
    }

    for tr in &design.transitions {
        let mut guard_bounds: BTreeMap<String, ValueInterval> = BTreeMap::new();
        if let Some(guard) = &tr.guard {
            extract_guard_intervals(guard, &mut guard_bounds);
            scan_expr_literals(
                &format!("{}.{}", design.name, tr.cmd_name),
                guard,
                plan,
                seen_symbols,
            );
        }
        let param_sym = format!("{}.{}.{}", design.name, tr.cmd_name, tr.param_name);
        let iv = guard_bounds.get(&tr.param_name).copied();
        if let Some(bound) = iv {
            intervals.insert(param_sym.clone(), bound);
        }
        let _ = classify_and_record_type(
            &param_sym,
            &tr.param_ty,
            iv,
            MemoryZone::ZoneA,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
        for (field, expr) in &tr.updates {
            scan_expr_literals(
                &format!("{}.{}.{}", design.name, tr.cmd_name, field),
                expr,
                plan,
                seen_symbols,
            );
        }
    }
}

pub(super) fn analyze_function(
    func: &FnDecl,
    zone: MemoryZone,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    let mut local_bounds: BTreeMap<String, ValueInterval> = BTreeMap::new();
    collect_block_guard_intervals(&func.body, &mut local_bounds);

    for param in &func.params {
        let sym = format!("{}.{}", func.name, param.name);
        let iv = local_bounds.get(&param.name).copied();
        if let Some(bound) = iv {
            intervals.insert(sym.clone(), bound);
        }
        let _ = classify_and_record_type(
            &sym,
            &param.ty,
            iv,
            zone,
            &empty_records,
            &empty_enums,
            &empty_cache,
            plan,
            seen_symbols,
        );
    }

    let ret_sym = format!("{}.return", func.name);
    let _ = classify_and_record_type(
        &ret_sym,
        &func.ret_ty,
        None,
        zone,
        &empty_records,
        &empty_enums,
        &empty_cache,
        plan,
        seen_symbols,
    );

    scan_block(&func.name, &func.body, zone, intervals, plan, seen_symbols);
}

fn scan_block(
    owner: &str,
    block: &Block,
    zone: MemoryZone,
    intervals: &mut BTreeMap<String, ValueInterval>,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    let empty_records = BTreeMap::new();
    let empty_enums = BTreeMap::new();
    let empty_cache = BTreeMap::new();

    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let sym = format!("{owner}.{name}");
                match value {
                    Expr::IntLit(v) => {
                        let iv = ValueInterval::point(*v);
                        intervals.insert(sym.clone(), iv);
                        let t = ty.as_ref().unwrap_or(&Type::Int);
                        let _ = classify_and_record_type(
                            &sym,
                            t,
                            Some(iv),
                            zone,
                            &empty_records,
                            &empty_enums,
                            &empty_cache,
                            plan,
                            seen_symbols,
                        );
                    }
                    Expr::DecimalLit {
                        raw,
                        mantissa,
                        scale,
                    } => {
                        let dec = synthesize_decimal_repr(
                            &sym,
                            raw,
                            Some(*scale),
                            Some(ValueInterval::point(*mantissa)),
                        );
                        if seen_symbols.insert(format!("dec:{sym}")) {
                            plan.decimal_reprs.push(dec);
                        }
                    }
                    Expr::StrLit(s) => {
                        // Immutable `let` string literal -> &'static str unless bounded type annotation requested.
                        let usage = if let Some(Type::Generic { name: tn, args }) = ty {
                            if matches!(tn.as_str(), "BoundedStr" | "Text" | "Str") {
                                let cap = args
                                    .first()
                                    .and_then(parse_const_usize_type_arg)
                                    .unwrap_or(s.len());
                                TextUsage::BoundedOwned { max_bytes: cap }
                            } else {
                                TextUsage::CompileTimeConst
                            }
                        } else {
                            TextUsage::CompileTimeConst
                        };
                        let dec = synthesize_text_repr(&sym, "Text", usage);
                        if seen_symbols.insert(format!("text:{sym}")) {
                            plan.text_reprs.push(dec);
                        }
                    }
                    Expr::DurationLit { raw, millis } => {
                        let kind = if *millis >= 0 {
                            TimeKind::MonotonicUnsignedNs
                        } else {
                            TimeKind::MonotonicSignedNs
                        };
                        let dec = synthesize_time_repr(&sym, raw, kind);
                        if seen_symbols.insert(format!("time:{sym}")) {
                            plan.time_reprs.push(dec);
                        }
                    }
                    other => {
                        if let Some(annotated_ty) = ty {
                            let _ = classify_and_record_type(
                                &sym,
                                annotated_ty,
                                None,
                                zone,
                                &empty_records,
                                &empty_enums,
                                &empty_cache,
                                plan,
                                seen_symbols,
                            );
                        }
                        scan_expr_literals(&sym, other, plan, seen_symbols);
                    }
                }
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let sym = format!("{owner}.{name}");
                match value {
                    Expr::StrLit(s) => {
                        let cap = ty
                            .as_ref()
                            .and_then(|t| match t {
                                Type::Generic { args, .. } => {
                                    args.first().and_then(parse_const_usize_type_arg)
                                }
                                _ => None,
                            })
                            .unwrap_or(s.len());
                        let dec = synthesize_text_repr(
                            &sym,
                            "Text",
                            TextUsage::BoundedOwned { max_bytes: cap },
                        );
                        if seen_symbols.insert(format!("text:{sym}")) {
                            plan.text_reprs.push(dec);
                        }
                    }
                    other => {
                        if let Some(annotated_ty) = ty {
                            let _ = classify_and_record_type(
                                &sym,
                                annotated_ty,
                                None,
                                zone,
                                &empty_records,
                                &empty_enums,
                                &empty_cache,
                                plan,
                                seen_symbols,
                            );
                        }
                        scan_expr_literals(&sym, other, plan, seen_symbols);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let sym = format!("{owner}.{var}");
                if let (Expr::IntLit(lo), Expr::IntLit(hi_excl)) = (start, end) {
                    let iv = ValueInterval::half_open(*lo, *hi_excl);
                    intervals.insert(sym.clone(), iv);
                    let dec = synthesize_int_repr(&sym, "Int", Some(iv), false, false);
                    if seen_symbols.insert(format!("int:{sym}")) {
                        plan.int_reprs.push(dec);
                    }
                }
                scan_block(owner, body, zone, intervals, plan, seen_symbols);
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                scan_expr_literals(owner, value, plan, seen_symbols);
            }
            Stmt::Expr { expr, .. } => {
                scan_expr_literals(owner, expr, plan, seen_symbols);
            }
        }
    }

    if let Some(tail) = &block.tail {
        scan_expr_literals(owner, tail, plan, seen_symbols);
    }
}

fn scan_expr_literals(
    owner: &str,
    expr: &Expr,
    plan: &mut TypeReprPlan,
    seen_symbols: &mut BTreeSet<String>,
) {
    match expr {
        Expr::DecimalLit {
            raw,
            mantissa,
            scale,
        } => {
            let sym = format!("{owner}.dec_{raw}");
            if seen_symbols.insert(format!("dec:{sym}")) {
                plan.decimal_reprs.push(synthesize_decimal_repr(
                    &sym,
                    raw,
                    Some(*scale),
                    Some(ValueInterval::point(*mantissa)),
                ));
            }
        }
        Expr::DurationLit { raw, millis } => {
            let sym = format!("{owner}.dur_{raw}");
            let kind = if *millis >= 0 {
                TimeKind::MonotonicUnsignedNs
            } else {
                TimeKind::MonotonicSignedNs
            };
            if seen_symbols.insert(format!("time:{sym}")) {
                plan.time_reprs.push(synthesize_time_repr(&sym, raw, kind));
            }
        }
        Expr::StrLit(s) => {
            let sym = format!("{owner}.str_{}", s.len());
            if seen_symbols.insert(format!("text:{sym}")) {
                plan.text_reprs.push(synthesize_text_repr(
                    &sym,
                    "Text",
                    TextUsage::CompileTimeConst,
                ));
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            scan_expr_literals(owner, inner, plan, seen_symbols);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            scan_expr_literals(owner, lhs, plan, seen_symbols);
            scan_expr_literals(owner, rhs, plan, seen_symbols);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_expr_literals(owner, cond, plan, seen_symbols);
            scan_expr_literals(owner, then_expr, plan, seen_symbols);
            scan_expr_literals(owner, else_expr, plan, seen_symbols);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                scan_expr_literals(owner, arg, plan, seen_symbols);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                scan_expr_literals(owner, v, plan, seen_symbols);
            }
        }
        Expr::FieldAccess { target, .. } => {
            scan_expr_literals(owner, target, plan, seen_symbols);
        }
        Expr::Match { scrutinee, arms } => {
            scan_expr_literals(owner, scrutinee, plan, seen_symbols);
            for arm in arms {
                scan_expr_literals(owner, &arm.body, plan, seen_symbols);
            }
        }
        Expr::Block(b) => {
            for s in &b.stmts {
                match s {
                    Stmt::Let { value, .. }
                    | Stmt::Var { value, .. }
                    | Stmt::Assign { value, .. }
                    | Stmt::Return { value, .. } => {
                        scan_expr_literals(owner, value, plan, seen_symbols);
                    }
                    Stmt::Expr { expr: e, .. } => {
                        scan_expr_literals(owner, e, plan, seen_symbols);
                    }
                    Stmt::For {
                        start, end, body, ..
                    } => {
                        scan_expr_literals(owner, start, plan, seen_symbols);
                        scan_expr_literals(owner, end, plan, seen_symbols);
                        if let Some(t) = &body.tail {
                            scan_expr_literals(owner, t, plan, seen_symbols);
                        }
                    }
                }
            }
            if let Some(t) = &b.tail {
                scan_expr_literals(owner, t, plan, seen_symbols);
            }
        }
        Expr::IntLit(_) | Expr::BoolLit(_) | Expr::Var(_) | Expr::EnumVariant { .. } => {}
    }
}

fn collect_block_guard_intervals(block: &Block, out: &mut BTreeMap<String, ValueInterval>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Expr {
                expr: Expr::If { cond, .. },
                ..
            }
            | Stmt::Return {
                value: Expr::If { cond, .. },
                ..
            } => extract_guard_intervals(cond, out),
            _ => {}
        }
    }
    if let Some(tail) = &block.tail
        && let Expr::If { cond, .. } = tail.as_ref()
    {
        extract_guard_intervals(cond, out);
    }
}

/// Extracts simple linear bounds (`x >= lo`, `x > lo`, `x <= hi`, `x < hi`) from guard expressions.
fn extract_guard_intervals(expr: &Expr, out: &mut BTreeMap<String, ValueInterval>) {
    match expr {
        Expr::BinOp {
            op: BinOp::And,
            lhs,
            rhs,
        } => {
            extract_guard_intervals(lhs, out);
            extract_guard_intervals(rhs, out);
        }
        Expr::BinOp { op, lhs, rhs } => {
            if let (Expr::Var(var), Expr::IntLit(k)) = (lhs.as_ref(), rhs.as_ref()) {
                let bound = match op {
                    BinOp::Ge => Some(ValueInterval::new(*k, i128::MAX)),
                    BinOp::Gt => Some(ValueInterval::new(k.saturating_add(1), i128::MAX)),
                    BinOp::Le => Some(ValueInterval::new(i128::MIN, *k)),
                    BinOp::Lt => Some(ValueInterval::new(i128::MIN, k.saturating_sub(1))),
                    BinOp::Eq => Some(ValueInterval::point(*k)),
                    _ => None,
                };
                if let Some(iv) = bound {
                    merge_guard_bound(out, var, iv);
                }
            } else if let (Expr::IntLit(k), Expr::Var(var)) = (lhs.as_ref(), rhs.as_ref()) {
                let bound = match op {
                    BinOp::Le => Some(ValueInterval::new(*k, i128::MAX)),
                    BinOp::Lt => Some(ValueInterval::new(k.saturating_add(1), i128::MAX)),
                    BinOp::Ge => Some(ValueInterval::new(i128::MIN, *k)),
                    BinOp::Gt => Some(ValueInterval::new(i128::MIN, k.saturating_sub(1))),
                    BinOp::Eq => Some(ValueInterval::point(*k)),
                    _ => None,
                };
                if let Some(iv) = bound {
                    merge_guard_bound(out, var, iv);
                }
            }
        }
        _ => {}
    }
}

fn merge_guard_bound(
    out: &mut BTreeMap<String, ValueInterval>,
    var: &str,
    incoming: ValueInterval,
) {
    if let Some(existing) = out.get(var).copied() {
        let merged = existing.intersect(incoming);
        if !merged.is_empty() {
            out.insert(var.to_string(), merged);
        }
    } else {
        out.insert(var.to_string(), incoming);
    }
}
