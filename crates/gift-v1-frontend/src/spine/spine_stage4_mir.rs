// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 3->4 of the Gift v1.0 6-Stage Single-Spine Compiler:
//! AST -> Typed MIR / SSA + CFG Ownership Dataflow + Maranget Decision Trees.
//!
//! Lowers every function in a parsed [`crate::Program`] into:
//!
//!   [`crate::mir_ssa_optimizer::MirFunction`] and runs fixed-point optimization
//!   (constant folding, copy propagation, reachability pruning, backward liveness DCE,
//!   and compile-time `i64`/`i128` overflow / division-by-zero rejection across nested
//!   control flow with exact operand witnesses).
//!
//!   [`crate::cfg_dataflow_ownership::CfgNode`] graph and runs forward definite-init /
//!   move-in-loop / partial-move analysis plus backward last-use move-eligibility analysis.
//!
//!   [`crate::pattern_decision_tree::MatchArm`] matrices for every `Expr::Match`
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
    let record_fields = build_record_field_types(program);
    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();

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
        let cfg_nodes = lower_fn_to_cfg(func, &record_fields, &enum_names);
        let ownership = analyze_cfg_ownership(&cfg_nodes, 0);
        if !ownership.passed {
            for own_diag in &ownership.diagnostics {
                diagnostics.push(MirDiagnostic {
                    code: own_diag.code.clone(),
                    function: func.name.clone(),
                    message: own_diag.message.clone(),
                    witness: Some(format!(
                        "node {} variable `{}`",
                        own_diag.node_id, own_diag.var
                    )),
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

    // 4. Execute live Zone A (M0-ANF) zero-heap-allocation & static stack-bound verification.
    if (!program.functions.is_empty()
        || !program.designs.is_empty()
        || !program.records.is_empty()
        || !program.enums.is_empty())
        && let Err(zone_a_errs) = lower_p1_program_to_mir(program, "")
    {
        let design_has_heap_collection = design_uses_dynamic_collection(program);
        for err_msg in zone_a_errs {
            if err_msg.starts_with("E-MIR-ZONE-A-HEAP-ALLOC") {
                let is_zone_b_collection = !design_has_heap_collection
                    && (err_msg.contains("`Vec<...>`")
                        || err_msg.contains("`BTreeMap<...>`")
                        || err_msg.contains("`BTreeSet<...>`"));
                if !is_zone_b_collection {
                    diagnostics.push(MirDiagnostic {
                            code: "E-MIR-ZONE-A-HEAP-ALLOC".to_string(),
                            function: "<zone_a>".to_string(),
                            message: err_msg,
                            witness: Some("Zone A M0-ANF zero-allocation check".to_string()),
                            fix_hint: "Replace dynamic heap allocation with fixed-capacity core_m0 `Bounded*` types or move out of Zone A.".to_string(),
                        });
                }
            } else if err_msg.starts_with("E-MEM-STACK-OVERFLOW") {
                diagnostics.push(MirDiagnostic {
                        code: "E-MEM-STACK-OVERFLOW".to_string(),
                        function: "<zone_a>".to_string(),
                        message: err_msg,
                        witness: Some(format!(
                            "max stack budget = {P1_MIR_MAX_STACK_BYTES} bytes"
                        )),
                        fix_hint: "Reduce local stack frame sizes to stay within the 16 KiB Zone A stack budget.".to_string(),
                    });
            }
        }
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

fn type_uses_dynamic_collection(ty: &Type) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Named(_) => false,
        Type::Generic { name, args } => {
            matches!(name.as_str(), "Vec" | "BTreeMap" | "BTreeSet")
                || args.iter().any(type_uses_dynamic_collection)
        }
    }
}

fn design_uses_dynamic_collection(program: &Program) -> bool {
    program.designs.iter().any(|design| {
        design
            .states
            .iter()
            .any(|st| type_uses_dynamic_collection(&st.ty))
            || design
                .transitions
                .iter()
                .any(|tr| type_uses_dynamic_collection(&tr.param_ty))
    })
}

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
            map.insert((enum_decl.name.clone(), variant.clone()), idx as i128);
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
        ERR_OWN_UNINIT => {
            format!("Initialize `{var}` on all control-flow paths before reading or moving it.")
        }
        ERR_OWN_USE_AFTER_MOVE => {
            format!("Avoid using `{var}` after it has been moved, or borrow it instead.")
        }
        ERR_OWN_MOVE_IN_LOOP => format!(
            "Re-initialize `{var}` before the next loop iteration or borrow it inside the loop."
        ),
        ERR_OWN_PARTIAL_MOVE => {
            format!("Do not use `{var}` as a whole after moving one or more of its fields.")
        }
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
            Expr::Block(block) => self.lower_block(block).unwrap_or(Operand::ConstInt(0)),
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

    fn eval_expr(&mut self, expr: &Expr, env: &mut BTreeMap<String, ConstVal>) -> Option<ConstVal> {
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
                        let sym = if matches!(op, BinOp::CheckedDiv) {
                            "/"
                        } else {
                            "%"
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
                        && arm_envs
                            .iter()
                            .all(|a_env| a_env.get(&key).copied() == first);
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

fn build_record_field_types(program: &Program) -> BTreeMap<String, Vec<Type>> {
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
    }
}

struct CfgBuilder<'a> {
    nodes: Vec<CfgNode>,
    current: usize,
    terminated: bool,
    records: &'a BTreeMap<String, Vec<Type>>,
    enums: &'a BTreeSet<String>,
    var_types: BTreeMap<String, Type>,
}

impl<'a> CfgBuilder<'a> {
    fn new(
        func: &FnDecl,
        records: &'a BTreeMap<String, Vec<Type>>,
        enums: &'a BTreeSet<String>,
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
            current: 0,
            terminated: false,
            records,
            enums,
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
            Expr::Call { name: _, args } => {
                for arg in args {
                    self.lower_consuming_expr(arg);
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

fn lower_fn_to_cfg(
    func: &FnDecl,
    records: &BTreeMap<String, Vec<Type>>,
    enums: &BTreeSet<String>,
) -> Vec<CfgNode> {
    let mut builder = CfgBuilder::new(func, records, enums);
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
            format!(
                "({} {sym} {})",
                expr_to_rust_str(lhs),
                expr_to_rust_str(rhs)
            )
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
// Part 4: P-1 Stage 4 MIR/M0-ANF Lowering (Submodule)
// ============================================================================

#[path = "p1_mir_pass.rs"]
mod p1_mir_pass;
pub use p1_mir_pass::*;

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
        assert!(
            entry.stmts.is_empty(),
            "all dead statements should be eliminated"
        );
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
        let errs =
            lower_and_optimize_mir(&program).expect_err("non-exhaustive match must be rejected");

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
            errs.iter()
                .any(|d| d.code == "E-MIR-DIV-ZERO" && d.function == "bad_div"),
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
            errs.iter()
                .any(|d| d.code == "E-MIR-OVERFLOW" && d.function == "bad_overflow"),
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

    #[test]
    fn test_stage4_cfg_catches_use_after_move_on_non_copy_call_and_record() {
        let src = r#"
            type Packet = { label: Str, seq: Int };

            fn sink(s: Str) -> Int {
                if s == "ok" { 1 } else { 0 }
            }

            fn bad_double_call(s: Str) -> Int {
                let a: Int = sink(s);
                let b: Int = sink(s);
                a + b
            }

            fn bad_record_move(tag: Str) -> Int {
                let p1: Packet = Packet { label: tag, seq: 1 };
                let p2: Packet = Packet { label: tag, seq: 2 };
                p1.seq + p2.seq
            }
        "#;
        let program = parse(src).expect("use-after-move program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("use-after-move on non-Copy Str must be rejected");

        assert!(
            errs.iter()
                .any(|d| d.code == ERR_OWN_USE_AFTER_MOVE && d.function == "bad_double_call"),
            "expected E-OWN-USE-AFTER-MOVE in bad_double_call, got: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|d| d.code == ERR_OWN_USE_AFTER_MOVE && d.function == "bad_record_move"),
            "expected E-OWN-USE-AFTER-MOVE in bad_record_move, got: {errs:?}"
        );
    }

    #[test]
    fn test_stage4_zone_a_zero_alloc_check_wired_in_lower_and_optimize_mir() {
        let src = r#"
            fn bad_heap_call(n: Int) -> Int {
                malloc(n)
            }
        "#;
        let program = parse(src).expect("zone-a heap call program should parse");
        let errs = lower_and_optimize_mir(&program)
            .expect_err("raw heap allocator call must be rejected by Zone A check");

        assert!(
            errs.iter().any(|d| d.code == "E-MIR-ZONE-A-HEAP-ALLOC"),
            "expected E-MIR-ZONE-A-HEAP-ALLOC diagnostic, got: {errs:?}"
        );
    }
}
