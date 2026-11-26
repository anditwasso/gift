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
}
