#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 3->4 of the Gift v1.0 6-Stage Single-Spine Compiler:
//! AST -> Typed MIR / SSA + CFG Ownership Dataflow + Maranget Decision Trees.
//!
//! Lowers every function in a parsed [`crate::Program`] into:
//! - [`crate::mir_ssa_optimizer::MirFunction`] and runs fixed-point optimization
//!   (constant folding, copy propagation, reachability pruning, backward liveness DCE,
//!   and compile-time `i64`/`i128` overflow / division-by-zero rejection across nested
//!   control flow with exact operand witnesses).
//! - [`crate::cfg_dataflow_ownership::CfgNode`] graph and runs forward definite-init /
//!   move-in-loop / partial-move analysis plus backward last-use move-eligibility analysis.
//! - [`crate::pattern_decision_tree::MatchArm`] matrices for every `Expr::Match`
//!   expression (including matches nested inside `for`, `if/else`, `let`, `var`,
//!   `assign`, `return`, and other `match` arms), compiling them via Maranget's
//!   decision-tree algorithm, rejecting non-exhaustive matches with
//!   `E-PAT-NON-EXHAUSTIVE` and exact missing witnesses, and flagging redundant arms
//!   with `W-PAT-REDUNDANT`.

use std::collections::{BTreeMap, BTreeSet};

use crate::cfg_dataflow_ownership::{
    CfgNode, CfgOp, DataflowResult, ERR_OWN_MOVE_IN_LOOP, ERR_OWN_PARTIAL_MOVE, ERR_OWN_UNINIT,
    ERR_OWN_USE_AFTER_MOVE, analyze_cfg_ownership,
};
use crate::mir_ssa_optimizer::{
    BasicBlock, BinOp as MirBinOp, BlockId, LocalId, MirFunction, MirStmt, Operand, OptStats,
    Rvalue, Terminator, optimize_mir,
};
use crate::pattern_decision_tree::{
    CtorSig, MatchArm as PatMatchArm, Pat, PatternCompileReport, TypeConstructors,
    compile_match_arms,
};
use crate::{BinOp, Block, Expr, FnDecl, Program, Stmt, Type};

/// Diagnostic code emitted when a `match` expression is non-exhaustive.
pub const ERR_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";

/// Warning code recorded when a `match` expression contains redundant/unreachable arms.
pub const WARN_PAT_REDUNDANT: &str = "W-PAT-REDUNDANT";

/// Diagnostic code emitted when nested constant folding detects division by zero.
pub const ERR_MIR_CONST_DIV_ZERO: &str = "E-MIR-CONST-DIV-ZERO";

/// Diagnostic code emitted when nested constant folding detects signed arithmetic overflow.
pub const ERR_MIR_CONST_OVERFLOW: &str = "E-MIR-CONST-OVERFLOW";

/// Stage 4 compiled representation of a single Gift function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirCompiledFn {
    pub name: String,
    pub mir: MirFunction,
    pub opt_stats: OptStats,
    pub ownership: DataflowResult,
    pub pattern_reports: Vec<PatternCompileReport>,
}

/// Stage 4 compiled representation of an entire Gift program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirProgram {
    pub functions: BTreeMap<String, MirCompiledFn>,
    pub total_constants_folded: usize,
    pub total_dead_stmts_removed: usize,
}

/// Structured Stage 4 diagnostic covering MIR optimization, CFG ownership,
/// and pattern-match exhaustiveness errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirDiagnostic {
    pub code: String,
    pub function: String,
    pub message: String,
    pub witness: Option<String>,
    pub fix_hint: String,
}

/// Lowers every function in `program` into MIR, CFG ownership graphs, and
/// Maranget pattern matrices, then executes live optimization, ownership
/// analysis, nested constant-folding verification, and exhaustiveness checking.
pub fn lower_and_optimize_mir(program: &Program) -> Result<MirProgram, Vec<MirDiagnostic>> {
    let ctors = build_type_constructors(program);
    let enum_discriminants = build_enum_discriminants(program);

    let mut functions: BTreeMap<String, MirCompiledFn> = BTreeMap::new();
    let mut diagnostics: Vec<MirDiagnostic> = Vec::new();
    let mut total_constants_folded: usize = 0;
    let mut total_dead_stmts_removed: usize = 0;

    for func in &program.functions {
        // 1. Lower AST -> Typed MIR and run fixed-point optimizer.
        let mut mir = lower_fn_to_mir(func, &enum_discriminants);
        let mut opt_stats = match optimize_mir(&mut mir) {
            Ok(stats) => stats,
            Err(err_msg) => {
                diagnostics.push(mir_error_to_diagnostic(&func.name, err_msg));
                OptStats::default()
            }
        };

        // 1b. Run nested constant-folding audit across all blocks, branches, loops,
        // and match arms to catch compile-time division-by-zero and i128/i64 overflow
        // even inside pruned or nested control-flow paths, with exact operand witnesses.
        check_nested_const_folding_fn(func, &mut diagnostics);

        // 2. Lower AST -> CFG ownership graph and run fixed-point dataflow analysis.
        let cfg_nodes = lower_fn_to_cfg(func);
        let ownership = analyze_cfg_ownership(&cfg_nodes, 0);
        if !ownership.passed {
            for own_diag in &ownership.diagnostics {
                diagnostics.push(MirDiagnostic {
                    code: own_diag.code.clone(),
                    function: func.name.clone(),
                    message: own_diag.message.clone(),
                    witness: Some(format!("node {} variable `{}`", own_diag.node_id, own_diag.var)),
                    fix_hint: ownership_fix_hint(&own_diag.code, &own_diag.var),
                });
            }
        }

        // 3. Compile every `Expr::Match` in the function (including nested matches)
        // via Maranget decision trees, verifying exhaustiveness and redundant arms.
        let mut pattern_reports = Vec::new();
        let mut var_types = initial_var_types(func);
        collect_and_compile_matches_block(
            &func.body,
            &func.name,
            &ctors,
            &mut var_types,
            &mut pattern_reports,
            &mut opt_stats.warnings,
            &mut diagnostics,
        );

        total_constants_folded += opt_stats.constants_folded;
        total_dead_stmts_removed += opt_stats.dead_stmts_removed;

        functions.insert(
            func.name.clone(),
            MirCompiledFn {
                name: func.name.clone(),
                mir,
                opt_stats,
                ownership,
                pattern_reports,
            },
        );
    }

    if diagnostics.is_empty() {
        Ok(MirProgram {
            functions,
            total_constants_folded,
            total_dead_stmts_removed,
        })
    } else {
        Err(diagnostics)
    }
}

// ============================================================================
// Enum & Diagnostic Helpers
// ============================================================================

fn build_type_constructors(program: &Program) -> TypeConstructors {
    let mut ctors = TypeConstructors::new();
    for enum_decl in &program.enums {
        let sigs = enum_decl
            .variants
            .iter()
            .map(|variant| CtorSig {
                name: variant.clone(),
                arity: 0,
            })
            .collect();
        ctors.insert(enum_decl.name.clone(), sigs);
    }
    ctors
}

fn build_enum_discriminants(program: &Program) -> BTreeMap<(String, String), i128> {
    let mut map = BTreeMap::new();
    for enum_decl in &program.enums {
        for (idx, variant) in enum_decl.variants.iter().enumerate() {
            map.insert(
                (enum_decl.name.clone(), variant.clone()),
                idx as i128,
            );
        }
    }
    map
}

fn initial_var_types(func: &FnDecl) -> BTreeMap<String, Type> {
    let mut env = BTreeMap::new();
    for param in &func.params {
        env.insert(param.name.clone(), param.ty.clone());
    }
    env
}

fn extract_mir_error_witness(err_msg: &str) -> Option<String> {
    for marker in ["overflow (", "division by zero ("] {
        if let Some(pos) = err_msg.find(marker) {
            let start = pos + marker.len();
            if let Some(end_rel) = err_msg[start..].find(')') {
                let inner = err_msg[start..start + end_rel].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }

    if let Some(pos) = err_msg.find("for operand ") {
        let rest = &err_msg[pos + "for operand ".len()..];
        let operand = rest.split_whitespace().next().unwrap_or_default();
        if !operand.is_empty() {
            if let Some(op_pos) = rest.find("in `") {
                let op_rest = &rest[op_pos + "in `".len()..];
                if let Some(op_end) = op_rest.find('`') {
                    let op_sym = &op_rest[..op_end];
                    return Some(format!("operand {operand} in `{op_sym}`"));
                }
            }
            return Some(format!("operand {operand}"));
        }
    }

    if err_msg.starts_with("E-MIR-DIV-ZERO") {
        return Some("divisor = 0".to_string());
    }

    None
}

fn mir_error_to_diagnostic(func_name: &str, err_msg: String) -> MirDiagnostic {
    let code = err_msg
        .split(':')
        .next()
        .filter(|prefix| prefix.starts_with("E-"))
        .unwrap_or("E-MIR-OPT")
        .to_string();

    let witness = extract_mir_error_witness(&err_msg);

    let fix_hint = match code.as_str() {
        "E-MIR-DIV-ZERO" | ERR_MIR_CONST_DIV_ZERO => {
            "Ensure the divisor is proven non-zero before dividing.".to_string()
        }
        "E-MIR-OVERFLOW" | ERR_MIR_CONST_OVERFLOW => {
            "Keep compile-time arithmetic operands and results within signed bounds.".to_string()
        }
        "E-MIR-TYPE" => {
            "Ensure branch conditions evaluate to Bool and binary operands have matching types."
                .to_string()
        }
        _ => "Inspect the MIR expression and operands in this function.".to_string(),
    };

    MirDiagnostic {
        code,
        function: func_name.to_string(),
        message: err_msg,
        witness,
        fix_hint,
    }
}

fn ownership_fix_hint(code: &str, var: &str) -> String {
    match code {
        ERR_OWN_UNINIT => format!(
            "Initialize `{var}` on all control-flow paths before reading or moving it."
        ),
        ERR_OWN_USE_AFTER_MOVE => format!(
            "Avoid using `{var}` after it has been moved, or borrow it instead."
        ),
        ERR_OWN_MOVE_IN_LOOP => format!(
            "Re-initialize `{var}` before the next loop iteration or borrow it inside the loop."
        ),
        ERR_OWN_PARTIAL_MOVE => format!(
            "Do not use `{var}` as a whole after moving one or more of its fields."
        ),
        _ => format!("Review ownership and initialization of `{var}`."),
    }
}

/// Deterministic 32-bit FNV-1a hash of a string literal, guaranteed to fit
/// safely inside `i64` for MIR constant operands.
fn deterministic_str_tag(s: &str) -> i128 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in s.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    i128::from(hash)
}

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
    fn new(
        func: &FnDecl,
        enum_discriminants: &'a BTreeMap<(String, String), i128>,
    ) -> Self {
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
                if let Expr::IntLit(val) = inner.as_ref() {
                    if let Some(neg) = val.checked_neg() {
                        if i64::try_from(neg).is_ok() {
                            return Operand::ConstInt(neg);
                        }
                    }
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
                        BinOp::And | BinOp::Or => unreachable!(),
                    }
                }
            }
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
                    Operand::Local(self.fresh_local())
                }
            }
            Expr::Perform {
                effect_name: _,
                op: _,
                args,
            } => {
                for arg in args {
                    let _ = self.lower_expr(arg);
                }
                Operand::Local(self.fresh_local())
            }
            Expr::RecordLit {
                type_name: _,
                fields,
            } => {
                for (_, field_expr) in fields {
                    let _ = self.lower_expr(field_expr);
                }
                Operand::Local(self.fresh_local())
            }
            Expr::FieldAccess { target, field: _ } => {
                let _ = self.lower_expr(target);
                Operand::Local(self.fresh_local())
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
            Expr::Block(block) => self
                .lower_block(block)
                .unwrap_or(Operand::ConstInt(0)),
        }
    }
}

fn lower_fn_to_mir(
    func: &FnDecl,
    enum_discriminants: &BTreeMap<(String, String), i128>,
) -> MirFunction {
    let mut builder = MirBuilder::new(func, enum_discriminants);
    let tail_op = builder.lower_block(&func.body);
    builder.finish(tail_op)
}

// ============================================================================
// Part 1B: Nested Compile-Time Constant Folding & Witness Verification
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConstVal {
    Int(i128),
    Bool(bool),
}

struct ConstFoldChecker<'a> {
    func_name: &'a str,
    diagnostics: &'a mut Vec<MirDiagnostic>,
    emitted_keys: BTreeSet<(String, String)>,
}

impl<'a> ConstFoldChecker<'a> {
    fn new(func_name: &'a str, diagnostics: &'a mut Vec<MirDiagnostic>) -> Self {
        Self {
            func_name,
            diagnostics,
            emitted_keys: BTreeSet::new(),
        }
    }

    fn emit_div_zero(&mut self, witness: String) {
        let key = (ERR_MIR_CONST_DIV_ZERO.to_string(), witness.clone());
        if !self.emitted_keys.insert(key) {
            return;
        }
        self.diagnostics.push(MirDiagnostic {
            code: ERR_MIR_CONST_DIV_ZERO.to_string(),
            function: self.func_name.to_string(),
            message: format!(
                "{ERR_MIR_CONST_DIV_ZERO}: compile-time division by zero ({witness}) in function `{}`",
                self.func_name
            ),
            witness: Some(witness),
            fix_hint: "Ensure the divisor is proven non-zero before dividing.".to_string(),
        });
    }

    fn emit_overflow(&mut self, op_desc: &str, witness: String) {
        let key = (ERR_MIR_CONST_OVERFLOW.to_string(), witness.clone());
        if !self.emitted_keys.insert(key) {
            return;
        }
        self.diagnostics.push(MirDiagnostic {
            code: ERR_MIR_CONST_OVERFLOW.to_string(),
            function: self.func_name.to_string(),
            message: format!(
                "{ERR_MIR_CONST_OVERFLOW}: compile-time {op_desc} overflow ({witness}) in function `{}`",
                self.func_name
            ),
            witness: Some(witness),
            fix_hint: "Keep compile-time arithmetic operands and results within signed bounds."
                .to_string(),
        });
    }

    fn check_block(
        &mut self,
        block: &Block,
        env: &mut BTreeMap<String, ConstVal>,
    ) -> Option<ConstVal> {
        let outer_keys: BTreeSet<String> = env.keys().cloned().collect();
        let saved_outer = env.clone();
        let mut inner_declared: BTreeSet<String> = BTreeSet::new();

        for stmt in &block.stmts {
            self.check_stmt(stmt, env, &mut inner_declared);
        }
        let tail_val = block
            .tail
            .as_deref()
            .and_then(|tail| self.eval_expr(tail, env));

        // Remove inner-only bindings and restore any outer bindings that were shadowed.
        let current_keys: Vec<String> = env.keys().cloned().collect();
        for key in current_keys {
            if !outer_keys.contains(&key) {
                env.remove(&key);
            }
        }
        for key in inner_declared {
            if let Some(orig) = saved_outer.get(&key).copied() {
                env.insert(key, orig);
            } else {
                env.remove(&key);
            }
        }

        tail_val
    }

    fn check_stmt(
        &mut self,
        stmt: &Stmt,
        env: &mut BTreeMap<String, ConstVal>,
        inner_declared: &mut BTreeSet<String>,
    ) {
        match stmt {
            Stmt::Let {
                name,
                ty: _,
                value,
                span: _,
            }
            | Stmt::Var {
                name,
                ty: _,
                value,
                span: _,
            } => {
                let val = self.eval_expr(value, env);
                inner_declared.insert(name.clone());
                match val {
                    Some(v) => {
                        env.insert(name.clone(), v);
                    }
                    None => {
                        env.remove(name);
                    }
                }
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                let val = self.eval_expr(value, env);
                match val {
                    Some(v) => {
                        env.insert(name.clone(), v);
                    }
                    None => {
                        env.remove(name);
                    }
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span: _,
            } => {
                let _ = self.eval_expr(start, env);
                let _ = self.eval_expr(end, env);

                // Invalidate any variable mutated inside the loop body before checking it
                // so loop-carried `var` accumulators are never treated as loop-invariant constants.
                let mut mutated = BTreeSet::new();
                collect_assigned_vars_block(body, &mut mutated);
                for name in &mutated {
                    env.remove(name);
                }

                let mut body_env = env.clone();
                body_env.remove(var);
                let _ = self.check_block(body, &mut body_env);

                for name in &mutated {
                    env.remove(name);
                }
            }
            Stmt::Return { value, span: _ } => {
                let _ = self.eval_expr(value, env);
            }
            Stmt::Expr { expr, span: _ } => {
                let _ = self.eval_expr(expr, env);
            }
        }
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        env: &mut BTreeMap<String, ConstVal>,
    ) -> Option<ConstVal> {
        match expr {
            Expr::IntLit(v) => Some(ConstVal::Int(*v)),
            Expr::DecimalLit { mantissa, .. } => Some(ConstVal::Int(*mantissa)),
            Expr::DurationLit { millis, .. } => Some(ConstVal::Int(*millis)),
            Expr::BoolLit(b) => Some(ConstVal::Bool(*b)),
            Expr::StrLit(_) | Expr::EnumVariant { .. } => None,
            Expr::Var(name) => env.get(name).copied(),
            Expr::UnaryNeg(inner) => {
                let val = self.eval_expr(inner, env)?;
                let ConstVal::Int(v) = val else {
                    return None;
                };
                match v.checked_neg() {
                    Some(neg) if i64::try_from(neg).is_ok() => Some(ConstVal::Int(neg)),
                    _ => {
                        self.emit_overflow("negation", format!("-({v})"));
                        None
                    }
                }
            }
            Expr::UnaryNot(inner) => {
                let val = self.eval_expr(inner, env)?;
                let ConstVal::Bool(b) = val else {
                    return None;
                };
                Some(ConstVal::Bool(!b))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let lhs_val = self.eval_expr(lhs, env);
                let rhs_val = self.eval_expr(rhs, env);
                match (lhs_val, rhs_val) {
                    (Some(ConstVal::Int(a)), Some(ConstVal::Int(b))) => {
                        self.eval_int_binop(*op, a, b)
                    }
                    (None, Some(ConstVal::Int(0)))
                        if matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod) =>
                    {
                        let sym = match op {
                            BinOp::CheckedDiv => "/",
                            BinOp::CheckedMod => "%",
                            _ => unreachable!(),
                        };
                        self.emit_div_zero(format!("{} {sym} 0", expr_to_rust_str(lhs)));
                        None
                    }
                    (Some(ConstVal::Bool(a)), Some(ConstVal::Bool(b))) => match op {
                        BinOp::Eq => Some(ConstVal::Bool(a == b)),
                        BinOp::Ne => Some(ConstVal::Bool(a != b)),
                        BinOp::And => Some(ConstVal::Bool(a && b)),
                        BinOp::Or => Some(ConstVal::Bool(a || b)),
                        BinOp::Add
                        | BinOp::Sub
                        | BinOp::Mul
                        | BinOp::CheckedAdd
                        | BinOp::CheckedSub
                        | BinOp::CheckedMul
                        | BinOp::CheckedDiv
                        | BinOp::CheckedMod
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge => None,
                    },
                    (Some(ConstVal::Bool(false)), None) if *op == BinOp::And => {
                        Some(ConstVal::Bool(false))
                    }
                    (Some(ConstVal::Bool(true)), None) if *op == BinOp::Or => {
                        Some(ConstVal::Bool(true))
                    }
                    _ => None,
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_val = self.eval_expr(cond, env);

                // Always inspect BOTH branches for nested constant overflow / div-by-zero.
                let mut then_env = env.clone();
                let then_val = self.eval_expr(then_expr, &mut then_env);

                let mut else_env = env.clone();
                let else_val = self.eval_expr(else_expr, &mut else_env);

                // Reconcile outer bindings: retain only bindings whose constant value agrees
                // across both branches.
                let outer_keys: Vec<String> = env.keys().cloned().collect();
                for key in outer_keys {
                    match (then_env.get(&key).copied(), else_env.get(&key).copied()) {
                        (Some(a), Some(b)) if a == b => {
                            env.insert(key, a);
                        }
                        _ => {
                            env.remove(&key);
                        }
                    }
                }

                match cond_val {
                    Some(ConstVal::Bool(true)) => then_val,
                    Some(ConstVal::Bool(false)) => else_val,
                    _ => match (then_val, else_val) {
                        (Some(a), Some(b)) if a == b => Some(a),
                        _ => None,
                    },
                }
            }
            Expr::Call { name, args } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for arg in args {
                    eval_args.push(self.eval_expr(arg, env));
                }

                if (name == "div" || name == "checked_div") && eval_args.len() == 2 {
                    if eval_args[1] == Some(ConstVal::Int(0)) {
                        let witness = match eval_args[0] {
                            Some(ConstVal::Int(a)) => format!("{a} / 0"),
                            _ => format!("{} / 0", expr_to_rust_str(&args[0])),
                        };
                        self.emit_div_zero(witness);
                        return None;
                    }
                    if let (Some(ConstVal::Int(a)), Some(ConstVal::Int(b))) =
                        (eval_args[0], eval_args[1])
                    {
                        let i128_res = a.checked_div(b);
                        let i64_res = i64::try_from(a)
                            .ok()
                            .zip(i64::try_from(b).ok())
                            .and_then(|(x, y)| x.checked_div(y));
                        match (i128_res, i64_res) {
                            (Some(res), Some(_)) => return Some(ConstVal::Int(res)),
                            _ => {
                                self.emit_overflow("division", format!("{a} / {b}"));
                                return None;
                            }
                        }
                    }
                }
                None
            }
            Expr::Perform { args, .. } => {
                for arg in args {
                    let _ = self.eval_expr(arg, env);
                }
                None
            }
            Expr::RecordLit { fields, .. } => {
                for (_, field_expr) in fields {
                    let _ = self.eval_expr(field_expr, env);
                }
                None
            }
            Expr::FieldAccess { target, .. } => {
                let _ = self.eval_expr(target, env);
                None
            }
            Expr::Match { scrutinee, arms } => {
                let _ = self.eval_expr(scrutinee, env);
                if arms.is_empty() {
                    return None;
                }
                let mut arm_envs = Vec::with_capacity(arms.len());
                let mut arm_vals = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut arm_env = env.clone();
                    let arm_val = self.eval_expr(&arm.body, &mut arm_env);
                    arm_envs.push(arm_env);
                    arm_vals.push(arm_val);
                }

                // Reconcile outer bindings across all match arms.
                let outer_keys: Vec<String> = env.keys().cloned().collect();
                for key in outer_keys {
                    let first = arm_envs[0].get(&key).copied();
                    let all_agree = first.is_some()
                        && arm_envs.iter().all(|a_env| a_env.get(&key).copied() == first);
                    if let (true, Some(val)) = (all_agree, first) {
                        env.insert(key, val);
                    } else {
                        env.remove(&key);
                    }
                }

                let first_val = arm_vals[0];
                if first_val.is_some() && arm_vals.iter().all(|v| *v == first_val) {
                    first_val
                } else {
                    None
                }
            }
            Expr::Block(block) => self.check_block(block, env),
        }
    }

    fn eval_int_binop(&mut self, op: BinOp, a: i128, b: i128) -> Option<ConstVal> {
        match op {
            BinOp::Add | BinOp::CheckedAdd => {
                let i128_res = a.checked_add(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_add(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("addition", format!("{a} + {b}"));
                        None
                    }
                }
            }
            BinOp::Sub | BinOp::CheckedSub => {
                let i128_res = a.checked_sub(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_sub(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("subtraction", format!("{a} - {b}"));
                        None
                    }
                }
            }
            BinOp::Mul | BinOp::CheckedMul => {
                let i128_res = a.checked_mul(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_mul(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("multiplication", format!("{a} * {b}"));
                        None
                    }
                }
            }
            BinOp::CheckedDiv => {
                if b == 0 {
                    self.emit_div_zero(format!("{a} / 0"));
                    return None;
                }
                let i128_res = a.checked_div(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_div(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("division", format!("{a} / {b}"));
                        None
                    }
                }
            }
            BinOp::CheckedMod => {
                if b == 0 {
                    self.emit_div_zero(format!("{a} % 0"));
                    return None;
                }
                let i128_res = a.checked_rem(b);
                let i64_res = i64::try_from(a)
                    .ok()
                    .zip(i64::try_from(b).ok())
                    .and_then(|(x, y)| x.checked_rem(y));
                match (i128_res, i64_res) {
                    (Some(res), Some(_)) => Some(ConstVal::Int(res)),
                    _ => {
                        self.emit_overflow("remainder", format!("{a} % {b}"));
                        None
                    }
                }
            }
            BinOp::Eq => Some(ConstVal::Bool(a == b)),
            BinOp::Ne => Some(ConstVal::Bool(a != b)),
            BinOp::Lt => Some(ConstVal::Bool(a < b)),
            BinOp::Le => Some(ConstVal::Bool(a <= b)),
            BinOp::Gt => Some(ConstVal::Bool(a > b)),
            BinOp::Ge => Some(ConstVal::Bool(a >= b)),
            BinOp::And | BinOp::Or => None,
        }
    }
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
        Stmt::Expr { expr, .. } => {
            collect_assigned_vars_expr(expr, out);
        }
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
            for (_, field_expr) in fields {
                collect_assigned_vars_expr(field_expr, out);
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

fn check_nested_const_folding_fn(func: &FnDecl, diagnostics: &mut Vec<MirDiagnostic>) {
    let mut checker = ConstFoldChecker::new(&func.name, diagnostics);
    let mut env = BTreeMap::new();
    let _ = checker.check_block(&func.body, &mut env);
}

// ============================================================================
// Part 2: AST -> CFG Ownership Graph Lowering
// ============================================================================

struct CfgBuilder {
    nodes: Vec<CfgNode>,
    current: usize,
    terminated: bool,
}

impl CfgBuilder {
    fn new(func: &FnDecl) -> Self {
        let mut entry_ops = Vec::with_capacity(func.params.len() * 2);
        for param in &func.params {
            entry_ops.push(CfgOp::Declare(param.name.clone()));
            entry_ops.push(CfgOp::Init(param.name.clone()));
        }
        let entry = CfgNode {
            id: 0,
            ops: entry_ops,
            succs: Vec::new(),
            is_loop_header: false,
        };
        Self {
            nodes: vec![entry],
            current: 0,
            terminated: false,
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
        if !self.nodes[from].succs.contains(&to) {
            self.nodes[from].succs.push(to);
        }
    }

    fn lower_block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.lower_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.lower_expr(tail);
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                ty: _,
                value,
                span: _,
            } => {
                self.lower_expr(value);
                self.push_op(CfgOp::Declare(name.clone()));
                self.push_op(CfgOp::Init(name.clone()));
            }
            Stmt::Var {
                name,
                ty: _,
                value,
                span: _,
            } => {
                self.lower_expr(value);
                self.push_op(CfgOp::Declare(name.clone()));
                self.push_op(CfgOp::Init(name.clone()));
            }
            Stmt::Assign {
                name,
                value,
                span: _,
            } => {
                self.lower_expr(value);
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
                self.lower_block(body);
                if !self.terminated {
                    self.push_op(CfgOp::Init(var.clone()));
                    let body_exit = self.current;
                    self.connect(body_exit, header);
                }

                self.current = exit;
                self.terminated = !pre_live;
            }
            Stmt::Return { value, span: _ } => {
                self.lower_expr(value);
                self.terminated = true;
            }
            Stmt::Expr { expr, span: _ } => {
                self.lower_expr(expr);
            }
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
                self.push_op(CfgOp::Read(name.clone()));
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

                self.current = then_node;
                self.terminated = false;
                self.lower_expr(then_expr);
                let then_falls = !self.terminated;
                if then_falls {
                    let then_exit = self.current;
                    self.connect(then_exit, merge_node);
                }

                self.current = else_node;
                self.terminated = false;
                self.lower_expr(else_expr);
                let else_falls = !self.terminated;
                if else_falls {
                    let else_exit = self.current;
                    self.connect(else_exit, merge_node);
                }

                self.current = merge_node;
                self.terminated = !(then_falls || else_falls);
            }
            Expr::Call { name: _, args } => {
                for arg in args {
                    self.lower_expr(arg);
                }
            }
            Expr::Perform {
                effect_name: _,
                op: _,
                args,
            } => {
                for arg in args {
                    self.lower_expr(arg);
                }
            }
            Expr::RecordLit {
                type_name: _,
                fields,
            } => {
                for (_, field_expr) in fields {
                    self.lower_expr(field_expr);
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

                for arm in arms {
                    let arm_node = self.alloc_node(false);
                    if dispatch_live {
                        self.connect(dispatch_node, arm_node);
                    }
                    self.current = arm_node;
                    self.terminated = false;
                    self.lower_expr(&arm.body);
                    if !self.terminated {
                        let arm_exit = self.current;
                        self.connect(arm_exit, merge_node);
                        any_falls = true;
                    }
                }

                self.current = merge_node;
                self.terminated = !any_falls;
            }
            Expr::Block(block) => {
                self.lower_block(block);
            }
        }
    }
}

fn lower_fn_to_cfg(func: &FnDecl) -> Vec<CfgNode> {
    let mut builder = CfgBuilder::new(func);
    builder.lower_block(&func.body);
    builder.nodes
}

// ============================================================================
// Part 3: Exhaustive AST Match Collection & Maranget Decision Tree Compilation
// ============================================================================

fn collect_and_compile_matches_block(
    block: &Block,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    let saved = var_types.clone();
    for stmt in &block.stmts {
        collect_and_compile_matches_stmt(
            stmt,
            func_name,
            ctors,
            var_types,
            reports,
            warnings,
            diagnostics,
        );
    }
    if let Some(tail) = &block.tail {
        collect_and_compile_matches_expr(
            tail,
            func_name,
            ctors,
            var_types,
            reports,
            warnings,
            diagnostics,
        );
    }
    *var_types = saved;
}

fn collect_and_compile_matches_stmt(
    stmt: &Stmt,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    match stmt {
        Stmt::Let {
            name,
            ty,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            if let Some(explicit_ty) = ty {
                var_types.insert(name.clone(), explicit_ty.clone());
            } else if let Some(inferred) = infer_simple_expr_type(value, var_types) {
                var_types.insert(name.clone(), inferred);
            }
        }
        Stmt::Var {
            name,
            ty,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            if let Some(explicit_ty) = ty {
                var_types.insert(name.clone(), explicit_ty.clone());
            } else if let Some(inferred) = infer_simple_expr_type(value, var_types) {
                var_types.insert(name.clone(), inferred);
            }
        }
        Stmt::Assign {
            name: _,
            value,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Stmt::For {
            var,
            start,
            end,
            body,
            span: _,
        } => {
            collect_and_compile_matches_expr(
                start,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            collect_and_compile_matches_expr(
                end,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            let prev = var_types.insert(var.clone(), Type::Int);
            collect_and_compile_matches_block(
                body,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            match prev {
                Some(ty) => {
                    var_types.insert(var.clone(), ty);
                }
                None => {
                    var_types.remove(var);
                }
            }
        }
        Stmt::Return { value, span: _ } => {
            collect_and_compile_matches_expr(
                value,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Stmt::Expr { expr, span: _ } => {
            collect_and_compile_matches_expr(
                expr,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
    }
}

fn collect_and_compile_matches_expr(
    expr: &Expr,
    func_name: &str,
    ctors: &TypeConstructors,
    var_types: &mut BTreeMap<String, Type>,
    reports: &mut Vec<PatternCompileReport>,
    warnings: &mut Vec<String>,
    diagnostics: &mut Vec<MirDiagnostic>,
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
            collect_and_compile_matches_expr(
                inner,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::BinOp { op: _, lhs, rhs } => {
            collect_and_compile_matches_expr(
                lhs,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            collect_and_compile_matches_expr(
                rhs,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_and_compile_matches_expr(
                cond,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
            let mut then_types = var_types.clone();
            collect_and_compile_matches_expr(
                then_expr,
                func_name,
                ctors,
                &mut then_types,
                reports,
                warnings,
                diagnostics,
            );
            let mut else_types = var_types.clone();
            collect_and_compile_matches_expr(
                else_expr,
                func_name,
                ctors,
                &mut else_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::Call { name: _, args } => {
            for arg in args {
                collect_and_compile_matches_expr(
                    arg,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::Perform {
            effect_name: _,
            op: _,
            args,
        } => {
            for arg in args {
                collect_and_compile_matches_expr(
                    arg,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::RecordLit {
            type_name: _,
            fields,
        } => {
            for (_, field_expr) in fields {
                collect_and_compile_matches_expr(
                    field_expr,
                    func_name,
                    ctors,
                    var_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::FieldAccess { target, field: _ } => {
            collect_and_compile_matches_expr(
                target,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
        Expr::Match { scrutinee, arms } => {
            collect_and_compile_matches_expr(
                scrutinee,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );

            let scrutinee_str = expr_to_rust_str(scrutinee);
            let root_ty = arms
                .first()
                .map(|arm| arm.enum_name.clone())
                .or_else(|| {
                    infer_simple_expr_type(scrutinee, var_types).map(|t| t.as_str().to_string())
                })
                .unwrap_or_default();

            let pat_arms: Vec<PatMatchArm> = arms
                .iter()
                .map(|arm| PatMatchArm {
                    pat: Pat::Ctor {
                        ty: arm.enum_name.clone(),
                        name: arm.variant.clone(),
                        subpats: Vec::new(),
                    },
                    guard: None,
                    body_rust: expr_to_rust_str(&arm.body),
                })
                .collect();

            let report = compile_match_arms(&scrutinee_str, &root_ty, &pat_arms, ctors);
            if !report.exhaustive {
                let witness_list = report.missing_witnesses.join(", ");
                let witness = if report.missing_witnesses.is_empty() {
                    None
                } else {
                    Some(witness_list.clone())
                };
                diagnostics.push(MirDiagnostic {
                    code: ERR_PAT_NON_EXHAUSTIVE.to_string(),
                    function: func_name.to_string(),
                    message: format!(
                        "non-exhaustive match on `{scrutinee_str}` of type `{root_ty}` in function `{func_name}`; missing pattern(s): {witness_list}"
                    ),
                    witness,
                    fix_hint: format!(
                        "Add match arm(s) covering the missing pattern(s): {witness_list}."
                    ),
                });
            }
            for &arm_idx in &report.unreachable_arms {
                let arm_label = arms
                    .get(arm_idx)
                    .map(|a| format!("{}.{}", a.enum_name, a.variant))
                    .unwrap_or_else(|| format!("arm #{arm_idx}"));
                warnings.push(format!(
                    "{WARN_PAT_REDUNDANT}: redundant/unreachable match arm #{arm_idx} (`{arm_label}`) on `{scrutinee_str}` in function `{func_name}`"
                ));
            }
            reports.push(report);

            for arm in arms {
                let mut arm_types = var_types.clone();
                collect_and_compile_matches_expr(
                    &arm.body,
                    func_name,
                    ctors,
                    &mut arm_types,
                    reports,
                    warnings,
                    diagnostics,
                );
            }
        }
        Expr::Block(block) => {
            collect_and_compile_matches_block(
                block,
                func_name,
                ctors,
                var_types,
                reports,
                warnings,
                diagnostics,
            );
        }
    }
}

fn infer_simple_expr_type(expr: &Expr, var_types: &BTreeMap<String, Type>) -> Option<Type> {
    match expr {
        Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => Some(Type::Int),
        Expr::BoolLit(_) => Some(Type::Bool),
        Expr::StrLit(_) => Some(Type::Named("String".to_string())),
        Expr::Var(name) => var_types.get(name).cloned(),
        Expr::UnaryNeg(_) => Some(Type::Int),
        Expr::UnaryNot(_) => Some(Type::Bool),
        Expr::BinOp { op, .. } => match op {
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::CheckedAdd
            | BinOp::CheckedSub
            | BinOp::CheckedMul
            | BinOp::CheckedDiv
            | BinOp::CheckedMod => Some(Type::Int),
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or => Some(Type::Bool),
        },
        Expr::If {
            then_expr,
            else_expr,
            ..
        } => infer_simple_expr_type(then_expr, var_types)
            .or_else(|| infer_simple_expr_type(else_expr, var_types)),
        Expr::Call { .. } | Expr::Perform { .. } | Expr::FieldAccess { .. } => None,
        Expr::RecordLit { type_name, .. } => Some(Type::Named(type_name.clone())),
        Expr::EnumVariant { enum_name, .. } => Some(Type::Named(enum_name.clone())),
        Expr::Match { arms, .. } => arms
            .iter()
            .find_map(|arm| infer_simple_expr_type(&arm.body, var_types)),
        Expr::Block(block) => block
            .tail
            .as_deref()
            .and_then(|tail| infer_simple_expr_type(tail, var_types)),
    }
}

fn expr_to_rust_str(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit {
            raw: _,
            mantissa,
            scale: _,
        } => mantissa.to_string(),
        Expr::DurationLit { raw: _, millis } => millis.to_string(),
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", expr_to_rust_str(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", expr_to_rust_str(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::Add | BinOp::CheckedAdd => "+",
                BinOp::Sub | BinOp::CheckedSub => "-",
                BinOp::Mul | BinOp::CheckedMul => "*",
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
            format!("({} {sym} {})", expr_to_rust_str(lhs), expr_to_rust_str(rhs))
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => format!(
            "if {} {{ {} }} else {{ {} }}",
            expr_to_rust_str(cond),
            expr_to_rust_str(then_expr),
            expr_to_rust_str(else_expr)
        ),
        Expr::Call { name, args } => {
            let rendered: Vec<String> = args.iter().map(expr_to_rust_str).collect();
            format!("{name}({})", rendered.join(", "))
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let rendered: Vec<String> = args.iter().map(expr_to_rust_str).collect();
            format!("{effect_name}::{op}({})", rendered.join(", "))
        }
        Expr::RecordLit { type_name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", expr_to_rust_str(v)))
                .collect();
            format!("{type_name} {{ {} }}", rendered.join(", "))
        }
        Expr::FieldAccess { target, field } => {
            format!("{}.{field}", expr_to_rust_str(target))
        }
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}::{variant}"),
        Expr::Match { scrutinee, arms } => {
            let rendered_arms: Vec<String> = arms
                .iter()
                .map(|a| {
                    format!(
                        "{}::{} => {}",
                        a.enum_name,
                        a.variant,
                        expr_to_rust_str(&a.body)
                    )
                })
                .collect();
            format!(
                "match {} {{ {} }}",
                expr_to_rust_str(scrutinee),
                rendered_arms.join(", ")
            )
        }
        Expr::Block(block) => {
            if let Some(tail) = &block.tail {
                format!("{{ {} }}", expr_to_rust_str(tail))
            } else {
                "{ () }".to_string()
            }
        }
    }
}

// ============================================================================
// Part 4: P-1 Stage 4 MIR/M0-ANF Bounded-Loop, Stack-Bound & Zero-Alloc Lowering
// ============================================================================

/// Hard M0-ANF static stack frame upper bound for Zone A (16 KiB).
pub const P1_MIR_MAX_STACK_BYTES: usize = 16_384;

/// Stage 4 MIR/M0-ANF lowering summary for P-1 source covering basic-block CFG
/// construction, bounded loop control flow (`for`/`break`/`continue`/`within`),
/// static stack-frame upper bound (`<= 16_384` bytes), and Zone A zero-heap
/// allocation verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1MirLoweringArtifact {
    pub basic_block_count: usize,
    pub bounded_loop_count: usize,
    pub has_within_fuel_bound: bool,
    pub zero_alloc_zone_a_ok: bool,
    pub estimated_stack_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokKind {
    Ident(String),
    IntLit(usize),
    DoubleColon,
    FatArrow,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LAngle,
    RAngle,
    Semi,
    Comma,
    Colon,
    Dot,
    Bang,
}

fn tokenize_p1_source(source: &str) -> Vec<P1TokKind> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Skip `//` line comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip `/* ... */` block comments safely
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip string literals with escape sequences
        if b == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Skip char literals with escape sequences
        if b == b'\'' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'\'' || bytes[i] == b'\n' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Identifiers and keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(P1TokKind::Ident(source[start..i].to_string()));
            continue;
        }
        // Integer / duration literals (e.g. `1024`, `16_384`, `200ms`)
        if b.is_ascii_digit() {
            let mut val: usize = 0;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i].is_ascii_digit() {
                    val = val
                        .saturating_mul(10)
                        .saturating_add(usize::from(bytes[i] - b'0'));
                }
                i += 1;
            }
            // Consume optional duration/unit suffix (e.g. `ms`, `s`, `us`, `ns`)
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            tokens.push(P1TokKind::IntLit(val));
            continue;
        }
        // Two-byte punctuators
        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            tokens.push(P1TokKind::DoubleColon);
            i += 2;
            continue;
        }
        if b == b'=' && i + 1 < len && bytes[i + 1] == b'>' {
            tokens.push(P1TokKind::FatArrow);
            i += 2;
            continue;
        }
        // Single-byte punctuators
        match b {
            b'{' => tokens.push(P1TokKind::LBrace),
            b'}' => tokens.push(P1TokKind::RBrace),
            b'(' => tokens.push(P1TokKind::LParen),
            b')' => tokens.push(P1TokKind::RParen),
            b'[' => tokens.push(P1TokKind::LBracket),
            b']' => tokens.push(P1TokKind::RBracket),
            b'<' => tokens.push(P1TokKind::LAngle),
            b'>' => tokens.push(P1TokKind::RAngle),
            b';' => tokens.push(P1TokKind::Semi),
            b',' => tokens.push(P1TokKind::Comma),
            b':' => tokens.push(P1TokKind::Colon),
            b'.' => tokens.push(P1TokKind::Dot),
            b'!' => tokens.push(P1TokKind::Bang),
            _ => {}
        }
        i += 1;
    }

    tokens
}

fn p1_primitive_size(ty_name: &str) -> usize {
    match ty_name {
        "Unit" | "Never" => 0,
        "Bool" | "u8" | "i8" | "Byte" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" => 4,
        "Int" | "Float" | "Duration" | "u64" | "i64" | "f64" | "usize" | "isize" => 8,
        "i128" | "u128" | "Str" => 16,
        _ => 16,
    }
}

fn parse_p1_type_stack_bytes(
    tokens: &[P1TokKind],
    idx: usize,
    unit_sizes: &BTreeMap<String, usize>,
) -> usize {
    // Fixed-size stack array: `[ElemTy; N]`
    if matches!(tokens.get(idx), Some(P1TokKind::LBracket)) {
        if let (
            Some(P1TokKind::Ident(elem)),
            Some(P1TokKind::Semi),
            Some(P1TokKind::IntLit(count)),
            Some(P1TokKind::RBracket),
        ) = (
            tokens.get(idx + 1),
            tokens.get(idx + 2),
            tokens.get(idx + 3),
            tokens.get(idx + 4),
        ) {
            let elem_sz = unit_sizes
                .get(elem)
                .copied()
                .unwrap_or_else(|| p1_primitive_size(elem));
            return elem_sz.saturating_mul(*count);
        }
    }

    let Some(P1TokKind::Ident(ty_name)) = tokens.get(idx) else {
        return 16;
    };

    // Fixed-capacity core_m0 containers:
    // - `BoundedStr<N>` / `Buffer<N>` / `StackBuf<N>`
    // - `BoundedVec<T, N>` / `BoundedSet<T, N>` / `StackArray<T, N>`
    // - `BoundedMap<K, V, N>`
    if matches!(tokens.get(idx + 1), Some(P1TokKind::LAngle)) {
        match ty_name.as_str() {
            "BoundedStr" | "Buffer" | "StackBuf" => {
                if let (Some(P1TokKind::IntLit(cap)), Some(P1TokKind::RAngle)) =
                    (tokens.get(idx + 2), tokens.get(idx + 3))
                {
                    return cap.saturating_add(8);
                }
            }
            "BoundedVec" | "BoundedSet" | "StackArray" => {
                if let (
                    Some(P1TokKind::Ident(elem)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::IntLit(cap)),
                    Some(P1TokKind::RAngle),
                ) = (
                    tokens.get(idx + 2),
                    tokens.get(idx + 3),
                    tokens.get(idx + 4),
                    tokens.get(idx + 5),
                ) {
                    let elem_sz = unit_sizes
                        .get(elem)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(elem));
                    return elem_sz.saturating_mul(*cap).saturating_add(16);
                }
            }
            "BoundedMap" => {
                if let (
                    Some(P1TokKind::Ident(k_ty)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::Ident(v_ty)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::IntLit(cap)),
                    Some(P1TokKind::RAngle),
                ) = (
                    tokens.get(idx + 2),
                    tokens.get(idx + 3),
                    tokens.get(idx + 4),
                    tokens.get(idx + 5),
                    tokens.get(idx + 6),
                    tokens.get(idx + 7),
                ) {
                    let k_sz = unit_sizes
                        .get(k_ty)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(k_ty));
                    let v_sz = unit_sizes
                        .get(v_ty)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(v_ty));
                    return k_sz
                        .saturating_add(v_sz)
                        .saturating_mul(*cap)
                        .saturating_add(32);
                }
            }
            _ => {}
        }
    }

    unit_sizes
        .get(ty_name)
        .copied()
        .unwrap_or_else(|| p1_primitive_size(ty_name))
}

fn collect_p1_unit_sizes(tokens: &[P1TokKind]) -> BTreeMap<String, usize> {
    let mut unit_sizes = BTreeMap::new();
    let mut i = 0;
    while i < tokens.len() {
        if let Some(P1TokKind::Ident(kw)) = tokens.get(i) {
            if kw == "unit" {
                if let Some(P1TokKind::Ident(unit_name)) = tokens.get(i + 1) {
                    let (open_tok, close_tok) = match tokens.get(i + 2) {
                        Some(P1TokKind::LParen) => (P1TokKind::LParen, P1TokKind::RParen),
                        Some(P1TokKind::LBrace) => (P1TokKind::LBrace, P1TokKind::RBrace),
                        _ => {
                            i += 1;
                            continue;
                        }
                    };
                    let mut j = i + 3;
                    let mut depth = 1usize;
                    let mut total = 0usize;
                    while j < tokens.len() && depth > 0 {
                        if tokens[j] == open_tok {
                            depth += 1;
                        } else if tokens[j] == close_tok {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        } else if depth == 1 && tokens[j] == P1TokKind::Colon {
                            let field_sz = parse_p1_type_stack_bytes(tokens, j + 1, &unit_sizes);
                            total = total.saturating_add(field_sz.max(8));
                        }
                        j += 1;
                    }
                    unit_sizes.insert(unit_name.clone(), total.max(8));
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    unit_sizes
}

fn find_matching_p1_brace(tokens: &[P1TokKind], open_idx: usize) -> Option<usize> {
    if tokens.get(open_idx) != Some(&P1TokKind::LBrace) {
        return None;
    }
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        match tok {
            P1TokKind::LBrace => depth += 1,
            P1TokKind::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn check_p1_zone_a_zero_alloc(tokens: &[P1TokKind], errors: &mut Vec<String>) -> bool {
    let mut ok = true;
    for idx in 0..tokens.len() {
        match tokens.get(idx) {
            Some(P1TokKind::Ident(base)) => {
                // 1. Qualified heap constructors or allocator paths (`Box::new`, `Vec::new`, `std::alloc`, etc.)
                if matches!(
                    tokens.get(idx + 1),
                    Some(P1TokKind::DoubleColon | P1TokKind::Dot)
                ) {
                    if let Some(P1TokKind::Ident(member)) = tokens.get(idx + 2) {
                        let is_heap_ctor = matches!(
                            base.as_str(),
                            "Box"
                                | "Vec"
                                | "String"
                                | "Rc"
                                | "Arc"
                                | "HashMap"
                                | "HashSet"
                                | "BTreeMap"
                                | "BTreeSet"
                                | "LinkedList"
                                | "VecDeque"
                                | "Heap"
                        ) && matches!(
                            member.as_str(),
                            "new" | "with_capacity" | "from" | "from_iter" | "alloc" | "allocate"
                        );
                        let is_alloc_path = base == "alloc"
                            || (base == "std" && member == "alloc")
                            || (base == "core" && member == "alloc");
                        if is_heap_ctor || is_alloc_path {
                            ok = false;
                            errors.push(format!(
                                "E-MIR-ZONE-A-HEAP-ALLOC: dynamic heap allocation primitive `{base}::{member}` is forbidden in Zone A (M0-ANF)"
                            ));
                        }
                    }
                }
                // 2. Dynamic heap generic container types (`Box<T>`, `Vec<T>`, `HashMap<K, V>`, etc.)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::LAngle))
                    && matches!(
                        base.as_str(),
                        "Box"
                            | "Vec"
                            | "Rc"
                            | "Arc"
                            | "HashMap"
                            | "HashSet"
                            | "BTreeMap"
                            | "BTreeSet"
                            | "LinkedList"
                            | "VecDeque"
                    )
                {
                    ok = false;
                    errors.push(format!(
                        "E-MIR-ZONE-A-HEAP-ALLOC: dynamic heap container type `{base}<...>` is forbidden in Zone A (M0-ANF); use fixed-capacity `Bounded*` types"
                    ));
                }
                // 3. Heap-allocating macros (`vec!`, `format!`)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::Bang))
                    && matches!(base.as_str(), "vec" | "format")
                {
                    ok = false;
                    errors.push(format!(
                        "E-MIR-ZONE-A-HEAP-ALLOC: heap-allocating macro `{base}!` is forbidden in Zone A (M0-ANF)"
                    ));
                }
                // 4. Direct raw allocator calls (`malloc(...)`, `calloc(...)`, `realloc(...)`, `alloc(...)`, `heap_alloc(...)`)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::LParen))
                    && matches!(
                        base.as_str(),
                        "malloc"
                            | "calloc"
                            | "realloc"
                            | "alloc"
                            | "alloc_zeroed"
                            | "heap_alloc"
                            | "box_new"
                    )
                {
                    ok = false;
                    errors.push(format!(
                        "E-MIR-ZONE-A-HEAP-ALLOC: raw dynamic heap allocator call `{base}(...)` is forbidden in Zone A (M0-ANF)"
                    ));
                }
            }
            Some(P1TokKind::Dot) => {
                // 5. Heap-allocating conversion methods (`.to_owned()`, `.to_vec()`, `.into_boxed_slice()`)
                if let (Some(P1TokKind::Ident(method)), Some(P1TokKind::LParen)) =
                    (tokens.get(idx + 1), tokens.get(idx + 2))
                {
                    if matches!(method.as_str(), "to_owned" | "to_vec" | "into_boxed_slice") {
                        ok = false;
                        errors.push(format!(
                            "E-MIR-ZONE-A-HEAP-ALLOC: heap-allocating method `.{method}()` is forbidden in Zone A (M0-ANF)"
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    ok
}

struct P1BodySummary {
    basic_block_count: usize,
    bounded_loop_count: usize,
    has_within_fuel_bound: bool,
    frame_bytes: usize,
    callees: BTreeSet<String>,
}

fn analyze_p1_body(
    body_tokens: &[P1TokKind],
    unit_sizes: &BTreeMap<String, usize>,
    errors: &mut Vec<String>,
) -> P1BodySummary {
    let mut basic_block_count: usize = 1; // Entry basic block
    let mut bounded_loop_count: usize = 0;
    let mut has_within_fuel_bound = false;
    let mut frame_bytes: usize = 32; // Base M0-ANF prologue/epilogue frame
    let mut callees = BTreeSet::new();

    let mut brace_depth: usize = 0;
    let mut loop_brace_depths: Vec<usize> = Vec::new();
    let mut pending_for_loop = false;

    for (idx, tok) in body_tokens.iter().enumerate() {
        match tok {
            P1TokKind::LBrace => {
                brace_depth += 1;
                if pending_for_loop {
                    loop_brace_depths.push(brace_depth);
                    pending_for_loop = false;
                }
            }
            P1TokKind::RBrace => {
                if loop_brace_depths.last().copied() == Some(brace_depth) {
                    loop_brace_depths.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            P1TokKind::FatArrow => {
                // Each `match` arm introduces a dedicated target basic block and ANF slot.
                basic_block_count += 1;
                frame_bytes = frame_bytes.saturating_add(8);
            }
            P1TokKind::Ident(kw) => match kw.as_str() {
                "while" | "loop" => {
                    errors.push(format!(
                        "E-MIR-P1-UNBOUNDED-LOOP: unbounded loop construct `{kw}` is forbidden in P-1 M0-ANF; use bounded `for ... within <bound>`"
                    ));
                }
                "for" => {
                    bounded_loop_count += 1;
                    // Bounded `for` lowers into header, body, and exit basic blocks.
                    basic_block_count += 3;
                    // Loop induction variable + bound + fuel counter register frame.
                    frame_bytes = frame_bytes.saturating_add(32);
                    pending_for_loop = true;
                }
                "within" => {
                    has_within_fuel_bound = true;
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::IntLit(0))) {
                        errors.push(
                            "E-MIR-P1-ZERO-FUEL: `within` fuel bound must be strictly greater than zero"
                                .to_string(),
                        );
                    }
                }
                "break" | "continue" => {
                    if loop_brace_depths.is_empty() {
                        errors.push(format!(
                            "E-MIR-P1-LOOP-CTRL: `{kw}` is only valid inside a bounded `for` loop"
                        ));
                    } else {
                        basic_block_count += 1;
                    }
                }
                "when" => {
                    // `when` lowers into then_bb + merge_bb.
                    basic_block_count += 2;
                    frame_bytes = frame_bytes.saturating_add(8);
                }
                "else" => {
                    let is_else_when = matches!(
                        body_tokens.get(idx + 1),
                        Some(P1TokKind::Ident(next_kw)) if next_kw == "when"
                    );
                    if !is_else_when {
                        basic_block_count += 1;
                    }
                }
                "check" => {
                    // `check cond else { Never }` lowers into pass_bb + diverge_bb.
                    basic_block_count += 2;
                    frame_bytes = frame_bytes.saturating_add(8);
                }
                "bind" => {
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::Ident(_)))
                        && matches!(body_tokens.get(idx + 2), Some(P1TokKind::Colon))
                    {
                        let ty_bytes =
                            parse_p1_type_stack_bytes(body_tokens, idx + 3, unit_sizes);
                        frame_bytes = frame_bytes.saturating_add(ty_bytes);
                    } else {
                        frame_bytes = frame_bytes.saturating_add(16);
                    }
                }
                other => {
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::LParen)) {
                        callees.insert(other.to_string());
                    }
                }
            },
            _ => {}
        }
    }

    P1BodySummary {
        basic_block_count,
        bounded_loop_count,
        has_within_fuel_bound,
        frame_bytes,
        callees,
    }
}

fn compute_p1_call_graph_stack_depth(
    name: &str,
    frames: &BTreeMap<String, (usize, BTreeSet<String>)>,
    color: &mut BTreeMap<String, u8>,
    memo: &mut BTreeMap<String, usize>,
    stack_path: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> usize {
    if let Some(&cached) = memo.get(name) {
        return cached;
    }
    if color.get(name).copied() == Some(1) {
        errors.push(format!(
            "E-MEM-STACK-CYCLE: recursion cycle detected in P-1 M0-ANF call graph: {} -> {name}",
            stack_path.join(" -> ")
        ));
        return 0;
    }

    color.insert(name.to_string(), 1);
    stack_path.push(name.to_string());

    let (self_bytes, callees) = match frames.get(name) {
        Some(entry) => entry,
        None => {
            stack_path.pop();
            color.insert(name.to_string(), 2);
            return 0;
        }
    };

    let mut max_callee_depth = 0usize;
    for callee in callees {
        if frames.contains_key(callee) {
            let depth = compute_p1_call_graph_stack_depth(
                callee, frames, color, memo, stack_path, errors,
            );
            if depth > max_callee_depth {
                max_callee_depth = depth;
            }
        }
    }

    stack_path.pop();
    let total = self_bytes.saturating_add(max_callee_depth);
    color.insert(name.to_string(), 2);
    memo.insert(name.to_string(), total);
    total
}

fn check_p1_ast_type_zone_a(ty: &Type, errors: &mut Vec<String>) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Named(_) => true,
        Type::Generic { name, args } => {
            let mut ok = true;
            if matches!(
                name.as_str(),
                "Box"
                    | "Vec"
                    | "Rc"
                    | "Arc"
                    | "HashMap"
                    | "HashSet"
                    | "BTreeMap"
                    | "BTreeSet"
                    | "LinkedList"
                    | "VecDeque"
            ) {
                ok = false;
                let msg = format!(
                    "E-MIR-ZONE-A-HEAP-ALLOC: dynamic heap container type `{name}<...>` is forbidden in Zone A (M0-ANF); use fixed-capacity `Bounded*` types"
                );
                if !errors.iter().any(|e| e == &msg) {
                    errors.push(msg);
                }
            }
            for arg in args {
                if !check_p1_ast_type_zone_a(arg, errors) {
                    ok = false;
                }
            }
            ok
        }
    }
}

fn p1_ast_type_stack_bytes(
    ty: &Type,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
) -> usize {
    match ty {
        Type::Int => 8,
        Type::Bool => 1,
        Type::Named(name) => {
            if let Some(&sz) = unit_sizes.get(name) {
                sz
            } else if enum_names.contains(name) {
                8
            } else {
                p1_primitive_size(name)
            }
        }
        Type::Generic { name, args } => match name.as_str() {
            "Option" => args
                .first()
                .map_or(8, |a| p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
                .saturating_add(8),
            "Result" => args
                .iter()
                .map(|a| p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
                .max()
                .unwrap_or(8)
                .saturating_add(8),
            _ => args.iter().fold(16usize, |acc, a| {
                acc.saturating_add(p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
            }),
        },
    }
}

struct P1AstWalkAcc {
    basic_block_count: usize,
    bounded_loop_count: usize,
    frame_bytes: usize,
    callees: BTreeSet<String>,
    zero_alloc_ok: bool,
}

impl P1AstWalkAcc {
    fn new(base_frame_bytes: usize) -> Self {
        Self {
            basic_block_count: 1,
            bounded_loop_count: 0,
            frame_bytes: base_frame_bytes,
            callees: BTreeSet::new(),
            zero_alloc_ok: true,
        }
    }
}

fn walk_p1_ast_expr(
    expr: &Expr,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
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
            walk_p1_ast_expr(inner, unit_sizes, enum_names, acc, errors);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            walk_p1_ast_expr(lhs, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(rhs, unit_sizes, enum_names, acc, errors);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            // `if / else` lowers into then_bb + else_bb + merge_bb.
            acc.basic_block_count = acc.basic_block_count.saturating_add(3);
            acc.frame_bytes = acc.frame_bytes.saturating_add(8);
            walk_p1_ast_expr(cond, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(then_expr, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(else_expr, unit_sizes, enum_names, acc, errors);
        }
        Expr::Call { name, args } => {
            acc.callees.insert(name.clone());
            if matches!(
                name.as_str(),
                "malloc"
                    | "calloc"
                    | "realloc"
                    | "alloc"
                    | "alloc_zeroed"
                    | "heap_alloc"
                    | "box_new"
            ) {
                acc.zero_alloc_ok = false;
                let msg = format!(
                    "E-MIR-ZONE-A-HEAP-ALLOC: raw dynamic heap allocator call `{name}(...)` is forbidden in Zone A (M0-ANF)"
                );
                if !errors.iter().any(|e| e == &msg) {
                    errors.push(msg);
                }
            }
            for arg in args {
                walk_p1_ast_expr(arg, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::Perform { args, .. } => {
            // Static effect evidence frame slot.
            acc.frame_bytes = acc.frame_bytes.saturating_add(16);
            for arg in args {
                walk_p1_ast_expr(arg, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            let rec_bytes = unit_sizes
                .get(type_name)
                .copied()
                .unwrap_or_else(|| fields.len().saturating_mul(8).max(8));
            acc.frame_bytes = acc.frame_bytes.saturating_add(rec_bytes);
            for (_, field_expr) in fields {
                walk_p1_ast_expr(field_expr, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::FieldAccess { target, .. } => {
            walk_p1_ast_expr(target, unit_sizes, enum_names, acc, errors);
        }
        Expr::Match { scrutinee, arms } => {
            acc.basic_block_count = acc.basic_block_count.saturating_add(arms.len().max(1));
            acc.frame_bytes = acc.frame_bytes.saturating_add(arms.len().saturating_mul(8));
            walk_p1_ast_expr(scrutinee, unit_sizes, enum_names, acc, errors);
            for arm in arms {
                walk_p1_ast_expr(&arm.body, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::Block(block) => {
            walk_p1_ast_block(block, unit_sizes, enum_names, acc, errors);
        }
    }
}

fn walk_p1_ast_stmt(
    stmt: &Stmt,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
) {
    match stmt {
        Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
            let slot_bytes = match ty {
                Some(t) => {
                    if !check_p1_ast_type_zone_a(t, errors) {
                        acc.zero_alloc_ok = false;
                    }
                    p1_ast_type_stack_bytes(t, unit_sizes, enum_names)
                }
                None => 16,
            };
            acc.frame_bytes = acc.frame_bytes.saturating_add(slot_bytes);
            walk_p1_ast_expr(value, unit_sizes, enum_names, acc, errors);
        }
        Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
            walk_p1_ast_expr(value, unit_sizes, enum_names, acc, errors);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            acc.bounded_loop_count = acc.bounded_loop_count.saturating_add(1);
            // Bounded `for` lowers into header, body, and exit basic blocks.
            acc.basic_block_count = acc.basic_block_count.saturating_add(3);
            // Loop induction variable + bound + fuel counter register frame.
            acc.frame_bytes = acc.frame_bytes.saturating_add(32);
            walk_p1_ast_expr(start, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(end, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_block(body, unit_sizes, enum_names, acc, errors);
        }
        Stmt::Expr { expr, .. } => {
            walk_p1_ast_expr(expr, unit_sizes, enum_names, acc, errors);
        }
    }
}

fn walk_p1_ast_block(
    block: &Block,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
) {
    for stmt in &block.stmts {
        walk_p1_ast_stmt(stmt, unit_sizes, enum_names, acc, errors);
    }
    if let Some(tail) = &block.tail {
        walk_p1_ast_expr(tail, unit_sizes, enum_names, acc, errors);
    }
}

/// Lowers a strongly-typed [`crate::Program`] IR together with optional P-1
/// surface `source` into Stage 4 MIR/M0-ANF control-flow and memory summary
/// statistics, computing real basic-block counts, bounded loops, call-graph
/// acyclic static stack frame upper bounds (`<= 16_384` bytes), and Zone A
/// zero-dynamic-heap compliance across `program.functions`, `program.designs`,
/// `program.records`, and `program.enums`.
pub fn lower_p1_program_to_mir(
    program: &crate::Program,
    source: &str,
) -> Result<P1MirLoweringArtifact, Vec<String>> {
    let tokens = tokenize_p1_source(source);
    let program_has_ir = !program.functions.is_empty()
        || !program.designs.is_empty()
        || !program.records.is_empty()
        || !program.enums.is_empty()
        || !program.specs.is_empty()
        || !program.effects.is_empty();

    if !program_has_ir && tokens.is_empty() {
        return Err(vec![
            "E-MIR-P1-EMPTY: P-1 source is empty; expected at least one declaration or expression"
                .to_string(),
        ]);
    }

    let mut errors: Vec<String> = Vec::new();

    // Global brace-balance verification on surface source (when provided).
    if !tokens.is_empty() {
        let mut global_brace_depth: isize = 0;
        for tok in &tokens {
            match tok {
                P1TokKind::LBrace => global_brace_depth += 1,
                P1TokKind::RBrace => {
                    global_brace_depth -= 1;
                    if global_brace_depth < 0 {
                        errors.push(
                            "E-MIR-P1-UNBALANCED-BRACE: unexpected closing `}` in P-1 source"
                                .to_string(),
                        );
                        break;
                    }
                }
                _ => {}
            }
        }
        if global_brace_depth > 0 {
            errors.push(
                "E-MIR-P1-UNBALANCED-BRACE: unclosed `{` block in P-1 source".to_string(),
            );
        }
    }

    // Zone A zero-heap-allocation verification across token stream (when present).
    let mut zero_alloc_zone_a_ok = if tokens.is_empty() {
        true
    } else {
        check_p1_zone_a_zero_alloc(&tokens, &mut errors)
    };

    // Collect `unit` record sizes from surface source, then enrich with strongly-typed
    // `program.records` and `program.enums` layouts.
    let mut unit_sizes = collect_p1_unit_sizes(&tokens);
    let mut enum_names: BTreeSet<String> = BTreeSet::new();
    for en in &program.enums {
        enum_names.insert(en.name.clone());
        unit_sizes.insert(en.name.clone(), 8);
    }
    for rec in &program.records {
        let mut total = 0usize;
        for field in &rec.fields {
            if !check_p1_ast_type_zone_a(&field.ty, &mut errors) {
                zero_alloc_zone_a_ok = false;
            }
            let fsz = p1_ast_type_stack_bytes(&field.ty, &unit_sizes, &enum_names);
            total = total.saturating_add(fsz.max(8));
        }
        unit_sizes.insert(rec.name.clone(), total.max(8));
    }
    // Second pass resolves records that reference later-declared record types.
    for rec in &program.records {
        let mut total = 0usize;
        for field in &rec.fields {
            let fsz = p1_ast_type_stack_bytes(&field.ty, &unit_sizes, &enum_names);
            total = total.saturating_add(fsz.max(8));
        }
        unit_sizes.insert(rec.name.clone(), total.max(8));
    }

    let mut total_basic_blocks: usize = 0;
    let mut total_bounded_loops: usize = 0;
    let mut has_within_fuel_bound = false;
    let mut fn_frames: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();

    if program_has_ir {
        // Honor `within` fuel bounds from surface source when present alongside AST IR.
        for (idx, tok) in tokens.iter().enumerate() {
            if let P1TokKind::Ident(kw) = tok {
                if kw == "within" {
                    has_within_fuel_bound = true;
                    if matches!(tokens.get(idx + 1), Some(P1TokKind::IntLit(0))) {
                        errors.push(
                            "E-MIR-P1-ZERO-FUEL: `within` fuel bound must be strictly greater than zero"
                                .to_string(),
                        );
                    }
                }
            }
        }

        // 1. Lower every `FnDecl` in `program.functions`.
        for func in &program.functions {
            let mut param_bytes: usize = 0;
            for param in &func.params {
                if !check_p1_ast_type_zone_a(&param.ty, &mut errors) {
                    zero_alloc_zone_a_ok = false;
                }
                param_bytes = param_bytes
                    .saturating_add(p1_ast_type_stack_bytes(&param.ty, &unit_sizes, &enum_names));
            }
            if !check_p1_ast_type_zone_a(&func.ret_ty, &mut errors) {
                zero_alloc_zone_a_ok = false;
            }
            let ret_bytes = p1_ast_type_stack_bytes(&func.ret_ty, &unit_sizes, &enum_names);

            let mut acc = P1AstWalkAcc::new(32usize.saturating_add(param_bytes).saturating_add(ret_bytes));
            walk_p1_ast_block(&func.body, &unit_sizes, &enum_names, &mut acc, &mut errors);
            zero_alloc_zone_a_ok &= acc.zero_alloc_ok;

            total_basic_blocks = total_basic_blocks.saturating_add(acc.basic_block_count);
            total_bounded_loops = total_bounded_loops.saturating_add(acc.bounded_loop_count);
            fn_frames.insert(func.name.clone(), (acc.frame_bytes, acc.callees));
        }

        // 2. Lower every `DesignDecl` state machine in `program.designs`.
        for design in &program.designs {
            let mut state_bytes: usize = 0;
            for st in &design.states {
                if !check_p1_ast_type_zone_a(&st.ty, &mut errors) {
                    zero_alloc_zone_a_ok = false;
                }
                state_bytes = state_bytes.saturating_add(
                    p1_ast_type_stack_bytes(&st.ty, &unit_sizes, &enum_names).max(8),
                );
            }

            if design.transitions.is_empty() {
                total_basic_blocks = total_basic_blocks.saturating_add(1);
                fn_frames.insert(
                    format!("design::{}", design.name),
                    (32usize.saturating_add(state_bytes), BTreeSet::new()),
                );
            } else {
                for tr in &design.transitions {
                    if !check_p1_ast_type_zone_a(&tr.param_ty, &mut errors) {
                        zero_alloc_zone_a_ok = false;
                    }
                    let param_sz =
                        p1_ast_type_stack_bytes(&tr.param_ty, &unit_sizes, &enum_names);
                    let mut acc = P1AstWalkAcc::new(
                        32usize.saturating_add(state_bytes).saturating_add(param_sz),
                    );
                    if let Some(guard) = &tr.guard {
                        acc.basic_block_count = acc.basic_block_count.saturating_add(2);
                        acc.frame_bytes = acc.frame_bytes.saturating_add(8);
                        walk_p1_ast_expr(guard, &unit_sizes, &enum_names, &mut acc, &mut errors);
                    }
                    for (_, upd_expr) in &tr.updates {
                        walk_p1_ast_expr(
                            upd_expr,
                            &unit_sizes,
                            &enum_names,
                            &mut acc,
                            &mut errors,
                        );
                    }
                    zero_alloc_zone_a_ok &= acc.zero_alloc_ok;
                    total_basic_blocks = total_basic_blocks.saturating_add(acc.basic_block_count);
                    total_bounded_loops = total_bounded_loops.saturating_add(acc.bounded_loop_count);
                    fn_frames.insert(
                        format!("{}::{}", design.name, tr.cmd_name),
                        (acc.frame_bytes, acc.callees),
                    );
                }
            }
        }

        // 3. Account for type-only / spec-only / effect-only programs.
        if fn_frames.is_empty() {
            let max_type_bytes = unit_sizes.values().copied().max().unwrap_or(0);
            let type_overhead = program
                .records
                .len()
                .saturating_add(program.enums.len())
                .saturating_add(program.effects.len())
                .saturating_mul(8);
            total_basic_blocks = total_basic_blocks.max(1);
            fn_frames.insert(
                "<program_types>".to_string(),
                (
                    32usize
                        .saturating_add(max_type_bytes)
                        .saturating_add(type_overhead),
                    BTreeSet::new(),
                ),
            );
        }
    } else {
        // Fallback P-1 surface token-stream path (for P-1 `decide`/`unit`/`bind` syntax).
        let mut i = 0;
        let mut found_fn_decl = false;
        while i < tokens.len() {
            if let Some(P1TokKind::Ident(kw)) = tokens.get(i) {
                if kw == "decide" || kw == "fn" {
                    if let Some(P1TokKind::Ident(fn_name)) = tokens.get(i + 1) {
                        found_fn_decl = true;
                        let mut j = i + 2;
                        let mut param_bytes: usize = 0;

                        // Parse parameter list `(...)`
                        if matches!(tokens.get(j), Some(P1TokKind::LParen)) {
                            j += 1;
                            let mut paren_depth = 1usize;
                            while j < tokens.len() && paren_depth > 0 {
                                match &tokens[j] {
                                    P1TokKind::LParen => paren_depth += 1,
                                    P1TokKind::RParen => {
                                        paren_depth -= 1;
                                        if paren_depth == 0 {
                                            j += 1;
                                            break;
                                        }
                                    }
                                    P1TokKind::Colon if paren_depth == 1 => {
                                        let ty_sz = parse_p1_type_stack_bytes(
                                            &tokens,
                                            j + 1,
                                            &unit_sizes,
                                        );
                                        param_bytes = param_bytes.saturating_add(ty_sz);
                                    }
                                    _ => {}
                                }
                                j += 1;
                            }
                        }

                        // Scan signature header up to body `{` for `within` bound
                        while j < tokens.len() && tokens[j] != P1TokKind::LBrace {
                            if let P1TokKind::Ident(hdr_kw) = &tokens[j] {
                                if hdr_kw == "within" {
                                    has_within_fuel_bound = true;
                                    if matches!(tokens.get(j + 1), Some(P1TokKind::IntLit(0))) {
                                        errors.push(
                                            "E-MIR-P1-ZERO-FUEL: `within` fuel bound must be strictly greater than zero"
                                                .to_string(),
                                        );
                                    }
                                }
                            }
                            j += 1;
                        }

                        if let Some(close_idx) = find_matching_p1_brace(&tokens, j) {
                            let body_slice = &tokens[j + 1..close_idx];
                            let summary = analyze_p1_body(body_slice, &unit_sizes, &mut errors);
                            total_basic_blocks =
                                total_basic_blocks.saturating_add(summary.basic_block_count);
                            total_bounded_loops =
                                total_bounded_loops.saturating_add(summary.bounded_loop_count);
                            has_within_fuel_bound |= summary.has_within_fuel_bound;

                            let frame_bytes = summary.frame_bytes.saturating_add(param_bytes);
                            fn_frames.insert(fn_name.clone(), (frame_bytes, summary.callees));
                            i = close_idx + 1;
                            continue;
                        }
                    }
                } else if kw == "within" {
                    has_within_fuel_bound = true;
                    if matches!(tokens.get(i + 1), Some(P1TokKind::IntLit(0))) {
                        errors.push(
                            "E-MIR-P1-ZERO-FUEL: `within` fuel bound must be strictly greater than zero"
                                .to_string(),
                        );
                    }
                }
            }
            i += 1;
        }

        if !found_fn_decl {
            let summary = analyze_p1_body(&tokens, &unit_sizes, &mut errors);
            total_basic_blocks = summary.basic_block_count;
            total_bounded_loops = summary.bounded_loop_count;
            has_within_fuel_bound |= summary.has_within_fuel_bound;
            fn_frames.insert("<root>".to_string(), (summary.frame_bytes, summary.callees));
        }
    }

    // Compute worst-case acyclic call-graph stack depth across all functions/designs.
    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    let mut memo: BTreeMap<String, usize> = BTreeMap::new();
    let mut stack_path: Vec<String> = Vec::new();
    let mut estimated_stack_bytes: usize = 0;

    let fn_names: Vec<String> = fn_frames.keys().cloned().collect();
    for name in &fn_names {
        let depth = compute_p1_call_graph_stack_depth(
            name,
            &fn_frames,
            &mut color,
            &mut memo,
            &mut stack_path,
            &mut errors,
        );
        if depth > estimated_stack_bytes {
            estimated_stack_bytes = depth;
        }
    }

    if estimated_stack_bytes > P1_MIR_MAX_STACK_BYTES {
        errors.push(format!(
            "E-MEM-STACK-EXCEEDED: estimated M0-ANF static stack frame {estimated_stack_bytes} bytes exceeds {P1_MIR_MAX_STACK_BYTES}-byte hard boundary"
        ));
    }

    if errors.is_empty() {
        Ok(P1MirLoweringArtifact {
            basic_block_count: total_basic_blocks,
            bounded_loop_count: total_bounded_loops,
            has_within_fuel_bound,
            zero_alloc_zone_a_ok,
            estimated_stack_bytes,
        })
    } else {
        Err(errors)
    }
}

/// Lowers P-1 source code into Stage 4 MIR/M0-ANF control-flow and memory
/// summary statistics, parsing into a strongly-typed [`crate::Program`] IR
/// when available and delegating to [`lower_p1_program_to_mir`].
pub fn lower_p1_source_to_mir(source: &str) -> Result<P1MirLoweringArtifact, Vec<String>> {
    let parsed_program = crate::parse(source).unwrap_or_else(|_| Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    lower_p1_program_to_mir(&parsed_program, source)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn test_stage4_constant_folding_and_dce() {
        let src = r#"
            fn compute() -> Int {
                let a = 10 + 20;
                let dead_val = 99 * 2;
                let b = a * 3;
                b - 15
            }
        "#;
        let program = parse(src).expect("valid Gift program should parse");
        let compiled = lower_and_optimize_mir(&program).expect("MIR optimization should succeed");

        assert!(compiled.total_constants_folded >= 3);
        assert!(compiled.total_dead_stmts_removed >= 4);

        let func = compiled
            .functions
            .get("compute")
            .expect("compute function should be present");
        let entry = func
            .mir
            .blocks
            .get(&func.mir.entry)
            .expect("entry block should exist");
        assert!(entry.stmts.is_empty(), "all dead statements should be eliminated");
        assert_eq!(entry.term, Terminator::Return(Operand::ConstInt(75)));
        assert!(func.ownership.passed);
    }

    #[test]
    fn test_stage4_exhaustive_match_compiles_cleanly() {
        let src = r#"
            type TxKind = Transfer | Fee | Refund;

            fn tx_weight(kind: TxKind) -> Int {
                match kind {
                    TxKind.Transfer => 10,
                    TxKind.Fee => 2,
                    TxKind.Refund => 5
                }
            }
        "#;
        let program = parse(src).expect("valid Gift enum match program should parse");
        let compiled = lower_and_optimize_mir(&program).expect("exhaustive match should pass");

        let func = compiled
            .functions
            .get("tx_weight")
            .expect("tx_weight function should be present");
        assert_eq!(func.pattern_reports.len(), 1);
        let report = &func.pattern_reports[0];
        assert!(report.exhaustive);
        assert!(report.missing_witnesses.is_empty());
        assert!(report.unreachable_arms.is_empty());
        assert!(func.ownership.passed);
    }

    #[test]
    fn test_stage4_non_exhaustive_match_reports_missing_witness() {
        let src = r#"
            type TxKind = Transfer | Fee | Refund;

            fn tx_weight_incomplete(kind: TxKind) -> Int {
                match kind {
                    TxKind.Transfer => 10,
                    TxKind.Fee => 2
                }
            }
        "#;
        let program = parse(src).expect("incomplete match program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("non-exhaustive match must be rejected");

        let pat_err = errs
            .iter()
            .find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE)
            .expect("expected E-PAT-NON-EXHAUSTIVE diagnostic");
        assert_eq!(pat_err.function, "tx_weight_incomplete");
        assert_eq!(pat_err.witness.as_deref(), Some("Refund"));
        assert!(pat_err.message.contains("Refund"));
    }

    #[test]
    fn test_stage4_loop_and_var_cfg_lowering() {
        let src = r#"
            fn sum_range(n: Int) -> Int {
                var acc: Int = 0;
                for i in 0..n {
                    acc = acc + i;
                }
                acc
            }
        "#;
        let program = parse(src).expect("loop program should parse");
        let compiled = lower_and_optimize_mir(&program).expect("loop lowering should succeed");

        let func = compiled
            .functions
            .get("sum_range")
            .expect("sum_range function should be present");
        assert!(func.ownership.passed);
        assert!(func.ownership.diagnostics.is_empty());
        assert!(
            !func.ownership.last_use_move_eligible.is_empty(),
            "last-use move-eligible sites should be recorded"
        );
        assert!(
            func.mir.blocks.len() >= 3,
            "for-loop should lower into header, body, and exit MIR blocks"
        );
    }

    #[test]
    fn test_stage4_compile_time_div_by_zero_rejected() {
        let src = r#"
            fn bad_div() -> Int {
                let x = div(42, 0);
                x
            }
        "#;
        let program = parse(src).expect("div-by-zero program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("compile-time division by zero must be rejected");

        assert!(
            errs.iter().any(|d| d.code == "E-MIR-DIV-ZERO" && d.function == "bad_div"),
            "expected E-MIR-DIV-ZERO diagnostic, got: {errs:?}"
        );
    }

    #[test]
    fn test_stage4_compile_time_overflow_rejected() {
        let src = r#"
            fn bad_overflow() -> Int {
                let x = 9223372036854775807 +? 1;
                x
            }
        "#;
        let program = parse(src).expect("overflow program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("compile-time i64 overflow must be rejected");

        assert!(
            errs.iter().any(|d| d.code == "E-MIR-OVERFLOW" && d.function == "bad_overflow"),
            "expected E-MIR-OVERFLOW diagnostic, got: {errs:?}"
        );
    }

    #[test]
    fn test_stage4_match_nested_inside_for_loop() {
        let src = r#"
            type StepKind = AddOne | AddTwo | Skip;

            fn accumulate_steps(n: Int, kind: StepKind) -> Int {
                var total: Int = 0;
                for i in 0..n {
                    let delta = match kind {
                        StepKind.AddOne => 1,
                        StepKind.AddTwo => 2,
                        StepKind.Skip => 0
                    };
                    total = total + delta + i;
                }
                total
            }
        "#;
        let program = parse(src).expect("match inside for-loop should parse");
        let compiled =
            lower_and_optimize_mir(&program).expect("exhaustive match inside loop should pass");

        let func = compiled
            .functions
            .get("accumulate_steps")
            .expect("accumulate_steps function should be present");
        assert_eq!(func.pattern_reports.len(), 1);
        assert!(func.pattern_reports[0].exhaustive);
        assert!(func.pattern_reports[0].missing_witnesses.is_empty());
        assert!(func.pattern_reports[0].unreachable_arms.is_empty());
        assert!(func.ownership.passed);
        assert!(func.ownership.diagnostics.is_empty());
        assert!(
            func.mir.blocks.len() >= 4,
            "for-loop containing match should lower into loop + match CFG blocks"
        );
    }

    #[test]
    fn test_stage4_non_exhaustive_match_nested_inside_if_branch() {
        let src = r#"
            type Mode = Fast | Safe | Audit;

            fn mode_score(flag: Bool, mode: Mode) -> Int {
                if flag {
                    match mode {
                        Mode.Fast => 10,
                        Mode.Safe => 20
                    }
                } else {
                    0
                }
            }
        "#;
        let program = parse(src).expect("nested non-exhaustive match should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("non-exhaustive match inside if-branch must be rejected");

        let pat_err = errs
            .iter()
            .find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE && d.function == "mode_score")
            .expect("expected E-PAT-NON-EXHAUSTIVE diagnostic for mode_score");
        assert_eq!(pat_err.witness.as_deref(), Some("Audit"));
        assert!(pat_err.message.contains("Audit"));
    }

    #[test]
    fn test_stage4_constant_overflow_witness_reporting_nested() {
        let src = r#"
            fn nested_const_hazards(flag: Bool) -> Int {
                if flag {
                    let big = 170141183460469231731687303715884105727;
                    big + 1
                } else {
                    div(100, 0)
                }
            }
        "#;
        let program = parse(src).expect("nested const overflow/div-zero program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("nested constant overflow and div-by-zero must be rejected");

        let overflow_err = errs
            .iter()
            .find(|d| d.code == ERR_MIR_CONST_OVERFLOW && d.function == "nested_const_hazards")
            .expect("expected E-MIR-CONST-OVERFLOW diagnostic");
        assert_eq!(
            overflow_err.witness.as_deref(),
            Some("170141183460469231731687303715884105727 + 1")
        );

        let div_err = errs
            .iter()
            .find(|d| d.code == ERR_MIR_CONST_DIV_ZERO && d.function == "nested_const_hazards")
            .expect("expected E-MIR-CONST-DIV-ZERO diagnostic");
        assert_eq!(div_err.witness.as_deref(), Some("100 / 0"));
    }

    #[test]
    fn test_stage4_mutable_var_loop_accumulation_across_branches() {
        let src = r#"
            fn branch_loop_accumulate(flag: Bool, n: Int) -> Int {
                var acc: Int = 1;
                if flag {
                    for i in 0..n {
                        acc = acc + i;
                    }
                    acc
                } else {
                    for j in 0..n {
                        acc = acc + 2;
                    }
                    acc
                }
            }
        "#;
        let program = parse(src).expect("nested for-loops inside if/else should parse");
        let compiled = lower_and_optimize_mir(&program)
            .expect("mutable var loop accumulation across branches should succeed");

        let func = compiled
            .functions
            .get("branch_loop_accumulate")
            .expect("branch_loop_accumulate function should be present");
        assert!(func.ownership.passed);
        assert!(func.ownership.diagnostics.is_empty());
        assert!(
            func.mir.blocks.len() >= 6,
            "if/else with nested for-loops should preserve multi-block CFG structure"
        );
    }
}

#[cfg(test)]
mod p1_mir_lowering_tests {
    use super::{
        P1_MIR_MAX_STACK_BYTES, P1MirLoweringArtifact, lower_p1_program_to_mir,
        lower_p1_source_to_mir,
    };

    #[test]
    fn test_p1_mir_bounded_loop_within_break_continue_succeeds() {
        let src = r#"
            unit Cursor(pos: Int, total: Int)

            decide _step(v: Int) -> Int {
                bind next = v + 1
                next
            }

            decide scan_bounded(limit: Int) -> Cursor within 200ms {
                bind cur = Cursor(pos: 0, total: 0)
                for idx in 0..limit by 1 within 1024 {
                    check idx < limit else {
                        break
                    }
                    when idx == 10 {
                        continue
                    } else {
                        cur.total += _step(idx)
                    }
                    match idx {
                        0 => { cur.pos += 1 },
                        _ => { cur.pos += 2 }
                    }
                }
                cur
            }
        "#;

        let artifact: P1MirLoweringArtifact =
            lower_p1_source_to_mir(src).expect("valid P-1 bounded-loop source should lower cleanly");

        assert_eq!(artifact.bounded_loop_count, 1);
        assert!(artifact.has_within_fuel_bound);
        assert!(artifact.zero_alloc_zone_a_ok);
        assert!(
            artifact.basic_block_count >= 10,
            "expected multi-block CFG for decide + for + check + when/else + match + break/continue, got {}",
            artifact.basic_block_count
        );
        assert!(artifact.estimated_stack_bytes > 0);
        assert!(artifact.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);
    }

    #[test]
    fn test_p1_mir_rejects_unbounded_loop_and_invalid_loop_control() {
        let unbounded_src = r#"
            decide spin(n: Int) -> Int {
                while n > 0 {
                    n
                }
                0
            }
        "#;
        let errs = lower_p1_source_to_mir(unbounded_src)
            .expect_err("unbounded `while` loop must be rejected in P-1 M0-ANF");
        assert!(
            errs.iter().any(|e| e.contains("E-MIR-P1-UNBOUNDED-LOOP")),
            "expected E-MIR-P1-UNBOUNDED-LOOP, got: {errs:?}"
        );

        let stray_break_src = r#"
            decide bad_break(x: Int) -> Int {
                when x > 0 {
                    break
                }
                x
            }
        "#;
        let break_errs = lower_p1_source_to_mir(stray_break_src)
            .expect_err("`break` outside a `for` loop must be rejected");
        assert!(
            break_errs.iter().any(|e| e.contains("E-MIR-P1-LOOP-CTRL")),
            "expected E-MIR-P1-LOOP-CTRL, got: {break_errs:?}"
        );

        let zero_fuel_src = r#"
            decide bad_fuel(n: Int) -> Int {
                for i in 0..n within 0 {
                    i
                }
                0
            }
        "#;
        let fuel_errs = lower_p1_source_to_mir(zero_fuel_src)
            .expect_err("`within 0` fuel bound must be rejected");
        assert!(
            fuel_errs.iter().any(|e| e.contains("E-MIR-P1-ZERO-FUEL")),
            "expected E-MIR-P1-ZERO-FUEL, got: {fuel_errs:?}"
        );
    }

    #[test]
    fn test_p1_mir_enforces_16kb_stack_hard_limit_and_acyclic_calls() {
        let within_budget_src = r#"
            decide small_stack_buf(n: Int) -> Int {
                bind ring: BoundedVec<Int, 64> = 0
                for i in 0..n within 64 {
                    i
                }
                0
            }
        "#;
        let ok = lower_p1_source_to_mir(within_budget_src)
            .expect("fixed-capacity BoundedVec within 16 KiB should pass");
        assert!(ok.zero_alloc_zone_a_ok);
        assert!(ok.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);
        assert!(ok.estimated_stack_bytes >= 512);

        let over_budget_src = r#"
            decide stack_overflow_risk() -> Int {
                bind giant: [u8; 16384] = 0
                0
            }
        "#;
        let stack_errs = lower_p1_source_to_mir(over_budget_src)
            .expect_err("stack frame exceeding 16_384 bytes must be rejected");
        assert!(
            stack_errs.iter().any(|e| e.contains("E-MEM-STACK-EXCEEDED")),
            "expected E-MEM-STACK-EXCEEDED, got: {stack_errs:?}"
        );

        let recursive_src = r#"
            decide ping(n: Int) -> Int {
                pong(n)
            }
            decide pong(n: Int) -> Int {
                ping(n)
            }
        "#;
        let cycle_errs = lower_p1_source_to_mir(recursive_src)
            .expect_err("mutual recursion cycle must be rejected in M0-ANF");
        assert!(
            cycle_errs.iter().any(|e| e.contains("E-MEM-STACK-CYCLE")),
            "expected E-MEM-STACK-CYCLE, got: {cycle_errs:?}"
        );
    }

    #[test]
    fn test_p1_mir_verifies_zone_a_zero_dynamic_heap_alloc() {
        let heap_samples = [
            "decide f() -> Int { bind b = Box::new(1)\n 0 }",
            "decide f() -> Int { bind v = Vec::new()\n 0 }",
            "decide f() -> Int { bind v = vec![1, 2, 3]\n 0 }",
            "decide f() -> Int { bind p = malloc(64)\n 0 }",
            "decide f(x: Vec<Int>) -> Int { 0 }",
        ];
        for sample in heap_samples {
            let errs = lower_p1_source_to_mir(sample)
                .expect_err("Zone A dynamic heap allocation primitive must be rejected");
            assert!(
                errs.iter().any(|e| e.contains("E-MIR-ZONE-A-HEAP-ALLOC")),
                "expected E-MIR-ZONE-A-HEAP-ALLOC for `{sample}`, got: {errs:?}"
            );
        }

        // Comments and string literals mentioning heap primitives must not trigger false positives.
        let clean_with_comments = r#"
            // Box::new(1) Vec::new() malloc(128)
            decide clean_core(n: Int) -> Int {
                bind note = "Vec::new() Box::new(42) malloc(64)"
                for i in 0..n within 32 {
                    i
                }
                0
            }
        "#;
        let artifact = lower_p1_source_to_mir(clean_with_comments)
            .expect("heap primitives inside comments/strings should not fail Zone A check");
        assert!(artifact.zero_alloc_zone_a_ok);
        assert_eq!(artifact.bounded_loop_count, 1);
        assert!(artifact.has_within_fuel_bound);
    }

    #[test]
    fn test_p1_mir_program_ir_lowering_computes_ast_cfg_loops_and_stack() {
        let src = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            type TxKind = Transfer | Refund;

            design Vault {
                state alice: Int = 1000;
                state bob: Int = 500;
                on Transfer(amt: Int) when alice >= amt {
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }

            fn bump(v: Int) -> Int {
                v + 1
            }

            fn accumulate(limit: Int) -> Int {
                var acc: Int = 0;
                for i in 0..limit {
                    if i > 0 {
                        acc = acc + bump(i);
                    } else {
                        acc = acc + 1;
                    }
                }
                acc
            }
        "#;

        let program = crate::parse(src).expect("typed Gift v1 program should parse");
        let ir_artifact = lower_p1_program_to_mir(&program, src)
            .expect("typed Program IR lowering should succeed within 16 KiB stack");
        let src_artifact = lower_p1_source_to_mir(src)
            .expect("lower_p1_source_to_mir should route through typed Program IR");

        assert_eq!(ir_artifact, src_artifact);
        assert_eq!(ir_artifact.bounded_loop_count, 1);
        assert!(ir_artifact.zero_alloc_zone_a_ok);
        assert!(
            ir_artifact.basic_block_count >= 10,
            "expected CFG basic blocks from functions + for + if/else + design transition, got {}",
            ir_artifact.basic_block_count
        );
        assert!(ir_artifact.estimated_stack_bytes > 0);
        assert!(ir_artifact.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);

        // Program-only call (empty source) still computes real AST metrics & detects recursion cycles.
        let rec_src = r#"
            fn ping(n: Int) -> Int { pong(n) }
            fn pong(n: Int) -> Int { ping(n) }
        "#;
        let rec_prog = crate::parse(rec_src).expect("mutual recursion program should parse");
        let cycle_errs = lower_p1_program_to_mir(&rec_prog, "")
            .expect_err("AST call-graph mutual recursion must be rejected");
        assert!(
            cycle_errs.iter().any(|e| e.contains("E-MEM-STACK-CYCLE")),
            "expected E-MEM-STACK-CYCLE, got: {cycle_errs:?}"
        );
    }
}
