//! @spec(SPEC-M4)
//! Algebraic effect operation signature collection and static evidence trait injection.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::EffectOpSig;
use super::analysis::{to_pascal_case, validate_ident};
use super::types::lower_type;
use crate::{Block, Expr, Program, Stmt};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Recognizes canonical Gift algebraic-effect protocol types (`Outcome4`, `PersistedCps`,
/// `OneShotLease`, bare or generic) that carry linear/recovery-lattice obligations and must
/// always be required `#[must_use]` trait methods without scalar default fallbacks.
pub(super) fn is_protocol_effect_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    let base = trimmed
        .split_once('<')
        .map_or(trimmed, |(head, _)| head.trim());
    let tail = base.rsplit("::").next().unwrap_or(base);
    matches!(tail, "Outcome4" | "PersistedCps" | "OneShotLease")
}

pub(super) fn collect_effect_op_sigs(
    program: &Program,
) -> Result<BTreeMap<(String, String), EffectOpSig>, String> {
    let mut ops = BTreeMap::new();
    for eff in &program.effects {
        validate_ident(&eff.name, "effect")?;
        for op in &eff.ops {
            validate_ident(&op.name, "effect operation")?;
            let mut params = Vec::with_capacity(op.params.len());
            for p in &op.params {
                validate_ident(&p.name, "effect operation parameter")?;
                let raw_ty = lower_type(&p.ty)?;
                let is_str = raw_ty == "String" || raw_ty == "std::string::String";
                let lowered_param_ty = if is_str && !is_protocol_effect_type(&raw_ty) {
                    "&str".to_owned()
                } else {
                    raw_ty
                };
                params.push((p.name.clone(), lowered_param_ty, is_str));
            }
            let ret_ty = lower_type(&op.ret_ty)?;
            ops.insert(
                (eff.name.clone(), op.name.clone()),
                EffectOpSig { params, ret_ty },
            );
        }
    }
    for func in &program.functions {
        collect_perform_ops_block(&func.body, &mut ops)?;
    }
    Ok(ops)
}

fn collect_perform_ops_block(
    block: &Block,
    ops: &mut BTreeMap<(String, String), EffectOpSig>,
) -> Result<(), String> {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_perform_ops_expr(value, ops)?,
            Stmt::For {
                start, end, body, ..
            } => {
                collect_perform_ops_expr(start, ops)?;
                collect_perform_ops_expr(end, ops)?;
                collect_perform_ops_block(body, ops)?;
            }
            Stmt::Expr { expr, .. } => collect_perform_ops_expr(expr, ops)?,
        }
    }
    if let Some(tail) = &block.tail {
        collect_perform_ops_expr(tail, ops)?;
    }
    Ok(())
}

fn collect_perform_ops_expr(
    expr: &Expr,
    ops: &mut BTreeMap<(String, String), EffectOpSig>,
) -> Result<(), String> {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => Ok(()),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            collect_perform_ops_expr(inner, ops)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_perform_ops_expr(lhs, ops)?;
            collect_perform_ops_expr(rhs, ops)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_perform_ops_expr(cond, ops)?;
            collect_perform_ops_expr(then_expr, ops)?;
            collect_perform_ops_expr(else_expr, ops)
        }
        Expr::Call { args, .. } => {
            for arg in args {
                collect_perform_ops_expr(arg, ops)?;
            }
            Ok(())
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            for arg in args {
                collect_perform_ops_expr(arg, ops)?;
            }
            let key = (effect_name.clone(), op.clone());
            if let std::collections::btree_map::Entry::Vacant(e) = ops.entry(key) {
                validate_ident(effect_name, "effect")?;
                validate_ident(op, "effect operation")?;
                let params = args
                    .iter()
                    .enumerate()
                    .map(|(idx, arg)| {
                        let is_str = matches!(arg, Expr::StrLit(_));
                        let ty = if is_str {
                            "&str".to_owned()
                        } else {
                            "i128".to_owned()
                        };
                        (format!("arg_{idx}"), ty, is_str)
                    })
                    .collect();
                e.insert(EffectOpSig {
                    params,
                    ret_ty: "i128".to_owned(),
                });
            }
            Ok(())
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_perform_ops_expr(fexpr, ops)?;
            }
            Ok(())
        }
        Expr::Match { scrutinee, arms } => {
            collect_perform_ops_expr(scrutinee, ops)?;
            for arm in arms {
                collect_perform_ops_expr(&arm.body, ops)?;
            }
            Ok(())
        }
        Expr::Block(block) => collect_perform_ops_block(block, ops),
    }
}

/// Injects typed operation methods with default evidence-tag fallbacks into each emitted
/// `pub trait <Name>Effect` block so `Expr::Perform` dispatches real trait methods with
/// real arguments while remaining compatible with minimal `evidence_tag`-only impls.
pub(super) fn inject_effect_trait_methods(
    base_lib_rs: &str,
    effect_ops: &BTreeMap<(String, String), EffectOpSig>,
) -> String {
    if effect_ops.is_empty() {
        return base_lib_rs.to_owned();
    }

    let mut ops_by_trait: BTreeMap<String, Vec<(&str, &EffectOpSig)>> = BTreeMap::new();
    for ((eff_name, op_name), sig) in effect_ops {
        ops_by_trait
            .entry(effect_trait_name(eff_name))
            .or_default()
            .push((op_name.as_str(), sig));
    }

    let mut out = String::with_capacity(base_lib_rs.len() + effect_ops.len() * 128);
    let mut active_trait: Option<String> = None;

    for line in base_lib_rs.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub trait ")
            && let Some(trait_name) = rest.strip_suffix(" {")
            && ops_by_trait.contains_key(trait_name)
        {
            active_trait = Some(trait_name.to_owned());
        }
        if trimmed == "}"
            && let Some(trait_name) = active_trait.take()
            && let Some(methods) = ops_by_trait.get(&trait_name)
        {
            for (op_name, sig) in methods {
                let _ = writeln!(out);
                let mut param_list = vec!["&mut self".to_owned()];
                for (pname, pty, _) in &sig.params {
                    param_list.push(format!("{pname}: {pty}"));
                }
                let is_protocol_ret = is_protocol_effect_type(&sig.ret_ty);
                let default_body = if is_protocol_ret {
                    None
                } else {
                    match sig.ret_ty.as_str() {
                        "i128" => Some("self.evidence_tag() as i128"),
                        "i64" => Some("self.evidence_tag() as i64"),
                        "u64" => Some("self.evidence_tag()"),
                        "bool" => Some("self.evidence_tag() != 0"),
                        "()" => Some("let _ = self.evidence_tag();"),
                        _ => None,
                    }
                };
                if let Some(body_expr) = default_body {
                    if sig.ret_ty == "()" {
                        let _ = writeln!(out, "    fn {op_name}({}) {{", param_list.join(", "));
                    } else {
                        let _ = writeln!(out, "    #[must_use]");
                        let _ = writeln!(
                            out,
                            "    fn {op_name}({}) -> {} {{",
                            param_list.join(", "),
                            sig.ret_ty
                        );
                    }
                    for (pname, _, _) in &sig.params {
                        let _ = writeln!(out, "        let _ = &{pname};");
                    }
                    let _ = writeln!(out, "        {body_expr}");
                    let _ = writeln!(out, "    }}");
                } else if sig.ret_ty == "()" {
                    let _ = writeln!(out, "    fn {op_name}({});", param_list.join(", "));
                } else {
                    let _ = writeln!(out, "    #[must_use]");
                    let _ = writeln!(
                        out,
                        "    fn {op_name}({}) -> {};",
                        param_list.join(", "),
                        sig.ret_ty
                    );
                }
            }
        }
        out.push_str(line);
    }

    out
}

/// Produces the canonical static effect trait name matching `rust0_master_backend`.
pub(super) fn effect_trait_name(effect: &str) -> String {
    let pascal = to_pascal_case(effect);
    if pascal.ends_with("Effect") {
        pascal
    } else {
        format!("{pascal}Effect")
    }
}
