// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-SSA-LIVENESS-MOVES)
#![forbid(unsafe_code)]

//! Exact CFG Dataflow Engine: Cooper-Harvey-Kennedy Dominator Tree,
//! Sparse Backward Fixed-Point Liveness, Dead-Store Elimination &
//! Last-Use Move Conversion (`p1_ssa_liveness_moves`).
//!
//! Replaces fragile text-based `.clone()` and dead-store heuristics with
//! sound, deterministic graph-theoretic dataflow analyses operating solely
//! over ordered collections (`BTreeMap`, `BTreeSet`, `Vec`):
//!
//! 1. **Cooper-Harvey-Kennedy (2001) Iterative Dominator Tree**
//!    ([`compute_dominators`]) — iterative reverse post-order (RPO) traversal,
//!    exact immediate dominator (`idom`) fixed point, dominator tree queries
//!    ([`DominatorTree::dominates`], [`DominatorTree::strictly_dominates`]),
//!    and dominance frontiers ([`DominatorTree::dominance_frontiers`]).
//! 2. **Sparse Backward Fixed-Point Liveness** ([`compute_liveness`]) —
//!    computes exact block-level `live_in` / `live_out` sets and exact
//!    per-instruction `live_before` / `live_after` sets across arbitrary
//!    CFGs including diamonds, loops, and irreducible control flow.
//! 3. **Last-Use Move Conversion & Dead-Store Elimination**
//!    ([`optimize_cfg_liveness_and_moves`]) — iterates to a fixed point:
//!    - eliminates pure dead stores whose defined variable is not live after
//!      the instruction (preserving all impure / side-effecting operations);
//!    - converts `CloneCall { dst, src }` to a zero-cost `Move { dst, src }`
//!      whenever `src` is not live after the instruction (or `dst == src`),
//!      while soundly preserving clones when `src` remains live across
//!      branches or loop back-edges.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

// ============================================================================
// Core CFG & MIR Instruction Types
// ============================================================================

/// Strongly-typed identifier for a basic block in a [`ControlFlowGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BasicBlockId(pub usize);

/// Compact MIR instruction model for CFG liveness, DSE, and move conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MirInstr {
    /// Assignment computing `dst` from `uses`.
    /// When `pure` is `true`, the instruction has no observable side effects
    /// and may be eliminated if `dst` is dead immediately after execution.
    Assign {
        dst: String,
        uses: Vec<String>,
        pure: bool,
    },
    /// Explicit `.clone()` of `src` into `dst`.
    /// Converted to [`MirInstr::Move`] when `src` is dead after this point,
    /// or eliminated when `dst` is dead after this point.
    CloneCall {
        dst: String,
        src: String,
    },
    /// Zero-cost ownership transfer from `src` into `dst`.
    Move {
        dst: String,
        src: String,
    },
    /// Function call reading `args` and optionally binding `dst`.
    /// Only pure calls with a dead `dst` may be eliminated.
    Call {
        dst: Option<String>,
        callee: String,
        args: Vec<String>,
        pure: bool,
    },
    /// Observable read of a variable (e.g., branch predicate, sink, or I/O).
    UseVar {
        var: String,
    },
    /// Function return terminator optionally returning `var`.
    Return {
        var: Option<String>,
    },
}

impl MirInstr {
    /// Returns the variable defined (written) by this instruction, if any.
    pub fn defined_var(&self) -> Option<&str> {
        match self {
            Self::Assign { dst, .. }
            | Self::CloneCall { dst, .. }
            | Self::Move { dst, .. } => Some(dst.as_str()),
            Self::Call { dst, .. } => dst.as_deref(),
            Self::UseVar { .. } | Self::Return { .. } => None,
        }
    }

    /// Returns all variables read (used) by this instruction in deterministic order.
    pub fn used_vars(&self) -> Vec<&str> {
        match self {
            Self::Assign { uses, .. } => uses.iter().map(String::as_str).collect(),
            Self::CloneCall { src, .. } | Self::Move { src, .. } => vec![src.as_str()],
            Self::Call { args, .. } => args.iter().map(String::as_str).collect(),
            Self::UseVar { var } => vec![var.as_str()],
            Self::Return { var } => match var {
                Some(v) => vec![v.as_str()],
                None => Vec::new(),
            },
        }
    }

    /// Returns `true` if this instruction has no observable side effects and
    /// can be soundly removed when its defined variable is dead.
    pub fn is_pure(&self) -> bool {
        match self {
            Self::Assign { pure, .. } => *pure,
            Self::CloneCall { .. } | Self::Move { .. } => true,
            Self::Call { pure, .. } => *pure,
            Self::UseVar { .. } | Self::Return { .. } => false,
        }
    }
}

/// Single basic block containing a linear instruction sequence and successor edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfgBlock {
    pub id: BasicBlockId,
    pub instrs: Vec<MirInstr>,
    pub successors: Vec<BasicBlockId>,
}

impl CfgBlock {
    /// Constructs a new basic block with the given ID, instructions, and successors.
    pub fn new(id: BasicBlockId, instrs: Vec<MirInstr>, successors: Vec<BasicBlockId>) -> Self {
        Self {
            id,
            instrs,
            successors,
        }
    }
}

/// Deterministic control-flow graph keyed by [`BasicBlockId`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlFlowGraph {
    pub entry: BasicBlockId,
    pub blocks: BTreeMap<BasicBlockId, CfgBlock>,
}

impl ControlFlowGraph {
    /// Creates an empty control-flow graph with the specified entry block ID.
    pub fn new(entry: BasicBlockId) -> Self {
        Self {
            entry,
            blocks: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a basic block in the graph.
    pub fn add_block(&mut self, block: CfgBlock) {
        self.blocks.insert(block.id, block);
    }

    /// Computes deterministic, deduplicated predecessor lists for every block.
    pub fn predecessors(&self) -> BTreeMap<BasicBlockId, Vec<BasicBlockId>> {
        let mut pred_sets: BTreeMap<BasicBlockId, BTreeSet<BasicBlockId>> = BTreeMap::new();
        for &id in self.blocks.keys() {
            pred_sets.insert(id, BTreeSet::new());
        }
        for (&src_id, block) in &self.blocks {
            for &succ_id in &block.successors {
                if let Some(set) = pred_sets.get_mut(&succ_id) {
                    set.insert(src_id);
                }
            }
        }
        pred_sets
            .into_iter()
            .map(|(id, set)| (id, set.into_iter().collect()))
            .collect()
    }

    /// Returns the set of all basic blocks reachable from `self.entry`.
    pub fn reachable_blocks(&self) -> BTreeSet<BasicBlockId> {
        let rpo = compute_rpo(self);
        rpo.into_iter().collect()
    }
}

// ============================================================================
// Cooper-Harvey-Kennedy (2001) Iterative Dominator Tree
// ============================================================================

/// Exact dominator tree computed by [`compute_dominators`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DominatorTree {
    /// Entry block of the analyzed CFG.
    pub entry: BasicBlockId,
    /// Reachable blocks in Reverse Post-Order (`entry` is index `0` when present).
    pub rpo: Vec<BasicBlockId>,
    /// Immediate dominator map for every reachable block (`entry` maps to `entry`).
    pub idom: BTreeMap<BasicBlockId, BasicBlockId>,
    /// Dominator tree children for every reachable block in deterministic order.
    pub children: BTreeMap<BasicBlockId, Vec<BasicBlockId>>,
}

impl DominatorTree {
    /// Returns the strict immediate dominator of `block`, or `None` for the
    /// entry block and any unreachable block.
    pub fn strict_idom(&self, block: BasicBlockId) -> Option<BasicBlockId> {
        if block == self.entry {
            return None;
        }
        self.idom.get(&block).copied()
    }

    /// Returns `true` iff `a` dominates `b` (reflexive: every reachable block
    /// dominates itself; unreachable blocks neither dominate nor are dominated).
    pub fn dominates(&self, a: BasicBlockId, b: BasicBlockId) -> bool {
        if !self.idom.contains_key(&a) || !self.idom.contains_key(&b) {
            return false;
        }
        let mut cur = b;
        let max_steps = self.idom.len().saturating_add(1);
        for _ in 0..max_steps {
            if cur == a {
                return true;
            }
            if cur == self.entry {
                return false;
            }
            match self.idom.get(&cur) {
                Some(&parent) if parent != cur => cur = parent,
                _ => return false,
            }
        }
        false
    }

    /// Returns `true` iff `a` strictly dominates `b` (`a != b && dominates(a, b)`).
    pub fn strictly_dominates(&self, a: BasicBlockId, b: BasicBlockId) -> bool {
        a != b && self.dominates(a, b)
    }

    /// Computes Cooper-Harvey-Kennedy dominance frontiers for all reachable blocks.
    pub fn dominance_frontiers(
        &self,
        cfg: &ControlFlowGraph,
    ) -> BTreeMap<BasicBlockId, BTreeSet<BasicBlockId>> {
        let mut frontiers: BTreeMap<BasicBlockId, BTreeSet<BasicBlockId>> = BTreeMap::new();
        for &b in &self.rpo {
            frontiers.insert(b, BTreeSet::new());
        }
        let preds = cfg.predecessors();
        for &b in &self.rpo {
            let Some(block_preds) = preds.get(&b) else {
                continue;
            };
            let reachable_preds: Vec<BasicBlockId> = block_preds
                .iter()
                .copied()
                .filter(|p| self.idom.contains_key(p))
                .collect();
            if reachable_preds.len() < 2 {
                continue;
            }
            let Some(&b_idom) = self.idom.get(&b) else {
                continue;
            };
            for p in reachable_preds {
                let mut runner = p;
                let max_steps = self.idom.len().saturating_add(1);
                for _ in 0..max_steps {
                    if runner == b_idom {
                        break;
                    }
                    if let Some(df_set) = frontiers.get_mut(&runner) {
                        df_set.insert(b);
                    }
                    if runner == self.entry {
                        break;
                    }
                    match self.idom.get(&runner) {
                        Some(&next) if next != runner => runner = next,
                        _ => break,
                    }
                }
            }
        }
        frontiers
    }
}

/// Computes iterative Reverse Post-Order (RPO) over reachable blocks from `cfg.entry`.
fn compute_rpo(cfg: &ControlFlowGraph) -> Vec<BasicBlockId> {
    if !cfg.blocks.contains_key(&cfg.entry) {
        return Vec::new();
    }
    let mut visited: BTreeSet<BasicBlockId> = BTreeSet::new();
    let mut postorder: Vec<BasicBlockId> = Vec::with_capacity(cfg.blocks.len());
    let mut stack: Vec<(BasicBlockId, usize)> = Vec::new();

    visited.insert(cfg.entry);
    stack.push((cfg.entry, 0));

    while let Some((node, next_idx)) = stack.pop() {
        let succ_opt = cfg
            .blocks
            .get(&node)
            .and_then(|blk| blk.successors.get(next_idx).copied());
        if let Some(succ) = succ_opt {
            stack.push((node, next_idx + 1));
            if cfg.blocks.contains_key(&succ) && visited.insert(succ) {
                stack.push((succ, 0));
            }
        } else {
            postorder.push(node);
        }
    }

    postorder.reverse();
    postorder
}

/// Cooper-Harvey-Kennedy `intersect` routine in RPO-index coordinates
/// (`entry` has RPO index `0`; walking up `doms` strictly decreases RPO index).
fn chk_intersect(mut finger1: usize, mut finger2: usize, doms: &[Option<usize>]) -> usize {
    let max_steps = doms.len().saturating_mul(2).saturating_add(1);
    for _ in 0..max_steps {
        if finger1 == finger2 {
            return finger1;
        }
        while finger1 > finger2 {
            match doms[finger1] {
                Some(parent) if parent != finger1 => finger1 = parent,
                _ => return finger1,
            }
        }
        while finger2 > finger1 {
            match doms[finger2] {
                Some(parent) if parent != finger2 => finger2 = parent,
                _ => return finger2,
            }
        }
    }
    finger1
}

/// Computes the exact [`DominatorTree`] for `cfg` using the Cooper-Harvey-Kennedy
/// (2001) iterative dominance algorithm.
pub fn compute_dominators(cfg: &ControlFlowGraph) -> DominatorTree {
    let rpo = compute_rpo(cfg);
    if rpo.is_empty() {
        return DominatorTree {
            entry: cfg.entry,
            rpo,
            idom: BTreeMap::new(),
            children: BTreeMap::new(),
        };
    }

    let mut rpo_index: BTreeMap<BasicBlockId, usize> = BTreeMap::new();
    for (idx, &block_id) in rpo.iter().enumerate() {
        rpo_index.insert(block_id, idx);
    }

    let preds = cfg.predecessors();
    let mut rpo_preds: Vec<Vec<usize>> = vec![Vec::new(); rpo.len()];
    for (idx, &block_id) in rpo.iter().enumerate() {
        if let Some(block_preds) = preds.get(&block_id) {
            let mut mapped: Vec<usize> = block_preds
                .iter()
                .filter_map(|p| rpo_index.get(p).copied())
                .collect();
            mapped.sort_unstable();
            mapped.dedup();
            rpo_preds[idx] = mapped;
        }
    }

    let mut doms: Vec<Option<usize>> = vec![None; rpo.len()];
    doms[0] = Some(0);

    let mut changed = true;
    while changed {
        changed = false;
        for b_idx in 1..rpo.len() {
            let mut new_idom: Option<usize> = None;
            for &p_idx in &rpo_preds[b_idx] {
                if doms[p_idx].is_some() {
                    new_idom = match new_idom {
                        None => Some(p_idx),
                        Some(current) => Some(chk_intersect(p_idx, current, &doms)),
                    };
                }
            }
            if new_idom.is_some() && doms[b_idx] != new_idom {
                doms[b_idx] = new_idom;
                changed = true;
            }
        }
    }

    let mut idom: BTreeMap<BasicBlockId, BasicBlockId> = BTreeMap::new();
    let mut children: BTreeMap<BasicBlockId, Vec<BasicBlockId>> = BTreeMap::new();
    for &b in &rpo {
        children.insert(b, Vec::new());
    }
    for (idx, &block_id) in rpo.iter().enumerate() {
        if let Some(parent_idx) = doms[idx] {
            let parent_id = rpo[parent_idx];
            idom.insert(block_id, parent_id);
            if idx != 0 {
                if let Some(child_list) = children.get_mut(&parent_id) {
                    child_list.push(block_id);
                }
            }
        }
    }
    for child_list in children.values_mut() {
        child_list.sort();
        child_list.dedup();
    }

    DominatorTree {
        entry: cfg.entry,
        rpo,
        idom,
        children,
    }
}

// ============================================================================
// Sparse Backward Fixed-Point Liveness Analysis
// ============================================================================

/// Exact liveness sets immediately before and after a single MIR instruction.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InstrLiveness {
    pub live_before: BTreeSet<String>,
    pub live_after: BTreeSet<String>,
}

/// Complete block-level and instruction-level liveness solution for a CFG.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LivenessInfo {
    pub block_live_in: BTreeMap<BasicBlockId, BTreeSet<String>>,
    pub block_live_out: BTreeMap<BasicBlockId, BTreeSet<String>>,
    pub instr_liveness: BTreeMap<BasicBlockId, Vec<InstrLiveness>>,
    pub iterations: usize,
}

/// Computes exact backward fixed-point liveness (`live_in` / `live_out` per
/// block and `live_before` / `live_after` per instruction) for `cfg`.
pub fn compute_liveness(cfg: &ControlFlowGraph) -> LivenessInfo {
    if cfg.blocks.is_empty() {
        return LivenessInfo::default();
    }

    // Precompute upward-exposed uses and killed definitions per block.
    let mut block_use: BTreeMap<BasicBlockId, BTreeSet<String>> = BTreeMap::new();
    let mut block_def: BTreeMap<BasicBlockId, BTreeSet<String>> = BTreeMap::new();
    let mut block_live_in: BTreeMap<BasicBlockId, BTreeSet<String>> = BTreeMap::new();
    let mut block_live_out: BTreeMap<BasicBlockId, BTreeSet<String>> = BTreeMap::new();

    for (&block_id, block) in &cfg.blocks {
        let mut uses: BTreeSet<String> = BTreeSet::new();
        let mut defs: BTreeSet<String> = BTreeSet::new();
        for instr in &block.instrs {
            for var in instr.used_vars() {
                if !defs.contains(var) {
                    uses.insert(var.to_string());
                }
            }
            if let Some(dst) = instr.defined_var() {
                defs.insert(dst.to_string());
            }
        }
        block_use.insert(block_id, uses);
        block_def.insert(block_id, defs);
        block_live_in.insert(block_id, BTreeSet::new());
        block_live_out.insert(block_id, BTreeSet::new());
    }

    // Evaluate reachable blocks in post-order (reverse RPO) for fast convergence,
    // followed by any unreachable blocks in deterministic BTreeMap order.
    let mut eval_order: Vec<BasicBlockId> = compute_rpo(cfg);
    eval_order.reverse();
    let mut in_order: BTreeSet<BasicBlockId> = eval_order.iter().copied().collect();
    for &block_id in cfg.blocks.keys() {
        if in_order.insert(block_id) {
            eval_order.push(block_id);
        }
    }

    let mut iterations = 0usize;
    let mut changed = true;
    while changed {
        changed = false;
        iterations = iterations.saturating_add(1);
        for &block_id in &eval_order {
            let Some(block) = cfg.blocks.get(&block_id) else {
                continue;
            };
            let mut new_out: BTreeSet<String> = BTreeSet::new();
            for &succ_id in &block.successors {
                if let Some(succ_in) = block_live_in.get(&succ_id) {
                    for var in succ_in {
                        new_out.insert(var.clone());
                    }
                }
            }

            let mut new_in: BTreeSet<String> = block_use
                .get(&block_id)
                .cloned()
                .unwrap_or_default();
            let defs = block_def.get(&block_id);
            for var in &new_out {
                let killed = defs.map_or(false, |d| d.contains(var));
                if !killed {
                    new_in.insert(var.clone());
                }
            }

            let out_changed = block_live_out.get(&block_id) != Some(&new_out);
            let in_changed = block_live_in.get(&block_id) != Some(&new_in);
            if out_changed || in_changed {
                block_live_out.insert(block_id, new_out);
                block_live_in.insert(block_id, new_in);
                changed = true;
            }
        }
    }

    // Reconstruct exact per-instruction liveness in a single backward sweep per block.
    let mut instr_liveness: BTreeMap<BasicBlockId, Vec<InstrLiveness>> = BTreeMap::new();
    for (&block_id, block) in &cfg.blocks {
        let mut live = block_live_out
            .get(&block_id)
            .cloned()
            .unwrap_or_default();
        let mut per_instr: Vec<InstrLiveness> = vec![InstrLiveness::default(); block.instrs.len()];
        for (idx, instr) in block.instrs.iter().enumerate().rev() {
            let live_after = live.clone();
            if let Some(dst) = instr.defined_var() {
                live.remove(dst);
            }
            for var in instr.used_vars() {
                live.insert(var.to_string());
            }
            let live_before = live.clone();
            per_instr[idx] = InstrLiveness {
                live_before,
                live_after,
            };
        }
        instr_liveness.insert(block_id, per_instr);
    }

    LivenessInfo {
        block_live_in,
        block_live_out,
        instr_liveness,
        iterations,
    }
}

// ============================================================================
// Last-Use Move Conversion & Dead-Store Elimination
// ============================================================================

/// Deterministic audit report returned by [`optimize_cfg_liveness_and_moves`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivenessOptReport {
    /// Number of `CloneCall` instructions soundly converted to zero-cost `Move`.
    pub clones_converted_to_moves: usize,
    /// Number of `CloneCall` instructions preserved because `src` remained live.
    pub clones_preserved: usize,
    /// Number of pure dead-store instructions eliminated.
    pub dead_stores_eliminated: usize,
    /// Number of fixed-point optimization rounds executed.
    pub optimization_rounds: usize,
    /// Audit log of converted moves: `(block_id, instr_index, dst, src)`.
    pub converted_moves: Vec<(BasicBlockId, usize, String, String)>,
    /// Audit log of eliminated dead stores: `(block_id, dst)`.
    pub eliminated_dead_stores: Vec<(BasicBlockId, String)>,
}

/// Runs fixed-point Dead-Store Elimination (DSE) and Last-Use Move Conversion
/// over `cfg` using exact backward liveness analysis.
///
/// - Any pure instruction whose `dst` is not in `live_after` is eliminated.
/// - Any live `CloneCall { dst, src }` whose `src` is not in `live_after`
///   (or where `dst == src`) is converted in place to `MirInstr::Move { dst, src }`.
/// - Repeats until a fixed point is reached so DSE cascades and unlocks
///   further last-use move conversions cleanly.
pub fn optimize_cfg_liveness_and_moves(cfg: &mut ControlFlowGraph) -> LivenessOptReport {
    let mut report = LivenessOptReport::default();
    if cfg.blocks.is_empty() {
        return report;
    }

    let block_ids: Vec<BasicBlockId> = cfg.blocks.keys().copied().collect();

    loop {
        report.optimization_rounds = report.optimization_rounds.saturating_add(1);
        let liveness = compute_liveness(cfg);
        let mut round_changed = false;

        for &block_id in &block_ids {
            let Some(block) = cfg.blocks.get_mut(&block_id) else {
                continue;
            };
            let Some(per_instr) = liveness.instr_liveness.get(&block_id) else {
                continue;
            };

            let mut updated_instrs: Vec<MirInstr> = Vec::with_capacity(block.instrs.len());
            for (idx, instr) in block.instrs.drain(..).enumerate() {
                let live_after = per_instr
                    .get(idx)
                    .map(|il| &il.live_after);

                // 1. Dead-Store Elimination: remove pure defs whose dst is not live after.
                if instr.is_pure() {
                    if let Some(dst) = instr.defined_var() {
                        let dst_live = live_after.map_or(true, |set| set.contains(dst));
                        if !dst_live {
                            report.dead_stores_eliminated =
                                report.dead_stores_eliminated.saturating_add(1);
                            report
                                .eliminated_dead_stores
                                .push((block_id, dst.to_string()));
                            round_changed = true;
                            continue;
                        }
                    }
                }

                // 2. Last-Use Move Conversion: convert CloneCall -> Move when src is not live after.
                match instr {
                    MirInstr::CloneCall { dst, src } => {
                        let src_live_after = live_after.map_or(true, |set| set.contains(&src));
                        if !src_live_after || dst == src {
                            let new_idx = updated_instrs.len();
                            report.clones_converted_to_moves =
                                report.clones_converted_to_moves.saturating_add(1);
                            report.converted_moves.push((
                                block_id,
                                new_idx,
                                dst.clone(),
                                src.clone(),
                            ));
                            updated_instrs.push(MirInstr::Move { dst, src });
                            round_changed = true;
                        } else {
                            updated_instrs.push(MirInstr::CloneCall { dst, src });
                        }
                    }
                    other => updated_instrs.push(other),
                }
            }
            block.instrs = updated_instrs;
        }

        if !round_changed {
            break;
        }
    }

    // Count remaining preserved CloneCall instructions after convergence.
    let mut preserved = 0usize;
    for block in cfg.blocks.values() {
        for instr in &block.instrs {
            if matches!(instr, MirInstr::CloneCall { .. }) {
                preserved = preserved.saturating_add(1);
            }
        }
    }
    report.clones_preserved = preserved;

    report
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dominator_tree_diamond_cfg_and_frontiers() {
        // 0 -> {1, 2}, 1 -> {3}, 2 -> {3}, 3 -> {}
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![],
            vec![BasicBlockId(1), BasicBlockId(2)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(1),
            vec![],
            vec![BasicBlockId(3)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(2),
            vec![],
            vec![BasicBlockId(3)],
        ));
        cfg.add_block(CfgBlock::new(BasicBlockId(3), vec![], vec![]));

        let dom = compute_dominators(&cfg);
        assert_eq!(dom.rpo.len(), 4);
        assert_eq!(dom.rpo[0], BasicBlockId(0));
        assert_eq!(dom.idom.get(&BasicBlockId(0)), Some(&BasicBlockId(0)));
        assert_eq!(dom.idom.get(&BasicBlockId(1)), Some(&BasicBlockId(0)));
        assert_eq!(dom.idom.get(&BasicBlockId(2)), Some(&BasicBlockId(0)));
        assert_eq!(dom.idom.get(&BasicBlockId(3)), Some(&BasicBlockId(0)));

        assert!(dom.dominates(BasicBlockId(0), BasicBlockId(3)));
        assert!(dom.strictly_dominates(BasicBlockId(0), BasicBlockId(3)));
        assert!(!dom.dominates(BasicBlockId(1), BasicBlockId(3)));
        assert!(!dom.dominates(BasicBlockId(2), BasicBlockId(3)));
        assert!(dom.dominates(BasicBlockId(3), BasicBlockId(3)));
        assert!(!dom.strictly_dominates(BasicBlockId(3), BasicBlockId(3)));

        let df = dom.dominance_frontiers(&cfg);
        assert_eq!(df.get(&BasicBlockId(0)), Some(&BTreeSet::new()));
        assert_eq!(
            df.get(&BasicBlockId(1)),
            Some(&BTreeSet::from([BasicBlockId(3)]))
        );
        assert_eq!(
            df.get(&BasicBlockId(2)),
            Some(&BTreeSet::from([BasicBlockId(3)]))
        );
        assert_eq!(df.get(&BasicBlockId(3)), Some(&BTreeSet::new()));
    }

    #[test]
    fn test_dominator_tree_loop_and_unreachable_block() {
        // 0 -> 1 -> {2, 3}, 2 -> 1 (back-edge), 99 is unreachable
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![],
            vec![BasicBlockId(1)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(1),
            vec![],
            vec![BasicBlockId(2), BasicBlockId(3)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(2),
            vec![],
            vec![BasicBlockId(1)],
        ));
        cfg.add_block(CfgBlock::new(BasicBlockId(3), vec![], vec![]));
        cfg.add_block(CfgBlock::new(BasicBlockId(99), vec![], vec![]));

        let dom = compute_dominators(&cfg);
        assert_eq!(dom.rpo.len(), 4);
        assert_eq!(dom.strict_idom(BasicBlockId(0)), None);
        assert_eq!(dom.strict_idom(BasicBlockId(1)), Some(BasicBlockId(0)));
        assert_eq!(dom.strict_idom(BasicBlockId(2)), Some(BasicBlockId(1)));
        assert_eq!(dom.strict_idom(BasicBlockId(3)), Some(BasicBlockId(1)));
        assert_eq!(dom.strict_idom(BasicBlockId(99)), None);

        assert!(dom.dominates(BasicBlockId(1), BasicBlockId(2)));
        assert!(!dom.dominates(BasicBlockId(2), BasicBlockId(1)));
        assert!(!dom.dominates(BasicBlockId(0), BasicBlockId(99)));
        assert!(!dom.dominates(BasicBlockId(99), BasicBlockId(99)));
    }

    #[test]
    fn test_dominator_tree_irreducible_cfg() {
        // Irreducible two-entry loop: 0 -> {1, 2}, 1 -> 2, 2 -> 1
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![],
            vec![BasicBlockId(1), BasicBlockId(2)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(1),
            vec![],
            vec![BasicBlockId(2)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(2),
            vec![],
            vec![BasicBlockId(1)],
        ));

        let dom = compute_dominators(&cfg);
        assert_eq!(dom.strict_idom(BasicBlockId(1)), Some(BasicBlockId(0)));
        assert_eq!(dom.strict_idom(BasicBlockId(2)), Some(BasicBlockId(0)));
        assert!(!dom.dominates(BasicBlockId(1), BasicBlockId(2)));
        assert!(!dom.dominates(BasicBlockId(2), BasicBlockId(1)));
    }

    #[test]
    fn test_straight_line_last_use_clone_converted_to_move() {
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![
                MirInstr::Assign {
                    dst: "a".to_string(),
                    uses: vec![],
                    pure: true,
                },
                MirInstr::CloneCall {
                    dst: "b".to_string(),
                    src: "a".to_string(),
                },
                MirInstr::Return {
                    var: Some("b".to_string()),
                },
            ],
            vec![],
        ));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.clones_converted_to_moves, 1);
        assert_eq!(report.clones_preserved, 0);
        assert_eq!(report.dead_stores_eliminated, 0);
        assert_eq!(
            cfg.blocks[&BasicBlockId(0)].instrs[1],
            MirInstr::Move {
                dst: "b".to_string(),
                src: "a".to_string(),
            }
        );
    }

    #[test]
    fn test_loop_back_edge_preserves_clone_when_src_stays_live() {
        // 0: a = init() -> 1
        // 1: b = a.clone(); use(b) -> {1, 2}
        // 2: return
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![MirInstr::Assign {
                dst: "a".to_string(),
                uses: vec![],
                pure: false,
            }],
            vec![BasicBlockId(1)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(1),
            vec![
                MirInstr::CloneCall {
                    dst: "b".to_string(),
                    src: "a".to_string(),
                },
                MirInstr::UseVar {
                    var: "b".to_string(),
                },
            ],
            vec![BasicBlockId(1), BasicBlockId(2)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(2),
            vec![MirInstr::Return { var: None }],
            vec![],
        ));

        let liveness = compute_liveness(&cfg);
        assert!(liveness.block_live_in[&BasicBlockId(1)].contains("a"));
        assert!(liveness.block_live_out[&BasicBlockId(1)].contains("a"));
        assert!(liveness.instr_liveness[&BasicBlockId(1)][0]
            .live_after
            .contains("a"));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.clones_converted_to_moves, 0);
        assert_eq!(report.clones_preserved, 1);
        assert_eq!(
            cfg.blocks[&BasicBlockId(1)].instrs[0],
            MirInstr::CloneCall {
                dst: "b".to_string(),
                src: "a".to_string(),
            }
        );
    }

    #[test]
    fn test_diamond_branch_clone_preserved_if_src_live_at_merge_and_moved_otherwise() {
        // 0: x = init() -> {1, 2}
        // 1: y = x.clone(); use(y) -> 3  (x is live at 3, so clone MUST stay)
        // 2: z = x.clone(); return z     (early exit, x NOT live after, so converts to Move)
        // 3: return x
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![MirInstr::Assign {
                dst: "x".to_string(),
                uses: vec![],
                pure: true,
            }],
            vec![BasicBlockId(1), BasicBlockId(2)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(1),
            vec![
                MirInstr::CloneCall {
                    dst: "y".to_string(),
                    src: "x".to_string(),
                },
                MirInstr::UseVar {
                    var: "y".to_string(),
                },
            ],
            vec![BasicBlockId(3)],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(2),
            vec![
                MirInstr::CloneCall {
                    dst: "z".to_string(),
                    src: "x".to_string(),
                },
                MirInstr::Return {
                    var: Some("z".to_string()),
                },
            ],
            vec![],
        ));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(3),
            vec![MirInstr::Return {
                var: Some("x".to_string()),
            }],
            vec![],
        ));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.clones_preserved, 1);
        assert_eq!(report.clones_converted_to_moves, 1);
        assert_eq!(
            cfg.blocks[&BasicBlockId(1)].instrs[0],
            MirInstr::CloneCall {
                dst: "y".to_string(),
                src: "x".to_string(),
            }
        );
        assert_eq!(
            cfg.blocks[&BasicBlockId(2)].instrs[0],
            MirInstr::Move {
                dst: "z".to_string(),
                src: "x".to_string(),
            }
        );
    }

    #[test]
    fn test_cascading_dead_store_elimination_and_impure_call_preservation() {
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![
                MirInstr::Assign {
                    dst: "live_in_arg".to_string(),
                    uses: vec![],
                    pure: true,
                },
                MirInstr::Assign {
                    dst: "dead1".to_string(),
                    uses: vec!["live_in_arg".to_string()],
                    pure: true,
                },
                MirInstr::Assign {
                    dst: "dead2".to_string(),
                    uses: vec!["dead1".to_string()],
                    pure: true,
                },
                MirInstr::Call {
                    dst: Some("ignored_pure".to_string()),
                    callee: "pure_helper".to_string(),
                    args: vec!["dead2".to_string()],
                    pure: true,
                },
                MirInstr::Call {
                    dst: Some("ignored_effect".to_string()),
                    callee: "audit_log".to_string(),
                    args: vec!["live_in_arg".to_string()],
                    pure: false,
                },
                MirInstr::Return { var: None },
            ],
            vec![],
        ));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.dead_stores_eliminated, 3);
        // Only live_in_arg assignment, impure audit_log call, and Return remain.
        assert_eq!(cfg.blocks[&BasicBlockId(0)].instrs.len(), 3);
        assert!(matches!(
            &cfg.blocks[&BasicBlockId(0)].instrs[1],
            MirInstr::Call { callee, pure: false, .. } if callee == "audit_log"
        ));
    }

    #[test]
    fn test_dse_unlocks_last_use_move_conversion_on_subsequent_round() {
        // Round 1 removes dead `tmp = a + 1`; Round 2 sees `a` is now dead after
        // `b = a.clone()` and converts it to `Move`.
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![
                MirInstr::Assign {
                    dst: "a".to_string(),
                    uses: vec![],
                    pure: true,
                },
                MirInstr::CloneCall {
                    dst: "b".to_string(),
                    src: "a".to_string(),
                },
                MirInstr::Assign {
                    dst: "dead_user".to_string(),
                    uses: vec!["a".to_string()],
                    pure: true,
                },
                MirInstr::Return {
                    var: Some("b".to_string()),
                },
            ],
            vec![],
        ));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.dead_stores_eliminated, 1);
        assert_eq!(report.clones_converted_to_moves, 1);
        assert_eq!(report.clones_preserved, 0);
        assert!(report.optimization_rounds >= 2);
        assert_eq!(
            cfg.blocks[&BasicBlockId(0)].instrs[1],
            MirInstr::Move {
                dst: "b".to_string(),
                src: "a".to_string(),
            }
        );
    }

    #[test]
    fn test_multi_clone_preserves_first_and_moves_last_use() {
        let mut cfg = ControlFlowGraph::new(BasicBlockId(0));
        cfg.add_block(CfgBlock::new(
            BasicBlockId(0),
            vec![
                MirInstr::Assign {
                    dst: "a".to_string(),
                    uses: vec![],
                    pure: true,
                },
                MirInstr::CloneCall {
                    dst: "b".to_string(),
                    src: "a".to_string(),
                },
                MirInstr::CloneCall {
                    dst: "c".to_string(),
                    src: "a".to_string(),
                },
                MirInstr::UseVar {
                    var: "b".to_string(),
                },
                MirInstr::Return {
                    var: Some("c".to_string()),
                },
            ],
            vec![],
        ));

        let report = optimize_cfg_liveness_and_moves(&mut cfg);
        assert_eq!(report.clones_preserved, 1);
        assert_eq!(report.clones_converted_to_moves, 1);
        assert_eq!(
            cfg.blocks[&BasicBlockId(0)].instrs[1],
            MirInstr::CloneCall {
                dst: "b".to_string(),
                src: "a".to_string(),
            }
        );
        assert_eq!(
            cfg.blocks[&BasicBlockId(0)].instrs[2],
            MirInstr::Move {
                dst: "c".to_string(),
                src: "a".to_string(),
            }
        );
    }
}
