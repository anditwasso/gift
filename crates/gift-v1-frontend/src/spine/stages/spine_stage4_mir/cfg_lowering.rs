//! @spec(SPEC-M4)
//! Part 2: AST -> CFG Ownership Graph Lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::cfg_dataflow_ownership::{CfgNode, CfgOp};
use crate::{BinOp, Block, Expr, FnDecl, Program, Stmt, Type};

use super::match_compile::infer_simple_expr_type;

// ============================================================================
// Part 2: AST -> CFG Ownership Graph Lowering
// ============================================================================

pub(super) fn build_record_field_types(program: &Program) -> BTreeMap<String, Vec<Type>> {
    let mut map = BTreeMap::new();
    for rec in &program.records {
        let field_tys: Vec<Type> = rec.fields.iter().map(|f| f.ty.clone()).collect();
        map.insert(rec.name.clone(), field_tys);
    }
    map
}

fn is_type_copy_cfg(
    ty: &Type,
    records: &BTreeMap<String, Vec<Type>>,
    enums: &BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> bool {
    match ty {
        Type::Int | Type::Bool => true,
        Type::Named(name) => match name.as_str() {
            "Int" | "I128" | "i128" | "I64" | "i64" | "I32" | "i32" | "I16" | "i16" | "I8"
            | "i8" | "U128" | "u128" | "U64" | "u64" | "U32" | "u32" | "U16" | "u16" | "U8"
            | "u8" | "Usize" | "usize" | "Isize" | "isize" | "Bool" | "bool" | "Decimal"
            | "Duration" | "Timestamp" | "Unit" | "()" => true,
            "Str" | "String" | "Text" | "Bytes" => false,
            other => {
                if enums.contains(other) {
                    return true;
                }
                if let Some(fields) = records.get(other) {
                    if !visiting.insert(other.to_string()) {
                        return false;
                    }
                    let all_copy = fields
                        .iter()
                        .all(|f_ty| is_type_copy_cfg(f_ty, records, enums, visiting));
                    visiting.remove(other);
                    all_copy
                } else {
                    false
                }
            }
        },
        Type::Generic { name, args } => match name.as_str() {
            "Decimal" => true,
            "Option" | "Result" => args
                .iter()
                .all(|arg| is_type_copy_cfg(arg, records, enums, visiting)),
            "Vec" | "BTreeMap" | "BTreeSet" | "Box" | "Rc" | "Arc" | "LinkedList" | "VecDeque" => {
                false
            }
            _ => false,
        },
        Type::Fn { .. } => true,
    }
}

/// Computes per-function borrow-first parameter flags matching Stage 6 Rust-0 ABI.
///
/// A non-`Copy` parameter is borrowed when the callee never mutates it and never
/// consumes/moves it into a returned value, record field, variable binding, or
/// non-borrowed callee argument.
pub(super) fn collect_fn_borrowed_params(
    program: &Program,
    records: &BTreeMap<String, Vec<Type>>,
    enums: &BTreeSet<String>,
) -> BTreeMap<String, Vec<bool>> {
    let mut borrowed_map: BTreeMap<String, Vec<bool>> = BTreeMap::new();
    for func in &program.functions {
        let mut flags = Vec::with_capacity(func.params.len());
        for param in &func.params {
            let is_copy = is_type_copy_cfg(&param.ty, records, enums, &mut BTreeSet::new());
            flags.push(!is_copy);
        }
        borrowed_map.insert(func.name.clone(), flags);
    }

    let max_iters = program.functions.len().min(8) + 1;
    for _ in 0..max_iters {
        let mut changed = false;
        let snapshot = borrowed_map.clone();
        for func in &program.functions {
            let mut next_flags = Vec::with_capacity(func.params.len());
            for (idx, param) in func.params.iter().enumerate() {
                let was_borrowed = snapshot
                    .get(&func.name)
                    .and_then(|v| v.get(idx))
                    .copied()
                    .unwrap_or(false);
                let stay_borrowed = was_borrowed
                    && !param_is_mutated_or_moved_in_block(&param.name, &func.body, &snapshot);
                if stay_borrowed != was_borrowed {
                    changed = true;
                }
                next_flags.push(stay_borrowed);
            }
            borrowed_map.insert(func.name.clone(), next_flags);
        }
        if !changed {
            break;
        }
    }

    borrowed_map
}

fn param_is_mutated_or_moved_in_block(
    var: &str,
    block: &Block,
    borrowed_map: &BTreeMap<String, Vec<bool>>,
) -> bool {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                if expr_moves_var(var, value, borrowed_map) {
                    return true;
                }
                if name == var {
                    return false;
                }
            }
            Stmt::Assign { name, value, .. } => {
                if name == var || expr_moves_var(var, value, borrowed_map) {
                    return true;
                }
            }
            Stmt::For {
                var: loop_var,
                start,
                end,
                body,
                ..
            } => {
                if expr_has_inner_move(var, start, borrowed_map)
                    || expr_has_inner_move(var, end, borrowed_map)
                {
                    return true;
                }
                if loop_var != var && param_is_mutated_or_moved_in_block(var, body, borrowed_map) {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if expr_moves_var(var, value, borrowed_map) {
                    return true;
                }
            }
            Stmt::Expr { expr, .. } => {
                if expr_has_inner_move(var, expr, borrowed_map) {
                    return true;
                }
            }
        }
    }
    if let Some(tail) = &block.tail
        && expr_moves_var(var, tail, borrowed_map)
    {
        return true;
    }
    false
}

/// Checks whether `var` appears in an ownership-consuming position within `expr`.
fn expr_moves_var(var: &str, expr: &Expr, borrowed_map: &BTreeMap<String, Vec<bool>>) -> bool {
    match expr {
        Expr::Var(name) => name == var,
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_has_inner_move(var, cond, borrowed_map)
                || expr_moves_var(var, then_expr, borrowed_map)
                || expr_moves_var(var, else_expr, borrowed_map)
        }
        Expr::Match { scrutinee, arms } => {
            expr_has_inner_move(var, scrutinee, borrowed_map)
                || arms
                    .iter()
                    .any(|arm| expr_moves_var(var, &arm.body, borrowed_map))
        }
        Expr::Block(block) => param_is_mutated_or_moved_in_block(var, block, borrowed_map),
        other => expr_has_inner_move(var, other, borrowed_map),
    }
}

/// Checks whether evaluating `expr` consumes `var` via a nested consuming construct
/// (record construction, variable binding, return, or non-borrowed call argument).
fn expr_has_inner_move(var: &str, expr: &Expr, borrowed_map: &BTreeMap<String, Vec<bool>>) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. }
        | Expr::Var(_) => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            expr_has_inner_move(var, inner, borrowed_map)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            expr_has_inner_move(var, lhs, borrowed_map)
                || expr_has_inner_move(var, rhs, borrowed_map)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_has_inner_move(var, cond, borrowed_map)
                || expr_has_inner_move(var, then_expr, borrowed_map)
                || expr_has_inner_move(var, else_expr, borrowed_map)
        }
        Expr::Call { name, args } => {
            for (idx, arg) in args.iter().enumerate() {
                let is_borrowed_slot = borrowed_map
                    .get(name)
                    .and_then(|v| v.get(idx))
                    .copied()
                    .unwrap_or(false);
                if is_borrowed_slot {
                    if expr_has_inner_move(var, arg, borrowed_map) {
                        return true;
                    }
                } else if expr_moves_var(var, arg, borrowed_map) {
                    return true;
                }
            }
            false
        }
        Expr::Perform { args, .. } => args
            .iter()
            .any(|arg| expr_moves_var(var, arg, borrowed_map)),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, field_expr)| expr_moves_var(var, field_expr, borrowed_map)),
        Expr::FieldAccess { target, .. } => expr_has_inner_move(var, target, borrowed_map),
        Expr::Match { scrutinee, arms } => {
            expr_has_inner_move(var, scrutinee, borrowed_map)
                || arms
                    .iter()
                    .any(|arm| expr_has_inner_move(var, &arm.body, borrowed_map))
        }
        Expr::Block(block) => param_is_mutated_or_moved_in_block(var, block, borrowed_map),
    }
}

struct CfgBuilder<'a> {
    nodes: Vec<CfgNode>,
    succ_sets: Vec<BTreeSet<usize>>,
    current: usize,
    terminated: bool,
    records: &'a BTreeMap<String, Vec<Type>>,
    enums: &'a BTreeSet<String>,
    borrowed_fn_params: &'a BTreeMap<String, Vec<bool>>,
    var_types: BTreeMap<String, Type>,
}

impl<'a> CfgBuilder<'a> {
    fn new(
        func: &FnDecl,
        records: &'a BTreeMap<String, Vec<Type>>,
        enums: &'a BTreeSet<String>,
        borrowed_fn_params: &'a BTreeMap<String, Vec<bool>>,
    ) -> Self {
        let mut entry_ops = Vec::with_capacity(func.params.len() * 2);
        let mut var_types = BTreeMap::new();
        for param in &func.params {
            entry_ops.push(CfgOp::Declare(param.name.clone()));
            entry_ops.push(CfgOp::Init(param.name.clone()));
            var_types.insert(param.name.clone(), param.ty.clone());
        }
        let entry = CfgNode {
            id: 0,
            ops: entry_ops,
            succs: Vec::new(),
            is_loop_header: false,
        };
        Self {
            nodes: vec![entry],
            succ_sets: vec![BTreeSet::new()],
            current: 0,
            terminated: false,
            records,
            enums,
            borrowed_fn_params,
            var_types,
        }
    }

    fn is_non_copy_var(&self, name: &str) -> bool {
        match self.var_types.get(name) {
            Some(ty) => !is_type_copy_cfg(ty, self.records, self.enums, &mut BTreeSet::new()),
            None => false,
        }
    }

    fn alloc_node(&mut self, is_loop_header: bool) -> usize {
        let id = self.nodes.len();
        self.nodes.push(CfgNode {
            id,
            ops: Vec::new(),
            succs: Vec::new(),
            is_loop_header,
        });
        self.succ_sets.push(BTreeSet::new());
        id
    }

    fn push_op(&mut self, op: CfgOp) {
        if self.terminated {
            let dead = self.alloc_node(false);
            self.current = dead;
            self.terminated = false;
        }
        self.nodes[self.current].ops.push(op);
    }

    fn connect(&mut self, from: usize, to: usize) {
        if let Some(seen) = self.succ_sets.get_mut(from)
            && seen.insert(to)
            && let Some(node) = self.nodes.get_mut(from)
        {
            node.succs.push(to);
        }
    }

    fn lower_block(&mut self, block: &Block) {
        let saved_types = self.var_types.clone();
        for stmt in &block.stmts {
            self.lower_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.lower_consuming_expr(tail);
        }
        self.var_types = saved_types;
    }

    fn lower_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span: _,
            } => {
                let inferred_ty = ty
                    .clone()
                    .or_else(|| infer_simple_expr_type(value, &self.var_types));
                self.lower_consuming_expr(value);
                if let Some(resolved_ty) = inferred_ty {
                    self.var_types.insert(name.clone(), resolved_ty);
                }
                self.push_op(CfgOp::Declare(name.clone()));
                self.push_op(CfgOp::Init(name.clone()));
            }
            Stmt::Var {
                name,
                ty,
                value,
                span: _,
            } => {
                let inferred_ty = ty
                    .clone()
                    .or_else(|| infer_simple_expr_type(value, &self.var_types));
                self.lower_consuming_expr(value);
                if let Some(resolved_ty) = inferred_ty {
                    self.var_types.insert(name.clone(), resolved_ty);
                }
                self.push_op(CfgOp::Declare(name.clone()));
                self.push_op(CfgOp::Init(name.clone()));
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                self.lower_consuming_expr(value);
                self.push_op(CfgOp::Init(name.clone()));
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                self.lower_expr(start);
                self.lower_expr(end);
                self.push_op(CfgOp::Declare(var.clone()));
                self.push_op(CfgOp::Init(var.clone()));

                let pre_header = self.current;
                let pre_live = !self.terminated;
                let header = self.alloc_node(true);
                let body_entry = self.alloc_node(false);
                let exit = self.alloc_node(false);

                if pre_live {
                    self.connect(pre_header, header);
                }
                self.connect(header, body_entry);
                self.connect(header, exit);

                self.current = body_entry;
                self.terminated = false;
                let prev_var_ty = self.var_types.insert(var.clone(), Type::Int);
                self.lower_block(body);
                match prev_var_ty {
                    Some(prev) => {
                        self.var_types.insert(var.clone(), prev);
                    }
                    None => {
                        self.var_types.remove(var);
                    }
                }
                if !self.terminated {
                    self.push_op(CfgOp::Init(var.clone()));
                    let body_exit = self.current;
                    self.connect(body_exit, header);
                }

                self.current = exit;
                self.terminated = !pre_live;
            }
            Stmt::Return { value, span: _ } => {
                self.lower_consuming_expr(value);
                self.terminated = true;
            }
            Stmt::Expr { expr, span: _ } => {
                self.lower_expr(expr);
            }
        }
    }

    /// Lowers an expression in an ownership-consuming position (call arguments,
    /// record field construction, variable binding/assignment, and returns),
    /// emitting `CfgOp::Move` for non-`Copy` variables.
    fn lower_consuming_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Var(name) => {
                if self.is_non_copy_var(name) {
                    self.push_op(CfgOp::Move(name.clone()));
                } else {
                    self.push_op(CfgOp::Read(name.clone()));
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                self.lower_expr(cond);
                let branch_node = self.current;
                let branch_live = !self.terminated;

                let then_node = self.alloc_node(false);
                let else_node = self.alloc_node(false);
                let merge_node = self.alloc_node(false);

                if branch_live {
                    self.connect(branch_node, then_node);
                    self.connect(branch_node, else_node);
                }

                let saved_types = self.var_types.clone();
                self.current = then_node;
                self.terminated = false;
                self.lower_consuming_expr(then_expr);
                let then_falls = !self.terminated;
                if then_falls {
                    let then_exit = self.current;
                    self.connect(then_exit, merge_node);
                }

                self.var_types = saved_types.clone();
                self.current = else_node;
                self.terminated = false;
                self.lower_consuming_expr(else_expr);
                let else_falls = !self.terminated;
                if else_falls {
                    let else_exit = self.current;
                    self.connect(else_exit, merge_node);
                }

                self.var_types = saved_types;
                self.current = merge_node;
                self.terminated = !(then_falls || else_falls);
            }
            Expr::Match { scrutinee, arms } => {
                self.lower_expr(scrutinee);
                if arms.is_empty() {
                    return;
                }

                let dispatch_node = self.current;
                let dispatch_live = !self.terminated;
                let merge_node = self.alloc_node(false);
                let mut any_falls = false;
                let saved_types = self.var_types.clone();

                for arm in arms {
                    let arm_node = self.alloc_node(false);
                    if dispatch_live {
                        self.connect(dispatch_node, arm_node);
                    }
                    self.var_types = saved_types.clone();
                    self.current = arm_node;
                    self.terminated = false;
                    self.lower_consuming_expr(&arm.body);
                    if !self.terminated {
                        let arm_exit = self.current;
                        self.connect(arm_exit, merge_node);
                        any_falls = true;
                    }
                }

                self.var_types = saved_types;
                self.current = merge_node;
                self.terminated = !any_falls;
            }
            Expr::Block(block) => {
                self.lower_block(block);
            }
            _ => self.lower_expr(expr),
        }
    }

    fn lower_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::EnumVariant { .. } => {}
            Expr::Var(name) => {
                if self.is_non_copy_var(name) {
                    self.push_op(CfgOp::BorrowShared(name.clone()));
                } else {
                    self.push_op(CfgOp::Read(name.clone()));
                }
            }
            Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
                self.lower_expr(inner);
            }
            Expr::BinOp { op, lhs, rhs } => match op {
                BinOp::And | BinOp::Or => {
                    self.lower_expr(lhs);
                    let branch_node = self.current;
                    let branch_live = !self.terminated;
                    let rhs_node = self.alloc_node(false);
                    let merge_node = self.alloc_node(false);

                    if branch_live {
                        self.connect(branch_node, rhs_node);
                        self.connect(branch_node, merge_node);
                    }

                    self.current = rhs_node;
                    self.terminated = false;
                    self.lower_expr(rhs);
                    if !self.terminated {
                        let rhs_exit = self.current;
                        self.connect(rhs_exit, merge_node);
                    }

                    self.current = merge_node;
                    self.terminated = !branch_live;
                }
                BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::CheckedAdd
                | BinOp::CheckedSub
                | BinOp::CheckedMul
                | BinOp::CheckedDiv
                | BinOp::CheckedMod
                | BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge => {
                    self.lower_expr(lhs);
                    self.lower_expr(rhs);
                }
            },
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                self.lower_expr(cond);
                let branch_node = self.current;
                let branch_live = !self.terminated;

                let then_node = self.alloc_node(false);
                let else_node = self.alloc_node(false);
                let merge_node = self.alloc_node(false);

                if branch_live {
                    self.connect(branch_node, then_node);
                    self.connect(branch_node, else_node);
                }

                let saved_types = self.var_types.clone();
                self.current = then_node;
                self.terminated = false;
                self.lower_expr(then_expr);
                let then_falls = !self.terminated;
                if then_falls {
                    let then_exit = self.current;
                    self.connect(then_exit, merge_node);
                }

                self.var_types = saved_types.clone();
                self.current = else_node;
                self.terminated = false;
                self.lower_expr(else_expr);
                let else_falls = !self.terminated;
                if else_falls {
                    let else_exit = self.current;
                    self.connect(else_exit, merge_node);
                }

                self.var_types = saved_types;
                self.current = merge_node;
                self.terminated = !(then_falls || else_falls);
            }
            Expr::Call { name, args } => {
                for (idx, arg) in args.iter().enumerate() {
                    let is_borrowed = self
                        .borrowed_fn_params
                        .get(name)
                        .and_then(|v| v.get(idx))
                        .copied()
                        .unwrap_or(false);
                    if is_borrowed {
                        self.lower_expr(arg);
                    } else {
                        self.lower_consuming_expr(arg);
                    }
                }
            }
            Expr::Perform {
                effect_name: _,
                op: _,
                args,
            } => {
                for arg in args {
                    self.lower_consuming_expr(arg);
                }
            }
            Expr::RecordLit {
                type_name: _,
                fields,
            } => {
                for (_, field_expr) in fields {
                    self.lower_consuming_expr(field_expr);
                }
            }
            Expr::FieldAccess { target, field: _ } => {
                self.lower_expr(target);
            }
            Expr::Match { scrutinee, arms } => {
                self.lower_expr(scrutinee);
                if arms.is_empty() {
                    return;
                }

                let dispatch_node = self.current;
                let dispatch_live = !self.terminated;
                let merge_node = self.alloc_node(false);
                let mut any_falls = false;
                let saved_types = self.var_types.clone();

                for arm in arms {
                    let arm_node = self.alloc_node(false);
                    if dispatch_live {
                        self.connect(dispatch_node, arm_node);
                    }
                    self.var_types = saved_types.clone();
                    self.current = arm_node;
                    self.terminated = false;
                    self.lower_expr(&arm.body);
                    if !self.terminated {
                        let arm_exit = self.current;
                        self.connect(arm_exit, merge_node);
                        any_falls = true;
                    }
                }

                self.var_types = saved_types;
                self.current = merge_node;
                self.terminated = !any_falls;
            }
            Expr::Block(block) => {
                self.lower_block(block);
            }
        }
    }
}

pub(super) fn lower_fn_to_cfg(
    func: &FnDecl,
    records: &BTreeMap<String, Vec<Type>>,
    enums: &BTreeSet<String>,
    borrowed_fn_params: &BTreeMap<String, Vec<bool>>,
) -> Vec<CfgNode> {
    let mut builder = CfgBuilder::new(func, records, enums, borrowed_fn_params);
    builder.lower_block(&func.body);
    builder.nodes
}
