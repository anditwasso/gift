//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Expression, binary operator, and pure helper call-inlining lowering for [`VmLowerer`].

use std::collections::{BTreeMap, BTreeSet};

use crate::vm_full_compiler::VmOp;
use crate::{BinOp, Expr};

use super::lowerer::{BlockOutcome, CollectionLayout, LocalBinding, MAX_INLINE_DEPTH, VmLowerer};

impl<'a> VmLowerer<'a> {
    pub(super) fn lower_binop(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Result<(), String> {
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
            BinOp::And | BinOp::Or => self.lower_short_circuit(op, lhs, rhs).map(|_| ()),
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

    /// Evaluates the right operand only when the left operand cannot determine the result.
    fn lower_short_circuit(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Result<bool, String> {
        if !self.lower_expr_checked(lhs)? {
            return Ok(false);
        }
        let jump_false = self.builder.emit(VmOp::JumpIfFalse(0));
        if op == BinOp::And {
            let rhs_falls = self.lower_expr_checked(rhs)?;
            if rhs_falls {
                self.builder.emit(VmOp::PushBool(true));
                self.builder.emit(VmOp::BoolAnd);
            }
            let jump_end = rhs_falls.then(|| self.builder.emit(VmOp::Jump(0)));
            let false_pc = self.builder.current_pc();
            self.builder.patch_jump(jump_false, false_pc);
            self.builder.emit(VmOp::PushBool(false));
            let end_pc = self.builder.current_pc();
            if let Some(jump) = jump_end {
                self.builder.patch_jump(jump, end_pc);
            }
        } else {
            self.builder.emit(VmOp::PushBool(true));
            let jump_end = self.builder.emit(VmOp::Jump(0));
            let rhs_pc = self.builder.current_pc();
            self.builder.patch_jump(jump_false, rhs_pc);
            if self.lower_expr_checked(rhs)? {
                self.builder.emit(VmOp::PushBool(false));
                self.builder.emit(VmOp::BoolOr);
            }
            let end_pc = self.builder.current_pc();
            self.builder.patch_jump(jump_end, end_pc);
        }
        self.last_expr_collection = None;
        // One branch always supplies the short-circuit Boolean, even if rhs returns.
        Ok(true)
    }

    pub(super) fn lower_expr(&mut self, expr: &Expr) -> Result<(), String> {
        let _ = self.lower_expr_checked(expr)?;
        Ok(())
    }

    /// Lowers an expression, returning `Ok(true)` if control falls through with a value
    /// on top of the VM stack, or `Ok(false)` if every path diverged via `Stmt::Return`.
    pub(super) fn lower_expr_checked(&mut self, expr: &Expr) -> Result<bool, String> {
        match expr {
            Expr::IntLit(v) => {
                self.last_expr_collection = None;
                self.builder.emit(VmOp::PushInt(*v));
                Ok(true)
            }
            Expr::DecimalLit {
                raw: _,
                mantissa,
                scale: _,
            } => {
                self.last_expr_collection = None;
                self.builder.emit(VmOp::PushInt(*mantissa));
                Ok(true)
            }
            Expr::DurationLit { raw: _, millis } => {
                self.last_expr_collection = None;
                self.builder.emit(VmOp::PushInt(*millis));
                Ok(true)
            }
            Expr::BoolLit(b) => {
                self.last_expr_collection = None;
                self.builder.emit(VmOp::PushBool(*b));
                Ok(true)
            }
            Expr::StrLit(s) => {
                self.last_expr_collection = None;
                self.builder.emit(VmOp::LoadStr(s.clone()));
                Ok(true)
            }
            Expr::Var(name) => {
                let binding = self.lookup_var(name).ok_or_else(|| {
                    format!("E-VM-UNKNOWN-VAR: reference to unbound variable `{name}`")
                })?;
                self.last_expr_collection = self.slot_collections.get(&binding.slot).cloned();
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
                if matches!(op, BinOp::And | BinOp::Or) {
                    return self.lower_short_circuit(*op, lhs, rhs);
                }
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
                if name == "__try" && args.len() == 1 {
                    self.lower_expr(&args[0])?;
                    self.builder.emit(VmOp::GetField("__ok".to_string()));
                    return Ok(true);
                }
                if (name == "Outcome::Ok" || name == "Ok") && args.len() == 1 {
                    self.lower_expr(&args[0])?;
                    self.builder
                        .emit(VmOp::MakeRecord(vec!["__ok".to_string()]));
                    return Ok(true);
                }
                if (name == "Outcome::Fail" || name == "Fail") && args.len() == 1 {
                    self.lower_expr(&args[0])?;
                    self.builder
                        .emit(VmOp::MakeRecord(vec!["__err".to_string()]));
                    return Ok(true);
                }
                if name.starts_with('.') {
                    for arg in args {
                        self.lower_expr(arg)?;
                        self.builder.emit(VmOp::StoreLocal(self.discard_slot));
                    }
                    self.builder
                        .emit(VmOp::LoadStr(name.trim_start_matches('.').to_string()));
                    return Ok(true);
                }
                match name.as_str() {
                    "__list" => return self.lower_list_literal(args),
                    "__map" => return self.lower_map_literal(args),
                    "__set" => return self.lower_set_literal(args),
                    "__index" | "__index_get" => return self.lower_index_get(args),
                    "__index_set" => return self.lower_index_set(args),
                    "break" => return self.lower_loop_break(),
                    "continue" => return self.lower_loop_continue(),
                    _ => {}
                }
                if let Some((module, func)) = self.resolve_std_intrinsic(name) {
                    for arg in args {
                        self.lower_expr(arg)?;
                    }
                    self.builder.emit(VmOp::CallStdIntrinsic {
                        module,
                        func,
                        arity: args.len(),
                    });
                    return Ok(true);
                }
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
                if (type_name == "Ok" || type_name == "Outcome::Ok") && fields.len() == 1 {
                    self.lower_expr(&fields[0].1)?;
                    self.builder
                        .emit(VmOp::MakeRecord(vec!["__ok".to_string()]));
                    return Ok(true);
                }
                if (type_name == "Fail" || type_name == "Outcome::Fail") && fields.len() == 1 {
                    self.lower_expr(&fields[0].1)?;
                    self.builder
                        .emit(VmOp::MakeRecord(vec!["__err".to_string()]));
                    return Ok(true);
                }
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
                if enum_name == "_" {
                    let mut matched_tag: Option<u16> = None;
                    for ((_, ev), tag) in &self.enum_tags {
                        if ev == variant {
                            matched_tag = Some(*tag);
                            break;
                        }
                    }
                    if let Some(tag) = matched_tag {
                        self.builder.emit(VmOp::PushInt(0));
                        self.builder.emit(VmOp::MakeEnum(tag));
                    } else {
                        self.builder.emit(VmOp::LoadStr(variant.clone()));
                    }
                    return Ok(true);
                }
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

    fn resolve_std_intrinsic(&self, name: &str) -> Option<(String, String)> {
        use crate::std_prelude_registry::STD_FN_SIGNATURES;
        use crate::std_prelude_registry::std_bindings::{StdBindingKind, lookup_std_binding};

        if name.starts_with("std.") {
            let (module, func) = name.rsplit_once('.')?;
            if module.starts_with("std.")
                && !func.is_empty()
                && lookup_std_binding(module)
                    .is_some_and(|b| b.kind == StdBindingKind::RustCrateIntrinsic)
            {
                return Some((module.to_string(), func.to_string()));
            }
            return None;
        }
        if self.fn_map.contains_key(name) {
            return None;
        }
        let sig = STD_FN_SIGNATURES
            .iter()
            .find(|sig| sig.name == name && sig.required_effect == "Pure")?;
        if lookup_std_binding(sig.module)
            .is_some_and(|b| b.kind == StdBindingKind::RustCrateIntrinsic)
        {
            Some((sig.module.to_string(), sig.name.to_string()))
        } else {
            None
        }
    }

    pub(super) fn lower_helper_call(&mut self, name: &str, args: &[Expr]) -> Result<(), String> {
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
            let col_layout = self.last_expr_collection.take();
            let slot = self.builder.alloc_local();
            if let Some(layout) = col_layout {
                self.slot_collections.insert(slot, layout);
            }
            self.builder.emit(VmOp::StoreLocal(slot));
            arg_slots.push(slot);
            arg_ranges.push(int_range);
        }

        // Switch to isolated callee lexical scope.
        let mut callee_scope = BTreeMap::new();
        let mut callee_ranges = BTreeMap::new();
        for ((param, slot), int_range) in callee.params.iter().zip(arg_slots).zip(arg_ranges) {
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
        let saved_loop_frames = std::mem::take(&mut self.loop_frames);

        self.call_stack.push(callee.name.clone());
        self.return_frames.push(Vec::new());

        let body_res = self.lower_block_outcome(&callee.body);

        let ret_jumps = self.return_frames.pop().unwrap_or_default();
        self.call_stack.pop();
        self.loop_frames = saved_loop_frames;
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

    fn lower_list_literal(&mut self, args: &[Expr]) -> Result<bool, String> {
        let mut field_names = Vec::with_capacity(args.len().saturating_add(2));
        self.builder.emit(VmOp::LoadStr("__list".to_string()));
        field_names.push("__kind".to_string());
        self.builder.emit(VmOp::PushInt(args.len() as i128));
        field_names.push("__len".to_string());
        for (idx, arg) in args.iter().enumerate() {
            self.lower_expr(arg)?;
            field_names.push(idx.to_string());
        }
        self.builder.emit(VmOp::MakeRecord(field_names));
        self.last_expr_collection = Some(CollectionLayout::List { len: args.len() });
        Ok(true)
    }

    fn lower_map_literal(&mut self, args: &[Expr]) -> Result<bool, String> {
        if !args.len().is_multiple_of(2) {
            return Err(format!(
                "E-VM-MALFORMED-MAP: `__map` requires an even number of key/value arguments, found {}",
                args.len()
            ));
        }
        let pair_count = args.len() / 2;
        let mut field_names = Vec::with_capacity(args.len().saturating_add(2));
        self.builder.emit(VmOp::LoadStr("__map".to_string()));
        field_names.push("__kind".to_string());
        self.builder.emit(VmOp::PushInt(pair_count as i128));
        field_names.push("__len".to_string());
        for (pair_idx, pair) in args.as_chunks::<2>().0.iter().enumerate() {
            let Some(k_expr) = pair.first() else {
                return Err("E-VM-MALFORMED-MAP: missing map key expression".to_string());
            };
            let Some(v_expr) = pair.get(1) else {
                return Err("E-VM-MALFORMED-MAP: missing map value expression".to_string());
            };
            self.lower_expr(k_expr)?;
            field_names.push(format!("__k{pair_idx}"));
            self.lower_expr(v_expr)?;
            field_names.push(format!("__v{pair_idx}"));
        }
        self.builder.emit(VmOp::MakeRecord(field_names));
        self.last_expr_collection = Some(CollectionLayout::Map { len: pair_count });
        Ok(true)
    }

    fn lower_set_literal(&mut self, args: &[Expr]) -> Result<bool, String> {
        let mut field_names = Vec::with_capacity(args.len().saturating_add(2));
        self.builder.emit(VmOp::LoadStr("__set".to_string()));
        field_names.push("__kind".to_string());
        self.builder.emit(VmOp::PushInt(args.len() as i128));
        field_names.push("__len".to_string());
        for (idx, arg) in args.iter().enumerate() {
            self.lower_expr(arg)?;
            field_names.push(idx.to_string());
        }
        self.builder.emit(VmOp::MakeRecord(field_names));
        self.last_expr_collection = Some(CollectionLayout::Set { len: args.len() });
        Ok(true)
    }

    fn emit_collection_index_get(
        &mut self,
        col_slot: usize,
        idx_slot: usize,
        layout: &CollectionLayout,
    ) -> Result<(), String> {
        match layout {
            CollectionLayout::List { len } => {
                let mut end_jumps = Vec::with_capacity(*len);
                for k in 0..*len {
                    self.builder.emit(VmOp::LoadLocal(idx_slot));
                    self.builder.emit(VmOp::PushInt(k as i128));
                    self.builder.emit(VmOp::CmpEq);
                    let next_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                    self.builder.emit(VmOp::LoadLocal(col_slot));
                    self.builder.emit(VmOp::GetField(k.to_string()));
                    let end_jmp = self.builder.emit(VmOp::Jump(0));
                    end_jumps.push(end_jmp);
                    let next_pc = self.builder.current_pc();
                    self.builder.patch_jump(next_jmp, next_pc);
                }
                // Bounds-checked zero-panic trap on out-of-range index.
                self.builder.emit(VmOp::LoadLocal(col_slot));
                self.builder
                    .emit(VmOp::GetField("__index_out_of_bounds__".to_string()));
                let end_pc = self.builder.current_pc();
                for jmp in end_jumps {
                    self.builder.patch_jump(jmp, end_pc);
                }
                Ok(())
            }
            CollectionLayout::Map { len } => {
                // Scan in reverse so later overwrites win (BTreeMap::insert semantics).
                let mut end_jumps = Vec::with_capacity(*len);
                for k in (0..*len).rev() {
                    self.builder.emit(VmOp::LoadLocal(col_slot));
                    self.builder.emit(VmOp::GetField(format!("__k{k}")));
                    self.builder.emit(VmOp::LoadLocal(idx_slot));
                    self.builder.emit(VmOp::CmpEq);
                    let next_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                    self.builder.emit(VmOp::LoadLocal(col_slot));
                    self.builder.emit(VmOp::GetField(format!("__v{k}")));
                    let end_jmp = self.builder.emit(VmOp::Jump(0));
                    end_jumps.push(end_jmp);
                    let next_pc = self.builder.current_pc();
                    self.builder.patch_jump(next_jmp, next_pc);
                }
                self.builder.emit(VmOp::LoadLocal(col_slot));
                self.builder
                    .emit(VmOp::GetField("__map_key_not_found__".to_string()));
                let end_pc = self.builder.current_pc();
                for jmp in end_jumps {
                    self.builder.patch_jump(jmp, end_pc);
                }
                Ok(())
            }
            CollectionLayout::Set { len } => {
                let mut end_jumps = Vec::with_capacity(*len);
                for k in 0..*len {
                    self.builder.emit(VmOp::LoadLocal(col_slot));
                    self.builder.emit(VmOp::GetField(k.to_string()));
                    self.builder.emit(VmOp::LoadLocal(idx_slot));
                    self.builder.emit(VmOp::CmpEq);
                    let next_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                    self.builder.emit(VmOp::PushBool(true));
                    let end_jmp = self.builder.emit(VmOp::Jump(0));
                    end_jumps.push(end_jmp);
                    let next_pc = self.builder.current_pc();
                    self.builder.patch_jump(next_jmp, next_pc);
                }
                self.builder.emit(VmOp::PushBool(false));
                let end_pc = self.builder.current_pc();
                for jmp in end_jumps {
                    self.builder.patch_jump(jmp, end_pc);
                }
                Ok(())
            }
        }
    }

    fn lower_index_get(&mut self, args: &[Expr]) -> Result<bool, String> {
        let (Some(target_expr), Some(index_expr)) = (args.first(), args.get(1)) else {
            return Err(format!(
                "E-VM-INDEX-ARITY: `__index` requires 2 arguments, found {}",
                args.len()
            ));
        };
        if args.len() != 2 {
            return Err(format!(
                "E-VM-INDEX-ARITY: `__index` requires 2 arguments, found {}",
                args.len()
            ));
        }

        self.lower_expr(target_expr)?;
        let Some(layout) = self.last_expr_collection.take() else {
            return Err(
                "E-VM-INDEX-TARGET: `__index` target is not a statically tracked list/map/set collection"
                    .to_string(),
            );
        };
        let col_slot = self.builder.alloc_local();
        self.builder.emit(VmOp::StoreLocal(col_slot));

        self.lower_expr(index_expr)?;
        let idx_slot = self.builder.alloc_local();
        self.builder.emit(VmOp::StoreLocal(idx_slot));

        self.emit_collection_index_get(col_slot, idx_slot, &layout)?;
        self.last_expr_collection = None;
        Ok(true)
    }

    fn lower_index_set(&mut self, args: &[Expr]) -> Result<bool, String> {
        let (Some(target_expr), Some(val_expr)) = (args.first(), args.get(1)) else {
            return Err(format!(
                "E-VM-INDEX-SET-ARITY: `__index_set` requires 2 or 3 arguments, found {}",
                args.len()
            ));
        };
        if args.len() > 3 {
            return Err(format!(
                "E-VM-INDEX-SET-ARITY: `__index_set` requires 2 or 3 arguments, found {}",
                args.len()
            ));
        }

        let (var_name, index_expr) = match target_expr {
            Expr::Call {
                name,
                args: idx_args,
            } if (name == "__index" || name == "__index_get") && idx_args.len() == 2 => {
                match (idx_args.first(), idx_args.get(1)) {
                    (Some(Expr::Var(v)), Some(idx_e)) => (v.as_str(), idx_e),
                    _ => {
                        return Err(
                            "E-VM-INDEX-SET-TARGET: `__index_set` target must be a local variable index expression `xs[i]`"
                                .to_string(),
                        );
                    }
                }
            }
            _ => {
                return Err(
                    "E-VM-INDEX-SET-TARGET: `__index_set` target must be an `__index(xs, i)` expression"
                        .to_string(),
                );
            }
        };

        let binding = self.lookup_var(var_name).ok_or_else(|| {
            format!("E-VM-UNKNOWN-VAR: index assignment to undeclared variable `{var_name}`")
        })?;
        let layout = self
            .slot_collections
            .get(&binding.slot)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "E-VM-INDEX-SET-TARGET: variable `{var_name}` is not a tracked list/map collection"
                )
            })?;

        self.lower_expr(index_expr)?;
        let idx_slot = self.builder.alloc_local();
        self.builder.emit(VmOp::StoreLocal(idx_slot));

        let compound_op = match args.get(2) {
            Some(Expr::StrLit(op)) => Some(op.as_str()),
            Some(_) => {
                return Err(
                    "E-VM-INDEX-SET-OP: invalid compound operator tag in `__index_set`".to_string(),
                );
            }
            None => None,
        };

        let val_slot = self.builder.alloc_local();
        match compound_op {
            Some("+=") => {
                self.emit_collection_index_get(binding.slot, idx_slot, &layout)?;
                self.lower_expr(val_expr)?;
                self.builder.emit(VmOp::CheckedAdd);
                self.builder.emit(VmOp::StoreLocal(val_slot));
            }
            Some("-=") => {
                self.emit_collection_index_get(binding.slot, idx_slot, &layout)?;
                self.lower_expr(val_expr)?;
                self.builder.emit(VmOp::CheckedSub);
                self.builder.emit(VmOp::StoreLocal(val_slot));
            }
            None | Some("=") => {
                self.lower_expr(val_expr)?;
                self.builder.emit(VmOp::StoreLocal(val_slot));
            }
            Some(other) => {
                return Err(format!(
                    "E-VM-INDEX-SET-OP: unsupported compound operator `{other}` in `__index_set`"
                ));
            }
        }

        match layout {
            CollectionLayout::List { len } => {
                // Bounds check: trap if idx < 0 or idx >= len.
                self.builder.emit(VmOp::LoadLocal(idx_slot));
                self.builder.emit(VmOp::PushInt(0));
                self.builder.emit(VmOp::CmpLt);
                let non_neg_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                self.builder.emit(VmOp::LoadLocal(binding.slot));
                self.builder
                    .emit(VmOp::GetField("__index_out_of_bounds__".to_string()));
                let non_neg_pc = self.builder.current_pc();
                self.builder.patch_jump(non_neg_jmp, non_neg_pc);

                self.builder.emit(VmOp::LoadLocal(idx_slot));
                self.builder.emit(VmOp::PushInt(len as i128));
                self.builder.emit(VmOp::CmpLt);
                let oob_hi_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                let in_bounds_jmp = self.builder.emit(VmOp::Jump(0));
                let oob_hi_pc = self.builder.current_pc();
                self.builder.patch_jump(oob_hi_jmp, oob_hi_pc);
                self.builder.emit(VmOp::LoadLocal(binding.slot));
                self.builder
                    .emit(VmOp::GetField("__index_out_of_bounds__".to_string()));
                let in_bounds_pc = self.builder.current_pc();
                self.builder.patch_jump(in_bounds_jmp, in_bounds_pc);

                let mut field_names = Vec::with_capacity(len.saturating_add(2));
                self.builder.emit(VmOp::LoadStr("__list".to_string()));
                field_names.push("__kind".to_string());
                self.builder.emit(VmOp::PushInt(len as i128));
                field_names.push("__len".to_string());
                for k in 0..len {
                    self.builder.emit(VmOp::LoadLocal(idx_slot));
                    self.builder.emit(VmOp::PushInt(k as i128));
                    self.builder.emit(VmOp::CmpEq);
                    let keep_jmp = self.builder.emit(VmOp::JumpIfFalse(0));
                    self.builder.emit(VmOp::LoadLocal(val_slot));
                    let done_jmp = self.builder.emit(VmOp::Jump(0));
                    let keep_pc = self.builder.current_pc();
                    self.builder.patch_jump(keep_jmp, keep_pc);
                    self.builder.emit(VmOp::LoadLocal(binding.slot));
                    self.builder.emit(VmOp::GetField(k.to_string()));
                    let done_pc = self.builder.current_pc();
                    self.builder.patch_jump(done_jmp, done_pc);
                    field_names.push(k.to_string());
                }
                self.builder.emit(VmOp::MakeRecord(field_names));
                self.builder.emit(VmOp::StoreLocal(binding.slot));
            }
            CollectionLayout::Map { len } => {
                let new_len = len.saturating_add(1);
                let mut field_names =
                    Vec::with_capacity(new_len.saturating_mul(2).saturating_add(2));
                self.builder.emit(VmOp::LoadStr("__map".to_string()));
                field_names.push("__kind".to_string());
                self.builder.emit(VmOp::PushInt(new_len as i128));
                field_names.push("__len".to_string());
                for k in 0..len {
                    let k_field = format!("__k{k}");
                    let v_field = format!("__v{k}");
                    self.builder.emit(VmOp::LoadLocal(binding.slot));
                    self.builder.emit(VmOp::GetField(k_field.clone()));
                    field_names.push(k_field);
                    self.builder.emit(VmOp::LoadLocal(binding.slot));
                    self.builder.emit(VmOp::GetField(v_field.clone()));
                    field_names.push(v_field);
                }
                self.builder.emit(VmOp::LoadLocal(idx_slot));
                field_names.push(format!("__k{len}"));
                self.builder.emit(VmOp::LoadLocal(val_slot));
                field_names.push(format!("__v{len}"));
                self.builder.emit(VmOp::MakeRecord(field_names));
                self.builder.emit(VmOp::StoreLocal(binding.slot));
                self.slot_collections
                    .insert(binding.slot, CollectionLayout::Map { len: new_len });
            }
            CollectionLayout::Set { .. } => {
                return Err(format!(
                    "E-VM-SET-INDEX-SET: cannot perform index assignment on set `{var_name}`"
                ));
            }
        }

        // Emit unit value so enclosing `Stmt::Expr` cleanly stores into `discard_slot`.
        self.builder.emit(VmOp::PushInt(0));
        self.last_expr_collection = None;
        Ok(true)
    }

    fn lower_loop_break(&mut self) -> Result<bool, String> {
        if self.loop_frames.is_empty() {
            return Err("E-VM-BREAK-OUTSIDE-LOOP: `break` used outside a loop".to_string());
        }
        let jmp_pc = self.builder.emit(VmOp::Jump(0));
        if let Some(frame) = self.loop_frames.last_mut() {
            frame.break_jumps.push(jmp_pc);
        }
        self.last_expr_collection = None;
        Ok(false)
    }

    fn lower_loop_continue(&mut self) -> Result<bool, String> {
        if self.loop_frames.is_empty() {
            return Err("E-VM-CONTINUE-OUTSIDE-LOOP: `continue` used outside a loop".to_string());
        }
        let jmp_pc = self.builder.emit(VmOp::Jump(0));
        if let Some(frame) = self.loop_frames.last_mut() {
            frame.continue_jumps.push(jmp_pc);
        }
        self.last_expr_collection = None;
        Ok(false)
    }
}
