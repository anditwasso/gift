//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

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
use crate::cfg_dataflow_ownership::{
    DataflowResult, ERR_OWN_MOVE_IN_LOOP, ERR_OWN_PARTIAL_MOVE, ERR_OWN_UNINIT,
    ERR_OWN_USE_AFTER_MOVE, analyze_cfg_ownership,
};
use crate::mir_ssa_optimizer::{
    BinOp as MirBinOp, BlockId, LocalId, MirFunction, Operand, OptStats, Rvalue, Terminator,
    optimize_mir,
};
use crate::pattern_decision_tree::{CtorSig, PatternCompileReport, TypeConstructors};
use crate::{FnDecl, Program, Type};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod cfg_lowering;
mod const_fold;
mod match_compile;
mod mir_lowering;
mod type_members;
pub use type_members::{
    MirInvariantHook, MirTypeMethod, MirTypeObligation, inject_construction_invariant_hooks,
    lower_and_optimize_mir_with_thir,
};
use self::cfg_lowering::{build_record_field_types, collect_fn_borrowed_params, lower_fn_to_cfg};
use self::const_fold::check_nested_const_folding_fn;
use self::match_compile::collect_and_compile_matches_block;
use self::mir_lowering::lower_fn_to_mir;
use crate::diagnostic_catalog_ssot::ERR_E_MEM_STACK_OVERFLOW;
const ERR_MIR_DIV_ZERO: &str = "E-MIR-DIV-ZERO";
const ERR_MIR_ENTRY: &str = "E-MIR-ENTRY";
const ERR_MIR_OPT: &str = "E-MIR-OPT";
const ERR_MIR_OVERFLOW: &str = "E-MIR-OVERFLOW";
const ERR_MIR_TYPE: &str = "E-MIR-TYPE";
const ERR_MIR_ZONE_A_HEAP_ALLOC: &str = "E-MIR-ZONE-A-HEAP-ALLOC";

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
    pub type_obligations: BTreeMap<String, Vec<MirTypeObligation>>,
    pub type_methods: BTreeMap<(String, String), MirTypeMethod>,
    pub construction_invariant_hooks: Vec<MirInvariantHook>,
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
    let borrowed_fn_params = collect_fn_borrowed_params(program, &record_fields, &enum_names);

    let mut functions: BTreeMap<String, MirCompiledFn> = BTreeMap::new();
    let mut diagnostics: Vec<MirDiagnostic> = Vec::new();
    let mut total_constants_folded: usize = 0;
    let mut total_dead_stmts_removed: usize = 0;

    for func in &program.functions {
        let compiled = compile_single_fn_to_mir(
            func,
            &ctors,
            &enum_discriminants,
            &record_fields,
            &enum_names,
            &borrowed_fn_params,
            &mut diagnostics,
        );
        total_constants_folded += compiled.opt_stats.constants_folded;
        total_dead_stmts_removed += compiled.opt_stats.dead_stmts_removed;
        functions.insert(func.name.clone(), compiled);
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
            if err_msg.starts_with(ERR_MIR_ZONE_A_HEAP_ALLOC) {
                let is_zone_b_collection = !design_has_heap_collection
                    && (err_msg.contains("`Vec<...>`")
                        || err_msg.contains("`BTreeMap<...>`")
                        || err_msg.contains("`BTreeSet<...>`"));
                if !is_zone_b_collection {
                    diagnostics.push(MirDiagnostic {
                            code: ERR_MIR_ZONE_A_HEAP_ALLOC.to_string(),
                            function: "<zone_a>".to_string(),
                            message: err_msg,
                            witness: Some("Zone A M0-ANF zero-allocation check".to_string()),
                            fix_hint: "Replace dynamic heap allocation with fixed-capacity core_m0 `Bounded*` types or move out of Zone A.".to_string(),
                        });
                }
            } else if err_msg.starts_with(ERR_E_MEM_STACK_OVERFLOW) {
                diagnostics.push(MirDiagnostic {
                        code: ERR_E_MEM_STACK_OVERFLOW.to_string(),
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

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let mut mir_program = MirProgram {
        functions,
        type_obligations: BTreeMap::new(),
        type_methods: BTreeMap::new(),
        construction_invariant_hooks: Vec::new(),
        total_constants_folded,
        total_dead_stmts_removed,
    };
    type_members::lower_record_members_into_mir(program, &mut mir_program, &mut diagnostics);
    if diagnostics.is_empty() {
        Ok(mir_program)
    } else {
        Err(diagnostics)
    }
}

// ============================================================================
pub(super) fn compile_single_fn_to_mir(
    func: &FnDecl,
    ctors: &TypeConstructors,
    enum_discriminants: &BTreeMap<(String, String), i128>,
    record_fields: &BTreeMap<String, Vec<Type>>,
    enum_names: &BTreeSet<String>,
    borrowed_fn_params: &BTreeMap<String, Vec<bool>>,
    diagnostics: &mut Vec<MirDiagnostic>,
) -> MirCompiledFn {
    let mut mir = lower_fn_to_mir(func, enum_discriminants);
    let mut opt_stats = match run_worklist_sccp_and_dce(&mut mir) {
        Ok(mut sccp_stats) => match optimize_mir(&mut mir) {
            Ok(post_stats) => {
                sccp_stats.constants_folded += post_stats.constants_folded;
                sccp_stats.copies_propagated += post_stats.copies_propagated;
                sccp_stats.dead_stmts_removed += post_stats.dead_stmts_removed;
                sccp_stats.unreachable_blocks_removed += post_stats.unreachable_blocks_removed;
                sccp_stats.warnings.extend(post_stats.warnings);
                sccp_stats
            }
            Err(err_msg) => {
                diagnostics.push(mir_error_to_diagnostic(&func.name, err_msg));
                sccp_stats
            }
        },
        Err(err_msg) => {
            diagnostics.push(mir_error_to_diagnostic(&func.name, err_msg));
            OptStats::default()
        }
    };

    check_nested_const_folding_fn(func, diagnostics);

    let cfg_nodes = lower_fn_to_cfg(func, record_fields, enum_names, borrowed_fn_params);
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

    let mut pattern_reports = Vec::new();
    let mut var_types = initial_var_types(func);
    collect_and_compile_matches_block(
        &func.body,
        &func.name,
        ctors,
        &mut var_types,
        &mut pattern_reports,
        &mut opt_stats.warnings,
        diagnostics,
    );

    MirCompiledFn {
        name: func.name.clone(),
        mir,
        opt_stats,
        ownership,
        pattern_reports,
    }
}

// Wave 19: Wegman-Zadeck Worklist SCCP + Unreachable Pruning + Worklist DCE
// ============================================================================

/// Monotone 3-level Wegman-Zadeck SCCP lattice: `Top < Const(v) < Bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SccpLattice {
    Top,
    ConstInt(i128),
    ConstBool(bool),
    Bottom,
}

impl SccpLattice {
    const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Top, x) | (x, Self::Top) => x,
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::ConstInt(a), Self::ConstInt(b)) if a == b => Self::ConstInt(a),
            (Self::ConstBool(a), Self::ConstBool(b)) if a == b => Self::ConstBool(a),
            _ => Self::Bottom,
        }
    }

    const fn as_const_operand(self) -> Option<Operand> {
        match self {
            Self::ConstInt(v) => Some(Operand::ConstInt(v)),
            Self::ConstBool(b) => Some(Operand::ConstBool(b)),
            Self::Top | Self::Bottom => None,
        }
    }
}

/// Runs Wegman-Zadeck Sparse Conditional Constant Propagation (SCCP) over a monotone
/// `Top < Const(v) < Bottom` worklist, prunes unreachable CFG basic blocks (emitting
/// `W-DEAD-CODE`), and eliminates dead assignments via a predecessor-driven worklist
/// backward liveness pass in `O(V + E)` deterministic `BTreeMap`/`BTreeSet`/`VecDeque` time.
pub fn run_worklist_sccp_and_dce(func: &mut MirFunction) -> Result<OptStats, String> {
    if !func.blocks.contains_key(&func.entry) {
        return Err(format!(
            "{ERR_MIR_ENTRY}: function `{}` is missing entry block {}",
            func.name, func.entry
        ));
    }

    let mut stats = OptStats::default();
    let func_name = func.name.clone();

    // 1. Single linear pre-index: def counts and sparse use-sites (`LocalId -> blocks`).
    let mut def_counts: BTreeMap<LocalId, usize> = BTreeMap::new();
    let mut use_sites: BTreeMap<LocalId, BTreeSet<BlockId>> = BTreeMap::new();
    let mut all_locals: BTreeSet<LocalId> = BTreeSet::new();

    for (&bb_id, block) in &func.blocks {
        for stmt in &block.stmts {
            *def_counts.entry(stmt.dst).or_insert(0) += 1;
            all_locals.insert(stmt.dst);
            sccp_record_rvalue_uses(&stmt.rhs, bb_id, &mut use_sites, &mut all_locals);
        }
        sccp_record_term_uses(block.term, bb_id, &mut use_sites, &mut all_locals);
    }

    // Parameters / external locals (0 defs) start at `Bottom` (overdefined).
    let mut lattice: BTreeMap<LocalId, SccpLattice> = BTreeMap::new();
    for local in all_locals {
        if def_counts.get(&local).copied().unwrap_or(0) == 0 {
            lattice.insert(local, SccpLattice::Bottom);
        } else {
            lattice.insert(local, SccpLattice::Top);
        }
    }

    // 2. Dual Wegman-Zadeck worklists (CFG edges + SSA value transitions).
    let mut sccp = SccpWorklistState {
        lattice,
        cfg_worklist: VecDeque::new(),
        ssa_worklist: VecDeque::new(),
        ssa_in_queue: BTreeSet::new(),
        executable_blocks: BTreeSet::new(),
        executable_edges: BTreeSet::new(),
    };
    sccp.cfg_worklist.push_back((None, func.entry));

    while !sccp.cfg_worklist.is_empty() || !sccp.ssa_worklist.is_empty() {
        while let Some((_from, bb_id)) = sccp.cfg_worklist.pop_front() {
            if !func.blocks.contains_key(&bb_id) {
                continue;
            }
            sccp.executable_blocks.insert(bb_id);
            sccp.eval_block(func, &func_name, bb_id)?;
        }

        while let Some(local) = sccp.ssa_worklist.pop_front() {
            sccp.ssa_in_queue.remove(&local);
            let Some(blocks_using) = use_sites.get(&local) else {
                continue;
            };
            for &use_bb in blocks_using {
                if sccp.executable_blocks.contains(&use_bb) {
                    sccp.eval_block(func, &func_name, use_bb)?;
                }
            }
        }
    }

    let lattice = sccp.lattice;
    let executable_blocks = sccp.executable_blocks;

    // 3. Prune unreachable basic blocks discovered by SCCP.
    let unreachable: Vec<BlockId> = func
        .blocks
        .keys()
        .copied()
        .filter(|id| !executable_blocks.contains(id))
        .collect();
    for bb_id in unreachable {
        func.blocks.remove(&bb_id);
        stats.unreachable_blocks_removed += 1;
        stats.warnings.push(format!(
            "W-DEAD-CODE: unreachable basic block {bb_id} removed in function `{func_name}`"
        ));
    }

    // 4. Materialize proven constants into statements and terminators.
    for (&bb_id, block) in &mut func.blocks {
        for stmt in &mut block.stmts {
            match &mut stmt.rhs {
                Rvalue::Use(op) => {
                    if let Operand::Local(id) = *op
                        && let Some(const_op) = lattice
                            .get(&id)
                            .copied()
                            .and_then(SccpLattice::as_const_operand)
                    {
                        *op = const_op;
                        stats.copies_propagated += 1;
                    }
                }
                Rvalue::Binary(op, lhs, rhs) => {
                    if let Operand::Local(id) = *lhs
                        && let Some(const_op) = lattice
                            .get(&id)
                            .copied()
                            .and_then(SccpLattice::as_const_operand)
                    {
                        *lhs = const_op;
                        stats.copies_propagated += 1;
                    }
                    if let Operand::Local(id) = *rhs
                        && let Some(const_op) = lattice
                            .get(&id)
                            .copied()
                            .and_then(SccpLattice::as_const_operand)
                    {
                        *rhs = const_op;
                        stats.copies_propagated += 1;
                    }
                    let lv = sccp_operand_const(*lhs);
                    let rv = sccp_operand_const(*rhs);
                    if let Some(folded) =
                        sccp_eval_binary(*op, lv, rv, &func_name, bb_id, stmt.dst)?
                            .as_const_operand()
                    {
                        stmt.rhs = Rvalue::Use(folded);
                        stats.constants_folded += 1;
                    }
                }
                other => other.visit_operands_mut(|operand| {
                    if let Operand::Local(id) = *operand
                        && let Some(value) = lattice
                            .get(&id)
                            .copied()
                            .and_then(SccpLattice::as_const_operand)
                    {
                        *operand = value;
                        stats.copies_propagated += 1;
                    }
                }),
            }
        }

        match &mut block.term {
            Terminator::Return(op) => {
                if let Operand::Local(id) = *op
                    && let Some(const_op) = lattice
                        .get(&id)
                        .copied()
                        .and_then(SccpLattice::as_const_operand)
                {
                    *op = const_op;
                    stats.copies_propagated += 1;
                }
            }
            Terminator::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                if let Operand::Local(id) = *cond
                    && let Some(const_op) = lattice
                        .get(&id)
                        .copied()
                        .and_then(SccpLattice::as_const_operand)
                {
                    *cond = const_op;
                    stats.copies_propagated += 1;
                }
                match *cond {
                    Operand::ConstBool(true) => {
                        block.term = Terminator::Goto(*then_bb);
                        stats.constants_folded += 1;
                    }
                    Operand::ConstBool(false) => {
                        block.term = Terminator::Goto(*else_bb);
                        stats.constants_folded += 1;
                    }
                    Operand::ConstInt(val) => {
                        return Err(format!(
                            "{ERR_MIR_TYPE}: branch condition in `{func_name}` ({bb_id}) must be bool, found integer {val}"
                        ));
                    }
                    Operand::Local(_) if *then_bb == *else_bb => {
                        block.term = Terminator::Goto(*then_bb);
                    }
                    Operand::Local(_) => {}
                }
            }
            Terminator::Goto(_) => {}
        }
    }

    // 5. Predecessor-driven worklist backward liveness & dead assignment elimination (DCE).
    sccp_worklist_dce(func, &mut stats);

    Ok(stats)
}

struct SccpWorklistState {
    lattice: BTreeMap<LocalId, SccpLattice>,
    cfg_worklist: VecDeque<(Option<BlockId>, BlockId)>,
    ssa_worklist: VecDeque<LocalId>,
    ssa_in_queue: BTreeSet<LocalId>,
    executable_blocks: BTreeSet<BlockId>,
    executable_edges: BTreeSet<(BlockId, BlockId)>,
}

impl SccpWorklistState {
    fn eval_block(
        &mut self,
        func: &MirFunction,
        func_name: &str,
        bb_id: BlockId,
    ) -> Result<(), String> {
        let Some(block) = func.blocks.get(&bb_id) else {
            return Ok(());
        };

        let mut local_env: BTreeMap<LocalId, SccpLattice> = BTreeMap::new();

        for stmt in &block.stmts {
            let val = match &stmt.rhs {
                Rvalue::Use(op) => sccp_lookup_operand(*op, &local_env, &self.lattice),
                Rvalue::Binary(op, lhs, rhs) => {
                    let lv = sccp_lookup_operand(*lhs, &local_env, &self.lattice);
                    let rv = sccp_lookup_operand(*rhs, &local_env, &self.lattice);
                    sccp_eval_binary(*op, lv, rv, func_name, bb_id, stmt.dst)?
                }
                Rvalue::Call { .. }
                | Rvalue::Perform { .. }
                | Rvalue::Construct { .. }
                | Rvalue::Project { .. } => SccpLattice::Bottom,
            };

            local_env.insert(stmt.dst, val);
            let prev = self
                .lattice
                .get(&stmt.dst)
                .copied()
                .unwrap_or(SccpLattice::Top);
            let merged = prev.meet(val);
            if merged != prev {
                self.lattice.insert(stmt.dst, merged);
                if self.ssa_in_queue.insert(stmt.dst) {
                    self.ssa_worklist.push_back(stmt.dst);
                }
            }
        }

        match block.term {
            Terminator::Return(_) => {}
            Terminator::Goto(target) => {
                if self.executable_edges.insert((bb_id, target)) {
                    self.cfg_worklist.push_back((Some(bb_id), target));
                }
            }
            Terminator::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                let cond_val = sccp_lookup_operand(cond, &local_env, &self.lattice);
                match cond_val {
                    SccpLattice::ConstBool(true) => {
                        if self.executable_edges.insert((bb_id, then_bb)) {
                            self.cfg_worklist.push_back((Some(bb_id), then_bb));
                        }
                    }
                    SccpLattice::ConstBool(false) => {
                        if self.executable_edges.insert((bb_id, else_bb)) {
                            self.cfg_worklist.push_back((Some(bb_id), else_bb));
                        }
                    }
                    SccpLattice::ConstInt(val) => {
                        return Err(format!(
                            "{ERR_MIR_TYPE}: branch condition in `{func_name}` ({bb_id}) must be bool, found integer {val}"
                        ));
                    }
                    SccpLattice::Bottom => {
                        if self.executable_edges.insert((bb_id, then_bb)) {
                            self.cfg_worklist.push_back((Some(bb_id), then_bb));
                        }
                        if self.executable_edges.insert((bb_id, else_bb)) {
                            self.cfg_worklist.push_back((Some(bb_id), else_bb));
                        }
                    }
                    SccpLattice::Top => {}
                }
            }
        }

        Ok(())
    }
}

fn sccp_lookup_operand(
    op: Operand,
    local_env: &BTreeMap<LocalId, SccpLattice>,
    lattice: &BTreeMap<LocalId, SccpLattice>,
) -> SccpLattice {
    match op {
        Operand::ConstInt(v) => SccpLattice::ConstInt(v),
        Operand::ConstBool(b) => SccpLattice::ConstBool(b),
        Operand::Local(id) => local_env
            .get(&id)
            .copied()
            .or_else(|| lattice.get(&id).copied())
            .unwrap_or(SccpLattice::Top),
    }
}

const fn sccp_operand_const(op: Operand) -> SccpLattice {
    match op {
        Operand::ConstInt(v) => SccpLattice::ConstInt(v),
        Operand::ConstBool(b) => SccpLattice::ConstBool(b),
        Operand::Local(_) => SccpLattice::Bottom,
    }
}

fn sccp_eval_binary(
    op: MirBinOp,
    lhs: SccpLattice,
    rhs: SccpLattice,
    func_name: &str,
    bb_id: BlockId,
    dst: LocalId,
) -> Result<SccpLattice, String> {
    if op == MirBinOp::Div && rhs == SccpLattice::ConstInt(0) {
        return Err(format!(
            "{ERR_MIR_DIV_ZERO}: compile-time division by zero in `{func_name}` ({bb_id}) assigning {dst}"
        ));
    }

    match (lhs, rhs) {
        (SccpLattice::Bottom, _) | (_, SccpLattice::Bottom) => Ok(SccpLattice::Bottom),
        (SccpLattice::Top, _) | (_, SccpLattice::Top) => Ok(SccpLattice::Top),
        (SccpLattice::ConstInt(a), SccpLattice::ConstInt(b)) => match op {
            MirBinOp::Add | MirBinOp::Sub | MirBinOp::Mul | MirBinOp::Div => {
                let a_i64 = sccp_checked_i64(a, op, func_name, bb_id, dst)?;
                let b_i64 = sccp_checked_i64(b, op, func_name, bb_id, dst)?;
                let res = match op {
                    MirBinOp::Add => a_i64.checked_add(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_MIR_OVERFLOW}: compile-time i64 addition overflow ({a_i64} + {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    MirBinOp::Sub => a_i64.checked_sub(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_MIR_OVERFLOW}: compile-time i64 subtraction overflow ({a_i64} - {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    MirBinOp::Mul => a_i64.checked_mul(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_MIR_OVERFLOW}: compile-time i64 multiplication overflow ({a_i64} * {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    MirBinOp::Div => a_i64.checked_div(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_MIR_OVERFLOW}: compile-time i64 division overflow ({a_i64} / {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    MirBinOp::Eq | MirBinOp::Lt | MirBinOp::Gt => return Ok(SccpLattice::Bottom),
                };
                Ok(SccpLattice::ConstInt(i128::from(res)))
            }
            MirBinOp::Eq => Ok(SccpLattice::ConstBool(a == b)),
            MirBinOp::Lt => Ok(SccpLattice::ConstBool(a < b)),
            MirBinOp::Gt => Ok(SccpLattice::ConstBool(a > b)),
        },
        (SccpLattice::ConstBool(a), SccpLattice::ConstBool(b)) => match op {
            MirBinOp::Eq => Ok(SccpLattice::ConstBool(a == b)),
            _ => Err(format!(
                "{ERR_MIR_TYPE}: operator `{op}` is invalid for bool operands in `{func_name}` ({bb_id}) assigning {dst}"
            )),
        },
        (SccpLattice::ConstInt(_), SccpLattice::ConstBool(_))
        | (SccpLattice::ConstBool(_), SccpLattice::ConstInt(_)) => Err(format!(
            "{ERR_MIR_TYPE}: mismatched operand types for `{op}` in `{func_name}` ({bb_id}) assigning {dst}"
        )),
    }
}

fn sccp_checked_i64(
    val: i128,
    op: MirBinOp,
    func_name: &str,
    bb_id: BlockId,
    dst: LocalId,
) -> Result<i64, String> {
    i64::try_from(val).map_err(|_| {
        format!(
            "{ERR_MIR_OVERFLOW}: compile-time i64 range overflow for operand {val} in `{op}` inside `{func_name}` ({bb_id}) assigning {dst} (valid range {}..={})",
            i64::MIN,
            i64::MAX
        )
    })
}

fn sccp_record_operand_use(
    op: Operand,
    bb_id: BlockId,
    use_sites: &mut BTreeMap<LocalId, BTreeSet<BlockId>>,
    all_locals: &mut BTreeSet<LocalId>,
) {
    if let Operand::Local(id) = op {
        all_locals.insert(id);
        use_sites.entry(id).or_default().insert(bb_id);
    }
}

fn sccp_record_rvalue_uses(
    rhs: &Rvalue,
    bb_id: BlockId,
    use_sites: &mut BTreeMap<LocalId, BTreeSet<BlockId>>,
    all_locals: &mut BTreeSet<LocalId>,
) {
    rhs.visit_operands(|operand| sccp_record_operand_use(operand, bb_id, use_sites, all_locals));
}

fn sccp_record_term_uses(
    term: Terminator,
    bb_id: BlockId,
    use_sites: &mut BTreeMap<LocalId, BTreeSet<BlockId>>,
    all_locals: &mut BTreeSet<LocalId>,
) {
    match term {
        Terminator::Return(op) | Terminator::Branch { cond: op, .. } => {
            sccp_record_operand_use(op, bb_id, use_sites, all_locals);
        }
        Terminator::Goto(_) => {}
    }
}

fn sccp_term_succs(term: Terminator) -> Vec<BlockId> {
    match term {
        Terminator::Return(_) => Vec::new(),
        Terminator::Goto(target) => vec![target],
        Terminator::Branch {
            then_bb, else_bb, ..
        } => {
            if then_bb == else_bb {
                vec![then_bb]
            } else {
                vec![then_bb, else_bb]
            }
        }
    }
}

fn sccp_collect_rvalue_locals(rhs: &Rvalue, out: &mut BTreeSet<LocalId>) {
    rhs.visit_operands(|operand| {
        if let Operand::Local(id) = operand {
            out.insert(id);
        }
    });
}

fn sccp_collect_term_locals(term: Terminator, out: &mut BTreeSet<LocalId>) {
    match term {
        Terminator::Return(Operand::Local(id))
        | Terminator::Branch {
            cond: Operand::Local(id),
            ..
        } => {
            out.insert(id);
        }
        Terminator::Return(_) | Terminator::Branch { .. } | Terminator::Goto(_) => {}
    }
}

/// Predecessor-driven worklist backward liveness and dead assignment elimination.
fn sccp_worklist_dce(func: &mut MirFunction, stats: &mut OptStats) {
    let mut preds: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
    let mut live_in: BTreeMap<BlockId, BTreeSet<LocalId>> = BTreeMap::new();
    let mut live_out: BTreeMap<BlockId, BTreeSet<LocalId>> = BTreeMap::new();

    for (&bb_id, block) in &func.blocks {
        preds.entry(bb_id).or_default();
        live_in.insert(bb_id, BTreeSet::new());
        live_out.insert(bb_id, BTreeSet::new());
        for succ in sccp_term_succs(block.term) {
            if func.blocks.contains_key(&succ) {
                preds.entry(succ).or_default().push(bb_id);
            }
        }
    }

    let mut worklist: VecDeque<BlockId> = VecDeque::new();
    let mut in_queue: BTreeSet<BlockId> = BTreeSet::new();
    for &bb_id in func.blocks.keys().rev() {
        worklist.push_back(bb_id);
        in_queue.insert(bb_id);
    }

    while let Some(bb_id) = worklist.pop_front() {
        in_queue.remove(&bb_id);
        let Some(block) = func.blocks.get(&bb_id) else {
            continue;
        };

        let mut out_set: BTreeSet<LocalId> = BTreeSet::new();
        for succ in sccp_term_succs(block.term) {
            if let Some(succ_in) = live_in.get(&succ) {
                out_set.extend(succ_in.iter().copied());
            }
        }

        let mut in_set = out_set.clone();
        sccp_collect_term_locals(block.term, &mut in_set);
        for stmt in block.stmts.iter().rev() {
            if in_set.remove(&stmt.dst) || stmt.rhs.must_preserve() {
                sccp_collect_rvalue_locals(&stmt.rhs, &mut in_set);
            }
        }

        live_out.insert(bb_id, out_set);
        if live_in.get(&bb_id) != Some(&in_set) {
            live_in.insert(bb_id, in_set);
            if let Some(bb_preds) = preds.get(&bb_id) {
                for &pred in bb_preds {
                    if in_queue.insert(pred) {
                        worklist.push_back(pred);
                    }
                }
            }
        }
    }

    // Single linear sweep removing dead assignments across all remaining blocks.
    for (&bb_id, block) in &mut func.blocks {
        let mut live = live_out.get(&bb_id).cloned().unwrap_or_default();
        sccp_collect_term_locals(block.term, &mut live);

        let mut keep = vec![false; block.stmts.len()];
        for (idx, stmt) in block.stmts.iter().enumerate().rev() {
            if live.remove(&stmt.dst) || stmt.rhs.must_preserve() {
                keep[idx] = true;
                sccp_collect_rvalue_locals(&stmt.rhs, &mut live);
            }
        }

        let mut new_stmts = Vec::with_capacity(block.stmts.len());
        let mut removed = 0usize;
        for (idx, stmt) in block.stmts.iter().cloned().enumerate() {
            if keep.get(idx).copied().unwrap_or(false) {
                new_stmts.push(stmt);
            } else {
                removed += 1;
            }
        }
        if removed > 0 {
            block.stmts = new_stmts;
            stats.dead_stmts_removed += removed;
        }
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
        Type::Fn { params, ret } => {
            params.iter().any(type_uses_dynamic_collection) || type_uses_dynamic_collection(ret)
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

    if err_msg.starts_with(ERR_MIR_DIV_ZERO) {
        return Some("divisor = 0".to_string());
    }

    None
}

fn mir_error_to_diagnostic(func_name: &str, err_msg: String) -> MirDiagnostic {
    let code = err_msg
        .split(':')
        .next()
        .filter(|prefix| prefix.starts_with("E-"))
        .unwrap_or(ERR_MIR_OPT)
        .to_string();

    let witness = extract_mir_error_witness(&err_msg);

    let fix_hint = match code.as_str() {
        ERR_MIR_DIV_ZERO | ERR_MIR_CONST_DIV_ZERO => {
            "Ensure the divisor is proven non-zero before dividing.".to_string()
        }
        ERR_MIR_OVERFLOW | ERR_MIR_CONST_OVERFLOW => {
            "Keep compile-time arithmetic operands and results within signed bounds.".to_string()
        }
        ERR_MIR_TYPE => {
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
// Part 4: P-1 Stage 4 MIR/M0-ANF Lowering (Submodule)
// ============================================================================

#[path = "../../passes/mir_pass.rs"]
mod p1_mir_pass;
pub use p1_mir_pass::*;

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests;
