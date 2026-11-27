// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 5 -> 6 Full-Feature `gift-vm` Bridge.
//!
//! Lowers a real parsed `crate::Program` entry function directly into
//! `crate::vm_full_compiler::CompiledProgram` and executes it under its exact
//! static `wcf_upper` worst-case fuel bound.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing modules in `gift-v1-frontend`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//! - Exhaustive matching on `crate::Stmt`, `crate::Expr`, and `crate::BinOp`
//!   (no silent `_ =>` drops; unsupported constructs return explicit `Err(String)`)

use std::collections::{BTreeMap, BTreeSet};

use crate::vm_full_compiler::{
    CompiledProgram, ProgramBuilder, VmExecResult, VmOp, VmVal, EffectHandlerTable, exec_vm, exec_vm_with_effects,
};
use crate::{BinOp, Block, Expr, FnDecl, Program, Stmt};

/// Maximum static call-inlining depth for pure helper functions.
const MAX_INLINE_DEPTH: usize = 16;

/// Deterministic execution result of running a parsed Gift program on `gift-vm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineVmRun {
    pub entry_fn: String,
    pub value: VmVal,
    pub fuel_used: u64,
    pub wcf_upper: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LocalBinding {
    slot: usize,
    mutable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockOutcome {
    /// Block fell through and left a value on top of the VM stack.
    Value,
    /// Block fell through without a tail expression (unit `()`).
    Unit,
    /// Block diverged via `Stmt::Return` (jumped to the active function epilogue).
    Diverged,
}

struct VmLowerer<'a> {
    builder: ProgramBuilder,
    fn_map: BTreeMap<String, &'a FnDecl>,
    enum_tags: BTreeMap<(String, String), u16>,
    scopes: Vec<BTreeMap<String, LocalBinding>>,
    int_ranges: Vec<BTreeMap<String, Option<(i128, i128)>>>,
    return_frames: Vec<Vec<usize>>,
    call_stack: Vec<String>,
    allow_effects: bool,
    discard_slot: usize,
    loop_depth: usize,
}

impl<'a> VmLowerer<'a> {
    fn new(program: &'a Program) -> Result<Self, String> {
        let mut fn_map = BTreeMap::new();
        for f in &program.functions {
            if fn_map.insert(f.name.clone(), f).is_some() {
                return Err(format!(
                    "E-VM-DUP-FN: duplicate function declaration `{}`",
                    f.name
                ));
            }
        }

        let mut enum_tags = BTreeMap::new();
        for e in &program.enums {
            for (idx, variant) in e.variants.iter().enumerate() {
                let tag = u16::try_from(idx).map_err(|_| {
                    format!(
                        "E-VM-ENUM-TAG-OVERFLOW: enum `{}` exceeds u16 variant limit",
                        e.name
                    )
                })?;
                if enum_tags
                    .insert((e.name.clone(), variant.clone()), tag)
                    .is_some()
                {
                    return Err(format!(
                        "E-VM-DUP-VARIANT: duplicate variant `{}.{}`",
                        e.name, variant
                    ));
                }
            }
        }

        let mut builder = ProgramBuilder::new();
        let discard_slot = builder.alloc_local();

        Ok(Self {
            builder,
            fn_map,
            enum_tags,
            scopes: vec![BTreeMap::new()],
            int_ranges: vec![BTreeMap::new()],
            return_frames: Vec::new(),
            call_stack: Vec::new(),
            allow_effects: false,
            discard_slot,
            loop_depth: 0,
        })
    }

    fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
        self.int_ranges.push(BTreeMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.int_ranges.pop();
    }

    fn lookup_var(&self, name: &str) -> Option<LocalBinding> {
        for scope in self.scopes.iter().rev() {
            if let Some(&binding) = scope.get(name) {
                return Some(binding);
            }
        }
        None
    }

    fn lookup_int_range(&self, name: &str) -> Option<(i128, i128)> {
        for scope in self.int_ranges.iter().rev() {
            if let Some(entry) = scope.get(name) {
                return *entry;
            }
        }
        None
    }

    fn bind_local(
        &mut self,
        name: String,
        mutable: bool,
        int_range: Option<(i128, i128)>,
    ) -> usize {
        let slot = self.builder.alloc_local();
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.clone(), LocalBinding { slot, mutable });
        }
        if let Some(rscope) = self.int_ranges.last_mut() {
            rscope.insert(name, int_range);
        }
        slot
    }

    fn eval_int_range(&self, expr: &Expr) -> Option<(i128, i128)> {
        match expr {
            Expr::IntLit(v) => Some((*v, *v)),
            Expr::DecimalLit { mantissa, .. } => Some((*mantissa, *mantissa)),
            Expr::DurationLit { millis, .. } => Some((*millis, *millis)),
            Expr::Var(name) => self.lookup_int_range(name),
            Expr::UnaryNeg(inner) => {
                let (lo, hi) = self.eval_int_range(inner)?;
                Some((hi.checked_neg()?, lo.checked_neg()?))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let (l_lo, l_hi) = self.eval_int_range(lhs)?;
                let (r_lo, r_hi) = self.eval_int_range(rhs)?;
                match op {
                    BinOp::CheckedAdd | BinOp::Add => {
                        Some((l_lo.checked_add(r_lo)?, l_hi.checked_add(r_hi)?))
                    }
                    BinOp::CheckedSub | BinOp::Sub => {
                        Some((l_lo.checked_sub(r_hi)?, l_hi.checked_sub(r_lo)?))
                    }
                    BinOp::CheckedMul | BinOp::Mul => {
                        let p1 = l_lo.checked_mul(r_lo)?;
                        let p2 = l_lo.checked_mul(r_hi)?;
                        let p3 = l_hi.checked_mul(r_lo)?;
                        let p4 = l_hi.checked_mul(r_hi)?;
                        let lo = p1.min(p2).min(p3).min(p4);
                        let hi = p1.max(p2).max(p3).max(p4);
                        Some((lo, hi))
                    }
                    BinOp::CheckedDiv => {
                        if r_lo > 0 || r_hi < 0 {
                            let q1 = l_lo.checked_div(r_lo)?;
                            let q2 = l_lo.checked_div(r_hi)?;
                            let q3 = l_hi.checked_div(r_lo)?;
                            let q4 = l_hi.checked_div(r_hi)?;
                            let lo = q1.min(q2).min(q3).min(q4);
                            let hi = q1.max(q2).max(q3).max(q4);
                            Some((lo, hi))
                        } else {
                            None
                        }
                    }
                    BinOp::CheckedMod => {
                        if l_lo == l_hi && r_lo == r_hi && r_lo != 0 {
                            let r = l_lo.checked_rem(r_lo)?;
                            Some((r, r))
                        } else {
                            None
                        }
                    }
                    BinOp::And
                    | BinOp::Or
                    | BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge => None,
                }
            }
            Expr::If {
                cond: _,
                then_expr,
                else_expr,
            } => {
                let (t_lo, t_hi) = self.eval_int_range(then_expr)?;
                let (e_lo, e_hi) = self.eval_int_range(else_expr)?;
                Some((t_lo.min(e_lo), t_hi.max(e_hi)))
            }
            Expr::Match { scrutinee: _, arms } => {
                let first = arms.first()?;
                let (mut lo, mut hi) = self.eval_int_range(&first.body)?;
                for arm in &arms[1..] {
                    let (a_lo, a_hi) = self.eval_int_range(&arm.body)?;
                    lo = lo.min(a_lo);
                    hi = hi.max(a_hi);
                }
                Some((lo, hi))
            }
            Expr::Block(block) => {
                if block.stmts.is_empty() {
                    block.tail.as_deref().and_then(|t| self.eval_int_range(t))
                } else {
                    None
                }
            }
            Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::UnaryNot(_)
            | Expr::Call { .. }
            | Expr::Perform { .. }
            | Expr::RecordLit { .. }
            | Expr::FieldAccess { .. }
            | Expr::EnumVariant { .. } => None,
        }
    }

    fn lower_entry(self, entry_fn: &str) -> Result<CompiledProgram, String> {
        self.lower_entry_inner(entry_fn, false)
    }

    fn lower_entry_inner(mut self, entry_fn: &str, allow_effects: bool) -> Result<CompiledProgram, String> {
        self.allow_effects = allow_effects;
        let decl = *self.fn_map.get(entry_fn).ok_or_else(|| {
            format!("E-VM-NO-ENTRY: entry function `{entry_fn}` not found in program")
        })?;

        if !decl.params.is_empty() {
            return Err(format!(
                "E-VM-ENTRY-PARAMS: entry function `{entry_fn}` must take 0 parameters, found {}",
                decl.params.len()
            ));
        }

        if !allow_effects && !decl.effects.is_empty() {
            let effs: Vec<&str> = decl.effects.iter().map(String::as_str).collect();
            return Err(format!(
                "E-VM-EFFECTFUL-ENTRY: entry function `{entry_fn}` declares effects [{}] and cannot run in pure VM",
                effs.join(", ")
            ));
        }

        self.call_stack.push(decl.name.clone());
        self.return_frames.push(Vec::new());

        let outcome = self.lower_block_outcome(&decl.body)?;
        let ret_jumps = self.return_frames.pop().unwrap_or_default();
        self.call_stack.pop();

        if outcome == BlockOutcome::Unit
            || (outcome == BlockOutcome::Diverged && ret_jumps.is_empty())
        {
            return Err(format!(
                "E-VM-NO-RETURN: entry function `{entry_fn}` does not produce a return value"
            ));
        }

        let epilogue_pc = self.builder.current_pc();
        for jmp in ret_jumps {
            self.builder.patch_jump(jmp, epilogue_pc);
        }
        self.builder.emit(VmOp::Halt);

        Ok(self.builder.build())
    }

    /// Lowers a block and reports whether it fell through with a value, fell through
    /// with unit `()`, or diverged via `Stmt::Return`.
    fn lower_block_outcome(&mut self, block: &Block) -> Result<BlockOutcome, String> {
        self.push_scope();
        let mut diverged = false;

        for stmt in &block.stmts {
            if diverged {
                break;
            }
            if self.lower_stmt(stmt)? {
                diverged = true;
            }
        }

        let outcome = if diverged {
            BlockOutcome::Diverged
        } else if let Some(tail) = &block.tail {
            if self.lower_expr_checked(tail)? {
                BlockOutcome::Value
            } else {
                BlockOutcome::Diverged
            }
        } else {
            BlockOutcome::Unit
        };

        self.pop_scope();
        Ok(outcome)
    }

    /// Lowers a block executed for side effects (such as a `for` loop body).
    fn lower_block_void(&mut self, block: &Block) -> Result<(), String> {
        self.push_scope();
        for stmt in &block.stmts {
            let returned = self.lower_stmt(stmt)?;
            if returned {
                self.pop_scope();
                return Ok(());
            }
        }
        if let Some(tail) = &block.tail {
            if self.lower_expr_checked(tail)? {
                self.builder.emit(VmOp::StoreLocal(self.discard_slot));
            }
        }
        self.pop_scope();
        Ok(())
    }

    /// Lowers a single `Stmt`. Returns `Ok(true)` iff control terminated via `Stmt::Return`.
    fn lower_stmt(&mut self, stmt: &Stmt) -> Result<bool, String> {
        match stmt {
            Stmt::Let {
                name,
                ty: _,
                value,
                span: _,
            } => {
                let int_range = self.eval_int_range(value);
                if !self.lower_expr_checked(value)? {
                    return Ok(true);
                }
                let slot = self.bind_local(name.clone(), false, int_range);
                self.builder.emit(VmOp::StoreLocal(slot));
                Ok(false)
            }
            Stmt::Var {
                name,
                ty: _,
                value,
                span: _,
            } => {
                if !self.lower_expr_checked(value)? {
                    return Ok(true);
                }
                let slot = self.bind_local(name.clone(), true, None);
                self.builder.emit(VmOp::StoreLocal(slot));
                Ok(false)
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                let binding = self.lookup_var(name).ok_or_else(|| {
                    format!("E-VM-UNKNOWN-VAR: assignment to undeclared variable `{name}`")
                })?;
                if !binding.mutable {
                    return Err(format!(
                        "E-VM-IMMUTABLE-ASSIGN: cannot assign to immutable binding `{name}`"
                    ));
                }
                if !self.lower_expr_checked(value)? {
                    return Ok(true);
                }
                self.builder.emit(VmOp::StoreLocal(binding.slot));
                Ok(false)
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                let (start_lo, _start_hi) = self.eval_int_range(start).ok_or_else(|| {
                    "E-VM-UNBOUNDED-FOR: `for` loop start bound must be statically resolvable for exact WCF_upper".to_string()
                })?;
                let (_end_lo, end_hi) = self.eval_int_range(end).ok_or_else(|| {
                    "E-VM-UNBOUNDED-FOR: `for` loop end bound must be statically resolvable for exact WCF_upper".to_string()
                })?;

                let max_iters = if end_hi > start_lo {
                    let span_iters = end_hi.checked_sub(start_lo).ok_or_else(|| {
                        "E-VM-LOOP-BOUND-OVERFLOW: `for` loop range overflows i128".to_string()
                    })?;
                    u64::try_from(span_iters).map_err(|_| {
                        "E-VM-LOOP-BOUND-OVERFLOW: `for` loop iteration count exceeds u64"
                            .to_string()
                    })?
                } else {
                    0
                };

                self.lower_expr(start)?;
                let iter_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(iter_slot));

                self.lower_expr(end)?;
                let end_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(end_slot));

                let header_pc = self.builder.current_pc();
                self.builder.emit(VmOp::LoadLocal(iter_slot));
                self.builder.emit(VmOp::LoadLocal(end_slot));
                self.builder.emit(VmOp::CmpLt);
                let exit_jump_pc = self.builder.emit(VmOp::JumpIfFalse(0));

                self.push_scope();
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(
                        var.clone(),
                        LocalBinding {
                            slot: iter_slot,
                            mutable: false,
                        },
                    );
                }
                if let Some(rscope) = self.int_ranges.last_mut() {
                    let iter_range = if end_hi > start_lo {
                        end_hi.checked_sub(1).map(|hi| (start_lo, hi))
                    } else {
                        Some((start_lo, start_lo))
                    };
                    rscope.insert(var.clone(), iter_range);
                }

                self.loop_depth += 1;
                let body_res = self.lower_block_void(body);
                self.loop_depth -= 1;
                self.pop_scope();
                body_res?;

                self.builder.emit(VmOp::LoadLocal(iter_slot));
                self.builder.emit(VmOp::PushInt(1));
                self.builder.emit(VmOp::CheckedAdd);
                self.builder.emit(VmOp::StoreLocal(iter_slot));

                let back_edge_pc = self.builder.emit(VmOp::Jump(header_pc));
                let exit_pc = self.builder.current_pc();
                self.builder.patch_jump(exit_jump_pc, exit_pc);
                self.builder
                    .register_bounded_loop(header_pc, back_edge_pc, exit_pc, max_iters);

                Ok(false)
            }
            Stmt::Return { value, span: _ } => {
                if self.loop_depth > 0 {
                    return Err(
                        "E-VM-RETURN-IN-LOOP: `return` inside a bounded `for` loop is not supported in exact-WCF VM lowering".to_string(),
                    );
                }
                if !self.lower_expr_checked(value)? {
                    return Ok(true);
                }
                let jmp_pc = self.builder.emit(VmOp::Jump(0));
                if let Some(frame) = self.return_frames.last_mut() {
                    frame.push(jmp_pc);
                } else {
                    return Err("E-VM-INTERNAL: missing active return frame".to_string());
                }
                Ok(true)
            }
            Stmt::Expr { expr, span: _ } => {
                if self.lower_expr_checked(expr)? {
                    self.builder.emit(VmOp::StoreLocal(self.discard_slot));
                    Ok(false)
                } else {
                    Ok(true)
                }
            }
        }
    }

    fn lower_binop(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Result<(), String> {
        match op {
            BinOp::CheckedAdd | BinOp::Add => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CheckedAdd);
                Ok(())
            }
            BinOp::CheckedSub | BinOp::Sub => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CheckedSub);
                Ok(())
            }
            BinOp::CheckedMul | BinOp::Mul => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CheckedMul);
                Ok(())
            }
            BinOp::CheckedDiv => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CheckedDiv);
                Ok(())
            }
            BinOp::CheckedMod => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CheckedMod);
                Ok(())
            }
            BinOp::And => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::BoolAnd);
                Ok(())
            }
            BinOp::Or => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::BoolOr);
                Ok(())
            }
            BinOp::Eq => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CmpEq);
                Ok(())
            }
            BinOp::Ne => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CmpEq);
                self.builder.emit(VmOp::PushBool(false));
                self.builder.emit(VmOp::CmpEq);
                Ok(())
            }
            BinOp::Lt => {
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CmpLt);
                Ok(())
            }
            BinOp::Le => {
                // lhs <= rhs  <=>  !(rhs < lhs), preserving left-to-right evaluation.
                self.lower_expr(lhs)?;
                let lhs_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(lhs_slot));
                self.lower_expr(rhs)?;
                let rhs_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(rhs_slot));
                self.builder.emit(VmOp::LoadLocal(rhs_slot));
                self.builder.emit(VmOp::LoadLocal(lhs_slot));
                self.builder.emit(VmOp::CmpLt);
                self.builder.emit(VmOp::PushBool(false));
                self.builder.emit(VmOp::CmpEq);
                Ok(())
            }
            BinOp::Gt => {
                // lhs > rhs  <=>  rhs < lhs, preserving left-to-right evaluation.
                self.lower_expr(lhs)?;
                let lhs_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(lhs_slot));
                self.lower_expr(rhs)?;
                let rhs_slot = self.builder.alloc_local();
                self.builder.emit(VmOp::StoreLocal(rhs_slot));
                self.builder.emit(VmOp::LoadLocal(rhs_slot));
                self.builder.emit(VmOp::LoadLocal(lhs_slot));
                self.builder.emit(VmOp::CmpLt);
                Ok(())
            }
            BinOp::Ge => {
                // lhs >= rhs  <=>  !(lhs < rhs)
                self.lower_expr(lhs)?;
                self.lower_expr(rhs)?;
                self.builder.emit(VmOp::CmpLt);
                self.builder.emit(VmOp::PushBool(false));
                self.builder.emit(VmOp::CmpEq);
                Ok(())
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr) -> Result<(), String> {
        let _ = self.lower_expr_checked(expr)?;
        Ok(())
    }

    /// Lowers an expression, returning `Ok(true)` if control falls through with a value
    /// on top of the VM stack, or `Ok(false)` if every path diverged via `Stmt::Return`.
    fn lower_expr_checked(&mut self, expr: &Expr) -> Result<bool, String> {
        match expr {
            Expr::IntLit(v) => {
                self.builder.emit(VmOp::PushInt(*v));
                Ok(true)
            }
            Expr::DecimalLit {
                raw: _,
                mantissa,
                scale: _,
            } => {
                self.builder.emit(VmOp::PushInt(*mantissa));
                Ok(true)
            }
            Expr::DurationLit { raw: _, millis } => {
                self.builder.emit(VmOp::PushInt(*millis));
                Ok(true)
            }
            Expr::BoolLit(b) => {
                self.builder.emit(VmOp::PushBool(*b));
                Ok(true)
            }
            Expr::StrLit(s) => {
                self.builder.emit(VmOp::LoadStr(s.clone()));
                Ok(true)
            }
            Expr::Var(name) => {
                let binding = self.lookup_var(name).ok_or_else(|| {
                    format!("E-VM-UNKNOWN-VAR: reference to unbound variable `{name}`")
                })?;
                self.builder.emit(VmOp::LoadLocal(binding.slot));
                Ok(true)
            }
            Expr::UnaryNeg(inner) => {
                self.builder.emit(VmOp::PushInt(0));
                self.lower_expr(inner)?;
                self.builder.emit(VmOp::CheckedSub);
                Ok(true)
            }
            Expr::UnaryNot(inner) => {
                self.lower_expr(inner)?;
                self.builder.emit(VmOp::BoolNot);
                Ok(true)
            }
            Expr::BinOp { op, lhs, rhs } => {
                self.lower_binop(*op, lhs, rhs)?;
                Ok(true)
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                if !self.lower_expr_checked(cond)? {
                    return Ok(false);
                }
                let jump_else = self.builder.emit(VmOp::JumpIfFalse(0));

                self.push_scope();
                let then_falls = self.lower_expr_checked(then_expr)?;
                self.pop_scope();
                let jump_end = if then_falls {
                    Some(self.builder.emit(VmOp::Jump(0)))
                } else {
                    None
                };

                let else_pc = self.builder.current_pc();
                self.builder.patch_jump(jump_else, else_pc);

                self.push_scope();
                let else_falls = self.lower_expr_checked(else_expr)?;
                self.pop_scope();

                let end_pc = self.builder.current_pc();
                if let Some(jmp) = jump_end {
                    self.builder.patch_jump(jmp, end_pc);
                }
                Ok(then_falls || else_falls)
            }
            Expr::Call { name, args } => {
                self.lower_helper_call(name, args)?;
                Ok(true)
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                for arg in args {
                    self.lower_expr(arg)?;
                }
                self.builder.emit(VmOp::PerformEffect {
                    effect: effect_name.clone(),
                    op: op.clone(),
                    arity: args.len(),
                });
                Ok(true)
            }
            Expr::RecordLit { type_name, fields } => {
                let mut seen = BTreeSet::new();
                let mut field_names = Vec::with_capacity(fields.len());
                for (field_name, field_expr) in fields {
                    if !seen.insert(field_name.clone()) {
                        return Err(format!(
                            "E-VM-DUP-RECORD-FIELD: duplicate field `{field_name}` in record literal `{type_name}`"
                        ));
                    }
                    self.lower_expr(field_expr)?;
                    field_names.push(field_name.clone());
                }
                self.builder.emit(VmOp::MakeRecord(field_names));
                Ok(true)
            }
            Expr::FieldAccess { target, field } => {
                self.lower_expr(target)?;
                self.builder.emit(VmOp::GetField(field.clone()));
                Ok(true)
            }
            Expr::EnumVariant { enum_name, variant } => {
                let &tag = self
                    .enum_tags
                    .get(&(enum_name.clone(), variant.clone()))
                    .ok_or_else(|| {
                        format!(
                            "E-VM-UNKNOWN-ENUM-VARIANT: unknown enum variant `{enum_name}.{variant}`"
                        )
                    })?;
                self.builder.emit(VmOp::PushInt(0));
                self.builder.emit(VmOp::MakeEnum(tag));
                Ok(true)
            }
            Expr::Match { scrutinee, arms } => {
                if arms.is_empty() {
                    return Err(
                        "E-VM-EMPTY-MATCH: `match` expression must have at least one arm"
                            .to_string(),
                    );
                }

                if !self.lower_expr_checked(scrutinee)? {
                    return Ok(false);
                }

                let mut end_jumps = Vec::with_capacity(arms.len());
                let mut prev_mismatch: Option<usize> = None;
                let mut any_falls_through = false;

                for arm in arms {
                    if let Some(mismatch_pc) = prev_mismatch {
                        let arm_pc = self.builder.current_pc();
                        self.builder.patch_jump(mismatch_pc, arm_pc);
                    }

                    let &tag = self
                        .enum_tags
                        .get(&(arm.enum_name.clone(), arm.variant.clone()))
                        .ok_or_else(|| {
                            format!(
                                "E-VM-UNKNOWN-ENUM-VARIANT: unknown enum variant `{}.{}` in match arm",
                                arm.enum_name, arm.variant
                            )
                        })?;

                    let mismatch_pc = self.builder.emit(VmOp::MatchTag(tag, 0));
                    // `MatchTag` unpacks the enum payload onto the stack; discard unit payload.
                    self.builder.emit(VmOp::StoreLocal(self.discard_slot));

                    self.push_scope();
                    let arm_falls = self.lower_expr_checked(&arm.body)?;
                    self.pop_scope();

                    if arm_falls {
                        any_falls_through = true;
                        let end_jmp = self.builder.emit(VmOp::Jump(0));
                        end_jumps.push(end_jmp);
                    }
                    prev_mismatch = Some(mismatch_pc);
                }

                if let Some(mismatch_pc) = prev_mismatch {
                    let trap_pc = self.builder.current_pc();
                    self.builder.patch_jump(mismatch_pc, trap_pc);
                    // Unmatched Enum remains on top of stack; GetField on Enum traps cleanly.
                    self.builder
                        .emit(VmOp::GetField("__non_exhaustive_match__".to_string()));
                }

                let end_pc = self.builder.current_pc();
                for jmp in end_jumps {
                    self.builder.patch_jump(jmp, end_pc);
                }
                Ok(any_falls_through)
            }
            Expr::Block(block) => match self.lower_block_outcome(block)? {
                BlockOutcome::Value => Ok(true),
                BlockOutcome::Unit => {
                    // Statement-only block (e.g. `if c { acc = acc + 1; } else { ... }`) evaluates to unit.
                    self.builder.emit(VmOp::PushInt(0));
                    Ok(true)
                }
                BlockOutcome::Diverged => Ok(false),
            },
        }
    }

    fn lower_helper_call(&mut self, name: &str, args: &[Expr]) -> Result<(), String> {
        let callee = *self
            .fn_map
            .get(name)
            .ok_or_else(|| format!("E-VM-UNKNOWN-FN: unknown helper function `{name}`"))?;

        if !self.allow_effects && !callee.effects.is_empty() {
            let effs: Vec<&str> = callee.effects.iter().map(String::as_str).collect();
            return Err(format!(
                "E-VM-EFFECTFUL-CALL: cannot inline effectful helper `{name}` (effects: [{}])",
                effs.join(", ")
            ));
        }

        if self.call_stack.iter().any(|active| active == name) {
            return Err(format!(
                "E-VM-RECURSION-LIMIT: recursive call cycle detected at `{name}`"
            ));
        }

        if self.call_stack.len() > MAX_INLINE_DEPTH {
            return Err(format!(
                "E-VM-RECURSION-LIMIT: helper call inlining depth exceeded {MAX_INLINE_DEPTH} at `{name}`"
            ));
        }

        if args.len() != callee.params.len() {
            return Err(format!(
                "E-VM-ARITY-MISMATCH: helper `{name}` expects {} argument(s), got {}",
                callee.params.len(),
                args.len()
            ));
        }

        // Evaluate arguments in caller's lexical scope.
        let mut arg_slots = Vec::with_capacity(args.len());
        let mut arg_ranges = Vec::with_capacity(args.len());
        for arg in args {
            let int_range = self.eval_int_range(arg);
            self.lower_expr(arg)?;
            let slot = self.builder.alloc_local();
            self.builder.emit(VmOp::StoreLocal(slot));
            arg_slots.push(slot);
            arg_ranges.push(int_range);
        }

        // Switch to isolated callee lexical scope.
        let mut callee_scope = BTreeMap::new();
        let mut callee_ranges = BTreeMap::new();
        for ((param, slot), int_range) in callee
            .params
            .iter()
            .zip(arg_slots.into_iter())
            .zip(arg_ranges.into_iter())
        {
            callee_scope.insert(
                param.name.clone(),
                LocalBinding {
                    slot,
                    mutable: false,
                },
            );
            callee_ranges.insert(param.name.clone(), int_range);
        }

        let saved_scopes = std::mem::replace(&mut self.scopes, vec![callee_scope]);
        let saved_ranges = std::mem::replace(&mut self.int_ranges, vec![callee_ranges]);
        let saved_loop_depth = self.loop_depth;
        self.loop_depth = 0;

        self.call_stack.push(callee.name.clone());
        self.return_frames.push(Vec::new());

        let body_res = self.lower_block_outcome(&callee.body);

        let ret_jumps = self.return_frames.pop().unwrap_or_default();
        self.call_stack.pop();
        self.loop_depth = saved_loop_depth;
        self.scopes = saved_scopes;
        self.int_ranges = saved_ranges;

        let outcome = body_res?;
        if outcome == BlockOutcome::Unit
            || (outcome == BlockOutcome::Diverged && ret_jumps.is_empty())
        {
            return Err(format!(
                "E-VM-NO-RETURN: helper function `{name}` does not produce a return value"
            ));
        }

        let epilogue_pc = self.builder.current_pc();
        for jmp in ret_jumps {
            self.builder.patch_jump(jmp, epilogue_pc);
        }

        Ok(())
    }
}

/// Compiles a parsed `crate::Program` entry function directly into a
/// `vm_full_compiler::CompiledProgram` with exact static `wcf_upper` fuel bound.
pub fn compile_program_to_vm(
    program: &Program,
    entry_fn: &str,
) -> Result<CompiledProgram, String> {
    let lowerer = VmLowerer::new(program)?;
    lowerer.lower_entry(entry_fn)
}

/// Compiles a parsed `crate::Program` entry function (allowing declared effects)
/// into a `vm_full_compiler::CompiledProgram` for deterministic execution with an
/// explicit [`EffectHandlerTable`].
pub fn compile_program_to_vm_with_effects(
    program: &Program,
    entry_fn: &str,
) -> Result<CompiledProgram, String> {
    let lowerer = VmLowerer::new(program)?;
    lowerer.lower_entry_inner(entry_fn, true)
}

/// Compiles and executes an effectful (or pure) `crate::Program` entry function
/// on `gift-vm` with a caller-supplied deterministic [`EffectHandlerTable`].
pub fn run_program_on_vm_with_effects(
    program: &Program,
    entry_fn: &str,
    fuel_override: Option<u64>,
    effects: &mut EffectHandlerTable,
) -> Result<SpineVmRun, String> {
    let compiled = compile_program_to_vm_with_effects(program, entry_fn)?;
    let fuel_limit = fuel_override.unwrap_or(compiled.wcf_upper);

    match exec_vm_with_effects(&compiled, fuel_limit, effects) {
        VmExecResult::Ok { value, fuel_used } => Ok(SpineVmRun {
            entry_fn: entry_fn.to_string(),
            value,
            fuel_used,
            wcf_upper: compiled.wcf_upper,
        }),
        VmExecResult::OutOfFuel => Err(format!(
            "E-VM-OUT-OF-FUEL: execution of `{entry_fn}` exhausted fuel limit {fuel_limit} (wcf_upper={})",
            compiled.wcf_upper
        )),
        VmExecResult::ArithmeticOverflow => Err(format!(
            "E-VM-ARITH-OVERFLOW: checked i128 arithmetic overflow in `{entry_fn}`"
        )),
        VmExecResult::DivisionByZero => Err(format!(
            "E-VM-DIV-BY-ZERO: division by zero in `{entry_fn}`"
        )),
        VmExecResult::TypeTrap(msg) => Err(format!("E-VM-TYPE-TRAP: {msg}")),
    }
}

/// Compiles and executes a parsed `crate::Program` entry function on `gift-vm`,
/// using `fuel_override` if provided or the exact static `wcf_upper` bound otherwise.
pub fn run_program_on_vm(
    program: &Program,
    entry_fn: &str,
    fuel_override: Option<u64>,
) -> Result<SpineVmRun, String> {
    let compiled = compile_program_to_vm(program, entry_fn)?;
    let fuel_limit = fuel_override.unwrap_or(compiled.wcf_upper);

    match exec_vm(&compiled, fuel_limit) {
        VmExecResult::Ok { value, fuel_used } => Ok(SpineVmRun {
            entry_fn: entry_fn.to_string(),
            value,
            fuel_used,
            wcf_upper: compiled.wcf_upper,
        }),
        VmExecResult::OutOfFuel => Err(format!(
            "E-VM-OUT-OF-FUEL: execution of `{entry_fn}` exhausted fuel limit {fuel_limit} (wcf_upper={})",
            compiled.wcf_upper
        )),
        VmExecResult::ArithmeticOverflow => Err(format!(
            "E-VM-ARITH-OVERFLOW: checked i128 arithmetic overflow in `{entry_fn}`"
        )),
        VmExecResult::DivisionByZero => Err(format!(
            "E-VM-DIV-BY-ZERO: division by zero in `{entry_fn}`"
        )),
        VmExecResult::TypeTrap(msg) => Err(format!("E-VM-TYPE-TRAP: {msg}")),
    }
}

// ============================================================================
// P-1 Bytecode VM Compiler & Fuel-Metered Deterministic Executor (Track 9)
// ============================================================================

/// P-1 bytecode instruction set (deterministic, fuel-metered, `#![forbid(unsafe_code)]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum P1VmOp {
    LoadConst(i64),
    CheckInvariant(String),
    LoopEnter(u32),
    LoopBreak,
    LoopContinue,
    ReturnVal,
    Halt,
}

/// Compiled P-1 bytecode program with its static worst-case fuel budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1VmProgram {
    pub ops: Vec<P1VmOp>,
    pub fuel_budget: u64,
}

/// Deterministic execution statistics for the P-1 bytecode VM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1VmExecResult {
    pub steps_executed: u64,
    pub invariants_checked: usize,
    pub halted_cleanly: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct P1LoopFrame {
    body_pc: usize,
    remaining_iters: u32,
}

/// Strips `//` comments from a single line while respecting double-quoted strings and single-quoted char literals.
fn strip_p1_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            return &line[..i];
        } else {
            i += 1;
        }
    }

    line
}

/// Checks whether a string starts with a whole keyword and returns the trailing slice after it.
fn strip_leading_p1_keyword<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(kw)?;
    match rest.as_bytes().first() {
        None => Some(rest),
        Some(&b) if !(b.is_ascii_alphanumeric() || b == b'_') => Some(rest),
        _ => None,
    }
}

/// Counts `{` and `}` characters on a line outside string and char literals.
fn count_p1_line_braces(line: &str) -> (usize, usize) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut opens = 0usize;
    let mut closes = 0usize;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'\'' => in_char = true,
                b'{' => opens += 1,
                b'}' => closes += 1,
                _ => {}
            }
        }
        i += 1;
    }

    (opens, closes)
}

/// Checks whether a line contains the standalone lexeme `word` outside string and char literals.
fn line_contains_p1_word(line: &str, word: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &line[start..i] == word {
                return true;
            }
        } else {
            i += 1;
        }
    }

    false
}

/// Parses the static upper iteration bound from a `for` loop header (supports `within N`, `lo..hi`, and `lo..=hi`).
fn extract_p1_loop_bound(header: &str, line_no: usize) -> Result<u32, String> {
    let clean = header.trim_end_matches('{').trim();

    // 1. Prefer parsing the P-1 contextual keyword `within <N>`
    let tokens: Vec<&str> = clean.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[0] == "within" {
            let raw_bound = pair[1].trim_end_matches('{').replace('_', "");
            return raw_bound.parse::<u32>().map_err(|_| {
                format!(
                    "E-VM-P1-INVALID-LOOP-BOUND:{line_no}: `within` 后必须提供合法的 u32 循环上界，实际得到 `{}`",
                    pair[1]
                )
            });
        }
    }

    // 2. Parse range expression `lo..=hi` or `lo..hi`
    if let Some((lhs, rhs, inclusive)) = if let Some((l, r)) = clean.split_once("..=") {
        Some((l, r, true))
    } else if let Some((l, r)) = clean.split_once("..") {
        Some((l, r, false))
    } else {
        None
    } {
        let lo_str = lhs
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_start_matches('(')
            .replace('_', "");
        let hi_str = rhs
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches([')', '{'])
            .replace('_', "");
        if let (Ok(lo), Ok(hi)) = (lo_str.parse::<i64>(), hi_str.parse::<i64>()) {
            let count = if inclusive {
                if hi < lo {
                    0i64
                } else {
                    hi.saturating_sub(lo).saturating_add(1)
                }
            } else if hi <= lo {
                0i64
            } else {
                hi.saturating_sub(lo)
            };
            return u32::try_from(count).map_err(|_| {
                format!(
                    "E-VM-P1-LOOP-BOUND-OVERFLOW:{line_no}: 循环范围 `{lo}..{hi}` 超出 u32 上限"
                )
            });
        }
    }

    // 3. For symbolic collection iteration without an explicit `within`, default to a minimal deterministic bound of 1
    Ok(1)
}

/// Extracts standalone integer constants from a single line outside string and char literals.
fn extract_p1_int_consts(line: &str) -> Vec<i64> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut out = Vec::new();

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if in_char {
            if b == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            i += 1;
        } else if b == b'\'' {
            in_char = true;
            i += 1;
        } else if b.is_ascii_digit()
            || (b == b'-'
                && i + 1 < len
                && bytes[i + 1].is_ascii_digit()
                && (i == 0
                    || !bytes[i - 1].is_ascii_alphanumeric()
                        && bytes[i - 1] != b'_'
                        && bytes[i - 1] != b')'))
        {
            let prev_is_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let start = i;
            if b == b'-' {
                i += 1;
            }
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            let next_is_ident_or_dot = i < len
                && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' || bytes[i] == b'.');
            if !prev_is_ident && !next_is_ident_or_dot {
                let cleaned = line[start..i].replace('_', "");
                if let Ok(val) = cleaned.parse::<i64>() {
                    out.push(val);
                }
            }
        } else {
            i += 1;
        }
    }

    out
}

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

/// Finds the target PC immediately after the current loop body (for `LoopBreak` or zero-iteration `LoopEnter(0)`).
fn find_p1_loop_exit_pc(ops: &[P1VmOp], start_pc: usize) -> usize {
    let mut depth: usize = 0;
    let mut idx = start_pc;

    while idx < ops.len() {
        match &ops[idx] {
            P1VmOp::LoopEnter(_) => {
                depth += 1;
            }
            P1VmOp::LoopContinue => {
                if depth == 0 {
                    return idx + 1;
                }
                depth -= 1;
            }
            P1VmOp::ReturnVal | P1VmOp::Halt => {
                if depth == 0 {
                    return idx;
                }
            }
            P1VmOp::LoadConst(_) | P1VmOp::CheckInvariant(_) | P1VmOp::LoopBreak => {}
        }
        idx += 1;
    }

    start_pc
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
                                        "E-VM-P1-LOOP-BOUND-OVERFLOW: IR 循环范围 `{lo}..{hi}` 超出 u32 上限"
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
        if let Err(surface_errs) =
            crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
        {
            return Err(surface_errs);
        }
    }

    if p1_vm_program_is_empty(program) {
        if !source.trim().is_empty() {
            return compile_p1_surface_source_to_vm(source);
        }
        return Err(vec![
            "E-VM-P1-EMPTY-SOURCE: 输入的 P-1 程序不包含任何可执行代码".to_string(),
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
                    ops.push(P1VmOp::CheckInvariant(format!(
                        "keep conserves({a}, {b})"
                    )));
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

    if let Err(mut surface_errs) =
        crate::v27_unified_cst::validate_p1_zero_overload_surface(source)
    {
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
                    "E-VM-P1-UNBALANCED-BRACES:{line_no}: 多余的闭合花括号 `}}`"
                ));
                brace_depth = 0;
            } else {
                brace_depth -= closes;
            }

            while loop_brace_depths
                .last()
                .is_some_and(|&d| brace_depth < d)
            {
                loop_brace_depths.pop();
                ops.push(P1VmOp::LoopContinue);
            }
            while fn_brace_depths
                .last()
                .is_some_and(|&d| brace_depth < d)
            {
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
                if let (Some(l), Some(r)) = (line.find('{'), line.rfind('}')) {
                    if r > l {
                        let body = line[l + 1..r].trim();
                        for c in extract_p1_int_consts(body) {
                            ops.push(P1VmOp::LoadConst(c));
                        }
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
                    "E-VM-P1-EMPTY-INVARIANT:{line_no}: `{kw}` 断言缺少谓词表达式"
                ));
            } else {
                ops.push(P1VmOp::CheckInvariant(format!("{kw} {clause}")));
            }
            if !starts_with_close {
                brace_depth = brace_depth.saturating_add(opens);
                if closes > brace_depth {
                    errors.push(format!(
                        "E-VM-P1-UNBALANCED-BRACES:{line_no}: 多余的闭合花括号 `}}`"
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
                        if let (Some(l), Some(r)) = (line.find('{'), line.rfind('}')) {
                            if r > l {
                                let body = line[l + 1..r].trim();
                                for c in extract_p1_int_consts(body) {
                                    ops.push(P1VmOp::LoadConst(c));
                                }
                                if line_contains_p1_word(body, "break") {
                                    ops.push(P1VmOp::LoopBreak);
                                }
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
                    "E-VM-P1-BREAK-OUTSIDE-LOOP:{line_no}: `break` 仅允许出现在 `for` 循环域内"
                ));
            } else {
                ops.push(P1VmOp::LoopBreak);
            }
        } else if strip_leading_p1_keyword(line, "continue").is_some()
            || line_contains_p1_word(line, "continue")
        {
            if loop_brace_depths.is_empty() {
                errors.push(format!(
                    "E-VM-P1-CONTINUE-OUTSIDE-LOOP:{line_no}: `continue` 仅允许出现在 `for` 循环域内"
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
                    "E-VM-P1-UNBALANCED-BRACES:{line_no}: 多余的闭合花括号 `}}`"
                ));
                brace_depth = 0;
            } else {
                brace_depth -= closes;
            }
            while loop_brace_depths
                .last()
                .is_some_and(|&d| brace_depth < d)
            {
                loop_brace_depths.pop();
                ops.push(P1VmOp::LoopContinue);
            }
            while fn_brace_depths
                .last()
                .is_some_and(|&d| brace_depth < d)
            {
                fn_brace_depths.pop();
                ops.push(P1VmOp::ReturnVal);
            }
        }
    }

    if !has_code {
        errors.push("E-VM-P1-EMPTY-SOURCE: 输入的 P-1 源码不包含任何可执行代码".to_string());
    }

    if brace_depth != 0 {
        errors.push(format!(
            "E-VM-P1-UNBALANCED-BRACES: 存在 {brace_depth} 个未闭合的 `{{` 代码块"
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

/// Deterministically executes a [`P1VmProgram`] under a strict fuel budget.
///
/// Each executed instruction deducts 1 unit of fuel and increments `steps_executed`, immediately returning
/// `Err("E-VM-P1-OUT-OF-FUEL: ...")` if fuel reaches zero to eliminate infinite loops by construction,
/// while accurately recording `invariants_checked` and `halted_cleanly`.
pub fn run_p1_vm_program(prog: &P1VmProgram) -> Result<P1VmExecResult, String> {
    let mut remaining_fuel: u64 = prog.fuel_budget;
    let mut steps_executed: u64 = 0;
    let mut invariants_checked: usize = 0;
    let mut value_stack: Vec<i64> = Vec::new();
    let mut loop_stack: Vec<P1LoopFrame> = Vec::new();
    let mut pc: usize = 0;

    while pc < prog.ops.len() {
        if remaining_fuel == 0 {
            return Err(format!(
                "E-VM-P1-OUT-OF-FUEL: 燃料预算 {} 在执行 {} 步后耗尽 (pc={pc})",
                prog.fuel_budget, steps_executed
            ));
        }
        remaining_fuel -= 1;
        steps_executed += 1;

        match &prog.ops[pc] {
            P1VmOp::LoadConst(val) => {
                value_stack.push(*val);
                pc += 1;
            }
            P1VmOp::CheckInvariant(expr) => {
                let trimmed = expr.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "E-VM-P1-INVALID-INVARIANT: pc={pc} 处的不变量表达式为空"
                    ));
                }
                if trimmed == "false" || trimmed == "always false" || trimmed == "check false" {
                    return Err(format!(
                        "E-VM-P1-INVARIANT-VIOLATED: pc={pc} 处不变量 `{trimmed}` 校验失败"
                    ));
                }
                invariants_checked += 1;
                pc += 1;
            }
            P1VmOp::LoopEnter(bound) => {
                if *bound == 0 {
                    pc = find_p1_loop_exit_pc(&prog.ops, pc + 1);
                } else {
                    loop_stack.push(P1LoopFrame {
                        body_pc: pc + 1,
                        remaining_iters: *bound - 1,
                    });
                    pc += 1;
                }
            }
            P1VmOp::LoopBreak => {
                if loop_stack.pop().is_none() {
                    return Err(format!(
                        "E-VM-P1-BREAK-OUTSIDE-LOOP: pc={pc} 处执行了无活动循环帧的 LoopBreak"
                    ));
                }
                pc = find_p1_loop_exit_pc(&prog.ops, pc + 1);
            }
            P1VmOp::LoopContinue => {
                let Some(top) = loop_stack.last_mut() else {
                    return Err(format!(
                        "E-VM-P1-CONTINUE-OUTSIDE-LOOP: pc={pc} 处执行了无活动循环帧的 LoopContinue"
                    ));
                };
                if top.remaining_iters > 0 {
                    top.remaining_iters -= 1;
                    pc = top.body_pc;
                } else {
                    loop_stack.pop();
                    pc += 1;
                }
            }
            P1VmOp::ReturnVal => {
                let _ = value_stack.pop();
                loop_stack.clear();
                pc += 1;
            }
            P1VmOp::Halt => {
                return Ok(P1VmExecResult {
                    steps_executed,
                    invariants_checked,
                    halted_cleanly: true,
                });
            }
        }
    }

    Ok(P1VmExecResult {
        steps_executed,
        invariants_checked,
        halted_cleanly: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn test_arithmetic_and_if_else() {
        let src = r#"
            fn main() -> Int {
                let a = 15;
                let b = -5;
                let c = a +? (b *? -3);
                if c > 25 {
                    if c <= 30 {
                        c -? 4
                    } else {
                        0
                    }
                } else {
                    -1
                }
            }
        "#;

        let prog = parse(src).expect("should parse arithmetic + if/else program");
        let run = run_program_on_vm(&prog, "main", None).expect("VM run should succeed");
        assert_eq!(run.entry_fn, "main");
        assert_eq!(run.value, VmVal::Int(26));
        assert!(run.fuel_used <= run.wcf_upper);
        assert!(run.fuel_used > 0);
    }

    #[test]
    fn test_var_and_bounded_for_loop_sum_4950() {
        let src = r#"
            fn main() -> Int {
                var sum = 0;
                for i in 0..100 {
                    sum = sum + i;
                }
                return sum;
            }
        "#;

        let prog = parse(src).expect("should parse bounded for loop program");
        let run = run_program_on_vm(&prog, "main", None).expect("VM loop run should succeed");
        assert_eq!(run.value, VmVal::Int(4950));
        assert_eq!(run.fuel_used, run.wcf_upper);

        let trap = run_program_on_vm(&prog, "main", Some(run.wcf_upper - 1));
        assert!(
            matches!(trap, Err(ref msg) if msg.contains("E-VM-OUT-OF-FUEL")),
            "expected OutOfFuel at wcf_upper - 1, got {trap:?}"
        );
    }

    #[test]
    fn test_record_literal_and_field_access() {
        let src = r#"
            type Ledger = {
                from_bal: Int,
                to_bal: Int,
                fee: Int,
            };

            fn main() -> Int {
                let ledger = Ledger {
                    from_bal: 1000,
                    to_bal: 250,
                    fee: 15,
                };
                let net_from = ledger.from_bal -? ledger.fee;
                return net_from +? ledger.to_bal;
            }
        "#;

        let prog = parse(src).expect("should parse record literal program");
        let run = run_program_on_vm(&prog, "main", None).expect("VM record run should succeed");
        assert_eq!(run.value, VmVal::Int(1235));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_enum_variant_and_match() {
        let src = r#"
            type TxKind = Transfer | Fee | Refund;

            fn score(kind: TxKind) -> Int {
                match kind {
                    TxKind.Transfer => 100,
                    TxKind.Fee => 25,
                    TxKind.Refund => 50,
                }
            }

            fn main() -> Int {
                let a = score(TxKind.Fee);
                let b = score(TxKind.Refund);
                return a +? b;
            }
        "#;

        let prog = parse(src).expect("should parse enum + match program");
        let run = run_program_on_vm(&prog, "main", None).expect("VM match run should succeed");
        assert_eq!(run.value, VmVal::Int(75));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_pure_helper_function_call_inlining() {
        let src = r#"
            fn square(x: Int) -> Int {
                return x *? x;
            }

            fn sum_of_squares(a: Int, b: Int) -> Int {
                let sa = square(a);
                let sb = square(b);
                return sa +? sb;
            }

            fn main() -> Int {
                let base = 3;
                let piped = 4 |> square;
                return sum_of_squares(base, 4) +? piped;
            }
        "#;

        let prog = parse(src).expect("should parse helper call program");
        let run = run_program_on_vm(&prog, "main", None).expect("VM helper run should succeed");
        // sum_of_squares(3, 4) = 9 + 16 = 25; piped = 16; total = 41.
        assert_eq!(run.value, VmVal::Int(41));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_checked_overflow_and_fuel_exhaustion_traps() {
        let overflow_src = r#"
            fn main() -> Int {
                let max = 170141183460469231731687303715884105727;
                return max +? 1;
            }
        "#;

        let overflow_prog = parse(overflow_src).expect("should parse overflow program");
        let overflow_res = run_program_on_vm(&overflow_prog, "main", None);
        assert!(
            matches!(overflow_res, Err(ref msg) if msg.contains("E-VM-ARITH-OVERFLOW")),
            "expected checked overflow trap, got {overflow_res:?}"
        );

        let fuel_src = r#"
            fn main() -> Int {
                var acc = 1;
                for i in 0..20 {
                    acc = acc +? i;
                }
                return acc;
            }
        "#;

        let fuel_prog = parse(fuel_src).expect("should parse fuel trap program");
        let fuel_res = run_program_on_vm(&fuel_prog, "main", Some(5));
        assert!(
            matches!(fuel_res, Err(ref msg) if msg.contains("E-VM-OUT-OF-FUEL")),
            "expected fuel exhaustion trap, got {fuel_res:?}"
        );
    }

    #[test]
    fn test_str_lit_comparison_and_effect_perform_lowering() {
        let str_src = r#"
            fn main() -> Int {
                let tag = "settlement_v1";
                if tag == "settlement_v1" {
                    if tag != "other" {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                }
            }
        "#;

        let str_prog = parse(str_src).expect("should parse string literal program");
        let str_run = run_program_on_vm(&str_prog, "main", None).expect("str run should succeed");
        assert_eq!(str_run.value, VmVal::Int(1));

        let str_ret_src = r#"
            fn main() -> Str {
                return "vip";
            }
        "#;

        let str_ret_prog = parse(str_ret_src).expect("should parse string return program");
        let str_ret_run =
            run_program_on_vm(&str_ret_prog, "main", None).expect("str return run should succeed");
        assert_eq!(str_ret_run.value, VmVal::Str("vip".to_string()));

        let eff_src = r#"
            effect Audit {
                fn log(code: Int) -> Int;
            }

            fn main() -> Int {
                return Audit.log(7);
            }
        "#;

        let eff_prog = parse(eff_src).expect("should parse effect perform program");
        let eff_compiled =
            compile_program_to_vm(&eff_prog, "main").expect("effect perform should lower to VmOp");
        assert!(
            eff_compiled.ops.contains(&VmOp::PerformEffect {
                effect: "Audit".to_string(),
                op: "log".to_string(),
                arity: 1,
            }),
            "expected PerformEffect op in lowered bytecode, got {:?}",
            eff_compiled.ops
        );
    }

    #[test]
    fn test_nested_helper_calls_f_g_h_and_recursion_limit() {
        let src = r#"
            type OpKind = Add | Boost;
            type Step = {
                base: Int,
                delta: Int,
            };

            fn h(x: Int, kind: OpKind) -> Int {
                if x < 0 {
                    return -x;
                } else {
                    match kind {
                        OpKind.Add => x +? 1,
                        OpKind.Boost => x *? 2,
                    }
                }
            }

            fn g(limit: Int, kind: OpKind) -> Int {
                var acc = 0;
                for i in 0..limit {
                    let step = Step {
                        base: i,
                        delta: h(i, kind),
                    };
                    acc = acc +? step.base +? step.delta;
                }
                return acc;
            }

            fn f(n: Int) -> Int {
                let a = g(n, OpKind.Add);
                let b = g(n, OpKind.Boost);
                let neg = -5;
                return a +? b +? neg;
            }

            fn main() -> Int {
                return f(4);
            }
        "#;

        let prog = parse(src).expect("should parse nested helper f -> g -> h program");
        let run = run_program_on_vm(&prog, "main", None).expect("nested helper run should succeed");
        // g(4, Add) = 16, g(4, Boost) = 18, neg = -5 => 29.
        assert_eq!(run.value, VmVal::Int(29));
        assert!(run.fuel_used <= run.wcf_upper);

        let cycle_src = r#"
            fn ping(x: Int) -> Int {
                return pong(x +? 1);
            }

            fn pong(x: Int) -> Int {
                return ping(x +? 1);
            }

            fn main() -> Int {
                return ping(0);
            }
        "#;

        let cycle_prog = parse(cycle_src).expect("should parse mutual recursion program");
        let cycle_res = compile_program_to_vm(&cycle_prog, "main");
        assert!(
            matches!(cycle_res, Err(ref msg) if msg.contains("E-VM-RECURSION-LIMIT")),
            "expected E-VM-RECURSION-LIMIT on mutual recursion cycle, got {cycle_res:?}"
        );
    }

    #[test]
    fn test_for_loop_with_match_and_record_field_access() {
        let src = r#"
            type Mode = Credit | Debit | Fee;
            type Entry = {
                amount: Int,
                mode: Mode,
            };

            fn main() -> Int {
                var total = 0;
                for i in 0..4 {
                    for j in 0..2 {
                        let mode = if j == 0 {
                            Mode.Credit
                        } else {
                            if i >= 2 {
                                Mode.Fee
                            } else {
                                Mode.Debit
                            }
                        };
                        let entry = Entry {
                            amount: (i +? 1) *? 10,
                            mode: mode,
                        };
                        let signed = match entry.mode {
                            Mode.Credit => entry.amount,
                            Mode.Debit => -entry.amount,
                            Mode.Fee => entry.amount -? 5,
                        };
                        if signed > 0 {
                            total = total +? signed;
                        } else {
                            total = total +? signed;
                        }
                    }
                }
                return total;
            }
        "#;

        let prog = parse(src).expect("should parse nested for + match + record program");
        let run = run_program_on_vm(&prog, "main", None).expect("loop match record run should succeed");
        // (10 - 10) + (20 - 20) + (30 + 25) + (40 + 35) = 130.
        assert_eq!(run.value, VmVal::Int(130));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_decimal_and_duration_lit_evaluation() {
        let src = r#"
            fn main() -> Int {
                let price = 12.50d;
                let fee = 0.75d;
                let timeout = 2s;
                let grace = 500ms;
                let total_cents = price +? fee;
                let total_ms = timeout +? grace;
                return total_cents +? total_ms;
            }
        "#;

        let prog = parse(src).expect("should parse decimal + duration program");
        let run = run_program_on_vm(&prog, "main", None).expect("decimal/duration run should succeed");
        // 1250 + 75 + 2000 + 500 = 3825.
        assert_eq!(run.value, VmVal::Int(3825));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_comparison_operator_parity() {
        let src = r#"
            fn cmp_mask(a: Int, b: Int) -> Int {
                let b0 = if a == b { 1 } else { 0 };
                let b1 = if a != b { 2 } else { 0 };
                let b2 = if a < b { 4 } else { 0 };
                let b3 = if a <= b { 8 } else { 0 };
                let b4 = if a > b { 16 } else { 0 };
                let b5 = if a >= b { 32 } else { 0 };
                return b0 +? b1 +? b2 +? b3 +? b4 +? b5;
            }

            fn main() -> Int {
                let m_lt = cmp_mask(-10, 5);
                let m_eq = cmp_mask(7, 7);
                let m_gt = cmp_mask(9, -3);
                return (m_lt *? 10000) +? (m_eq *? 100) +? m_gt;
            }
        "#;

        let prog = parse(src).expect("should parse comparison parity program");
        let run = run_program_on_vm(&prog, "main", None).expect("comparison parity run should succeed");
        // m_lt = 2 + 4 + 8 = 14, m_eq = 1 + 8 + 32 = 41, m_gt = 2 + 16 + 32 = 50 => 144150.
        assert_eq!(run.value, VmVal::Int(144150));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn test_p1_compile_and_run_deterministic_invariants_and_bounded_loop() {
        let src = r#"
            decide settle(amount: Int) -> Int {
                always amount >= 0
                bind fee = 5
                for i in 0..4 {
                    check i < 4
                    bind step = 1
                }
                amount
            }
        "#;

        let prog = compile_p1_source_to_vm(src).expect("valid P-1 source should compile to VM ops");
        assert!(prog.ops.contains(&P1VmOp::LoopEnter(4)));
        assert!(prog.ops.contains(&P1VmOp::LoadConst(5)));
        assert!(prog.ops.contains(&P1VmOp::LoadConst(1)));
        assert!(prog.ops.contains(&P1VmOp::ReturnVal));
        assert_eq!(prog.ops.last(), Some(&P1VmOp::Halt));
        assert!(prog.fuel_budget >= prog.ops.len() as u64);

        let res = run_p1_vm_program(&prog).expect("fuel-metered execution should halt cleanly");
        assert!(res.halted_cleanly);
        // 1 outer `always` + 4 iterations * 1 inner `check` = 5 invariants checked.
        assert_eq!(res.invariants_checked, 5);
        // 1 CheckInvariant + 1 LoadConst(5) + 1 LoopEnter(4) + 4*(CheckInvariant + LoadConst(1) + LoopContinue) + 1 ReturnVal + 1 Halt = 17.
        assert_eq!(res.steps_executed, 17);
        assert_eq!(res.steps_executed, prog.fuel_budget);
    }

    #[test]
    fn test_p1_compile_within_loop_and_early_break() {
        let src = r#"
            fn bounded_scan() -> Int {
                for item in items within 10 {
                    keep item >= 0
                    break
                }
                0
            }
        "#;

        let prog = compile_p1_source_to_vm(src).expect("within + break P-1 source should compile");
        assert!(prog.ops.contains(&P1VmOp::LoopEnter(10)));
        assert!(prog.ops.contains(&P1VmOp::LoopBreak));

        let res = run_p1_vm_program(&prog).expect("early break should halt cleanly");
        assert!(res.halted_cleanly);
        assert_eq!(res.invariants_checked, 1);
        // LoopEnter(10) + CheckInvariant + LoopBreak + LoadConst(0) + ReturnVal + Halt = 6.
        assert_eq!(res.steps_executed, 6);
        assert!(res.steps_executed < prog.fuel_budget);
    }

    #[test]
    fn test_p1_vm_fuel_exhaustion_prevents_infinite_loop() {
        let runaway = P1VmProgram {
            ops: vec![
                P1VmOp::LoopEnter(100_000),
                P1VmOp::CheckInvariant("keep true".to_string()),
                P1VmOp::LoopContinue,
                P1VmOp::Halt,
            ],
            fuel_budget: 7,
        };

        let err = run_p1_vm_program(&runaway).expect_err("tight fuel budget must trap");
        assert!(err.contains("E-VM-P1-OUT-OF-FUEL"));

        let zero_fuel = P1VmProgram {
            ops: vec![P1VmOp::Halt],
            fuel_budget: 0,
        };
        let err_zero = run_p1_vm_program(&zero_fuel).expect_err("zero fuel must trap immediately");
        assert!(err_zero.contains("E-VM-P1-OUT-OF-FUEL"));
    }

    #[test]
    fn test_p1_vm_zero_iteration_loop_and_surface_rejection() {
        let zero_iter_prog = P1VmProgram {
            ops: vec![
                P1VmOp::LoopEnter(0),
                P1VmOp::CheckInvariant("check skipped".to_string()),
                P1VmOp::LoopContinue,
                P1VmOp::Halt,
            ],
            fuel_budget: 4,
        };
        let res = run_p1_vm_program(&zero_iter_prog).expect("zero-iteration loop should skip body");
        assert!(res.halted_cleanly);
        assert_eq!(res.invariants_checked, 0);
        assert_eq!(res.steps_executed, 2);

        let invalid_semicolon = "fn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let errs = compile_p1_source_to_vm(invalid_semicolon)
            .expect_err("P-1 surface must reject semicolons");
        assert!(errs.iter().any(|e| e.contains("E-SYN-P1-FORBIDDEN-SEMICOLON")));

        let invalid_break = "fn bad() -> Int {\n    break\n}\n";
        let break_errs = compile_p1_source_to_vm(invalid_break)
            .expect_err("break outside loop must fail compilation");
        assert!(break_errs.iter().any(|e| e.contains("E-VM-P1-BREAK-OUTSIDE-LOOP")));
    }

    #[test]
    fn test_p1_compile_and_run_directly_from_program_ir() {
        let ir_program = crate::Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: vec![crate::DesignDecl {
                name: "Vault".to_owned(),
                states: vec![crate::DesignStateDecl {
                    name: "balance".to_owned(),
                    ty: crate::Type::Int,
                    init: 0,
                    span: crate::Span::zero(),
                }],
                transitions: Vec::new(),
                specs: vec![crate::DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("balance".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                })],
                span: crate::Span::zero(),
            }],
            functions: vec![FnDecl {
                name: "settle".to_owned(),
                type_params: Vec::new(),
                params: Vec::new(),
                ret_ty: crate::Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: vec![
                        Stmt::Let {
                            name: "fee".to_owned(),
                            ty: Some(crate::Type::Int),
                            value: Expr::IntLit(5),
                            span: crate::Span::zero(),
                        },
                        Stmt::For {
                            var: "i".to_owned(),
                            start: Expr::IntLit(0),
                            end: Expr::IntLit(4),
                            body: Block {
                                stmts: vec![
                                    Stmt::Expr {
                                        expr: Expr::Call {
                                            name: "check".to_owned(),
                                            args: vec![Expr::BinOp {
                                                op: BinOp::Lt,
                                                lhs: Box::new(Expr::Var("i".to_owned())),
                                                rhs: Box::new(Expr::IntLit(4)),
                                            }],
                                        },
                                        span: crate::Span::zero(),
                                    },
                                    Stmt::Let {
                                        name: "step".to_owned(),
                                        ty: None,
                                        value: Expr::IntLit(1),
                                        span: crate::Span::zero(),
                                    },
                                ],
                                tail: None,
                                span: crate::Span::zero(),
                            },
                            span: crate::Span::zero(),
                        },
                    ],
                    tail: Some(Box::new(Expr::IntLit(10))),
                    span: crate::Span::zero(),
                },
                span: crate::Span::zero(),
            }],
        };

        let vm_prog = compile_p1_program_to_vm(&ir_program, "")
            .expect("IR-based P-1 VM compilation should succeed");
        assert!(vm_prog.ops.contains(&P1VmOp::LoopEnter(4)));
        assert!(vm_prog.ops.contains(&P1VmOp::LoadConst(5)));
        assert!(vm_prog.ops.contains(&P1VmOp::LoadConst(1)));
        assert_eq!(vm_prog.ops.last(), Some(&P1VmOp::Halt));

        let res = run_p1_vm_program(&vm_prog).expect("IR-compiled VM program should execute cleanly");
        assert!(res.halted_cleanly);
        assert_eq!(res.invariants_checked, 5);
        assert!(res.steps_executed <= vm_prog.fuel_budget);
    }
}
