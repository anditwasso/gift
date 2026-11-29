//! @spec(SPEC-M4)
//! Part 1: AST -> Typed MIR Lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::mir_ssa_optimizer::{
    BasicBlock, BinOp as MirBinOp, BlockId, LocalId, MirFunction, MirStmt, Operand, Rvalue,
    Terminator,
};
use crate::{BinOp, Block, Expr, FnDecl, Stmt};

use super::deterministic_str_tag;

// ============================================================================
// Part 1: AST -> Typed MIR Lowering
// ============================================================================

struct MirBuilder<'a> {
    func_name: String,
    enum_discriminants: &'a BTreeMap<(String, String), i128>,
    blocks: BTreeMap<BlockId, BasicBlock>,
    var_env: BTreeMap<String, LocalId>,
    next_local: u32,
    next_block: u32,
    current_bb: BlockId,
    current_stmts: Vec<MirStmt>,
    terminated: bool,
}

impl<'a> MirBuilder<'a> {
    fn new(func: &FnDecl, enum_discriminants: &'a BTreeMap<(String, String), i128>) -> Self {
        let mut var_env = BTreeMap::new();
        let mut next_local: u32 = 0;
        for param in &func.params {
            var_env.insert(param.name.clone(), LocalId(next_local));
            next_local += 1;
        }
        Self {
            func_name: func.name.clone(),
            enum_discriminants,
            blocks: BTreeMap::new(),
            var_env,
            next_local,
            next_block: 1,
            current_bb: BlockId(0),
            current_stmts: Vec::new(),
            terminated: false,
        }
    }

    fn fresh_local(&mut self) -> LocalId {
        let id = LocalId(self.next_local);
        self.next_local += 1;
        id
    }

    fn fresh_block(&mut self) -> BlockId {
        let id = BlockId(self.next_block);
        self.next_block += 1;
        id
    }

    fn ensure_active_block(&mut self) {
        if self.terminated {
            let dead_bb = self.fresh_block();
            self.current_bb = dead_bb;
            self.current_stmts = Vec::new();
            self.terminated = false;
        }
    }

    fn emit_stmt(&mut self, dst: LocalId, rhs: Rvalue) {
        self.ensure_active_block();
        self.current_stmts.push(MirStmt { dst, rhs });
    }

    fn terminate(&mut self, term: Terminator) {
        if self.terminated {
            return;
        }
        let stmts = std::mem::take(&mut self.current_stmts);
        let id = self.current_bb;
        self.blocks.insert(id, BasicBlock { id, stmts, term });
        self.terminated = true;
    }

    fn switch_to(&mut self, bb: BlockId) {
        self.current_bb = bb;
        self.current_stmts = Vec::new();
        self.terminated = false;
    }

    fn finish(mut self, tail_op: Option<Operand>) -> MirFunction {
        if !self.terminated {
            let ret_op = tail_op.unwrap_or(Operand::ConstInt(0));
            self.terminate(Terminator::Return(ret_op));
        }
        MirFunction {
            name: self.func_name,
            blocks: self.blocks,
            entry: BlockId(0),
        }
    }

    fn lower_block(&mut self, block: &Block) -> Option<Operand> {
        let outer_env = self.var_env.clone();
        for stmt in &block.stmts {
            self.lower_stmt(stmt);
        }
        let tail_op = block.tail.as_deref().map(|tail| self.lower_expr(tail));
        self.var_env = outer_env;
        tail_op
    }

    fn lower_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                ty: _,
                value,
                span: _,
            } => {
                let op = self.lower_expr(value);
                let dst = self.fresh_local();
                self.emit_stmt(dst, Rvalue::Use(op));
                self.var_env.insert(name.clone(), dst);
            }
            Stmt::Var {
                name,
                ty: _,
                value,
                span: _,
            } => {
                let op = self.lower_expr(value);
                let dst = self.fresh_local();
                self.emit_stmt(dst, Rvalue::Use(op));
                self.var_env.insert(name.clone(), dst);
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                let op = self.lower_expr(value);
                let dst = match self.var_env.get(name).copied() {
                    Some(existing) => existing,
                    None => {
                        let fresh = self.fresh_local();
                        self.var_env.insert(name.clone(), fresh);
                        fresh
                    }
                };
                self.emit_stmt(dst, Rvalue::Use(op));
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                let start_op = self.lower_expr(start);
                let end_op = self.lower_expr(end);

                let loop_var = self.fresh_local();
                self.emit_stmt(loop_var, Rvalue::Use(start_op));

                let end_local = self.fresh_local();
                self.emit_stmt(end_local, Rvalue::Use(end_op));

                let prev_binding = self.var_env.insert(var.clone(), loop_var);

                let header_bb = self.fresh_block();
                let body_bb = self.fresh_block();
                let exit_bb = self.fresh_block();

                self.terminate(Terminator::Goto(header_bb));

                // Loop header: `cond = loop_var < end_local; branch cond ? body_bb : exit_bb`
                self.switch_to(header_bb);
                let cond_local = self.fresh_local();
                self.emit_stmt(
                    cond_local,
                    Rvalue::Binary(
                        MirBinOp::Lt,
                        Operand::Local(loop_var),
                        Operand::Local(end_local),
                    ),
                );
                self.terminate(Terminator::Branch {
                    cond: Operand::Local(cond_local),
                    then_bb: body_bb,
                    else_bb: exit_bb,
                });

                // Loop body
                self.switch_to(body_bb);
                let _ = self.lower_block(body);
                if !self.terminated {
                    let next_i = self.fresh_local();
                    self.emit_stmt(
                        next_i,
                        Rvalue::Binary(
                            MirBinOp::Add,
                            Operand::Local(loop_var),
                            Operand::ConstInt(1),
                        ),
                    );
                    self.emit_stmt(loop_var, Rvalue::Use(Operand::Local(next_i)));
                    self.terminate(Terminator::Goto(header_bb));
                }

                // Restore outer binding if shadowed
                match prev_binding {
                    Some(prev) => {
                        self.var_env.insert(var.clone(), prev);
                    }
                    None => {
                        self.var_env.remove(var);
                    }
                }

                self.switch_to(exit_bb);
            }
            Stmt::Return { value, span: _ } => {
                let op = self.lower_expr(value);
                self.terminate(Terminator::Return(op));
            }
            Stmt::Expr { expr, span: _ } => {
                let _ = self.lower_expr(expr);
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr) -> Operand {
        match expr {
            Expr::IntLit(val) => Operand::ConstInt(*val),
            Expr::DecimalLit {
                raw: _,
                mantissa,
                scale: _,
            } => Operand::ConstInt(*mantissa),
            Expr::DurationLit { raw: _, millis } => Operand::ConstInt(*millis),
            Expr::BoolLit(b) => Operand::ConstBool(*b),
            Expr::StrLit(s) => Operand::ConstInt(deterministic_str_tag(s)),
            Expr::Var(name) => {
                if let Some(&local) = self.var_env.get(name) {
                    Operand::Local(local)
                } else {
                    let external = self.fresh_local();
                    self.var_env.insert(name.clone(), external);
                    Operand::Local(external)
                }
            }
            Expr::UnaryNeg(inner) => {
                if let Expr::IntLit(val) = inner.as_ref()
                    && let Some(neg) = val.checked_neg()
                    && i64::try_from(neg).is_ok()
                {
                    return Operand::ConstInt(neg);
                }
                let inner_op = self.lower_expr(inner);
                let dst = self.fresh_local();
                self.emit_stmt(
                    dst,
                    Rvalue::Binary(MirBinOp::Sub, Operand::ConstInt(0), inner_op),
                );
                Operand::Local(dst)
            }
            Expr::UnaryNot(inner) => {
                if let Expr::BoolLit(b) = inner.as_ref() {
                    return Operand::ConstBool(!b);
                }
                let inner_op = self.lower_expr(inner);
                let dst = self.fresh_local();
                self.emit_stmt(
                    dst,
                    Rvalue::Binary(MirBinOp::Eq, inner_op, Operand::ConstBool(false)),
                );
                Operand::Local(dst)
            }
            Expr::BinOp { op, lhs, rhs } => match op {
                BinOp::And => {
                    let lhs_op = self.lower_expr(lhs);
                    match lhs_op {
                        Operand::ConstBool(false) => Operand::ConstBool(false),
                        Operand::ConstBool(true) => self.lower_expr(rhs),
                        _ => {
                            let result_local = self.fresh_local();
                            let rhs_bb = self.fresh_block();
                            let short_bb = self.fresh_block();
                            let merge_bb = self.fresh_block();
                            let outer_env = self.var_env.clone();

                            self.terminate(Terminator::Branch {
                                cond: lhs_op,
                                then_bb: rhs_bb,
                                else_bb: short_bb,
                            });

                            self.switch_to(rhs_bb);
                            self.var_env = outer_env.clone();
                            let rhs_op = self.lower_expr(rhs);
                            if !self.terminated {
                                self.emit_stmt(result_local, Rvalue::Use(rhs_op));
                                self.terminate(Terminator::Goto(merge_bb));
                            }

                            self.switch_to(short_bb);
                            self.emit_stmt(result_local, Rvalue::Use(Operand::ConstBool(false)));
                            self.terminate(Terminator::Goto(merge_bb));

                            self.var_env = outer_env;
                            self.switch_to(merge_bb);
                            Operand::Local(result_local)
                        }
                    }
                }
                BinOp::Or => {
                    let lhs_op = self.lower_expr(lhs);
                    match lhs_op {
                        Operand::ConstBool(true) => Operand::ConstBool(true),
                        Operand::ConstBool(false) => self.lower_expr(rhs),
                        _ => {
                            let result_local = self.fresh_local();
                            let short_bb = self.fresh_block();
                            let rhs_bb = self.fresh_block();
                            let merge_bb = self.fresh_block();
                            let outer_env = self.var_env.clone();

                            self.terminate(Terminator::Branch {
                                cond: lhs_op,
                                then_bb: short_bb,
                                else_bb: rhs_bb,
                            });

                            self.switch_to(short_bb);
                            self.emit_stmt(result_local, Rvalue::Use(Operand::ConstBool(true)));
                            self.terminate(Terminator::Goto(merge_bb));

                            self.switch_to(rhs_bb);
                            self.var_env = outer_env.clone();
                            let rhs_op = self.lower_expr(rhs);
                            if !self.terminated {
                                self.emit_stmt(result_local, Rvalue::Use(rhs_op));
                                self.terminate(Terminator::Goto(merge_bb));
                            }

                            self.var_env = outer_env;
                            self.switch_to(merge_bb);
                            Operand::Local(result_local)
                        }
                    }
                }
                other_op => {
                    let lhs_op = self.lower_expr(lhs);
                    let rhs_op = self.lower_expr(rhs);
                    match other_op {
                        BinOp::Add | BinOp::CheckedAdd => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Add, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::Sub | BinOp::CheckedSub => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Sub, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::Mul | BinOp::CheckedMul => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Mul, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::CheckedDiv => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Div, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::CheckedMod => {
                            let quot = self.fresh_local();
                            self.emit_stmt(quot, Rvalue::Binary(MirBinOp::Div, lhs_op, rhs_op));
                            let prod = self.fresh_local();
                            self.emit_stmt(
                                prod,
                                Rvalue::Binary(MirBinOp::Mul, Operand::Local(quot), rhs_op),
                            );
                            let dst = self.fresh_local();
                            self.emit_stmt(
                                dst,
                                Rvalue::Binary(MirBinOp::Sub, lhs_op, Operand::Local(prod)),
                            );
                            Operand::Local(dst)
                        }
                        BinOp::Eq => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Eq, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::Lt => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Lt, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::Gt => {
                            let dst = self.fresh_local();
                            self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Gt, lhs_op, rhs_op));
                            Operand::Local(dst)
                        }
                        BinOp::Ne => {
                            let eq_tmp = self.fresh_local();
                            self.emit_stmt(eq_tmp, Rvalue::Binary(MirBinOp::Eq, lhs_op, rhs_op));
                            let dst = self.fresh_local();
                            self.emit_stmt(
                                dst,
                                Rvalue::Binary(
                                    MirBinOp::Eq,
                                    Operand::Local(eq_tmp),
                                    Operand::ConstBool(false),
                                ),
                            );
                            Operand::Local(dst)
                        }
                        BinOp::Le => {
                            let gt_tmp = self.fresh_local();
                            self.emit_stmt(gt_tmp, Rvalue::Binary(MirBinOp::Gt, lhs_op, rhs_op));
                            let dst = self.fresh_local();
                            self.emit_stmt(
                                dst,
                                Rvalue::Binary(
                                    MirBinOp::Eq,
                                    Operand::Local(gt_tmp),
                                    Operand::ConstBool(false),
                                ),
                            );
                            Operand::Local(dst)
                        }
                        BinOp::Ge => {
                            let lt_tmp = self.fresh_local();
                            self.emit_stmt(lt_tmp, Rvalue::Binary(MirBinOp::Lt, lhs_op, rhs_op));
                            let dst = self.fresh_local();
                            self.emit_stmt(
                                dst,
                                Rvalue::Binary(
                                    MirBinOp::Eq,
                                    Operand::Local(lt_tmp),
                                    Operand::ConstBool(false),
                                ),
                            );
                            Operand::Local(dst)
                        }
                        BinOp::And | BinOp::Or => Operand::ConstBool(false),
                    }
                }
            },
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_op = self.lower_expr(cond);
                let result_local = self.fresh_local();
                let then_bb = self.fresh_block();
                let else_bb = self.fresh_block();
                let merge_bb = self.fresh_block();
                let outer_env = self.var_env.clone();

                self.terminate(Terminator::Branch {
                    cond: cond_op,
                    then_bb,
                    else_bb,
                });

                self.switch_to(then_bb);
                self.var_env = outer_env.clone();
                let then_op = self.lower_expr(then_expr);
                let then_falls = !self.terminated;
                if then_falls {
                    self.emit_stmt(result_local, Rvalue::Use(then_op));
                    self.terminate(Terminator::Goto(merge_bb));
                }

                self.switch_to(else_bb);
                self.var_env = outer_env.clone();
                let else_op = self.lower_expr(else_expr);
                let else_falls = !self.terminated;
                if else_falls {
                    self.emit_stmt(result_local, Rvalue::Use(else_op));
                    self.terminate(Terminator::Goto(merge_bb));
                }

                self.var_env = outer_env;
                if then_falls || else_falls {
                    self.switch_to(merge_bb);
                } else {
                    self.terminated = true;
                }

                Operand::Local(result_local)
            }
            Expr::Call { name, args } => {
                let mut arg_ops = Vec::with_capacity(args.len());
                for arg in args {
                    arg_ops.push(self.lower_expr(arg));
                }
                if (name == "div" || name == "checked_div") && arg_ops.len() == 2 {
                    let dst = self.fresh_local();
                    self.emit_stmt(dst, Rvalue::Binary(MirBinOp::Div, arg_ops[0], arg_ops[1]));
                    Operand::Local(dst)
                } else {
                    let dst = self.fresh_local();
                    self.emit_stmt(
                        dst,
                        Rvalue::Call {
                            callee: name.clone(),
                            args: arg_ops,
                        },
                    );
                    Operand::Local(dst)
                }
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let args = args.iter().map(|arg| self.lower_expr(arg)).collect();
                let dst = self.fresh_local();
                self.emit_stmt(
                    dst,
                    Rvalue::Perform {
                        effect: effect_name.clone(),
                        operation: op.clone(),
                        args,
                    },
                );
                Operand::Local(dst)
            }
            Expr::RecordLit { type_name, fields } => {
                let fields = fields
                    .iter()
                    .map(|(name, value)| (name.clone(), self.lower_expr(value)))
                    .collect();
                let dst = self.fresh_local();
                self.emit_stmt(
                    dst,
                    Rvalue::Construct {
                        type_name: type_name.clone(),
                        fields,
                    },
                );
                Operand::Local(dst)
            }
            Expr::FieldAccess { target, field } => {
                let target = self.lower_expr(target);
                let dst = self.fresh_local();
                self.emit_stmt(
                    dst,
                    Rvalue::Project {
                        target,
                        field: field.clone(),
                    },
                );
                Operand::Local(dst)
            }
            Expr::EnumVariant { enum_name, variant } => {
                let disc = self
                    .enum_discriminants
                    .get(&(enum_name.clone(), variant.clone()))
                    .copied()
                    .unwrap_or(0);
                Operand::ConstInt(disc)
            }
            Expr::Match { scrutinee, arms } => {
                let scrut_op = self.lower_expr(scrutinee);
                if arms.is_empty() {
                    return Operand::ConstInt(0);
                }
                if arms.len() == 1 {
                    let outer_env = self.var_env.clone();
                    let op = self.lower_expr(&arms[0].body);
                    self.var_env = outer_env;
                    return op;
                }

                let result_local = self.fresh_local();
                let merge_bb = self.fresh_block();
                let last_idx = arms.len() - 1;
                let last_arm_bb = self.fresh_block();
                let outer_env = self.var_env.clone();
                let mut any_falls_through = false;

                for (idx, arm) in arms.iter().enumerate() {
                    if idx < last_idx {
                        let disc = self
                            .enum_discriminants
                            .get(&(arm.enum_name.clone(), arm.variant.clone()))
                            .copied()
                            .unwrap_or(idx as i128);
                        let cmp_local = self.fresh_local();
                        self.emit_stmt(
                            cmp_local,
                            Rvalue::Binary(MirBinOp::Eq, scrut_op, Operand::ConstInt(disc)),
                        );
                        let arm_bb = self.fresh_block();
                        let next_bb = if idx + 1 == last_idx {
                            last_arm_bb
                        } else {
                            self.fresh_block()
                        };
                        self.terminate(Terminator::Branch {
                            cond: Operand::Local(cmp_local),
                            then_bb: arm_bb,
                            else_bb: next_bb,
                        });

                        self.switch_to(arm_bb);
                        self.var_env = outer_env.clone();
                        let arm_op = self.lower_expr(&arm.body);
                        if !self.terminated {
                            self.emit_stmt(result_local, Rvalue::Use(arm_op));
                            self.terminate(Terminator::Goto(merge_bb));
                            any_falls_through = true;
                        }

                        self.switch_to(next_bb);
                    } else {
                        self.var_env = outer_env.clone();
                        let arm_op = self.lower_expr(&arm.body);
                        if !self.terminated {
                            self.emit_stmt(result_local, Rvalue::Use(arm_op));
                            self.terminate(Terminator::Goto(merge_bb));
                            any_falls_through = true;
                        }
                    }
                }

                self.var_env = outer_env;
                if any_falls_through {
                    self.switch_to(merge_bb);
                } else {
                    self.terminated = true;
                }

                Operand::Local(result_local)
            }
            Expr::Block(block) => self.lower_block(block).unwrap_or(Operand::ConstInt(0)),
        }
    }
}

pub(super) fn lower_fn_to_mir(
    func: &FnDecl,
    enum_discriminants: &BTreeMap<(String, String), i128>,
) -> MirFunction {
    let mut builder = MirBuilder::new(func, enum_discriminants);
    let tail_op = builder.lower_block(&func.body);
    builder.finish(tail_op)
}
