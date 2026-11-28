//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Expression, binary operator, and pure helper call-inlining lowering for [`VmLowerer`].

use std::collections::{BTreeMap, BTreeSet};

use crate::vm_full_compiler::VmOp;
use crate::{BinOp, Expr};

use super::lowerer::{BlockOutcome, LocalBinding, MAX_INLINE_DEPTH, VmLowerer};

/// Classifies a collection/loop-control intrinsic that the Stage-6 reference
/// interpreter cannot execute yet, so the failure names the construct instead of
/// surfacing as a generic `E-VM-UNKNOWN-FN: unknown helper function`.
fn vm_unsupported_intrinsic(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "__list" => Some(("COLLECTION", "list literal")),
        "__map" => Some(("COLLECTION", "map literal")),
        "__set" => Some(("COLLECTION", "set literal")),
        "__index" => Some(("COLLECTION", "index expression")),
        "__index_set" => Some(("COLLECTION", "index assignment")),
        "break" => Some(("LOOP-CONTROL", "`break`")),
        "continue" => Some(("LOOP-CONTROL", "`continue`")),
        _ => None,
    }
}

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

    pub(super) fn lower_expr(&mut self, expr: &Expr) -> Result<(), String> {
        let _ = self.lower_expr_checked(expr)?;
        Ok(())
    }

    /// Lowers an expression, returning `Ok(true)` if control falls through with a value
    /// on top of the VM stack, or `Ok(false)` if every path diverged via `Stmt::Return`.
    pub(super) fn lower_expr_checked(&mut self, expr: &Expr) -> Result<bool, String> {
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
                if let Some((code, kind)) = vm_unsupported_intrinsic(name) {
                    return Err(format!(
                        "E-VM-UNSUPPORTED-{code}: `{kind}` is not yet supported by the Stage-6 \
                         reference interpreter (no collection runtime / loop-control lowering); \
                         it is outside the executable reference subset"
                    ));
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
            let slot = self.builder.alloc_local();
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
