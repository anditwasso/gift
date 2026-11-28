//! @spec(SPEC-M4)
//! Rust-0 `#![forbid(unsafe_code)]` code generator for Gift v1 programs.
// SPDX-License-Identifier: MPL-2.0

use crate::ir_core::*;
use crate::v1_type_effect_checker::{design_decl_to_spec, extract_design_conserved_pools};
use std::collections::BTreeSet;

/// Emit a self-contained `#![forbid(unsafe_code)]` Rust 2024 library module
/// with records, enums, exhaustive `match`, and `checked_add`/`checked_sub`/`checked_mul`.
pub fn lower_to_rust0(prog: &Program) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");

    if let Some(m) = &prog.module {
        out.push_str(&format!("// module {}\n", m.path.join(".")));
    }
    for u in &prog.uses {
        out.push_str(&format!("// use {}\n", u.path.join(".")));
    }
    if prog.module.is_some() || !prog.uses.is_empty() {
        out.push('\n');
    }

    let enum_names: BTreeSet<String> = prog.enums.iter().map(|e| e.name.clone()).collect();

    for rec in &prog.records {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub struct {} {{\n", rec.name));
        for field in &rec.fields {
            out.push_str(&format!(
                "    pub {}: {},\n",
                field.name,
                field.ty.to_rust_string()
            ));
        }
        out.push_str("}\n\n");
    }

    for en in &prog.enums {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub enum {} {{\n", en.name));
        for variant in &en.variants {
            out.push_str(&format!("    {variant},\n"));
        }
        out.push_str("}\n\n");
    }

    for spec in &prog.specs {
        let params: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.as_str()))
            .collect();
        out.push_str(&format!(
            "// spec conserves {}({}) [Wall 2 GFC1v2 verified]\n",
            spec.name,
            params.join(", ")
        ));
    }
    if !prog.specs.is_empty() {
        out.push('\n');
    }

    for eff in &prog.effects {
        out.push_str(&format!("// effect {}\n", eff.name));
    }
    if !prog.effects.is_empty() {
        out.push('\n');
    }

    for design in &prog.designs {
        let sm_spec = design_decl_to_spec(design);
        let pools = extract_design_conserved_pools(design);
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools)
        {
            Ok(engine_rs) => {
                for line in engine_rs.lines() {
                    if line.trim() == "#![forbid(unsafe_code)]" {
                        continue;
                    }
                    if let Some(rest) = line.strip_prefix("//!") {
                        out.push_str("//");
                        out.push_str(rest);
                        out.push('\n');
                    } else {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                out.push('\n');
            }
            Err(err) => {
                out.push_str(&format!(
                    "// design {} lowering rejected: {err}\n\n",
                    design.name
                ));
            }
        }
    }

    for (idx, f) in prog.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        emit_fn(f, &enum_names, &mut out);
    }

    out
}

fn emit_fn(f: &FnDecl, enum_names: &BTreeSet<String>, out: &mut String) {
    if !f.effects.is_empty() {
        let effs: Vec<&str> = f.effects.iter().map(String::as_str).collect();
        out.push_str(&format!("// with {}\n", effs.join(" + ")));
    }
    out.push_str("pub fn ");
    out.push_str(&f.name);
    if !f.type_params.is_empty() {
        out.push('<');
        out.push_str(&f.type_params.join(", "));
        out.push('>');
    }
    out.push('(');
    for (idx, p) in f.params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&p.name);
        out.push_str(": ");
        out.push_str(&p.ty.to_rust_string());
    }
    out.push_str(") -> ");
    out.push_str(&f.ret_ty.to_rust_string());
    out.push_str(" {\n");
    emit_block_contents(&f.body, 1, enum_names, out);
    out.push_str("}\n");
}

fn emit_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn emit_block_contents(
    block: &Block,
    indent: usize,
    enum_names: &BTreeSet<String>,
    out: &mut String,
) {
    for stmt in &block.stmts {
        emit_indent(indent, out);
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                out.push_str("let ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                out.push_str("let mut ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Assign { name, value, .. } => {
                out.push_str(name);
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                out.push_str("for ");
                out.push_str(var);
                out.push_str(" in ");
                emit_operand(start, indent, enum_names, out);
                out.push_str("..");
                emit_operand(end, indent, enum_names, out);
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, enum_names, out);
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, .. } => {
                out.push_str("return ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Expr { expr, .. } => {
                out.push_str("let _ = ");
                emit_expr(expr, indent, enum_names, out);
                out.push_str(";\n");
            }
        }
    }
    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        emit_expr(tail, indent, enum_names, out);
        out.push('\n');
    }
}

fn is_tight_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::Var(_)
            | Expr::Call { .. }
            | Expr::FieldAccess { .. }
            | Expr::EnumVariant { .. }
            | Expr::BinOp {
                op: BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod,
                ..
            }
    )
}

fn emit_operand(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, enum_names, out);
    } else {
        out.push('(');
        emit_expr(expr, indent, enum_names, out);
        out.push(')');
    }
}

fn emit_expr(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    match expr {
        Expr::IntLit(v) => {
            out.push_str(&format!("{v}_i128"));
        }
        Expr::DecimalLit { mantissa, .. } => {
            out.push_str(&format!("{mantissa}_i128"));
        }
        Expr::DurationLit { millis, .. } => {
            out.push_str(&format!("{millis}_i128"));
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            out.push_str(&format!("{s:?}"));
        }
        Expr::Var(name) => {
            out.push_str(name);
        }
        Expr::UnaryNeg(inner) => {
            out.push('-');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::CheckedAdd => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_add(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_add overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedSub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_sub(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_sub overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedMul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_mul(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_mul overflow\"); std::process::exit(1) })");
            }
            BinOp::CheckedDiv => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_div(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_div overflow or div-by-zero\"); std::process::exit(1) })");
            }
            BinOp::CheckedMod => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_rem(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").unwrap_or_else(|| { eprintln!(\"gift checked_rem overflow or mod-by-zero\"); std::process::exit(1) })");
            }
            BinOp::Add => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" + ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Sub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" - ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Mul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" * ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Eq => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" == ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ne => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" != ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Lt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" < ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Le => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" <= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Gt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" > ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ge => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" >= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::And => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" && ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Or => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" || ");
                emit_operand(rhs, indent, enum_names, out);
            }
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, enum_names, out);
            out.push_str(" {\n");
            emit_branch_body(then_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body(else_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_expr(arg, indent, enum_names, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            if args.is_empty() {
                out.push_str(&format!("{{ /* perform {effect_name}.{op} */ 0_i128 }}"));
            } else {
                out.push_str("{ ");
                for arg in args {
                    out.push_str("let _ = ");
                    emit_expr(arg, indent, enum_names, out);
                    out.push_str("; ");
                }
                out.push_str(&format!("/* perform {effect_name}.{op} */ 0_i128 }}"));
            }
        }
        Expr::RecordLit { type_name, fields } => {
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(fname);
                out.push_str(": ");
                emit_expr(fexpr, indent, enum_names, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_operand(target, indent, enum_names, out);
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            out.push_str(enum_name);
            if enum_names.contains(enum_name) {
                out.push_str("::");
            } else {
                out.push('.');
            }
            out.push_str(variant);
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, enum_names, out);
            out.push_str(" {\n");
            for arm in arms {
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_expr(&arm.body, indent + 1, enum_names, out);
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
    }
}

fn emit_branch_body(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, enum_names, out);
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, enum_names, out);
        out.push('\n');
    }
}

