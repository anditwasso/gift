//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{Block, Expr, FnDecl, Program, Stmt, Type};

use super::{NllCfg, NllOp};

// ============================================================================
// AST -> MVS-2A NLL CFG Lowering Helpers
// ============================================================================

pub(super) struct CopyTypeOracle {
    enum_names: BTreeSet<String>,
    records: BTreeMap<String, Vec<Type>>,
    fn_ret_types: BTreeMap<String, Type>,
}

impl CopyTypeOracle {
    pub(super) fn from_program(program: &Program) -> Self {
        let enum_names = program.enums.iter().map(|e| e.name.clone()).collect();
        let records = program
            .records
            .iter()
            .map(|r| {
                (
                    r.name.clone(),
                    r.fields.iter().map(|f| f.ty.clone()).collect(),
                )
            })
            .collect();
        let mut fn_ret_types = BTreeMap::new();
        for f in &program.functions {
            fn_ret_types.insert(f.name.clone(), f.ret_ty.clone());
        }
        Self {
            enum_names,
            records,
            fn_ret_types,
        }
    }

    fn is_copy(&self, ty: &Type) -> bool {
        let mut visiting = BTreeSet::new();
        self.is_copy_inner(ty, &mut visiting)
    }

    fn is_copy_inner(&self, ty: &Type, visiting: &mut BTreeSet<String>) -> bool {
        match ty {
            Type::Int | Type::Bool | Type::Fn { .. } => true,
            Type::Named(name) => {
                if self.enum_names.contains(name)
                    || matches!(
                        name.as_str(),
                        "Int"
                            | "Bool"
                            | "Decimal"
                            | "Duration"
                            | "USD"
                            | "Bps"
                            | "EUR"
                            | "GBP"
                            | "Unit"
                            | "Lsn"
                            | "Page"
                            | "Byte"
                            | "Ms"
                            | "Sec"
                            | "Hz"
                            | "MilliDeg"
                            | "Pwm"
                            | "Throttle"
                            | "Token"
                            | "Tick"
                            | "Slot"
                            | "Epoch"
                    )
                {
                    return true;
                }
                if name == "String" {
                    return false;
                }
                if let Some(fields) = self.records.get(name) {
                    if !visiting.insert(name.clone()) {
                        return false;
                    }
                    let all_copy = fields.iter().all(|f| self.is_copy_inner(f, visiting));
                    visiting.remove(name);
                    all_copy
                } else {
                    // Unknown nominal resource/handle type defaults to non-Copy (move semantics).
                    false
                }
            }
            Type::Generic { name, args } => match name.as_str() {
                "Option" | "Result" => args.iter().all(|a| self.is_copy_inner(a, visiting)),
                _ => false,
            },
        }
    }
}

struct AstNllLowerer<'a> {
    cfg: NllCfg,
    oracle: &'a CopyTypeOracle,
    var_is_copy: BTreeMap<String, bool>,
    loan_counter: usize,
}

impl<'a> AstNllLowerer<'a> {
    fn new(func_name: &str, oracle: &'a CopyTypeOracle) -> Self {
        Self {
            cfg: NllCfg::new(func_name),
            oracle,
            var_is_copy: BTreeMap::new(),
            loan_counter: 0,
        }
    }

    fn fresh_loan(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}_{}", self.loan_counter);
        self.loan_counter += 1;
        id
    }

    fn infer_expr_is_copy(&self, expr: &Expr) -> bool {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::UnaryNeg(_)
            | Expr::UnaryNot(_)
            | Expr::BinOp { .. }
            | Expr::EnumVariant { .. } => true,
            Expr::StrLit(_) => false,
            Expr::Var(name) => self.var_is_copy.get(name).copied().unwrap_or(true),
            Expr::RecordLit { type_name, .. } => {
                self.oracle.is_copy(&Type::Named(type_name.clone()))
            }
            Expr::FieldAccess { .. } => true,
            Expr::If {
                then_expr,
                else_expr,
                ..
            } => self.infer_expr_is_copy(then_expr) && self.infer_expr_is_copy(else_expr),
            Expr::Match { arms, .. } => arms.iter().all(|a| self.infer_expr_is_copy(&a.body)),
            Expr::Block(b) => b.tail.as_deref().is_none_or(|t| self.infer_expr_is_copy(t)),
            Expr::Call { name, .. } => self
                .oracle
                .fn_ret_types
                .get(name)
                .map(|t| self.oracle.is_copy(t))
                .unwrap_or_else(|| {
                    !matches!(
                        name.as_str(),
                        "String::from" | "Vec::new" | "Box::new" | "format" | "make_handle"
                    )
                }),
            Expr::Perform { .. } => true,
        }
    }

    fn lower_block(&mut self, mut cur_bb: usize, block: &Block) -> usize {
        for stmt in &block.stmts {
            cur_bb = self.lower_stmt(cur_bb, stmt);
        }
        if let Some(tail) = &block.tail {
            cur_bb = self.lower_expr(cur_bb, tail, false);
        }
        cur_bb
    }

    fn lower_stmt(&mut self, mut cur_bb: usize, stmt: &Stmt) -> usize {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            }
            | Stmt::Var {
                name, ty, value, ..
            } => {
                cur_bb = self.lower_expr(cur_bb, value, false);
                let is_copy = ty.as_ref().map_or_else(
                    || self.infer_expr_is_copy(value),
                    |t| self.oracle.is_copy(t),
                );
                self.var_is_copy.insert(name.clone(), is_copy);
                self.cfg.push_op(
                    cur_bb,
                    NllOp::Declare {
                        var: name.clone(),
                        is_copy,
                    },
                );
                cur_bb
            }
            Stmt::Assign { name, value, .. } => {
                cur_bb = self.lower_expr(cur_bb, value, false);
                self.cfg
                    .push_op(cur_bb, NllOp::Assign { var: name.clone() });
                cur_bb
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                cur_bb = self.lower_expr(cur_bb, start, true);
                cur_bb = self.lower_expr(cur_bb, end, true);

                let header_bb = self.cfg.new_block();
                let body_bb = self.cfg.new_block();
                let exit_bb = self.cfg.new_block();

                self.cfg.add_edge(cur_bb, header_bb);
                self.cfg.add_edge(header_bb, body_bb);
                self.cfg.add_edge(header_bb, exit_bb);

                self.var_is_copy.insert(var.clone(), true);
                self.cfg.push_op(
                    body_bb,
                    NllOp::Declare {
                        var: var.clone(),
                        is_copy: true,
                    },
                );
                let body_end = self.lower_block(body_bb, body);
                self.cfg.add_edge(body_end, header_bb);
                exit_bb
            }
            Stmt::Return { value, .. } => self.lower_expr(cur_bb, value, false),
            Stmt::Expr { expr, .. } => self.lower_expr(cur_bb, expr, false),
        }
    }

    fn lower_expr(&mut self, mut cur_bb: usize, expr: &Expr, borrow_only: bool) -> usize {
        match expr {
            Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::StrLit(_)
            | Expr::EnumVariant { .. } => cur_bb,
            Expr::Var(name) => {
                let is_copy = self.var_is_copy.get(name).copied().unwrap_or(true);
                if borrow_only || is_copy {
                    self.cfg
                        .push_op(cur_bb, NllOp::UseValue { var: name.clone() });
                } else {
                    self.cfg.push_op(cur_bb, NllOp::Move { var: name.clone() });
                }
                cur_bb
            }
            Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => self.lower_expr(cur_bb, inner, true),
            Expr::BinOp { lhs, rhs, .. } => {
                cur_bb = self.lower_expr(cur_bb, lhs, true);
                self.lower_expr(cur_bb, rhs, true)
            }
            Expr::FieldAccess { target, .. } => {
                if let Expr::Var(v) = target.as_ref() {
                    let loan_id = self.fresh_loan("field_shr");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::SharedBorrow {
                            target: v.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    cur_bb
                } else {
                    self.lower_expr(cur_bb, target, true)
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                cur_bb = self.lower_expr(cur_bb, cond, true);
                let then_bb = self.cfg.new_block();
                let else_bb = self.cfg.new_block();
                let join_bb = self.cfg.new_block();
                self.cfg.add_edge(cur_bb, then_bb);
                self.cfg.add_edge(cur_bb, else_bb);
                let then_end = self.lower_expr(then_bb, then_expr, borrow_only);
                let else_end = self.lower_expr(else_bb, else_expr, borrow_only);
                self.cfg.add_edge(then_end, join_bb);
                self.cfg.add_edge(else_end, join_bb);
                join_bb
            }
            Expr::Match { scrutinee, arms } => {
                cur_bb = self.lower_expr(cur_bb, scrutinee, true);
                if arms.is_empty() {
                    return cur_bb;
                }
                let join_bb = self.cfg.new_block();
                for arm in arms {
                    let arm_bb = self.cfg.new_block();
                    self.cfg.add_edge(cur_bb, arm_bb);
                    let arm_end = self.lower_expr(arm_bb, &arm.body, borrow_only);
                    self.cfg.add_edge(arm_end, join_bb);
                }
                join_bb
            }
            Expr::Call { name, args } => {
                if (name == "borrow_mut" || name == "mut_ref")
                    && let [Expr::Var(target)] = args.as_slice()
                {
                    let loan_id = self.fresh_loan("call_mut");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::MutBorrow {
                            target: target.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    return cur_bb;
                }
                if (name == "borrow" || name == "shr_ref")
                    && let [Expr::Var(target)] = args.as_slice()
                {
                    let loan_id = self.fresh_loan("call_shr");
                    self.cfg.push_op(
                        cur_bb,
                        NllOp::SharedBorrow {
                            target: target.clone(),
                            loan_id: loan_id.clone(),
                        },
                    );
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                    return cur_bb;
                }
                // Check simultaneous borrow arguments inside a single call:
                // loans created for arguments remain live until the call completes.
                let mut arg_loans = Vec::new();
                for arg in args {
                    match arg {
                        Expr::Call {
                            name: inner_name,
                            args: inner_args,
                        } if (inner_name == "borrow_mut" || inner_name == "mut_ref")
                            && matches!(inner_args.as_slice(), [Expr::Var(_)]) =>
                        {
                            if let [Expr::Var(target)] = inner_args.as_slice() {
                                let loan_id = self.fresh_loan("arg_mut");
                                self.cfg.push_op(
                                    cur_bb,
                                    NllOp::MutBorrow {
                                        target: target.clone(),
                                        loan_id: loan_id.clone(),
                                    },
                                );
                                arg_loans.push(loan_id);
                            }
                        }
                        Expr::Call {
                            name: inner_name,
                            args: inner_args,
                        } if (inner_name == "borrow" || inner_name == "shr_ref")
                            && matches!(inner_args.as_slice(), [Expr::Var(_)]) =>
                        {
                            if let [Expr::Var(target)] = inner_args.as_slice() {
                                let loan_id = self.fresh_loan("arg_shr");
                                self.cfg.push_op(
                                    cur_bb,
                                    NllOp::SharedBorrow {
                                        target: target.clone(),
                                        loan_id: loan_id.clone(),
                                    },
                                );
                                arg_loans.push(loan_id);
                            }
                        }
                        _ => {
                            let is_borrowing_call = matches!(
                                name.as_str(),
                                "__index"
                                    | "index"
                                    | "index_get"
                                    | "index_set"
                                    | "get"
                                    | "set"
                                    | "len"
                                    | "contains"
                                    | "is_empty"
                                    | "push"
                            );
                            cur_bb = self.lower_expr(cur_bb, arg, is_borrowing_call);
                        }
                    }
                }
                for loan_id in arg_loans {
                    self.cfg.push_op(cur_bb, NllOp::UseLoan { loan_id });
                }
                cur_bb
            }
            Expr::Perform { args, .. } => {
                for arg in args {
                    cur_bb = self.lower_expr(cur_bb, arg, false);
                }
                cur_bb
            }
            Expr::RecordLit { fields, .. } => {
                for (_, val) in fields {
                    cur_bb = self.lower_expr(cur_bb, val, false);
                }
                cur_bb
            }
            Expr::Block(b) => self.lower_block(cur_bb, b),
        }
    }
}

pub(super) fn lower_fn_to_nll_cfg(func: &FnDecl, oracle: &CopyTypeOracle) -> NllCfg {
    let mut lowerer = AstNllLowerer::new(&func.name, oracle);
    for param in &func.params {
        let is_copy = oracle.is_copy(&param.ty);
        lowerer.var_is_copy.insert(param.name.clone(), is_copy);
        lowerer.cfg.push_op(
            0,
            NllOp::Declare {
                var: param.name.clone(),
                is_copy,
            },
        );
    }
    let _ = lowerer.lower_block(0, &func.body);
    lowerer.cfg
}
