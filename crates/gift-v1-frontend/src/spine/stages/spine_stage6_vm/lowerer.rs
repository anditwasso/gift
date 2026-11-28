//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Core `VmLowerer` state, scope/range tracking, and block/statement lowering
//! for the Stage 5 -> 6 `gift-vm` bridge.

use std::collections::BTreeMap;

use crate::vm_full_compiler::{CompiledProgram, ProgramBuilder, VmOp};
use crate::{BinOp, Block, Expr, FnDecl, Program, Stmt};

/// Maximum static call-inlining depth for pure helper functions.
pub(super) const MAX_INLINE_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LocalBinding {
    pub(super) slot: usize,
    pub(super) mutable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockOutcome {
    /// Block fell through and left a value on top of the VM stack.
    Value,
    /// Block fell through without a tail expression (unit `()`).
    Unit,
    /// Block diverged via `Stmt::Return`, `break`, or `continue`.
    Diverged,
}

/// Static layout metadata for a lowered collection stored in a VM local slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CollectionLayout {
    List { len: usize },
    Map { len: usize },
    Set { len: usize },
}

/// Active loop jump-patching targets for `break` (loop exit) and `continue` (loop step).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LoopControlFrame {
    pub(super) break_jumps: Vec<usize>,
    pub(super) continue_jumps: Vec<usize>,
}

pub(super) struct VmLowerer<'a> {
    pub(super) builder: ProgramBuilder,
    pub(super) fn_map: BTreeMap<String, &'a FnDecl>,
    pub(super) enum_tags: BTreeMap<(String, String), u16>,
    pub(super) scopes: Vec<BTreeMap<String, LocalBinding>>,
    pub(super) int_ranges: Vec<BTreeMap<String, Option<(i128, i128)>>>,
    pub(super) slot_collections: BTreeMap<usize, CollectionLayout>,
    pub(super) last_expr_collection: Option<CollectionLayout>,
    pub(super) return_frames: Vec<Vec<usize>>,
    pub(super) loop_frames: Vec<LoopControlFrame>,
    pub(super) call_stack: Vec<String>,
    pub(super) allow_effects: bool,
    pub(super) discard_slot: usize,
}

impl<'a> VmLowerer<'a> {
    pub(super) fn new(program: &'a Program) -> Result<Self, String> {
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
            slot_collections: BTreeMap::new(),
            last_expr_collection: None,
            return_frames: Vec::new(),
            loop_frames: Vec::new(),
            call_stack: Vec::new(),
            allow_effects: false,
            discard_slot,
        })
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(BTreeMap::new());
        self.int_ranges.push(BTreeMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
        self.int_ranges.pop();
    }

    pub(super) fn lookup_var(&self, name: &str) -> Option<LocalBinding> {
        for scope in self.scopes.iter().rev() {
            if let Some(&binding) = scope.get(name) {
                return Some(binding);
            }
        }
        None
    }

    pub(super) fn lookup_int_range(&self, name: &str) -> Option<(i128, i128)> {
        for scope in self.int_ranges.iter().rev() {
            if let Some(entry) = scope.get(name) {
                return *entry;
            }
        }
        None
    }

    pub(super) fn bind_local(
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

    pub(super) fn eval_int_range(&self, expr: &Expr) -> Option<(i128, i128)> {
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

    pub(super) fn lower_entry(self, entry_fn: &str) -> Result<CompiledProgram, String> {
        self.lower_entry_inner(entry_fn, false)
    }

    pub(super) fn lower_entry_inner(
        mut self,
        entry_fn: &str,
        allow_effects: bool,
    ) -> Result<CompiledProgram, String> {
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
    pub(super) fn lower_block_outcome(&mut self, block: &Block) -> Result<BlockOutcome, String> {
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
    pub(super) fn lower_block_void(&mut self, block: &Block) -> Result<(), String> {
        self.push_scope();
        for stmt in &block.stmts {
            let returned = self.lower_stmt(stmt)?;
            if returned {
                self.pop_scope();
                return Ok(());
            }
        }
        if let Some(tail) = &block.tail
            && self.lower_expr_checked(tail)?
        {
            self.builder.emit(VmOp::StoreLocal(self.discard_slot));
        }
        self.pop_scope();
        Ok(())
    }

    /// Lowers a single `Stmt`. Returns `Ok(true)` iff control terminated via `Stmt::Return`.
    pub(super) fn lower_stmt(&mut self, stmt: &Stmt) -> Result<bool, String> {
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
                let col_layout = self.last_expr_collection.take();
                let slot = self.bind_local(name.clone(), false, int_range);
                if let Some(layout) = col_layout {
                    self.slot_collections.insert(slot, layout);
                }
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
                let col_layout = self.last_expr_collection.take();
                let slot = self.bind_local(name.clone(), true, None);
                if let Some(layout) = col_layout {
                    self.slot_collections.insert(slot, layout);
                }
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
                if let Some(layout) = self.last_expr_collection.take() {
                    self.slot_collections.insert(binding.slot, layout);
                } else {
                    self.slot_collections.remove(&binding.slot);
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

                self.loop_frames.push(LoopControlFrame::default());
                let body_res = self.lower_block_void(body);
                let loop_frame = self.loop_frames.pop().unwrap_or_default();
                self.pop_scope();
                body_res?;

                let step_pc = self.builder.current_pc();
                for cont_jmp in loop_frame.continue_jumps {
                    self.builder.patch_jump(cont_jmp, step_pc);
                }
                self.builder.emit(VmOp::LoadLocal(iter_slot));
                self.builder.emit(VmOp::PushInt(1));
                self.builder.emit(VmOp::CheckedAdd);
                self.builder.emit(VmOp::StoreLocal(iter_slot));

                let back_edge_pc = self.builder.emit(VmOp::Jump(header_pc));
                let exit_pc = self.builder.current_pc();
                self.builder.patch_jump(exit_jump_pc, exit_pc);
                for brk_jmp in loop_frame.break_jumps {
                    self.builder.patch_jump(brk_jmp, exit_pc);
                }
                self.builder
                    .register_bounded_loop(header_pc, back_edge_pc, exit_pc, max_iters);

                Ok(false)
            }
            Stmt::Return { value, span: _ } => {
                if !self.loop_frames.is_empty() {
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
}
