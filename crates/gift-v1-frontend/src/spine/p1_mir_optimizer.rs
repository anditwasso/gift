// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

//! Industrial-grade P-1 MIR/M0-ANF Middle-End Optimizer (`p1_mir_optimizer`).
//!
//! Operates deterministically over [`crate::Program`] and
//! [`crate::spine_stage4_mir::P1MirLoweringArtifact`] using exclusively ordered
//! collections (`BTreeMap`, `BTreeSet`, `Vec`) with zero `unsafe` code.
//!
//! Five executable optimization and analysis passes:
//!
//!   **SCCP** — Sparse Conditional Constant Propagation, checked constant
//!    folding, algebraic simplification, dead-branch & zero-trip loop pruning.
//!
//!   **GVN** — Global Value Numbering via canonicalized `BTreeMap` expression
//!    keys ($O(N \log N)$) with commutative normalization and scoped dominator
//!    tables to eliminate redundant subexpressions.
//!
//!   **LICM** — Loop-Invariant Code Motion hoisting pure, trap-free invariant
//!    bindings and maximal invariant subexpressions out of bounded `for` loops.
//!
//!   **DCE** — Fixed-point backward liveness analysis eliminating dead stores,
//!    dead assignments, pure discarded expressions, empty pure loops, and
//!    unreachable post-return statements.
//!
//!   **Escape Analysis & Stack Promotion** — Classifies every local into
//!    [`EscapeClass`] (`StackScalar`, `CopyValue`, `BorrowedRef`,
//!    `HeapEscaping`), enforces 100% stack allocation for Zone A locals, and
//!    tracks stack promotion and copy/NRVO elision counts.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::spine_stage4_mir::P1MirLoweringArtifact;
use crate::{BinOp, Block, Expr, FnDecl, Program, Span, Stmt, Type};

// ============================================================================
// Public Report & Escape Analysis Types
// ============================================================================

/// Escape and allocation classification for a P-1 local variable or parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EscapeClass {
    /// Primitive scalar value kept in registers or fixed stack slot.
    StackScalar,
    /// Aggregate or enum value passed/returned by value on the stack.
    CopyValue,
    /// Non-escaping local aggregate accessed via read-only borrow (zero copy).
    BorrowedRef,
    /// Dynamic heap-allocated or heap-escaping value (forbidden in Zone A).
    HeapEscaping,
}

/// Deterministic summary report emitted by [`optimize_p1_program_mir`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1MirOptimizationReport {
    pub folded_constants: usize,
    pub gvn_eliminated: usize,
    pub hoisted_invariants: usize,
    pub dce_removed_stmts: usize,
    pub stack_promoted_locals: usize,
    pub copy_elided_locals: usize,
    pub escape_classes: BTreeMap<String, EscapeClass>,
}

impl P1MirOptimizationReport {
    /// Returns `true` when every classified local is stack-allocated (no
    /// `EscapeClass::HeapEscaping` entries).
    pub fn all_locals_stack_allocated(&self) -> bool {
        self.escape_classes
            .values()
            .all(|cls| *cls != EscapeClass::HeapEscaping)
    }

    /// Total count of middle-end transformations applied across all passes.
    pub fn total_transformations(&self) -> usize {
        self.folded_constants
            .saturating_add(self.gvn_eliminated)
            .saturating_add(self.hoisted_invariants)
            .saturating_add(self.dce_removed_stmts)
    }
}

// ============================================================================
// Program-Wide Metadata & Purity Helpers
// ============================================================================

struct ProgramContext<'a> {
    pure_fns: BTreeSet<String>,
    fn_ret_types: BTreeMap<&'a str, &'a Type>,
    effect_op_ret_types: BTreeMap<(&'a str, &'a str), &'a Type>,
    record_fields: BTreeMap<&'a str, BTreeMap<&'a str, &'a Type>>,
    enum_names: BTreeSet<&'a str>,
}

impl<'a> ProgramContext<'a> {
    fn from_program(program: &'a Program) -> Self {
        let mut pure_fns = BTreeSet::new();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            if f.effects.is_empty() {
                pure_fns.insert(f.name.clone());
            }
            fn_ret_types.insert(f.name.as_str(), &f.ret_ty);
        }

        let mut effect_op_ret_types = BTreeMap::new();
        for eff in &program.effects {
            for op in &eff.ops {
                effect_op_ret_types.insert((eff.name.as_str(), op.name.as_str()), &op.ret_ty);
            }
        }

        let mut record_fields = BTreeMap::new();
        for rec in &program.records {
            let mut fields = BTreeMap::new();
            for field in &rec.fields {
                fields.insert(field.name.as_str(), &field.ty);
            }
            record_fields.insert(rec.name.as_str(), fields);
        }

        let mut enum_names = BTreeSet::new();
        for en in &program.enums {
            enum_names.insert(en.name.as_str());
        }

        Self {
            pure_fns,
            fn_ret_types,
            effect_op_ret_types,
            record_fields,
            enum_names,
        }
    }
}

fn is_synthetic_temp(name: &str) -> bool {
    name.starts_with("__gvn_") || name.starts_with("__licm_")
}

fn is_heap_allocator_call(name: &str) -> bool {
    matches!(
        name,
        "malloc" | "calloc" | "realloc" | "alloc" | "alloc_zeroed" | "heap_alloc" | "box_new"
    )
}

fn is_dynamic_heap_type(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool => false,
        Type::Named(name) => matches!(
            name.as_str(),
            "Box" | "Vec" | "Rc" | "Arc" | "BTreeMap" | "BTreeSet" | "LinkedList" | "VecDeque"
        ),
        Type::Generic { name, args } => {
            matches!(
                name.as_str(),
                "Box" | "Vec" | "Rc" | "Arc" | "BTreeMap" | "BTreeSet" | "LinkedList" | "VecDeque"
            ) || args.iter().any(is_dynamic_heap_type)
        }
    }
}

fn is_scalar_type(ty: &Type, enum_names: &BTreeSet<&str>) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => {
            enum_names.contains(name.as_str())
                || matches!(
                    name.as_str(),
                    "Int"
                        | "Bool"
                        | "Unit"
                        | "Never"
                        | "Byte"
                        | "Decimal"
                        | "Duration"
                        | "u8"
                        | "i8"
                        | "u16"
                        | "i16"
                        | "u32"
                        | "i32"
                        | "u64"
                        | "i64"
                        | "u128"
                        | "i128"
                        | "usize"
                        | "isize"
                )
        }
        Type::Generic { .. } => false,
    }
}

fn is_nonzero_const_int(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(v) => *v != 0,
        Expr::DecimalLit { mantissa, .. } => *mantissa != 0,
        Expr::DurationLit { millis, .. } => *millis != 0,
        _ => false,
    }
}

/// Returns `true` if `expr` has no observable side effects (no `Perform`,
/// no impure/unknown calls, and no potentially trapping division by unknown 0).
fn is_expr_pure(expr: &Expr, pure_fns: &BTreeSet<String>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => true,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => is_expr_pure(inner, pure_fns),
        Expr::BinOp { op, lhs, rhs } => {
            let safe_op = match op {
                BinOp::CheckedDiv | BinOp::CheckedMod => is_nonzero_const_int(rhs),
                _ => true,
            };
            safe_op && is_expr_pure(lhs, pure_fns) && is_expr_pure(rhs, pure_fns)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            is_expr_pure(cond, pure_fns)
                && is_expr_pure(then_expr, pure_fns)
                && is_expr_pure(else_expr, pure_fns)
        }
        Expr::Call { name, args } => {
            pure_fns.contains(name) && args.iter().all(|a| is_expr_pure(a, pure_fns))
        }
        Expr::Perform { .. } => false,
        Expr::RecordLit { fields, .. } => fields.iter().all(|(_, e)| is_expr_pure(e, pure_fns)),
        Expr::FieldAccess { target, .. } => is_expr_pure(target, pure_fns),
        Expr::Match { scrutinee, arms } => {
            is_expr_pure(scrutinee, pure_fns)
                && arms.iter().all(|a| is_expr_pure(&a.body, pure_fns))
        }
        Expr::Block(block) => is_block_pure(block, pure_fns),
    }
}

fn is_block_pure(block: &Block, pure_fns: &BTreeSet<String>) -> bool {
    let stmts_ok = block.stmts.iter().all(|stmt| match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } => is_expr_pure(value, pure_fns),
        Stmt::Assign { .. } | Stmt::Return { .. } => false,
        Stmt::For {
            start, end, body, ..
        } => {
            is_expr_pure(start, pure_fns)
                && is_expr_pure(end, pure_fns)
                && is_block_pure(body, pure_fns)
        }
        Stmt::Expr { expr, .. } => is_expr_pure(expr, pure_fns),
    });
    let tail_ok = block
        .tail
        .as_deref()
        .is_none_or(|t| is_expr_pure(t, pure_fns));
    stmts_ok && tail_ok
}

fn collect_assigned_vars_block(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        collect_assigned_vars_stmt(stmt, out);
    }
    if let Some(tail) = &block.tail {
        collect_assigned_vars_expr(tail, out);
    }
}

fn collect_assigned_vars_stmt(stmt: &Stmt, out: &mut BTreeSet<String>) {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Return { value, .. } => {
            collect_assigned_vars_expr(value, out);
        }
        Stmt::Assign { name, value, .. } => {
            out.insert(name.clone());
            collect_assigned_vars_expr(value, out);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_assigned_vars_expr(start, out);
            collect_assigned_vars_expr(end, out);
            collect_assigned_vars_block(body, out);
        }
        Stmt::Expr { expr, .. } => collect_assigned_vars_expr(expr, out),
    }
}

fn collect_assigned_vars_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_assigned_vars_expr(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_assigned_vars_expr(lhs, out);
            collect_assigned_vars_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_assigned_vars_expr(cond, out);
            collect_assigned_vars_expr(then_expr, out);
            collect_assigned_vars_expr(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_assigned_vars_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, e) in fields {
                collect_assigned_vars_expr(e, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_assigned_vars_expr(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_assigned_vars_expr(scrutinee, out);
            for arm in arms {
                collect_assigned_vars_expr(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_assigned_vars_block(block, out),
    }
}

fn collect_expr_reads(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            out.insert(name.clone());
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_expr_reads(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_reads(lhs, out);
            collect_expr_reads(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_reads(cond, out);
            collect_expr_reads(then_expr, out);
            collect_expr_reads(else_expr, out);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                collect_expr_reads(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, e) in fields {
                collect_expr_reads(e, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_reads(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_expr_reads(scrutinee, out);
            for arm in arms {
                collect_expr_reads(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_block_reads(block, out),
    }
}

fn collect_block_reads(block: &Block, out: &mut BTreeSet<String>) {
    let mut local_defs = BTreeSet::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                let mut rhs_reads = BTreeSet::new();
                collect_expr_reads(value, &mut rhs_reads);
                for r in rhs_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
                local_defs.insert(name.clone());
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                let mut rhs_reads = BTreeSet::new();
                collect_expr_reads(value, &mut rhs_reads);
                for r in rhs_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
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
                let mut loop_reads = BTreeSet::new();
                collect_expr_reads(start, &mut loop_reads);
                collect_expr_reads(end, &mut loop_reads);
                let mut body_reads = BTreeSet::new();
                collect_block_reads(body, &mut body_reads);
                body_reads.remove(var);
                loop_reads.extend(body_reads);
                for r in loop_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
            }
            Stmt::Expr { expr, .. } => {
                let mut expr_reads = BTreeSet::new();
                collect_expr_reads(expr, &mut expr_reads);
                for r in expr_reads {
                    if !local_defs.contains(&r) {
                        out.insert(r);
                    }
                }
            }
        }
    }
    if let Some(tail) = &block.tail {
        let mut tail_reads = BTreeSet::new();
        collect_expr_reads(tail, &mut tail_reads);
        for r in tail_reads {
            if !local_defs.contains(&r) {
                out.insert(r);
            }
        }
    }
}

// ============================================================================
// Pass 1: SCCP (Sparse Conditional Constant Propagation & Dead Branch Pruning)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConstVal {
    Int(i128),
    Bool(bool),
    Str(String),
    EnumVariant(String, String),
}

impl ConstVal {
    fn to_expr(&self) -> Expr {
        match self {
            Self::Int(v) => Expr::IntLit(*v),
            Self::Bool(b) => Expr::BoolLit(*b),
            Self::Str(s) => Expr::StrLit(s.clone()),
            Self::EnumVariant(en, var) => Expr::EnumVariant {
                enum_name: en.clone(),
                variant: var.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LatticeVal {
    Top,
    Const(ConstVal),
    Bottom,
}

impl LatticeVal {
    fn meet(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (Self::Top, other) | (other, Self::Top) => other.clone(),
            (Self::Const(x), Self::Const(y)) if x == y => Self::Const(x.clone()),
            _ => Self::Bottom,
        }
    }
}

type SccpEnv = BTreeMap<String, LatticeVal>;

fn meet_sccp_envs(a: &SccpEnv, b: &SccpEnv) -> SccpEnv {
    let mut merged = BTreeMap::new();
    for (k, va) in a {
        let vb = b.get(k).unwrap_or(&LatticeVal::Top);
        merged.insert(k.clone(), LatticeVal::meet(va, vb));
    }
    for (k, vb) in b {
        if !a.contains_key(k) {
            merged.insert(k.clone(), LatticeVal::meet(&LatticeVal::Top, vb));
        }
    }
    merged
}

fn eval_const_expr(expr: &Expr) -> LatticeVal {
    match expr {
        Expr::IntLit(v) => LatticeVal::Const(ConstVal::Int(*v)),
        Expr::DecimalLit { mantissa, .. } => LatticeVal::Const(ConstVal::Int(*mantissa)),
        Expr::DurationLit { millis, .. } => LatticeVal::Const(ConstVal::Int(*millis)),
        Expr::BoolLit(b) => LatticeVal::Const(ConstVal::Bool(*b)),
        Expr::StrLit(s) => LatticeVal::Const(ConstVal::Str(s.clone())),
        Expr::EnumVariant { enum_name, variant } => {
            LatticeVal::Const(ConstVal::EnumVariant(enum_name.clone(), variant.clone()))
        }
        _ => LatticeVal::Bottom,
    }
}

fn fold_const_binop(op: BinOp, lhs: &ConstVal, rhs: &ConstVal) -> Option<ConstVal> {
    match (op, lhs, rhs) {
        (BinOp::Add | BinOp::CheckedAdd, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_add(*b).map(ConstVal::Int)
        }
        (BinOp::Sub | BinOp::CheckedSub, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_sub(*b).map(ConstVal::Int)
        }
        (BinOp::Mul | BinOp::CheckedMul, ConstVal::Int(a), ConstVal::Int(b)) => {
            a.checked_mul(*b).map(ConstVal::Int)
        }
        (BinOp::CheckedDiv, ConstVal::Int(a), ConstVal::Int(b)) => {
            if *b == 0 {
                None
            } else {
                a.checked_div(*b).map(ConstVal::Int)
            }
        }
        (BinOp::CheckedMod, ConstVal::Int(a), ConstVal::Int(b)) => {
            if *b == 0 {
                None
            } else {
                a.checked_rem(*b).map(ConstVal::Int)
            }
        }
        (BinOp::Eq, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::Lt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a < b)),
        (BinOp::Le, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a <= b)),
        (BinOp::Gt, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a > b)),
        (BinOp::Ge, ConstVal::Int(a), ConstVal::Int(b)) => Some(ConstVal::Bool(a >= b)),
        (BinOp::Eq, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::And, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(*a && *b)),
        (BinOp::Or, ConstVal::Bool(a), ConstVal::Bool(b)) => Some(ConstVal::Bool(*a || *b)),
        (BinOp::Eq, ConstVal::Str(a), ConstVal::Str(b)) => Some(ConstVal::Bool(a == b)),
        (BinOp::Ne, ConstVal::Str(a), ConstVal::Str(b)) => Some(ConstVal::Bool(a != b)),
        (BinOp::Eq, ConstVal::EnumVariant(e1, v1), ConstVal::EnumVariant(e2, v2)) => {
            Some(ConstVal::Bool(e1 == e2 && v1 == v2))
        }
        (BinOp::Ne, ConstVal::EnumVariant(e1, v1), ConstVal::EnumVariant(e2, v2)) => {
            Some(ConstVal::Bool(e1 != e2 || v1 != v2))
        }
        _ => None,
    }
}

fn sccp_expr(expr: &mut Expr, env: &mut SccpEnv, pure_fns: &BTreeSet<String>, folded: &mut usize) {
    let replacement: Option<Expr> = match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => None,
        Expr::Var(name) => {
            if let Some(LatticeVal::Const(c)) = env.get(name) {
                *folded += 1;
                Some(c.to_expr())
            } else {
                None
            }
        }
        Expr::UnaryNeg(inner) => {
            sccp_expr(inner, env, pure_fns, folded);
            if let Expr::IntLit(v) = inner.as_ref() {
                if let Some(neg) = v.checked_neg() {
                    *folded += 1;
                    Some(Expr::IntLit(neg))
                } else {
                    None
                }
            } else {
                None
            }
        }
        Expr::UnaryNot(inner) => {
            sccp_expr(inner, env, pure_fns, folded);
            if let Expr::BoolLit(b) = inner.as_ref() {
                *folded += 1;
                Some(Expr::BoolLit(!b))
            } else {
                None
            }
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_copy = *op;
            sccp_expr(lhs, env, pure_fns, folded);

            // Short-circuit constant boolean folding before evaluating RHS.
            if op_copy == BinOp::And {
                if matches!(lhs.as_ref(), Expr::BoolLit(false)) {
                    *folded += 1;
                    *expr = Expr::BoolLit(false);
                    return;
                }
                if matches!(lhs.as_ref(), Expr::BoolLit(true)) {
                    sccp_expr(rhs, env, pure_fns, folded);
                    *folded += 1;
                    let taken = std::mem::replace(rhs.as_mut(), Expr::BoolLit(false));
                    *expr = taken;
                    return;
                }
            } else if op_copy == BinOp::Or {
                if matches!(lhs.as_ref(), Expr::BoolLit(true)) {
                    *folded += 1;
                    *expr = Expr::BoolLit(true);
                    return;
                }
                if matches!(lhs.as_ref(), Expr::BoolLit(false)) {
                    sccp_expr(rhs, env, pure_fns, folded);
                    *folded += 1;
                    let taken = std::mem::replace(rhs.as_mut(), Expr::BoolLit(false));
                    *expr = taken;
                    return;
                }
            }

            sccp_expr(rhs, env, pure_fns, folded);

            if let (LatticeVal::Const(lc), LatticeVal::Const(rc)) =
                (eval_const_expr(lhs), eval_const_expr(rhs))
            {
                if let Some(res) = fold_const_binop(op_copy, &lc, &rc) {
                    *folded += 1;
                    Some(res.to_expr())
                } else {
                    None
                }
            } else {
                // Algebraic identity simplifications for pure operands.
                match op_copy {
                    BinOp::Add | BinOp::CheckedAdd => {
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            *folded += 1;
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else if matches!(lhs.as_ref(), Expr::IntLit(0)) {
                            *folded += 1;
                            Some(std::mem::replace(rhs.as_mut(), Expr::IntLit(0)))
                        } else {
                            None
                        }
                    }
                    BinOp::Sub | BinOp::CheckedSub => {
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            *folded += 1;
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else {
                            None
                        }
                    }
                    BinOp::Mul | BinOp::CheckedMul => {
                        if matches!(rhs.as_ref(), Expr::IntLit(1)) {
                            *folded += 1;
                            Some(std::mem::replace(lhs.as_mut(), Expr::IntLit(0)))
                        } else if matches!(lhs.as_ref(), Expr::IntLit(1)) {
                            *folded += 1;
                            Some(std::mem::replace(rhs.as_mut(), Expr::IntLit(0)))
                        } else if (matches!(rhs.as_ref(), Expr::IntLit(0))
                            && is_expr_pure(lhs, pure_fns))
                            || (matches!(lhs.as_ref(), Expr::IntLit(0))
                                && is_expr_pure(rhs, pure_fns))
                        {
                            *folded += 1;
                            Some(Expr::IntLit(0))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            sccp_expr(cond, env, pure_fns, folded);
            match cond.as_ref() {
                Expr::BoolLit(true) => {
                    // Dead else-branch pruned.
                    sccp_expr(then_expr, env, pure_fns, folded);
                    *folded += 1;
                    Some(std::mem::replace(then_expr.as_mut(), Expr::BoolLit(false)))
                }
                Expr::BoolLit(false) => {
                    // Dead then-branch pruned.
                    sccp_expr(else_expr, env, pure_fns, folded);
                    *folded += 1;
                    Some(std::mem::replace(else_expr.as_mut(), Expr::BoolLit(false)))
                }
                _ => {
                    let mut then_env = env.clone();
                    let mut else_env = env.clone();
                    sccp_expr(then_expr, &mut then_env, pure_fns, folded);
                    sccp_expr(else_expr, &mut else_env, pure_fns, folded);
                    *env = meet_sccp_envs(&then_env, &else_env);
                    None
                }
            }
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                sccp_expr(arg, env, pure_fns, folded);
            }
            None
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                sccp_expr(val, env, pure_fns, folded);
            }
            None
        }
        Expr::FieldAccess { target, field } => {
            sccp_expr(target, env, pure_fns, folded);
            if let Expr::RecordLit { fields, .. } = target.as_mut() {
                let all_others_pure = fields
                    .iter()
                    .all(|(k, v)| k == field || is_expr_pure(v, pure_fns));
                if all_others_pure {
                    if let Some(idx) = fields.iter().position(|(k, _)| k == field) {
                        *folded += 1;
                        Some(std::mem::replace(&mut fields[idx].1, Expr::IntLit(0)))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        }
        Expr::Match { scrutinee, arms } => {
            sccp_expr(scrutinee, env, pure_fns, folded);
            if let Expr::EnumVariant { enum_name, variant } = scrutinee.as_ref() {
                let matched_idx = arms
                    .iter()
                    .position(|arm| arm.enum_name == *enum_name && arm.variant == *variant);
                if let Some(idx) = matched_idx {
                    sccp_expr(&mut arms[idx].body, env, pure_fns, folded);
                    *folded += 1;
                    Some(std::mem::replace(&mut arms[idx].body, Expr::IntLit(0)))
                } else {
                    None
                }
            } else {
                let mut merged: Option<SccpEnv> = None;
                for arm in arms {
                    let mut arm_env = env.clone();
                    sccp_expr(&mut arm.body, &mut arm_env, pure_fns, folded);
                    merged = Some(match merged {
                        None => arm_env,
                        Some(prev) => meet_sccp_envs(&prev, &arm_env),
                    });
                }
                if let Some(m) = merged {
                    *env = m;
                }
                None
            }
        }
        Expr::Block(block) => {
            let mut inner_env = env.clone();
            sccp_block(block, &mut inner_env, pure_fns, folded);
            // Propagate updates to outer mutable variables.
            for (k, v) in env.iter_mut() {
                if let Some(inner_v) = inner_env.remove(k) {
                    *v = inner_v;
                }
            }
            None
        }
    };

    if let Some(new_expr) = replacement {
        *expr = new_expr;
    }
}

fn sccp_block(
    block: &mut Block,
    env: &mut SccpEnv,
    pure_fns: &BTreeSet<String>,
    folded: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                let val = eval_const_expr(value);
                env.insert(name.clone(), val);
                new_stmts.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                let val = eval_const_expr(value);
                env.insert(name.clone(), val);
                new_stmts.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                sccp_expr(start, env, pure_fns, folded);
                sccp_expr(end, env, pure_fns, folded);

                // Zero-trip constant loop pruning.
                if let (Expr::IntLit(s), Expr::IntLit(e)) = (&*start, &*end)
                    && s >= e
                {
                    *folded += 1;
                    continue;
                }

                // Sound fixed-point widening: all variables mutated in the loop
                // body become Bottom before analyzing the body.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for m in &mutated {
                    env.insert(m.clone(), LatticeVal::Bottom);
                }

                let prev_var = env.get(var).cloned();
                let induction_val = match (&*start, &*end) {
                    (Expr::IntLit(s), Expr::IntLit(e)) if s.checked_add(1) == Some(*e) => {
                        LatticeVal::Const(ConstVal::Int(*s))
                    }
                    _ => LatticeVal::Bottom,
                };
                env.insert(var.clone(), induction_val);

                sccp_block(body, env, pure_fns, folded);

                match prev_var {
                    Some(prev) => {
                        env.insert(var.clone(), prev);
                    }
                    None => {
                        env.remove(var);
                    }
                }
                for m in mutated {
                    env.insert(m, LatticeVal::Bottom);
                }
                new_stmts.push(stmt);
            }
            Stmt::Return { value, .. } => {
                sccp_expr(value, env, pure_fns, folded);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                sccp_expr(expr, env, pure_fns, folded);
                new_stmts.push(stmt);
            }
        }
    }
    block.stmts = new_stmts;
    if let Some(tail) = block.tail.as_deref_mut() {
        sccp_expr(tail, env, pure_fns, folded);
    }
}

fn run_sccp_fn(
    func: &FnDecl,
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut env = SccpEnv::new();
    for param in &func.params {
        env.insert(param.name.clone(), LatticeVal::Bottom);
    }
    sccp_block(body, &mut env, pure_fns, &mut report.folded_constants);
}

// ============================================================================
// Pass 2: GVN (Global Value Numbering via Canonical BTreeMap Keys, O(N log N))
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ValueId(u32);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GvnKey {
    ConstInt(i128),
    ConstDecimal(i128, u8),
    ConstDuration(i128),
    ConstBool(bool),
    ConstStr(String),
    ConstEnum(String, String),
    UnaryNeg(ValueId),
    UnaryNot(ValueId),
    Binary(BinOp, ValueId, ValueId),
    FieldAccess(ValueId, String),
    RecordLit(String, Vec<(String, ValueId)>),
    PureCall(String, Vec<ValueId>),
}

fn is_commutative_binop(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add
            | BinOp::CheckedAdd
            | BinOp::Mul
            | BinOp::CheckedMul
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::And
            | BinOp::Or
    )
}

#[derive(Debug, Clone)]
struct GvnState {
    next_id: u32,
    next_temp: u32,
    var_to_vn: BTreeMap<String, ValueId>,
    expr_to_vn: BTreeMap<GvnKey, ValueId>,
    vn_to_leader: BTreeMap<ValueId, String>,
}

impl GvnState {
    fn new(params: &[crate::Param]) -> Self {
        let mut st = Self {
            next_id: 0,
            next_temp: 0,
            var_to_vn: BTreeMap::new(),
            expr_to_vn: BTreeMap::new(),
            vn_to_leader: BTreeMap::new(),
        };
        for p in params {
            let id = st.fresh_id();
            st.var_to_vn.insert(p.name.clone(), id);
            st.vn_to_leader.insert(id, p.name.clone());
        }
        st
    }

    fn fresh_id(&mut self) -> ValueId {
        let id = ValueId(self.next_id);
        self.next_id += 1;
        id
    }

    fn fresh_temp_name(&mut self) -> String {
        let name = format!("__gvn_{}", self.next_temp);
        self.next_temp += 1;
        name
    }

    fn valid_leader(&self, vn: ValueId) -> Option<String> {
        let leader = self.vn_to_leader.get(&vn)?;
        if self.var_to_vn.get(leader).copied() == Some(vn) {
            Some(leader.clone())
        } else {
            None
        }
    }

    fn invalidate_var(&mut self, name: &str) {
        self.vn_to_leader.retain(|_, leader| leader != name);
        let fresh = self.fresh_id();
        self.var_to_vn.insert(name.to_string(), fresh);
        self.vn_to_leader.insert(fresh, name.to_string());
    }

    fn intern_key(&mut self, key: GvnKey) -> (ValueId, bool) {
        if let Some(&existing) = self.expr_to_vn.get(&key) {
            (existing, true)
        } else {
            let id = self.fresh_id();
            self.expr_to_vn.insert(key, id);
            (id, false)
        }
    }

    fn bind_var(&mut self, name: &str, vn: ValueId) {
        // Remove any previous leader mapping pointing to `name` under an old VN.
        self.vn_to_leader
            .retain(|&old_vn, leader| !(leader == name && old_vn != vn));
        self.var_to_vn.insert(name.to_string(), vn);
        self.vn_to_leader
            .entry(vn)
            .or_insert_with(|| name.to_string());
    }
}

fn gvn_expr(
    expr: &mut Expr,
    state: &mut GvnState,
    pure_fns: &BTreeSet<String>,
    hoisted_temps: &mut Vec<Stmt>,
    eliminated: &mut usize,
) -> ValueId {
    match expr {
        Expr::IntLit(v) => state.intern_key(GvnKey::ConstInt(*v)).0,
        Expr::DecimalLit {
            mantissa, scale, ..
        } => state.intern_key(GvnKey::ConstDecimal(*mantissa, *scale)).0,
        Expr::DurationLit { millis, .. } => state.intern_key(GvnKey::ConstDuration(*millis)).0,
        Expr::BoolLit(b) => state.intern_key(GvnKey::ConstBool(*b)).0,
        Expr::StrLit(s) => state.intern_key(GvnKey::ConstStr(s.clone())).0,
        Expr::EnumVariant { enum_name, variant } => {
            state
                .intern_key(GvnKey::ConstEnum(enum_name.clone(), variant.clone()))
                .0
        }
        Expr::Var(name) => {
            if let Some(&vn) = state.var_to_vn.get(name) {
                vn
            } else {
                let vn = state.fresh_id();
                state.var_to_vn.insert(name.clone(), vn);
                state.vn_to_leader.insert(vn, name.clone());
                vn
            }
        }
        Expr::UnaryNeg(inner) => {
            let inner_vn = gvn_expr(inner, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::UnaryNeg(inner_vn);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated += 1;
            }
            vn
        }
        Expr::UnaryNot(inner) => {
            let inner_vn = gvn_expr(inner, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::UnaryNot(inner_vn);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated += 1;
            }
            vn
        }
        Expr::BinOp { op, lhs, rhs } => {
            let op_copy = *op;
            let l_vn = gvn_expr(lhs, state, pure_fns, hoisted_temps, eliminated);
            let r_vn = gvn_expr(rhs, state, pure_fns, hoisted_temps, eliminated);
            if matches!(op_copy, BinOp::CheckedDiv | BinOp::CheckedMod)
                && !is_nonzero_const_int(rhs)
            {
                return state.fresh_id();
            }
            let (norm_l, norm_r) = if is_commutative_binop(op_copy) && r_vn < l_vn {
                (r_vn, l_vn)
            } else {
                (l_vn, r_vn)
            };
            let key = GvnKey::Binary(op_copy, norm_l, norm_r);
            let (vn, hit) = state.intern_key(key);
            if hit {
                if let Some(leader) = state.valid_leader(vn) {
                    *expr = Expr::Var(leader);
                    *eliminated += 1;
                } else {
                    let temp = state.fresh_temp_name();
                    state.bind_var(&temp, vn);
                    let orig = std::mem::replace(expr, Expr::Var(temp.clone()));
                    hoisted_temps.push(Stmt::Let {
                        name: temp,
                        ty: None,
                        value: orig,
                        span: Span::zero(),
                    });
                    *eliminated += 1;
                }
            }
            vn
        }
        Expr::FieldAccess { target, field } => {
            let field_name = field.clone();
            let t_vn = gvn_expr(target, state, pure_fns, hoisted_temps, eliminated);
            let key = GvnKey::FieldAccess(t_vn, field_name);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated += 1;
            }
            vn
        }
        Expr::RecordLit { type_name, fields } => {
            let ty = type_name.clone();
            let mut field_vns = Vec::with_capacity(fields.len());
            for (fname, fexpr) in fields.iter_mut() {
                let fvn = gvn_expr(fexpr, state, pure_fns, hoisted_temps, eliminated);
                field_vns.push((fname.clone(), fvn));
            }
            field_vns.sort_by(|a, b| a.0.cmp(&b.0));
            let key = GvnKey::RecordLit(ty, field_vns);
            let (vn, hit) = state.intern_key(key);
            if hit && let Some(leader) = state.valid_leader(vn) {
                *expr = Expr::Var(leader);
                *eliminated += 1;
            }
            vn
        }
        Expr::Call { name, args } => {
            let mut arg_vns = Vec::with_capacity(args.len());
            for arg in args.iter_mut() {
                arg_vns.push(gvn_expr(arg, state, pure_fns, hoisted_temps, eliminated));
            }
            if pure_fns.contains(name.as_str()) {
                let key = GvnKey::PureCall(name.clone(), arg_vns);
                let (vn, hit) = state.intern_key(key);
                if hit && let Some(leader) = state.valid_leader(vn) {
                    *expr = Expr::Var(leader);
                    *eliminated += 1;
                }
                vn
            } else {
                state.fresh_id()
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args.iter_mut() {
                gvn_expr(arg, state, pure_fns, hoisted_temps, eliminated);
            }
            state.fresh_id()
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let _ = gvn_expr(cond, state, pure_fns, hoisted_temps, eliminated);
            let mut then_state = state.clone();
            let mut then_temps = Vec::new();
            let _ = gvn_expr(
                then_expr,
                &mut then_state,
                pure_fns,
                &mut then_temps,
                eliminated,
            );

            let mut else_state = state.clone();
            else_state.next_id = then_state.next_id;
            else_state.next_temp = then_state.next_temp;
            let mut else_temps = Vec::new();
            let _ = gvn_expr(
                else_expr,
                &mut else_state,
                pure_fns,
                &mut else_temps,
                eliminated,
            );

            state.next_id = else_state.next_id;
            state.next_temp = else_state.next_temp;

            let mut mutated = BTreeSet::new();
            collect_assigned_vars_expr(then_expr, &mut mutated);
            collect_assigned_vars_expr(else_expr, &mut mutated);
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
        Expr::Match { scrutinee, arms } => {
            let _ = gvn_expr(scrutinee, state, pure_fns, hoisted_temps, eliminated);
            let mut mutated = BTreeSet::new();
            for arm in arms.iter_mut() {
                let mut arm_state = state.clone();
                let mut arm_temps = Vec::new();
                let _ = gvn_expr(
                    &mut arm.body,
                    &mut arm_state,
                    pure_fns,
                    &mut arm_temps,
                    eliminated,
                );
                state.next_id = arm_state.next_id;
                state.next_temp = arm_state.next_temp;
                collect_assigned_vars_expr(&arm.body, &mut mutated);
            }
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
        Expr::Block(block) => {
            let mut inner_state = state.clone();
            gvn_block(block, &mut inner_state, pure_fns, eliminated);
            state.next_id = inner_state.next_id;
            state.next_temp = inner_state.next_temp;
            let mut mutated = BTreeSet::new();
            collect_assigned_vars_block(block, &mut mutated);
            for m in mutated {
                state.invalidate_var(&m);
            }
            state.fresh_id()
        }
    }
}

fn gvn_block(
    block: &mut Block,
    state: &mut GvnState,
    pure_fns: &BTreeSet<String>,
    eliminated: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        let mut hoisted_temps = Vec::new();
        match &mut stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                let vn = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                state.bind_var(name, vn);
                new_stmts.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                let vn = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                state.bind_var(name, vn);
                new_stmts.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let _ = gvn_expr(start, state, pure_fns, &mut hoisted_temps, eliminated);
                let _ = gvn_expr(end, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);

                // Invalidate loop-mutated variables and bind fresh VN for loop induction var.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for m in &mutated {
                    state.invalidate_var(m);
                }
                let mut loop_state = state.clone();
                loop_state.invalidate_var(var);
                gvn_block(body, &mut loop_state, pure_fns, eliminated);

                state.next_id = loop_state.next_id;
                state.next_temp = loop_state.next_temp;
                for m in &mutated {
                    state.invalidate_var(m);
                }
                new_stmts.push(stmt);
            }
            Stmt::Return { value, .. } => {
                let _ = gvn_expr(value, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                let _ = gvn_expr(expr, state, pure_fns, &mut hoisted_temps, eliminated);
                new_stmts.extend(hoisted_temps);
                new_stmts.push(stmt);
            }
        }
    }
    if let Some(tail) = block.tail.as_deref_mut() {
        let mut hoisted_temps = Vec::new();
        let _ = gvn_expr(tail, state, pure_fns, &mut hoisted_temps, eliminated);
        new_stmts.extend(hoisted_temps);
    }
    block.stmts = new_stmts;
}

fn run_gvn_fn(
    func: &FnDecl,
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut state = GvnState::new(&func.params);
    gvn_block(body, &mut state, pure_fns, &mut report.gvn_eliminated);
}

// ============================================================================
// Pass 3: LICM (Loop-Invariant Code Motion for Bounded `for` Loops)
// ============================================================================

fn is_nontrivial_hoistable_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::UnaryNeg(_)
            | Expr::UnaryNot(_)
            | Expr::BinOp { .. }
            | Expr::FieldAccess { .. }
            | Expr::RecordLit { .. }
            | Expr::Call { .. }
            | Expr::If { .. }
            | Expr::Match { .. }
    )
}

fn expr_avoids_vars(expr: &Expr, variant_vars: &BTreeSet<String>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => true,
        Expr::Var(name) => !variant_vars.contains(name),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_avoids_vars(inner, variant_vars),
        Expr::BinOp { lhs, rhs, .. } => {
            expr_avoids_vars(lhs, variant_vars) && expr_avoids_vars(rhs, variant_vars)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_avoids_vars(cond, variant_vars)
                && expr_avoids_vars(then_expr, variant_vars)
                && expr_avoids_vars(else_expr, variant_vars)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().all(|a| expr_avoids_vars(a, variant_vars))
        }
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .all(|(_, e)| expr_avoids_vars(e, variant_vars)),
        Expr::FieldAccess { target, .. } => expr_avoids_vars(target, variant_vars),
        Expr::Match { scrutinee, arms } => {
            expr_avoids_vars(scrutinee, variant_vars)
                && arms.iter().all(|a| expr_avoids_vars(&a.body, variant_vars))
        }
        Expr::Block(block) => {
            let mut reads = BTreeSet::new();
            collect_block_reads(block, &mut reads);
            reads.iter().all(|v| !variant_vars.contains(v))
        }
    }
}

fn expr_is_loop_invariant(
    expr: &Expr,
    variant_vars: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
) -> bool {
    is_expr_pure(expr, pure_fns) && expr_avoids_vars(expr, variant_vars)
}

/// Computes the fixed-point set of loop-variant variables inside `body`:
/// the induction variable, any assigned variable, and any local binding whose
/// initializer depends on a variant variable or is impure.
fn compute_loop_variant_vars(
    loop_var: &str,
    body: &Block,
    pure_fns: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut variant = BTreeSet::new();
    variant.insert(loop_var.to_string());
    collect_assigned_vars_block(body, &mut variant);

    loop {
        let mut changed = false;
        for stmt in &body.stmts {
            match stmt {
                Stmt::Let { name, value, .. } => {
                    if !variant.contains(name) && !expr_is_loop_invariant(value, &variant, pure_fns)
                    {
                        variant.insert(name.clone());
                        changed = true;
                    }
                }
                Stmt::Var { name, .. } => {
                    // Mutable loop-local `var` is conservatively treated as variant
                    // if reassigned; if not reassigned, check initializer purity/invariance.
                    if !variant.contains(name) {
                        variant.insert(name.clone());
                        changed = true;
                    }
                }
                Stmt::For { var, .. } => {
                    if variant.insert(var.clone()) {
                        changed = true;
                    }
                }
                Stmt::Assign { .. } | Stmt::Return { .. } | Stmt::Expr { .. } => {}
            }
        }
        if !changed {
            break;
        }
    }
    variant
}

fn hoist_subexprs_in_expr(
    expr: &mut Expr,
    variant_vars: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    hoisted: &mut Vec<Stmt>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
    span: Span,
) {
    // Hoist maximal non-trivial invariant subexpression directly.
    if is_nontrivial_hoistable_expr(expr) && expr_is_loop_invariant(expr, variant_vars, pure_fns) {
        let temp_name = format!("__licm_{}", *next_id);
        *next_id += 1;
        let orig = std::mem::replace(expr, Expr::Var(temp_name.clone()));
        hoisted.push(Stmt::Let {
            name: temp_name,
            ty: None,
            value: orig,
            span,
        });
        *hoisted_count += 1;
        return;
    }

    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            hoist_subexprs_in_expr(
                inner,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            hoist_subexprs_in_expr(
                lhs,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                rhs,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            hoist_subexprs_in_expr(
                cond,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                then_expr,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            hoist_subexprs_in_expr(
                else_expr,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                hoist_subexprs_in_expr(
                    arg,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                hoist_subexprs_in_expr(
                    fexpr,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::FieldAccess { target, .. } => {
            hoist_subexprs_in_expr(
                target,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
        }
        Expr::Match { scrutinee, arms } => {
            hoist_subexprs_in_expr(
                scrutinee,
                variant_vars,
                pure_fns,
                hoisted,
                next_id,
                hoisted_count,
                span,
            );
            for arm in arms {
                hoist_subexprs_in_expr(
                    &mut arm.body,
                    variant_vars,
                    pure_fns,
                    hoisted,
                    next_id,
                    hoisted_count,
                    span,
                );
            }
        }
        Expr::Block(_) => {}
    }
}

fn licm_block(
    block: &mut Block,
    pure_fns: &BTreeSet<String>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
) {
    let mut new_stmts = Vec::with_capacity(block.stmts.len());

    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                // Process nested blocks/loops innermost-first so invariants can bubble out.
                licm_expr(start, pure_fns, next_id, hoisted_count);
                licm_expr(end, pure_fns, next_id, hoisted_count);
                licm_block(body, pure_fns, next_id, hoisted_count);

                let variant_vars = compute_loop_variant_vars(var, body, pure_fns);
                let mut hoisted_before_loop = Vec::new();
                let mut remaining_body_stmts = Vec::with_capacity(body.stmts.len());
                let loop_span = *span;

                for mut inner_stmt in std::mem::take(&mut body.stmts) {
                    match &mut inner_stmt {
                        Stmt::Let { name, value, .. } => {
                            if !variant_vars.contains(name)
                                && expr_is_loop_invariant(value, &variant_vars, pure_fns)
                            {
                                hoisted_before_loop.push(inner_stmt);
                                *hoisted_count += 1;
                                continue;
                            }
                            hoist_subexprs_in_expr(
                                value,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::Var { value, .. }
                        | Stmt::Assign { value, .. }
                        | Stmt::Return { value, .. } => {
                            hoist_subexprs_in_expr(
                                value,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::Expr { expr, .. } => {
                            hoist_subexprs_in_expr(
                                expr,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                        Stmt::For {
                            start: inner_start,
                            end: inner_end,
                            ..
                        } => {
                            hoist_subexprs_in_expr(
                                inner_start,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            hoist_subexprs_in_expr(
                                inner_end,
                                &variant_vars,
                                pure_fns,
                                &mut hoisted_before_loop,
                                next_id,
                                hoisted_count,
                                loop_span,
                            );
                            remaining_body_stmts.push(inner_stmt);
                        }
                    }
                }
                body.stmts = remaining_body_stmts;
                if let Some(tail) = body.tail.as_deref_mut() {
                    hoist_subexprs_in_expr(
                        tail,
                        &variant_vars,
                        pure_fns,
                        &mut hoisted_before_loop,
                        next_id,
                        hoisted_count,
                        loop_span,
                    );
                }

                new_stmts.extend(hoisted_before_loop);
                new_stmts.push(stmt);
            }
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                licm_expr(value, pure_fns, next_id, hoisted_count);
                new_stmts.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                licm_expr(expr, pure_fns, next_id, hoisted_count);
                new_stmts.push(stmt);
            }
        }
    }

    block.stmts = new_stmts;
    if let Some(tail) = block.tail.as_deref_mut() {
        licm_expr(tail, pure_fns, next_id, hoisted_count);
    }
}

fn licm_expr(
    expr: &mut Expr,
    pure_fns: &BTreeSet<String>,
    next_id: &mut u32,
    hoisted_count: &mut usize,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            licm_expr(inner, pure_fns, next_id, hoisted_count);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            licm_expr(lhs, pure_fns, next_id, hoisted_count);
            licm_expr(rhs, pure_fns, next_id, hoisted_count);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            licm_expr(cond, pure_fns, next_id, hoisted_count);
            licm_expr(then_expr, pure_fns, next_id, hoisted_count);
            licm_expr(else_expr, pure_fns, next_id, hoisted_count);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                licm_expr(arg, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                licm_expr(fexpr, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::FieldAccess { target, .. } => {
            licm_expr(target, pure_fns, next_id, hoisted_count);
        }
        Expr::Match { scrutinee, arms } => {
            licm_expr(scrutinee, pure_fns, next_id, hoisted_count);
            for arm in arms {
                licm_expr(&mut arm.body, pure_fns, next_id, hoisted_count);
            }
        }
        Expr::Block(block) => {
            licm_block(block, pure_fns, next_id, hoisted_count);
        }
    }
}

fn run_licm_fn(
    body: &mut Block,
    pure_fns: &BTreeSet<String>,
    report: &mut P1MirOptimizationReport,
) {
    let mut next_id: u32 = 0;
    licm_block(body, pure_fns, &mut next_id, &mut report.hoisted_invariants);
}

// ============================================================================
// Pass 4: DCE (Backward Liveness Analysis & Dead Code Elimination)
// ============================================================================

fn dce_nested_expr(expr: &mut Expr, pure_fns: &BTreeSet<String>, removed: &mut usize) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => dce_nested_expr(inner, pure_fns, removed),
        Expr::BinOp { lhs, rhs, .. } => {
            dce_nested_expr(lhs, pure_fns, removed);
            dce_nested_expr(rhs, pure_fns, removed);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            dce_nested_expr(cond, pure_fns, removed);
            dce_nested_expr(then_expr, pure_fns, removed);
            dce_nested_expr(else_expr, pure_fns, removed);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                dce_nested_expr(arg, pure_fns, removed);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                dce_nested_expr(fexpr, pure_fns, removed);
            }
        }
        Expr::FieldAccess { target, .. } => dce_nested_expr(target, pure_fns, removed),
        Expr::Match { scrutinee, arms } => {
            dce_nested_expr(scrutinee, pure_fns, removed);
            for arm in arms {
                dce_nested_expr(&mut arm.body, pure_fns, removed);
            }
        }
        Expr::Block(block) => {
            let mut empty_exit = BTreeSet::new();
            dce_block_fixed_point(block, &mut empty_exit, pure_fns, removed);
        }
    }
}

/// Runs a single backward liveness sweep over `block`, returning the set of
/// variables live at entry to `block` and whether any statement was eliminated.
fn dce_block_pass(
    block: &mut Block,
    live_out: &BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) -> (BTreeSet<String>, bool) {
    let mut changed = false;

    // 1. Eliminate unreachable statements strictly following an unconditional Return.
    if let Some(ret_idx) = block
        .stmts
        .iter()
        .position(|s| matches!(s, Stmt::Return { .. }))
    {
        let trailing = block.stmts.len().saturating_sub(ret_idx + 1);
        if trailing > 0 {
            block.stmts.truncate(ret_idx + 1);
            *removed += trailing;
            changed = true;
        }
        if block.tail.is_some() {
            block.tail = None;
            changed = true;
        }
    }

    // 2. Initialize backward live set from live_out + block.tail.
    let mut live = live_out.clone();
    if let Some(tail) = block.tail.as_deref_mut() {
        dce_nested_expr(tail, pure_fns, removed);
        collect_expr_reads(tail, &mut live);
    }

    // 3. Sweep statements in reverse order.
    let mut kept_rev = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts).into_iter().rev() {
        match &mut stmt {
            Stmt::Return { value, .. } => {
                dce_nested_expr(value, pure_fns, removed);
                live.clear();
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(value, pure_fns, removed);
                live.remove(name);
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Assign { name, value, .. } => {
                if !live.contains(name) && is_expr_pure(value, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(value, pure_fns, removed);
                live.remove(name);
                collect_expr_reads(value, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::Expr { expr, .. } => {
                if is_expr_pure(expr, pure_fns) {
                    *removed += 1;
                    changed = true;
                    continue;
                }
                dce_nested_expr(expr, pure_fns, removed);
                collect_expr_reads(expr, &mut live);
                kept_rev.push(stmt);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                // Compute fixed-point loop exit liveness: variables live after the
                // loop OR carried around the back-edge into the next iteration.
                let mut loop_live = live.clone();
                let mut body_reads = BTreeSet::new();
                collect_block_reads(body, &mut body_reads);
                body_reads.remove(var);
                loop_live.extend(body_reads);

                let (body_live_in, body_changed) =
                    dce_block_pass(body, &loop_live, pure_fns, removed);
                if body_changed {
                    changed = true;
                }

                if body.stmts.is_empty()
                    && body.tail.is_none()
                    && is_expr_pure(start, pure_fns)
                    && is_expr_pure(end, pure_fns)
                {
                    *removed += 1;
                    changed = true;
                    continue;
                }

                dce_nested_expr(start, pure_fns, removed);
                dce_nested_expr(end, pure_fns, removed);

                for v in body_live_in {
                    if v != *var {
                        live.insert(v);
                    }
                }
                collect_expr_reads(start, &mut live);
                collect_expr_reads(end, &mut live);
                kept_rev.push(stmt);
            }
        }
    }

    kept_rev.reverse();
    block.stmts = kept_rev;
    (live, changed)
}

fn dce_block_fixed_point(
    block: &mut Block,
    live_out: &mut BTreeSet<String>,
    pure_fns: &BTreeSet<String>,
    removed: &mut usize,
) {
    loop {
        let (_, changed) = dce_block_pass(block, live_out, pure_fns, removed);
        if !changed {
            break;
        }
    }
}

fn run_dce_fn(body: &mut Block, pure_fns: &BTreeSet<String>, report: &mut P1MirOptimizationReport) {
    let mut exit_live = BTreeSet::new();
    dce_block_fixed_point(
        body,
        &mut exit_live,
        pure_fns,
        &mut report.dce_removed_stmts,
    );
}

// ============================================================================
// Pass 5: Escape Analysis & Stack Promotion (Zone A 100% Stack Allocation)
// ============================================================================

#[derive(Debug, Clone, Default)]
struct LocalUseSummary {
    ty: Option<Type>,
    total_uses: usize,
    field_only_uses: usize,
    returned_directly: bool,
    escapes_to_effect: bool,
    escapes_to_impure_call: bool,
    init_from_heap_alloc: bool,
}

fn infer_expr_type(
    expr: &Expr,
    var_types: &BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
) -> Type {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Type::Int,
        Expr::BoolLit(_) => Type::Bool,
        Expr::StrLit(_) => Type::Named("String".to_string()),
        Expr::Var(name) => var_types.get(name).cloned().unwrap_or(Type::Int),
        Expr::UnaryNeg(_) => Type::Int,
        Expr::UnaryNot(_) => Type::Bool,
        Expr::BinOp { op, .. } => match op {
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => Type::Bool,
            _ => Type::Int,
        },
        Expr::If { then_expr, .. } => infer_expr_type(then_expr, var_types, ctx),
        Expr::Call { name, .. } => ctx
            .fn_ret_types
            .get(name.as_str())
            .copied()
            .cloned()
            .unwrap_or(Type::Int),
        Expr::Perform {
            effect_name, op, ..
        } => ctx
            .effect_op_ret_types
            .get(&(effect_name.as_str(), op.as_str()))
            .copied()
            .cloned()
            .unwrap_or(Type::Int),
        Expr::RecordLit { type_name, .. } => Type::Named(type_name.clone()),
        Expr::FieldAccess { target, field } => {
            if let Type::Named(rec_name) = infer_expr_type(target, var_types, ctx)
                && let Some(fields) = ctx.record_fields.get(rec_name.as_str())
                && let Some(&fty) = fields.get(field.as_str())
            {
                return fty.clone();
            }
            Type::Int
        }
        Expr::EnumVariant { enum_name, .. } => Type::Named(enum_name.clone()),
        Expr::Match { arms, .. } => arms
            .first()
            .map(|a| infer_expr_type(&a.body, var_types, ctx))
            .unwrap_or(Type::Int),
        Expr::Block(block) => block
            .tail
            .as_deref()
            .map(|t| infer_expr_type(t, var_types, ctx))
            .unwrap_or(Type::Int),
    }
}

fn expr_contains_heap_alloc(expr: &Expr) -> bool {
    match expr {
        Expr::Call { name, args } => {
            is_heap_allocator_call(name) || args.iter().any(expr_contains_heap_alloc)
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => expr_contains_heap_alloc(inner),
        Expr::BinOp { lhs, rhs, .. } => {
            expr_contains_heap_alloc(lhs) || expr_contains_heap_alloc(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_contains_heap_alloc(cond)
                || expr_contains_heap_alloc(then_expr)
                || expr_contains_heap_alloc(else_expr)
        }
        Expr::Perform { args, .. } => args.iter().any(expr_contains_heap_alloc),
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, e)| expr_contains_heap_alloc(e)),
        Expr::FieldAccess { target, .. } => expr_contains_heap_alloc(target),
        Expr::Match { scrutinee, arms } => {
            expr_contains_heap_alloc(scrutinee)
                || arms.iter().any(|a| expr_contains_heap_alloc(&a.body))
        }
        Expr::Block(block) => {
            block.stmts.iter().any(|s| match s {
                Stmt::Let { value, .. }
                | Stmt::Var { value, .. }
                | Stmt::Assign { value, .. }
                | Stmt::Return { value, .. } => expr_contains_heap_alloc(value),
                Stmt::For { start, end, .. } => {
                    expr_contains_heap_alloc(start) || expr_contains_heap_alloc(end)
                }
                Stmt::Expr { expr, .. } => expr_contains_heap_alloc(expr),
            }) || block.tail.as_deref().is_some_and(expr_contains_heap_alloc)
        }
        _ => false,
    }
}

fn record_escape_expr(
    expr: &Expr,
    in_return: bool,
    in_effect: bool,
    in_impure_call: bool,
    pure_fns: &BTreeSet<String>,
    var_types: &mut BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
    uses: &mut BTreeMap<String, LocalUseSummary>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => {}
        Expr::Var(name) => {
            if let Some(entry) = uses.get_mut(name) {
                entry.total_uses += 1;
                if in_return {
                    entry.returned_directly = true;
                }
                if in_effect {
                    entry.escapes_to_effect = true;
                }
                if in_impure_call {
                    entry.escapes_to_impure_call = true;
                }
            }
        }
        Expr::FieldAccess { target, .. } => {
            if let Expr::Var(name) = target.as_ref() {
                if let Some(entry) = uses.get_mut(name) {
                    entry.total_uses += 1;
                    entry.field_only_uses += 1;
                }
            } else {
                record_escape_expr(
                    target,
                    false,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            record_escape_expr(
                inner,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            record_escape_expr(
                lhs,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                rhs,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            record_escape_expr(
                cond,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                then_expr,
                in_return,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            record_escape_expr(
                else_expr,
                in_return,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
        }
        Expr::Call { name, args } => {
            let impure = !pure_fns.contains(name);
            for arg in args {
                record_escape_expr(
                    arg,
                    false,
                    in_effect,
                    in_impure_call || impure,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                record_escape_expr(
                    arg,
                    false,
                    true,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                record_escape_expr(
                    fexpr,
                    in_return,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Match { scrutinee, arms } => {
            record_escape_expr(
                scrutinee,
                false,
                in_effect,
                in_impure_call,
                pure_fns,
                var_types,
                ctx,
                uses,
            );
            for arm in arms {
                record_escape_expr(
                    &arm.body,
                    in_return,
                    in_effect,
                    in_impure_call,
                    pure_fns,
                    var_types,
                    ctx,
                    uses,
                );
            }
        }
        Expr::Block(block) => {
            record_escape_block(block, in_return, pure_fns, var_types, ctx, uses);
        }
    }
}

fn record_escape_block(
    block: &Block,
    tail_is_return: bool,
    pure_fns: &BTreeSet<String>,
    var_types: &mut BTreeMap<String, Type>,
    ctx: &ProgramContext<'_>,
    uses: &mut BTreeMap<String, LocalUseSummary>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            }
            | Stmt::Var {
                name, ty, value, ..
            } => {
                record_escape_expr(value, false, false, false, pure_fns, var_types, ctx, uses);
                let resolved_ty = ty
                    .clone()
                    .unwrap_or_else(|| infer_expr_type(value, var_types, ctx));
                if !is_synthetic_temp(name) {
                    let entry = uses.entry(name.clone()).or_default();
                    entry.ty = Some(resolved_ty.clone());
                    if expr_contains_heap_alloc(value) {
                        entry.init_from_heap_alloc = true;
                    }
                }
                var_types.insert(name.clone(), resolved_ty);
            }
            Stmt::Assign { name, value, .. } => {
                record_escape_expr(value, false, false, false, pure_fns, var_types, ctx, uses);
                if let Some(entry) = uses.get_mut(name)
                    && expr_contains_heap_alloc(value)
                {
                    entry.init_from_heap_alloc = true;
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                record_escape_expr(start, false, false, false, pure_fns, var_types, ctx, uses);
                record_escape_expr(end, false, false, false, pure_fns, var_types, ctx, uses);
                var_types.insert(var.clone(), Type::Int);
                if !is_synthetic_temp(var) {
                    let entry = uses.entry(var.clone()).or_default();
                    entry.ty = Some(Type::Int);
                }
                record_escape_block(body, false, pure_fns, var_types, ctx, uses);
            }
            Stmt::Return { value, .. } => {
                record_escape_expr(value, true, false, false, pure_fns, var_types, ctx, uses);
            }
            Stmt::Expr { expr, .. } => {
                record_escape_expr(expr, false, false, false, pure_fns, var_types, ctx, uses);
            }
        }
    }
    if let Some(tail) = &block.tail {
        record_escape_expr(
            tail,
            tail_is_return,
            false,
            false,
            pure_fns,
            var_types,
            ctx,
            uses,
        );
    }
}

fn classify_local(
    summary: &LocalUseSummary,
    mir: &P1MirLoweringArtifact,
    enum_names: &BTreeSet<&str>,
) -> (EscapeClass, bool, bool) {
    let ty = summary.ty.as_ref().unwrap_or(&Type::Int);

    // Explicit dynamic heap container or raw heap allocator call -> HeapEscaping.
    if is_dynamic_heap_type(ty) || summary.init_from_heap_alloc {
        return (EscapeClass::HeapEscaping, false, false);
    }

    // Outside Zone A zero-alloc compliance, non-scalar values escaping to an
    // external effect or impure boundary are conservatively marked HeapEscaping.
    if !mir.zero_alloc_zone_a_ok
        && !is_scalar_type(ty, enum_names)
        && (summary.escapes_to_effect || summary.escapes_to_impure_call)
    {
        return (EscapeClass::HeapEscaping, false, false);
    }

    // Primitive scalars & enum discriminants -> StackScalar (100% stack promoted).
    if is_scalar_type(ty, enum_names) {
        return (EscapeClass::StackScalar, true, false);
    }

    // Non-escaping aggregate accessed strictly by field borrow -> BorrowedRef
    // (stack-promoted + copy-elided).
    if !summary.returned_directly
        && !summary.escapes_to_effect
        && !summary.escapes_to_impure_call
        && summary.total_uses > 0
        && summary.field_only_uses == summary.total_uses
    {
        return (EscapeClass::BorrowedRef, true, true);
    }

    // Value-semantic aggregate in Zone A: CopyValue, stack-promoted.
    // Single-use move or direct return qualifies for NRVO / copy elision.
    let copy_elided =
        (summary.returned_directly && summary.total_uses <= 1) || summary.total_uses == 1;
    (EscapeClass::CopyValue, true, copy_elided)
}

fn run_escape_analysis_fn(
    func: &FnDecl,
    body: &Block,
    mir: &P1MirLoweringArtifact,
    ctx: &ProgramContext<'_>,
    report: &mut P1MirOptimizationReport,
) {
    let mut var_types = BTreeMap::new();
    let mut uses: BTreeMap<String, LocalUseSummary> = BTreeMap::new();

    for param in &func.params {
        var_types.insert(param.name.clone(), param.ty.clone());
        uses.insert(
            param.name.clone(),
            LocalUseSummary {
                ty: Some(param.ty.clone()),
                ..LocalUseSummary::default()
            },
        );
    }

    record_escape_block(body, true, &ctx.pure_fns, &mut var_types, ctx, &mut uses);

    for (local_name, summary) in &uses {
        let (escape_class, stack_promoted, copy_elided) =
            classify_local(summary, mir, &ctx.enum_names);
        let mut key = String::with_capacity(func.name.len() + 2 + local_name.len());
        key.push_str(&func.name);
        key.push_str("::");
        key.push_str(local_name);
        report.escape_classes.insert(key, escape_class);
        if stack_promoted {
            report.stack_promoted_locals += 1;
        }
        if copy_elided {
            report.copy_elided_locals += 1;
        }
    }
}

// ============================================================================
// Public Entry Point
// ============================================================================

/// Executes the 5-pass deterministic P-1 MIR middle-end optimization pipeline
/// (SCCP, GVN, LICM, DCE, and Escape Analysis & Stack Promotion) over `program`
/// using the Stage 4 lowering context in `mir`.
pub fn optimize_p1_program_mir(
    program: &crate::Program,
    mir: &crate::spine_stage4_mir::P1MirLoweringArtifact,
) -> P1MirOptimizationReport {
    let ctx = ProgramContext::from_program(program);
    let mut report = P1MirOptimizationReport::default();

    for func in &program.functions {
        let mut optimized_body = func.body.clone();

        // Pass 1: Sparse Conditional Constant Propagation & dead-branch pruning.
        run_sccp_fn(func, &mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 2: Global Value Numbering (canonical BTreeMap keys, O(N log N)).
        run_gvn_fn(func, &mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 3: Loop-Invariant Code Motion out of bounded `for` loops.
        run_licm_fn(&mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 4: Backward liveness analysis & dead-code elimination.
        run_dce_fn(&mut optimized_body, &ctx.pure_fns, &mut report);

        // Pass 5: Escape analysis & Zone A stack promotion.
        run_escape_analysis_fn(func, &optimized_body, mir, &ctx, &mut report);
    }

    // Fold constant expressions in `design` transitions and classify design state fields.
    for design in &program.designs {
        for trans in &design.transitions {
            let mut env = SccpEnv::new();
            env.insert(trans.param_name.clone(), LatticeVal::Bottom);
            for st in &design.states {
                env.insert(st.name.clone(), LatticeVal::Bottom);
            }
            if let Some(guard) = &trans.guard {
                let mut g = guard.clone();
                sccp_expr(
                    &mut g,
                    &mut env,
                    &ctx.pure_fns,
                    &mut report.folded_constants,
                );
            }
            for (_, upd) in &trans.updates {
                let mut u = upd.clone();
                sccp_expr(
                    &mut u,
                    &mut env,
                    &ctx.pure_fns,
                    &mut report.folded_constants,
                );
            }
        }
        for st in &design.states {
            let summary = LocalUseSummary {
                ty: Some(st.ty.clone()),
                ..LocalUseSummary::default()
            };
            let (cls, stack_promoted, copy_elided) = classify_local(&summary, mir, &ctx.enum_names);
            let mut key = String::with_capacity(8 + design.name.len() + 2 + st.name.len());
            key.push_str("design::");
            key.push_str(&design.name);
            key.push_str("::");
            key.push_str(&st.name);
            report.escape_classes.insert(key, cls);
            if stack_promoted {
                report.stack_promoted_locals += 1;
            }
            if copy_elided {
                report.copy_elided_locals += 1;
            }
        }
    }

    report
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use crate::spine_stage4_mir::lower_p1_program_to_mir;

    fn zone_a_mir(program: &Program, src: &str) -> P1MirLoweringArtifact {
        lower_p1_program_to_mir(program, src).unwrap_or(P1MirLoweringArtifact {
            basic_block_count: 1,
            bounded_loop_count: 0,
            has_within_fuel_bound: false,
            zero_alloc_zone_a_ok: true,
            estimated_stack_bytes: 64,
        })
    }

    #[test]
    fn test_sccp_constant_folding_and_dead_branch_pruning() {
        let src = r#"
            fn sccp_demo(x: Int) -> Int {
                let a: Int = 10 + 20;
                let b: Int = a * 2;
                let flag: Bool = b == 60;
                if flag {
                    x + b
                } else {
                    x + 9999
                }
            }
        "#;
        let program = parse(src).expect("sccp_demo should parse");
        let mir = zone_a_mir(&program, src);
        let report = optimize_p1_program_mir(&program, &mir);

        assert!(
            report.folded_constants >= 4,
            "expected constant folding + propagation + dead-branch pruning, got {}",
            report.folded_constants
        );
        assert!(report.all_locals_stack_allocated());
        assert_eq!(
            report.escape_classes.get("sccp_demo::x"),
            Some(&EscapeClass::StackScalar)
        );
    }

    #[test]
    fn test_gvn_commutative_subexpression_elimination() {
        let src = r#"
            fn gvn_demo(a: Int, b: Int) -> Int {
                let first: Int = a + b;
                let second: Int = b + a;
                let third: Int = (a * b) + (b * a);
                first + second + third
            }
        "#;
        let program = parse(src).expect("gvn_demo should parse");
        let mir = zone_a_mir(&program, src);
        let report = optimize_p1_program_mir(&program, &mir);

        assert!(
            report.gvn_eliminated >= 2,
            "expected commutative GVN elimination for `b + a` and `b * a`, got {}",
            report.gvn_eliminated
        );
        assert!(report.all_locals_stack_allocated());
    }

    #[test]
    fn test_licm_hoists_loop_invariant_binding_and_subexpr() {
        let src = r#"
            fn licm_demo(a: Int, b: Int, n: Int) -> Int {
                var acc: Int = 0;
                for i in 0..n {
                    let scale: Int = a * b;
                    acc = acc + scale + (a + b) + i;
                }
                acc
            }
        "#;
        let program = parse(src).expect("licm_demo should parse");
        let mir = zone_a_mir(&program, src);
        let report = optimize_p1_program_mir(&program, &mir);

        assert!(
            report.hoisted_invariants >= 2,
            "expected LICM to hoist `scale = a * b` and `a + b`, got {}",
            report.hoisted_invariants
        );
        assert!(report.all_locals_stack_allocated());
    }

    #[test]
    fn test_dce_backward_liveness_eliminates_dead_chain_and_post_return() {
        let src = r#"
            fn dce_demo(x: Int) -> Int {
                let dead1: Int = x + 1;
                let dead2: Int = dead1 * 3;
                let live: Int = x + 7;
                return live;
                let unreachable_local: Int = x + 42;
            }
        "#;
        let program = parse(src).expect("dce_demo should parse");
        let mir = zone_a_mir(&program, src);
        let report = optimize_p1_program_mir(&program, &mir);

        assert!(
            report.dce_removed_stmts >= 3,
            "expected DCE to eliminate dead2, dead1, and unreachable_local, got {}",
            report.dce_removed_stmts
        );
        assert!(
            !report.escape_classes.contains_key("dce_demo::dead1"),
            "dead1 should be removed before escape analysis"
        );
        assert!(
            !report.escape_classes.contains_key("dce_demo::dead2"),
            "dead2 should be removed before escape analysis"
        );
    }

    #[test]
    fn test_escape_analysis_stack_promotion_and_copy_elision_zone_a() {
        let src = r#"
            type Point = { x: Int, y: Int };

            fn read_point(a: Int, b: Int) -> Int {
                let pt: Point = Point { x: a, y: b };
                let sum: Int = pt.x + pt.y;
                sum
            }

            fn make_point(a: Int, b: Int) -> Point {
                let out: Point = Point { x: a, y: b };
                return out;
            }
        "#;
        let program = parse(src).expect("escape demo should parse");
        let mir = zone_a_mir(&program, src);
        assert!(mir.zero_alloc_zone_a_ok);

        let report = optimize_p1_program_mir(&program, &mir);

        assert!(report.all_locals_stack_allocated());
        assert_eq!(
            report.escape_classes.get("read_point::pt"),
            Some(&EscapeClass::BorrowedRef)
        );
        assert_eq!(
            report.escape_classes.get("read_point::sum"),
            Some(&EscapeClass::StackScalar)
        );
        assert_eq!(
            report.escape_classes.get("make_point::out"),
            Some(&EscapeClass::CopyValue)
        );
        assert!(report.stack_promoted_locals >= 6);
        assert!(report.copy_elided_locals >= 2);
    }

    #[test]
    fn test_escape_analysis_flags_heap_escaping_outside_zone_a() {
        let src = r#"
            type Blob = { id: Int };
            effect Net { fn send(b: Blob) -> Int; }

            fn transmit(n: Int) -> Int with Net {
                let payload: Blob = Blob { id: n };
                perform Net.send(payload)
            }
        "#;
        let program = parse(src).expect("transmit should parse");
        let non_zone_a_mir = P1MirLoweringArtifact {
            basic_block_count: 1,
            bounded_loop_count: 0,
            has_within_fuel_bound: false,
            zero_alloc_zone_a_ok: false,
            estimated_stack_bytes: 64,
        };

        let report = optimize_p1_program_mir(&program, &non_zone_a_mir);
        assert_eq!(
            report.escape_classes.get("transmit::payload"),
            Some(&EscapeClass::HeapEscaping)
        );
        assert!(!report.all_locals_stack_allocated());
    }

    #[test]
    fn test_determinism_across_repeated_runs() {
        let src = r#"
            fn combined(a: Int, b: Int, n: Int) -> Int {
                let c: Int = 2 + 3;
                let unused: Int = a + 99;
                let s1: Int = a + b;
                let s2: Int = b + a;
                var total: Int = s1 + s2;
                for i in 0..n {
                    let k: Int = a * c;
                    total = total + k + i;
                }
                total
            }
        "#;
        let program = parse(src).expect("combined should parse");
        let mir = zone_a_mir(&program, src);

        let r1 = optimize_p1_program_mir(&program, &mir);
        let r2 = optimize_p1_program_mir(&program, &mir);
        assert_eq!(r1, r2);
        assert!(r1.folded_constants >= 1);
        assert!(r1.gvn_eliminated >= 1);
        assert!(r1.hoisted_invariants >= 1);
        assert!(r1.dce_removed_stmts >= 1);
        assert!(r1.all_locals_stack_allocated());
    }
}
