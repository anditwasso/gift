// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Typed MIR / SSA Middle-End IR and Fixed-Point Optimizer.
//!
//! Provides a pure-`std`, zero-`unsafe`, deterministic (`BTreeMap`/`BTreeSet`)
//! middle-end optimizer with:
//!
//!   Fixed-point constant folding with compile-time `i64` overflow & division-by-zero detection
//!
//!   Global SSA + local intra-block copy & constant propagation
//!
//!   Constant & degenerate branch folding
//!
//!   BFS reachability pruning with `W-DEAD-CODE` diagnostics
//!
//!   Full-CFG backward liveness analysis and dead-code elimination (DCE)

#![forbid(unsafe_code)]

const ERR_E_MIR_DIV_ZERO: &str = "E-MIR-DIV-ZERO";
const ERR_E_MIR_ENTRY: &str = "E-MIR-ENTRY";
const ERR_E_MIR_INTERNAL: &str = "E-MIR-INTERNAL";
const ERR_E_MIR_OVERFLOW: &str = "E-MIR-OVERFLOW";
const ERR_E_MIR_TYPE: &str = "E-MIR-TYPE";

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Identifier for a local SSA/MIR register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

impl fmt::Display for LocalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "_{}", self.0)
    }
}

/// Identifier for a basic block in a control-flow graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bb{}", self.0)
    }
}

/// Binary operators supported by Typed MIR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Lt,
    Gt,
}

impl fmt::Display for BinOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sym = match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Eq => "==",
            Self::Lt => "<",
            Self::Gt => ">",
        };
        f.write_str(sym)
    }
}

/// An operand in a MIR statement or terminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Operand {
    ConstInt(i128),
    ConstBool(bool),
    Local(LocalId),
}

/// Right-hand side of a MIR assignment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rvalue {
    Use(Operand),
    Binary(BinOp, Operand, Operand),
    Call {
        callee: String,
        args: Vec<Operand>,
    },
    Perform {
        effect: String,
        operation: String,
        args: Vec<Operand>,
    },
    Construct {
        type_name: String,
        fields: Vec<(String, Operand)>,
    },
    Project {
        target: Operand,
        field: String,
    },
}

impl Rvalue {
    /// Effects and checked arithmetic failures remain observable until proven absent.
    pub fn must_preserve(&self) -> bool {
        matches!(
            self,
            Self::Call { .. }
                | Self::Perform { .. }
                | Self::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, _, _)
        )
    }

    /// Visits every used operand in source evaluation order.
    pub fn visit_operands(&self, mut visit: impl FnMut(Operand)) {
        match self {
            Self::Use(op) | Self::Project { target: op, .. } => visit(*op),
            Self::Binary(_, lhs, rhs) => {
                visit(*lhs);
                visit(*rhs);
            }
            Self::Call { args, .. } | Self::Perform { args, .. } => {
                for arg in args {
                    visit(*arg);
                }
            }
            Self::Construct { fields, .. } => {
                for (_, value) in fields {
                    visit(*value);
                }
            }
        }
    }

    /// Rewrites operand values without changing the operation or its identity.
    pub fn visit_operands_mut(&mut self, mut visit: impl FnMut(&mut Operand)) {
        match self {
            Self::Use(op) | Self::Project { target: op, .. } => visit(op),
            Self::Binary(_, lhs, rhs) => {
                visit(lhs);
                visit(rhs);
            }
            Self::Call { args, .. } | Self::Perform { args, .. } => {
                for arg in args {
                    visit(arg);
                }
            }
            Self::Construct { fields, .. } => {
                for (_, value) in fields {
                    visit(value);
                }
            }
        }
    }
}

/// A single MIR assignment statement (`dst = rhs`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MirStmt {
    pub dst: LocalId,
    pub rhs: Rvalue,
}

/// Control-flow terminator ending a basic block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Terminator {
    Return(Operand),
    Goto(BlockId),
    Branch {
        cond: Operand,
        then_bb: BlockId,
        else_bb: BlockId,
    },
}

/// A basic block containing straight-line statements and a single terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub stmts: Vec<MirStmt>,
    pub term: Terminator,
}

/// A MIR function represented as a deterministic CFG of basic blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirFunction {
    pub name: String,
    pub blocks: BTreeMap<BlockId, BasicBlock>,
    pub entry: BlockId,
}

/// Statistics and warnings emitted by [`optimize_mir`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptStats {
    pub constants_folded: usize,
    pub copies_propagated: usize,
    pub dead_stmts_removed: usize,
    pub unreachable_blocks_removed: usize,
    pub warnings: Vec<String>,
}

/// Runs the fixed-point MIR/SSA optimization pipeline on `func`.
///
/// Passes executed to convergence:
///
///   Branch folding (`Branch { cond: ConstBool(b), .. }` -> `Goto`)
///
///   BFS reachability pruning (emitting `W-DEAD-CODE` warnings)
///
///   Global SSA + local intra-block copy & constant propagation
///
///   Constant folding with compile-time `i64` overflow & division-by-zero errors
///
///   Post-fold branch folding & reachability pruning
///
///   Full-CFG backward liveness analysis and dead-code elimination (DCE)
pub fn optimize_mir(func: &mut MirFunction) -> Result<OptStats, String> {
    if !func.blocks.contains_key(&func.entry) {
        return Err(format!(
            "{ERR_E_MIR_ENTRY}: function `{}` is missing entry block {}",
            func.name, func.entry
        ));
    }

    let mut stats = OptStats::default();

    loop {
        let mut changed = false;

        if fold_branches(func, &mut stats)? {
            changed = true;
        }

        if prune_unreachable_blocks(func, &mut stats) {
            changed = true;
        }

        if propagate_copies(func, &mut stats) {
            changed = true;
        }

        if fold_constants(func, &mut stats)? {
            changed = true;
        }

        if fold_branches(func, &mut stats)? {
            changed = true;
        }

        if prune_unreachable_blocks(func, &mut stats) {
            changed = true;
        }

        if eliminate_dead_code(func, &mut stats) {
            changed = true;
        }

        if !changed {
            break;
        }
    }

    Ok(stats)
}

/// Folds constant branch conditions and degenerate branches (`then_bb == else_bb`).
fn fold_branches(func: &mut MirFunction, stats: &mut OptStats) -> Result<bool, String> {
    let mut changed = false;
    let func_name = func.name.clone();

    for (&bb_id, block) in &mut func.blocks {
        if let Terminator::Branch {
            cond,
            then_bb,
            else_bb,
        } = block.term
        {
            match cond {
                Operand::ConstBool(true) => {
                    block.term = Terminator::Goto(then_bb);
                    stats.constants_folded += 1;
                    changed = true;
                }
                Operand::ConstBool(false) => {
                    block.term = Terminator::Goto(else_bb);
                    stats.constants_folded += 1;
                    changed = true;
                }
                Operand::ConstInt(val) => {
                    return Err(format!(
                        "{ERR_E_MIR_TYPE}: branch condition in `{func_name}` ({bb_id}) must be bool, found integer {val}"
                    ));
                }
                Operand::Local(_) => {
                    if then_bb == else_bb {
                        block.term = Terminator::Goto(then_bb);
                        changed = true;
                    }
                }
            }
        }
    }

    Ok(changed)
}

/// Performs BFS from `func.entry` and removes all unreachable basic blocks,
/// emitting a `W-DEAD-CODE` warning for each pruned block.
fn prune_unreachable_blocks(func: &mut MirFunction, stats: &mut OptStats) -> bool {
    let mut reachable: BTreeSet<BlockId> = BTreeSet::new();
    let mut queue: VecDeque<BlockId> = VecDeque::new();

    if func.blocks.contains_key(&func.entry) {
        reachable.insert(func.entry);
        queue.push_back(func.entry);
    }

    while let Some(bb_id) = queue.pop_front() {
        let Some(block) = func.blocks.get(&bb_id) else {
            continue;
        };
        for succ in terminator_successors(block.term) {
            if func.blocks.contains_key(&succ) && reachable.insert(succ) {
                queue.push_back(succ);
            }
        }
    }

    let unreachable: Vec<BlockId> = func
        .blocks
        .keys()
        .copied()
        .filter(|id| !reachable.contains(id))
        .collect();

    if unreachable.is_empty() {
        return false;
    }

    for bb_id in unreachable {
        func.blocks.remove(&bb_id);
        stats.unreachable_blocks_removed += 1;
        stats.warnings.push(format!(
            "W-DEAD-CODE: unreachable basic block {} removed in function `{}`",
            bb_id, func.name
        ));
    }

    true
}

/// Propagates SSA-global single-definition copies/constants and local intra-block copies.
fn propagate_copies(func: &mut MirFunction, stats: &mut OptStats) -> bool {
    // Count definitions per local across all reachable blocks to identify SSA locals.
    let mut def_counts: BTreeMap<LocalId, usize> = BTreeMap::new();
    for block in func.blocks.values() {
        for stmt in &block.stmts {
            *def_counts.entry(stmt.dst).or_insert(0) += 1;
        }
    }

    // Build global SSA copy map for single-definition locals whose RHS is a constant
    // or another single-def/parameter local.
    let mut raw_ssa_copies: BTreeMap<LocalId, Operand> = BTreeMap::new();
    for block in func.blocks.values() {
        for stmt in &block.stmts {
            if def_counts.get(&stmt.dst).copied().unwrap_or(0) != 1 {
                continue;
            }
            if let Rvalue::Use(op) = stmt.rhs {
                let valid_target = match op {
                    Operand::ConstInt(_) | Operand::ConstBool(_) => true,
                    Operand::Local(src) => {
                        src != stmt.dst && def_counts.get(&src).copied().unwrap_or(0) <= 1
                    }
                };
                if valid_target {
                    raw_ssa_copies.insert(stmt.dst, op);
                }
            }
        }
    }

    // Resolve chains in the SSA copy map while breaking any copy cycles cleanly.
    let mut ssa_copies: BTreeMap<LocalId, Operand> = BTreeMap::new();
    for &local in raw_ssa_copies.keys() {
        if let Some(resolved) = resolve_ssa_copy(local, &raw_ssa_copies)
            && resolved != Operand::Local(local)
        {
            ssa_copies.insert(local, resolved);
        }
    }

    let mut changed = false;

    for block in func.blocks.values_mut() {
        let mut local_copies: BTreeMap<LocalId, Operand> = BTreeMap::new();

        for stmt in &mut block.stmts {
            let mut stmt_changed = false;
            match &mut stmt.rhs {
                Rvalue::Use(op) => {
                    if let Some(replacement) = lookup_copy(*op, &local_copies, &ssa_copies)
                        && replacement != Operand::Local(stmt.dst)
                    {
                        *op = replacement;
                        stats.copies_propagated += 1;
                        stmt_changed = true;
                    }
                }
                Rvalue::Binary(_, lhs, rhs) => {
                    if let Some(replacement) = lookup_copy(*lhs, &local_copies, &ssa_copies) {
                        *lhs = replacement;
                        stats.copies_propagated += 1;
                        stmt_changed = true;
                    }
                    if let Some(replacement) = lookup_copy(*rhs, &local_copies, &ssa_copies) {
                        *rhs = replacement;
                        stats.copies_propagated += 1;
                        stmt_changed = true;
                    }
                }
                other => other.visit_operands_mut(|op| {
                    if let Some(replacement) = lookup_copy(*op, &local_copies, &ssa_copies) {
                        *op = replacement;
                        stats.copies_propagated += 1;
                        stmt_changed = true;
                    }
                }),
            }

            if stmt_changed {
                changed = true;
            }

            // Invalidate any local mapping overwritten or referencing `stmt.dst`.
            let dst = stmt.dst;
            local_copies.retain(|k, v| *k != dst && *v != Operand::Local(dst));

            // Record intra-block copy if this statement is a simple `Use`.
            if let Rvalue::Use(op) = stmt.rhs
                && op != Operand::Local(dst)
            {
                local_copies.insert(dst, op);
            }
        }

        match &mut block.term {
            Terminator::Return(op) | Terminator::Branch { cond: op, .. } => {
                if let Some(replacement) = lookup_copy(*op, &local_copies, &ssa_copies) {
                    *op = replacement;
                    stats.copies_propagated += 1;
                    changed = true;
                }
            }
            Terminator::Goto(_) => {}
        }
    }

    changed
}

/// Follows a chain in `raw_copies` until a non-copy root is reached, returning `None` on cycles.
fn resolve_ssa_copy(start: LocalId, raw_copies: &BTreeMap<LocalId, Operand>) -> Option<Operand> {
    let mut visited: BTreeSet<LocalId> = BTreeSet::new();
    let mut current = start;
    visited.insert(current);

    loop {
        let next = *raw_copies.get(&current)?;
        match next {
            Operand::ConstInt(_) | Operand::ConstBool(_) => return Some(next),
            Operand::Local(next_local) => {
                if !visited.insert(next_local) {
                    // Cycle detected: do not substitute.
                    return None;
                }
                if raw_copies.contains_key(&next_local) {
                    current = next_local;
                } else {
                    return Some(next);
                }
            }
        }
    }
}

/// Looks up a copy replacement for `op`, prioritizing intra-block mappings over SSA mappings.
fn lookup_copy(
    op: Operand,
    local_copies: &BTreeMap<LocalId, Operand>,
    ssa_copies: &BTreeMap<LocalId, Operand>,
) -> Option<Operand> {
    let Operand::Local(local) = op else {
        return None;
    };
    let candidate = local_copies
        .get(&local)
        .copied()
        .or_else(|| ssa_copies.get(&local).copied())?;
    if candidate != op {
        Some(candidate)
    } else {
        None
    }
}

/// Evaluates constant binary expressions, detecting compile-time `i64` overflow,
/// division by zero, and constant type mismatches as hard errors.
fn fold_constants(func: &mut MirFunction, stats: &mut OptStats) -> Result<bool, String> {
    let mut changed = false;
    let func_name = func.name.clone();

    for (&bb_id, block) in &mut func.blocks {
        for stmt in &mut block.stmts {
            let Rvalue::Binary(op, lhs, rhs) = stmt.rhs else {
                continue;
            };

            // Catch division by literal zero even if the dividend is a non-constant local.
            if op == BinOp::Div && rhs == Operand::ConstInt(0) {
                return Err(format!(
                    "{ERR_E_MIR_DIV_ZERO}: compile-time division by zero in `{func_name}` ({bb_id}) assigning {}",
                    stmt.dst
                ));
            }

            if let Some(folded) = eval_const_binary(op, lhs, rhs, &func_name, bb_id, stmt.dst)? {
                stmt.rhs = Rvalue::Use(folded);
                stats.constants_folded += 1;
                changed = true;
            }
        }
    }

    Ok(changed)
}

/// Evaluates a binary operation when both operands are constants.
/// Returns `Ok(None)` if either operand is a runtime `Local`.
fn eval_const_binary(
    op: BinOp,
    lhs: Operand,
    rhs: Operand,
    func_name: &str,
    bb_id: BlockId,
    dst: LocalId,
) -> Result<Option<Operand>, String> {
    match (lhs, rhs) {
        (Operand::Local(_), _) | (_, Operand::Local(_)) => Ok(None),

        (Operand::ConstInt(a), Operand::ConstInt(b)) => match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                let a_i64 = to_checked_i64(a, op, func_name, bb_id, dst)?;
                let b_i64 = to_checked_i64(b, op, func_name, bb_id, dst)?;

                let result = match op {
                    BinOp::Add => a_i64.checked_add(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_E_MIR_OVERFLOW}: compile-time i64 addition overflow ({a_i64} + {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    BinOp::Sub => a_i64.checked_sub(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_E_MIR_OVERFLOW}: compile-time i64 subtraction overflow ({a_i64} - {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    BinOp::Mul => a_i64.checked_mul(b_i64).ok_or_else(|| {
                        format!(
                            "{ERR_E_MIR_OVERFLOW}: compile-time i64 multiplication overflow ({a_i64} * {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                        )
                    })?,
                    BinOp::Div => {
                        if b_i64 == 0 {
                            return Err(format!(
                                "{ERR_E_MIR_DIV_ZERO}: compile-time division by zero ({a_i64} / 0) in `{func_name}` ({bb_id}) assigning {dst}"
                            ));
                        }
                        a_i64.checked_div(b_i64).ok_or_else(|| {
                            format!(
                                "{ERR_E_MIR_OVERFLOW}: compile-time i64 division overflow ({a_i64} / {b_i64}) in `{func_name}` ({bb_id}) assigning {dst}"
                            )
                        })?
                    }
                    BinOp::Eq | BinOp::Lt | BinOp::Gt => {
                        return Err(format!(
                            "{ERR_E_MIR_INTERNAL}: unexpected comparison operator `{op}` in arithmetic folder for `{func_name}` ({bb_id}) assigning {dst}"
                        ));
                    }
                };

                Ok(Some(Operand::ConstInt(i128::from(result))))
            }
            BinOp::Eq => Ok(Some(Operand::ConstBool(a == b))),
            BinOp::Lt => Ok(Some(Operand::ConstBool(a < b))),
            BinOp::Gt => Ok(Some(Operand::ConstBool(a > b))),
        },

        (Operand::ConstBool(a), Operand::ConstBool(b)) => match op {
            BinOp::Eq => Ok(Some(Operand::ConstBool(a == b))),
            _ => Err(format!(
                "{ERR_E_MIR_TYPE}: operator `{op}` is invalid for bool operands in `{func_name}` ({bb_id}) assigning {dst}"
            )),
        },

        (Operand::ConstInt(_), Operand::ConstBool(_))
        | (Operand::ConstBool(_), Operand::ConstInt(_)) => Err(format!(
            "{ERR_E_MIR_TYPE}: mismatched operand types for `{op}` in `{func_name}` ({bb_id}) assigning {dst}"
        )),
    }
}

fn to_checked_i64(
    val: i128,
    op: BinOp,
    func_name: &str,
    bb_id: BlockId,
    dst: LocalId,
) -> Result<i64, String> {
    i64::try_from(val).map_err(|_| {
        format!(
            "{ERR_E_MIR_OVERFLOW}: compile-time i64 range overflow for operand {val} in `{op}` inside `{func_name}` ({bb_id}) assigning {dst} (valid range {}..={})",
            i64::MIN,
            i64::MAX
        )
    })
}

/// Runs full-CFG backward liveness analysis (faint-variable fixed point)
/// and eliminates all dead statements.
fn eliminate_dead_code(func: &mut MirFunction, stats: &mut OptStats) -> bool {
    let block_ids: Vec<BlockId> = func.blocks.keys().copied().collect();
    let mut live_in: BTreeMap<BlockId, BTreeSet<LocalId>> = BTreeMap::new();
    let mut live_out: BTreeMap<BlockId, BTreeSet<LocalId>> = BTreeMap::new();

    for &bb_id in &block_ids {
        live_in.insert(bb_id, BTreeSet::new());
        live_out.insert(bb_id, BTreeSet::new());
    }

    // Iterate backward liveness equations to least fixed point.
    loop {
        let mut liveness_changed = false;

        for &bb_id in block_ids.iter().rev() {
            let Some(block) = func.blocks.get(&bb_id) else {
                continue;
            };

            let mut out_set: BTreeSet<LocalId> = BTreeSet::new();
            for succ in terminator_successors(block.term) {
                if let Some(succ_in) = live_in.get(&succ) {
                    out_set.extend(succ_in.iter().copied());
                }
            }

            let mut in_set = out_set.clone();
            collect_terminator_locals(block.term, &mut in_set);

            for stmt in block.stmts.iter().rev() {
                if in_set.contains(&stmt.dst) || stmt.rhs.must_preserve() {
                    in_set.remove(&stmt.dst);
                    collect_rvalue_locals(&stmt.rhs, &mut in_set);
                }
            }

            if live_out.get(&bb_id) != Some(&out_set) {
                live_out.insert(bb_id, out_set);
                liveness_changed = true;
            }
            if live_in.get(&bb_id) != Some(&in_set) {
                live_in.insert(bb_id, in_set);
                liveness_changed = true;
            }
        }

        if !liveness_changed {
            break;
        }
    }

    // Sweep dead statements from every block using the converged `live_out` sets.
    let mut any_removed = false;

    for (&bb_id, block) in &mut func.blocks {
        let mut live = live_out.get(&bb_id).cloned().unwrap_or_default();
        collect_terminator_locals(block.term, &mut live);

        let mut keep = vec![false; block.stmts.len()];
        for (idx, stmt) in block.stmts.iter().enumerate().rev() {
            if live.contains(&stmt.dst) || stmt.rhs.must_preserve() {
                keep[idx] = true;
                live.remove(&stmt.dst);
                collect_rvalue_locals(&stmt.rhs, &mut live);
            }
        }

        let mut new_stmts = Vec::with_capacity(block.stmts.len());
        let mut removed = 0usize;
        for (idx, stmt) in block.stmts.iter().cloned().enumerate() {
            if keep[idx] {
                new_stmts.push(stmt);
            } else {
                removed += 1;
            }
        }

        if removed > 0 {
            block.stmts = new_stmts;
            stats.dead_stmts_removed += removed;
            any_removed = true;
        }
    }

    any_removed
}

fn terminator_successors(term: Terminator) -> Vec<BlockId> {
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

fn collect_operand_local(op: Operand, set: &mut BTreeSet<LocalId>) {
    if let Operand::Local(local) = op {
        set.insert(local);
    }
}

fn collect_rvalue_locals(rhs: &Rvalue, set: &mut BTreeSet<LocalId>) {
    rhs.visit_operands(|operand| collect_operand_local(operand, set));
}

fn collect_terminator_locals(term: Terminator, set: &mut BTreeSet<LocalId>) {
    match term {
        Terminator::Return(op) | Terminator::Branch { cond: op, .. } => {
            collect_operand_local(op, set);
        }
        Terminator::Goto(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_func(name: &str, entry: BlockId, blocks: Vec<BasicBlock>) -> MirFunction {
        let mut map = BTreeMap::new();
        for bb in blocks {
            map.insert(bb.id, bb);
        }
        MirFunction {
            name: name.to_string(),
            blocks: map,
            entry,
        }
    }

    #[test]
    fn test_fixed_point_constant_folding_and_copy_propagation() {
        // _0 = 10 + 20         -> 30
        // _1 = _0              -> 30
        // _2 = _1 * 3          -> 90
        // _3 = _2 - 15         -> 75
        // _4 = _3 / 5          -> 15
        // return _4            -> return 15
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Binary(BinOp::Add, Operand::ConstInt(10), Operand::ConstInt(20)),
                },
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Use(Operand::Local(LocalId(0))),
                },
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Binary(
                        BinOp::Mul,
                        Operand::Local(LocalId(1)),
                        Operand::ConstInt(3),
                    ),
                },
                MirStmt {
                    dst: LocalId(3),
                    rhs: Rvalue::Binary(
                        BinOp::Sub,
                        Operand::Local(LocalId(2)),
                        Operand::ConstInt(15),
                    ),
                },
                MirStmt {
                    dst: LocalId(4),
                    rhs: Rvalue::Binary(
                        BinOp::Div,
                        Operand::Local(LocalId(3)),
                        Operand::ConstInt(5),
                    ),
                },
            ],
            term: Terminator::Return(Operand::Local(LocalId(4))),
        };

        let mut func = make_func("arith_chain", BlockId(0), vec![bb0]);
        let stats = optimize_mir(&mut func).expect("optimization should succeed");

        let entry = func.blocks.get(&BlockId(0)).expect("entry block exists");
        assert!(
            entry.stmts.is_empty(),
            "all dead statements should be eliminated"
        );
        assert_eq!(entry.term, Terminator::Return(Operand::ConstInt(15)));
        assert_eq!(stats.constants_folded, 4);
        assert!(stats.copies_propagated >= 5);
        assert_eq!(stats.dead_stmts_removed, 5);
        assert_eq!(stats.unreachable_blocks_removed, 0);
        assert!(stats.warnings.is_empty());
    }

    #[test]
    fn test_comparison_binops_folding() {
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Binary(BinOp::Lt, Operand::ConstInt(3), Operand::ConstInt(7)),
                },
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Binary(BinOp::Gt, Operand::ConstInt(9), Operand::ConstInt(2)),
                },
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Binary(
                        BinOp::Eq,
                        Operand::Local(LocalId(0)),
                        Operand::Local(LocalId(1)),
                    ),
                },
            ],
            term: Terminator::Return(Operand::Local(LocalId(2))),
        };

        let mut func = make_func("cmp_chain", BlockId(0), vec![bb0]);
        let stats = optimize_mir(&mut func).expect("comparison folding should succeed");

        assert_eq!(
            func.blocks.get(&BlockId(0)).unwrap().term,
            Terminator::Return(Operand::ConstBool(true))
        );
        assert_eq!(stats.constants_folded, 3);
        assert_eq!(stats.dead_stmts_removed, 3);
    }

    #[test]
    fn test_compile_time_i64_overflow_errors() {
        let cases = vec![
            (
                "add_overflow",
                BinOp::Add,
                Operand::ConstInt(i128::from(i64::MAX)),
                Operand::ConstInt(1),
            ),
            (
                "sub_overflow",
                BinOp::Sub,
                Operand::ConstInt(i128::from(i64::MIN)),
                Operand::ConstInt(1),
            ),
            (
                "mul_overflow",
                BinOp::Mul,
                Operand::ConstInt(i128::from(i64::MAX)),
                Operand::ConstInt(2),
            ),
            (
                "div_min_neg_one_overflow",
                BinOp::Div,
                Operand::ConstInt(i128::from(i64::MIN)),
                Operand::ConstInt(-1),
            ),
            (
                "operand_exceeds_i64_range",
                BinOp::Add,
                Operand::ConstInt(i128::from(i64::MAX) + 10),
                Operand::ConstInt(0),
            ),
        ];

        for (name, op, lhs, rhs) in cases {
            let bb0 = BasicBlock {
                id: BlockId(0),
                stmts: vec![MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Binary(op, lhs, rhs),
                }],
                term: Terminator::Return(Operand::ConstInt(0)),
            };
            let mut func = make_func(name, BlockId(0), vec![bb0]);
            let err = optimize_mir(&mut func).expect_err("overflow must be a hard error");
            assert!(
                err.contains(ERR_E_MIR_OVERFLOW),
                "case `{name}` expected {ERR_E_MIR_OVERFLOW}, got: {err}"
            );
        }
    }

    #[test]
    fn test_compile_time_division_by_zero_errors() {
        let const_div_zero = BasicBlock {
            id: BlockId(0),
            stmts: vec![MirStmt {
                dst: LocalId(0),
                rhs: Rvalue::Binary(BinOp::Div, Operand::ConstInt(42), Operand::ConstInt(0)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(0))),
        };
        let mut func1 = make_func("const_div_zero", BlockId(0), vec![const_div_zero]);
        let err1 = optimize_mir(&mut func1).expect_err("const div by zero must fail");
        assert!(err1.contains(ERR_E_MIR_DIV_ZERO), "got: {err1}");

        let local_div_zero = BasicBlock {
            id: BlockId(0),
            stmts: vec![MirStmt {
                dst: LocalId(1),
                rhs: Rvalue::Binary(BinOp::Div, Operand::Local(LocalId(0)), Operand::ConstInt(0)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(1))),
        };
        let mut func2 = make_func("local_div_zero", BlockId(0), vec![local_div_zero]);
        let err2 = optimize_mir(&mut func2).expect_err("local div by literal zero must fail");
        assert!(err2.contains(ERR_E_MIR_DIV_ZERO), "got: {err2}");
    }

    #[test]
    fn test_branch_folding_reachability_pruning_and_dead_code_warning() {
        // bb0: _0 = (2 + 2 == 4); branch _0 ? bb1 : bb2
        // bb1: return 100
        // bb2 (unreachable after fold): _1 = 999; return _1
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(10),
                    rhs: Rvalue::Binary(BinOp::Add, Operand::ConstInt(2), Operand::ConstInt(2)),
                },
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Binary(
                        BinOp::Eq,
                        Operand::Local(LocalId(10)),
                        Operand::ConstInt(4),
                    ),
                },
            ],
            term: Terminator::Branch {
                cond: Operand::Local(LocalId(0)),
                then_bb: BlockId(1),
                else_bb: BlockId(2),
            },
        };
        let bb1 = BasicBlock {
            id: BlockId(1),
            stmts: vec![],
            term: Terminator::Return(Operand::ConstInt(100)),
        };
        let bb2 = BasicBlock {
            id: BlockId(2),
            stmts: vec![MirStmt {
                dst: LocalId(1),
                rhs: Rvalue::Use(Operand::ConstInt(999)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(1))),
        };

        let mut func = make_func("branch_prune", BlockId(0), vec![bb0, bb1, bb2]);
        let stats = optimize_mir(&mut func).expect("branch pruning should succeed");

        assert_eq!(func.blocks.len(), 2);
        assert!(func.blocks.contains_key(&BlockId(0)));
        assert!(func.blocks.contains_key(&BlockId(1)));
        assert!(!func.blocks.contains_key(&BlockId(2)));
        assert_eq!(
            func.blocks.get(&BlockId(0)).unwrap().term,
            Terminator::Goto(BlockId(1))
        );
        assert_eq!(stats.unreachable_blocks_removed, 1);
        assert_eq!(stats.warnings.len(), 1);
        assert!(stats.warnings[0].contains("W-DEAD-CODE"));
        assert!(stats.warnings[0].contains("bb2"));
    }

    #[test]
    fn test_pruned_unreachable_block_does_not_trigger_overflow_error() {
        // bb0 jumps directly to bb1; bb2 is dead and contains 1 / 0.
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![],
            term: Terminator::Branch {
                cond: Operand::ConstBool(true),
                then_bb: BlockId(1),
                else_bb: BlockId(2),
            },
        };
        let bb1 = BasicBlock {
            id: BlockId(1),
            stmts: vec![],
            term: Terminator::Return(Operand::ConstInt(1)),
        };
        let bb2 = BasicBlock {
            id: BlockId(2),
            stmts: vec![MirStmt {
                dst: LocalId(0),
                rhs: Rvalue::Binary(BinOp::Div, Operand::ConstInt(1), Operand::ConstInt(0)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(0))),
        };

        let mut func = make_func("dead_div_zero", BlockId(0), vec![bb0, bb1, bb2]);
        let stats = optimize_mir(&mut func).expect("dead unreachable branch should be pruned");
        assert_eq!(stats.unreachable_blocks_removed, 1);
        assert_eq!(stats.warnings.len(), 1);
        assert!(stats.warnings[0].contains("W-DEAD-CODE"));
    }

    #[test]
    fn test_backward_liveness_preserves_checked_arithmetic_and_removes_dead_comparisons() {
        // Parameter _0 (runtime local) is used in loop:
        // bb0: _1 = _0 + 1 (live); _99 = _0 * 2 (can overflow); _97 = _0 < 1 (dead).
        // bb1: _2 = _1 < 10 (live); _98 = _1 + 5 (can overflow); _96 = _1 < 5 (dead).
        // bb2: _1 = _1 + 1 (live via loop back-edge); goto bb1
        // bb3: return _1
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Binary(
                        BinOp::Add,
                        Operand::Local(LocalId(0)),
                        Operand::ConstInt(1),
                    ),
                },
                MirStmt {
                    dst: LocalId(99),
                    rhs: Rvalue::Binary(
                        BinOp::Mul,
                        Operand::Local(LocalId(0)),
                        Operand::ConstInt(2),
                    ),
                },
                MirStmt {
                    dst: LocalId(97),
                    rhs: Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Local(LocalId(0)),
                        Operand::ConstInt(1),
                    ),
                },
            ],
            term: Terminator::Goto(BlockId(1)),
        };
        let bb1 = BasicBlock {
            id: BlockId(1),
            stmts: vec![
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Local(LocalId(1)),
                        Operand::ConstInt(10),
                    ),
                },
                MirStmt {
                    dst: LocalId(98),
                    rhs: Rvalue::Binary(
                        BinOp::Add,
                        Operand::Local(LocalId(1)),
                        Operand::ConstInt(5),
                    ),
                },
                MirStmt {
                    dst: LocalId(96),
                    rhs: Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Local(LocalId(1)),
                        Operand::ConstInt(5),
                    ),
                },
            ],
            term: Terminator::Branch {
                cond: Operand::Local(LocalId(2)),
                then_bb: BlockId(2),
                else_bb: BlockId(3),
            },
        };
        let bb2 = BasicBlock {
            id: BlockId(2),
            stmts: vec![MirStmt {
                dst: LocalId(1),
                rhs: Rvalue::Binary(BinOp::Add, Operand::Local(LocalId(1)), Operand::ConstInt(1)),
            }],
            term: Terminator::Goto(BlockId(1)),
        };
        let bb3 = BasicBlock {
            id: BlockId(3),
            stmts: vec![],
            term: Terminator::Return(Operand::Local(LocalId(1))),
        };

        let mut func = make_func("loop_liveness", BlockId(0), vec![bb0, bb1, bb2, bb3]);
        let stats = optimize_mir(&mut func).expect("loop liveness DCE should succeed");

        assert_eq!(stats.dead_stmts_removed, 2);
        let destinations = |block_id| {
            func.blocks
                .get(&BlockId(block_id))
                .unwrap()
                .stmts
                .iter()
                .map(|stmt| stmt.dst)
                .collect::<Vec<_>>()
        };
        assert_eq!(destinations(0), [LocalId(1), LocalId(99)]);
        assert_eq!(destinations(1), [LocalId(2), LocalId(98)]);
        assert_eq!(func.blocks.get(&BlockId(2)).unwrap().stmts.len(), 1);
    }

    #[test]
    fn test_non_ssa_reassignment_soundness() {
        // _0 = 5
        // _1 = _0 + 1   -> 6
        // _0 = 20
        // _2 = _0 + _1  -> 26
        // return _2
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Use(Operand::ConstInt(5)),
                },
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Binary(
                        BinOp::Add,
                        Operand::Local(LocalId(0)),
                        Operand::ConstInt(1),
                    ),
                },
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Use(Operand::ConstInt(20)),
                },
                MirStmt {
                    dst: LocalId(2),
                    rhs: Rvalue::Binary(
                        BinOp::Add,
                        Operand::Local(LocalId(0)),
                        Operand::Local(LocalId(1)),
                    ),
                },
            ],
            term: Terminator::Return(Operand::Local(LocalId(2))),
        };

        let mut func = make_func("non_ssa_reassign", BlockId(0), vec![bb0]);
        let stats = optimize_mir(&mut func).expect("non-SSA reassignment should fold soundly");

        let entry = func.blocks.get(&BlockId(0)).unwrap();
        assert!(entry.stmts.is_empty());
        assert_eq!(entry.term, Terminator::Return(Operand::ConstInt(26)));
        assert_eq!(stats.dead_stmts_removed, 4);
    }

    #[test]
    fn test_copy_cycle_terminates_cleanly() {
        let bb0 = BasicBlock {
            id: BlockId(0),
            stmts: vec![
                MirStmt {
                    dst: LocalId(0),
                    rhs: Rvalue::Use(Operand::Local(LocalId(1))),
                },
                MirStmt {
                    dst: LocalId(1),
                    rhs: Rvalue::Use(Operand::Local(LocalId(0))),
                },
            ],
            term: Terminator::Return(Operand::Local(LocalId(0))),
        };

        let mut func = make_func("copy_cycle", BlockId(0), vec![bb0]);
        let stats = optimize_mir(&mut func).expect("copy cycle should terminate without error");
        assert_eq!(stats.unreachable_blocks_removed, 0);
    }

    #[test]
    fn test_missing_entry_block_and_type_mismatch_errors() {
        let mut empty_func = make_func("empty", BlockId(0), vec![]);
        let err = optimize_mir(&mut empty_func).expect_err("missing entry block must fail");
        assert!(err.contains(ERR_E_MIR_ENTRY), "got: {err}");

        let bad_branch = BasicBlock {
            id: BlockId(0),
            stmts: vec![],
            term: Terminator::Branch {
                cond: Operand::ConstInt(1),
                then_bb: BlockId(0),
                else_bb: BlockId(0),
            },
        };
        let mut bad_branch_func = make_func("bad_branch", BlockId(0), vec![bad_branch]);
        let err = optimize_mir(&mut bad_branch_func).expect_err("int branch cond must fail");
        assert!(err.contains(ERR_E_MIR_TYPE), "got: {err}");

        let bad_add = BasicBlock {
            id: BlockId(0),
            stmts: vec![MirStmt {
                dst: LocalId(0),
                rhs: Rvalue::Binary(BinOp::Add, Operand::ConstBool(true), Operand::ConstInt(1)),
            }],
            term: Terminator::Return(Operand::Local(LocalId(0))),
        };
        let mut bad_add_func = make_func("bad_add", BlockId(0), vec![bad_add]);
        let err = optimize_mir(&mut bad_add_func).expect_err("bool + int must fail");
        assert!(err.contains(ERR_E_MIR_TYPE), "got: {err}");
    }
}
