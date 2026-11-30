//! Cytron-Ferrante-Rosen-Wegman-Zadeck dominance frontier, minimal/pruned SSA
//! construction, and Briggs/Rideau Out-of-SSA parallel-copy sequentialization.
//!
//! Provides four strictly deterministic, `std`-only, `#![forbid(unsafe_code)]`
//! compiler passes over [`CfgGraph`] (`CfgView`) and [`DomTree`]:
//! 1. [`compute_dominance_frontiers`]: exact Cytron join-point dominance
//!    frontier computation (`|preds(b)| >= 2`, walking `runner = p` up to
//!    `idom(b)`, plus entry back-edge handling).
//! 2. [`compute_iterated_dominance_frontier`]: deterministic worklist `DF+(S)`
//!    for minimal `Phi` placement.
//! 3. [`construct_minimal_ssa`] (and [`construct_pruned_ssa`]): minimal/pruned
//!    `Phi` insertion at `DF+(Defs(v))` followed by iterative stack-based
//!    dominator-tree preorder SSA variable renaming (`v -> v_1, v_2, ...`).
//! 4. [`sequentialize_parallel_copies`]: Briggs/Rideau parallel-copy
//!    sequentialization resolving swap cycles (`a <- b, b <- a`) with a single
//!    temporary register for Out-of-SSA `Phi` destruction.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::dom::{CfgView, DomTree};
use crate::upq::BlockId;

/// Control-flow graph type used by Cytron SSA construction passes.
pub type CfgGraph = CfgView;

/// A single variable definition or use occurring in a basic block prior to SSA renaming.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum VarOp {
    /// Use (read) of the variable at `(block, inst_idx)`.
    Use {
        /// Basic block containing the use.
        block: BlockId,
        /// Program-order instruction index within `block`.
        inst_idx: u32,
    },
    /// Definition (assignment) of the variable at `(block, inst_idx)`.
    Def {
        /// Basic block containing the definition.
        block: BlockId,
        /// Program-order instruction index within `block`.
        inst_idx: u32,
    },
}

impl VarOp {
    /// Constructs a variable definition at `(block, inst_idx)`.
    #[must_use]
    pub const fn def(block: BlockId, inst_idx: u32) -> Self {
        Self::Def { block, inst_idx }
    }

    /// Constructs a variable use at `(block, inst_idx)`.
    #[must_use]
    pub const fn use_at(block: BlockId, inst_idx: u32) -> Self {
        Self::Use { block, inst_idx }
    }

    /// Returns the basic block containing this operation.
    #[must_use]
    pub const fn block(self) -> BlockId {
        match self {
            Self::Def { block, .. } | Self::Use { block, .. } => block,
        }
    }

    /// Returns the program-order instruction index within the block.
    #[must_use]
    pub const fn inst_idx(self) -> u32 {
        match self {
            Self::Def { inst_idx, .. } | Self::Use { inst_idx, .. } => inst_idx,
        }
    }

    /// Returns `true` if this operation is a definition.
    #[must_use]
    pub const fn is_def(self) -> bool {
        matches!(self, Self::Def { .. })
    }
}

/// An SSA `Phi` node placed at a join block's iterated dominance frontier.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PhiNode {
    /// Original source variable identifier.
    pub var: u32,
    /// Basic block where this `Phi` node resides.
    pub block: BlockId,
    /// Fresh 1-based SSA version defined by this `Phi` node (`1, 2, ...`).
    pub result_version: u32,
    /// Incoming `(predecessor_block, ssa_version)` operands sorted by predecessor [`BlockId`].
    pub incoming: Vec<(BlockId, u32)>,
}

/// A renamed variable definition or use produced by SSA construction.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RenamedOp {
    /// Original source variable identifier.
    pub var: u32,
    /// Basic block containing the operation.
    pub block: BlockId,
    /// Program-order instruction index within `block`.
    pub inst_idx: u32,
    /// `true` for a definition, `false` for a use.
    pub is_def: bool,
    /// Assigned SSA version (`1, 2, ...` for defs and dominated uses; `0` for live-in/undef uses).
    pub version: u32,
}

/// Output of minimal or pruned SSA construction and dominator-tree preorder renaming.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SsaConstructionResult {
    /// Dominance frontiers `DF(b)` indexed by `b.index()`.
    pub dominance_frontiers: Vec<BTreeSet<BlockId>>,
    /// Inserted `Phi` nodes per block, ordered by source variable identifier.
    pub phis: BTreeMap<BlockId, Vec<PhiNode>>,
    /// Renamed definitions and uses per block, in program order (`Use` before `Def` at same `inst_idx`).
    pub renamed_ops: BTreeMap<BlockId, Vec<RenamedOp>>,
    /// Total number of SSA versions allocated per source variable (`0` if never defined).
    pub version_counts: BTreeMap<u32, u32>,
}

impl SsaConstructionResult {
    /// Returns the slice of `Phi` nodes inserted in `block`.
    #[must_use]
    pub fn phis_in(&self, block: BlockId) -> &[PhiNode] {
        self.phis.get(&block).map_or(&[], Vec::as_slice)
    }

    /// Returns the slice of renamed operations in `block`.
    #[must_use]
    pub fn ops_in(&self, block: BlockId) -> &[RenamedOp] {
        self.renamed_ops.get(&block).map_or(&[], Vec::as_slice)
    }

    /// Returns the total number of `Phi` nodes inserted across all blocks.
    #[must_use]
    pub fn total_phis(&self) -> usize {
        self.phis.values().map(Vec::len).sum()
    }
}

/// Computes exact dominance frontiers `DF(b)` for all blocks in `cfg` using the
/// Cytron-Ferrante-Rosen-Wegman-Zadeck / Cooper-Harvey-Kennedy join-point walk.
///
/// For each reachable block `b` with at least two reachable predecessors (or a
/// reachable entry block with a back-edge predecessor), walks `runner = p` up
/// the dominator tree until `runner == idom(b)`, inserting `b` into `DF(runner)`.
#[must_use]
pub fn compute_dominance_frontiers(cfg: &CfgGraph, dom: &DomTree) -> Vec<BTreeSet<BlockId>> {
    let num_blocks = cfg.num_blocks();
    let mut df = vec![BTreeSet::new(); num_blocks];

    for b_idx in 0..num_blocks {
        let b = BlockId(u32::try_from(b_idx).expect("CFG block count overflow"));
        if !dom.is_reachable(b) {
            continue;
        }

        let reachable_preds: Vec<BlockId> = cfg
            .preds(b)
            .iter()
            .copied()
            .filter(|&p| dom.is_reachable(p))
            .collect();

        if reachable_preds.len() >= 2 || (b == cfg.entry() && !reachable_preds.is_empty()) {
            let stop = dom.idom(b);
            for p in reachable_preds {
                let mut runner = p;
                while runner.is_some() && runner != stop {
                    df[runner.index()].insert(b);
                    runner = dom.idom(runner);
                }
            }
        }
    }

    df
}

/// Computes the iterated dominance frontier `DF+(S)` for a set of defining
/// blocks `def_blocks` using a deterministic FIFO worklist.
#[must_use]
pub fn compute_iterated_dominance_frontier(
    df: &[BTreeSet<BlockId>],
    def_blocks: &BTreeSet<BlockId>,
) -> BTreeSet<BlockId> {
    let mut idf = BTreeSet::new();
    let mut worklist: VecDeque<BlockId> = def_blocks.iter().copied().collect();
    let mut in_worklist: BTreeSet<BlockId> = def_blocks.clone();

    while let Some(x) = worklist.pop_front() {
        if x.is_none() || x.index() >= df.len() {
            continue;
        }
        for &y in &df[x.index()] {
            if idf.insert(y) && in_worklist.insert(y) {
                worklist.push_back(y);
            }
        }
    }

    idf
}

/// Constructs minimal SSA form by inserting `Phi` nodes at `DF+(Defs(v))` for
/// every variable `v` and performing stack-based dominator-tree preorder SSA
/// variable renaming (`v -> v_1, v_2, ...`).
#[must_use]
pub fn construct_minimal_ssa(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
) -> SsaConstructionResult {
    construct_ssa_impl(cfg, dom, vars, false)
}

/// Constructs pruned SSA form by restricting `Phi` placement to blocks in
/// `DF+(Defs(v))` where `v` is live-in, then performing stack-based
/// dominator-tree preorder SSA variable renaming (`v -> v_1, v_2, ...`).
#[must_use]
pub fn construct_pruned_ssa(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
) -> SsaConstructionResult {
    construct_ssa_impl(cfg, dom, vars, true)
}

fn construct_ssa_impl(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
    pruned: bool,
) -> SsaConstructionResult {
    let dominance_frontiers = compute_dominance_frontiers(cfg, dom);
    let mut phis: BTreeMap<BlockId, Vec<PhiNode>> = BTreeMap::new();
    let mut block_ops: BTreeMap<BlockId, Vec<(u32, VarOp)>> = BTreeMap::new();
    let mut version_counts: BTreeMap<u32, u32> = BTreeMap::new();

    for (&var, ops) in vars {
        version_counts.insert(var, 0);

        let mut def_blocks = BTreeSet::new();
        for &op in ops {
            let blk = op.block();
            if !dom.is_reachable(blk) {
                continue;
            }
            block_ops.entry(blk).or_default().push((var, op));
            if op.is_def() {
                def_blocks.insert(blk);
            }
        }

        let live_in = if pruned {
            Some(compute_var_live_in(cfg, dom, ops))
        } else {
            None
        };

        let idf = compute_iterated_dominance_frontier(&dominance_frontiers, &def_blocks);
        for blk in idf {
            if !dom.is_reachable(blk) {
                continue;
            }
            if let Some(live) = &live_in
                && !live.contains(&blk)
            {
                continue;
            }
            phis.entry(blk).or_default().push(PhiNode {
                var,
                block: blk,
                result_version: 0,
                incoming: Vec::new(),
            });
        }
    }

    for ops in block_ops.values_mut() {
        ops.sort_unstable_by_key(|&(var, op)| (op.inst_idx(), op.is_def(), var));
    }

    let mut stacks: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut renamed_ops: BTreeMap<BlockId, Vec<RenamedOp>> = BTreeMap::new();

    let entry = cfg.entry();
    if dom.is_reachable(entry) {
        let mut rename_stack: Vec<(BlockId, usize, Vec<u32>)> = Vec::new();
        let entry_pushed = enter_block_rename(
            entry,
            cfg,
            &mut phis,
            &block_ops,
            &mut version_counts,
            &mut stacks,
            &mut renamed_ops,
        );
        rename_stack.push((entry, 0, entry_pushed));

        while let Some((curr, next_child_idx, _)) = rename_stack.last_mut() {
            let children = dom.dom_children(*curr);
            if *next_child_idx < children.len() {
                let child = children[*next_child_idx];
                *next_child_idx += 1;
                let pushed = enter_block_rename(
                    child,
                    cfg,
                    &mut phis,
                    &block_ops,
                    &mut version_counts,
                    &mut stacks,
                    &mut renamed_ops,
                );
                rename_stack.push((child, 0, pushed));
            } else if let Some((_, _, pushed)) = rename_stack.pop() {
                for var in pushed {
                    if let Some(ver_stack) = stacks.get_mut(&var) {
                        ver_stack.pop();
                    }
                }
            }
        }
    }

    for block_phis in phis.values_mut() {
        for phi in block_phis {
            phi.incoming.sort_unstable_by_key(|&(pred, _)| pred);
        }
    }

    SsaConstructionResult {
        dominance_frontiers,
        phis,
        renamed_ops,
        version_counts,
    }
}

fn enter_block_rename(
    block: BlockId,
    cfg: &CfgGraph,
    phis: &mut BTreeMap<BlockId, Vec<PhiNode>>,
    block_ops: &BTreeMap<BlockId, Vec<(u32, VarOp)>>,
    version_counts: &mut BTreeMap<u32, u32>,
    stacks: &mut BTreeMap<u32, Vec<u32>>,
    renamed_ops: &mut BTreeMap<BlockId, Vec<RenamedOp>>,
) -> Vec<u32> {
    let mut pushed_vars = Vec::new();

    if let Some(block_phis) = phis.get_mut(&block) {
        for phi in block_phis {
            let counter = version_counts.entry(phi.var).or_insert(0);
            *counter += 1;
            let ver = *counter;
            phi.result_version = ver;
            stacks.entry(phi.var).or_default().push(ver);
            pushed_vars.push(phi.var);
        }
    }

    if let Some(ops) = block_ops.get(&block) {
        let out = renamed_ops.entry(block).or_default();
        for &(var, op) in ops {
            match op {
                VarOp::Use {
                    block: op_blk,
                    inst_idx,
                } => {
                    let ver = stacks
                        .get(&var)
                        .and_then(|s| s.last().copied())
                        .unwrap_or(0);
                    out.push(RenamedOp {
                        var,
                        block: op_blk,
                        inst_idx,
                        is_def: false,
                        version: ver,
                    });
                }
                VarOp::Def {
                    block: op_blk,
                    inst_idx,
                } => {
                    let counter = version_counts.entry(var).or_insert(0);
                    *counter += 1;
                    let ver = *counter;
                    stacks.entry(var).or_default().push(ver);
                    pushed_vars.push(var);
                    out.push(RenamedOp {
                        var,
                        block: op_blk,
                        inst_idx,
                        is_def: true,
                        version: ver,
                    });
                }
            }
        }
    }

    for &succ in cfg.succs(block) {
        if let Some(succ_phis) = phis.get_mut(&succ) {
            for phi in succ_phis {
                let ver = stacks
                    .get(&phi.var)
                    .and_then(|s| s.last().copied())
                    .unwrap_or(0);
                phi.incoming.push((block, ver));
            }
        }
    }

    pushed_vars
}

/// Computes the set of reachable blocks where a single variable is live-in
/// via backward iterative dataflow over `cfg`.
fn compute_var_live_in(cfg: &CfgGraph, dom: &DomTree, ops: &[VarOp]) -> BTreeSet<BlockId> {
    let mut per_block: BTreeMap<BlockId, Vec<VarOp>> = BTreeMap::new();
    for &op in ops {
        let blk = op.block();
        if dom.is_reachable(blk) {
            per_block.entry(blk).or_default().push(op);
        }
    }

    let mut use_before_def = BTreeSet::new();
    let mut def_in_block = BTreeSet::new();
    for (blk, mut blk_ops) in per_block {
        blk_ops.sort_unstable_by_key(|op| (op.inst_idx(), op.is_def()));
        if let Some(first) = blk_ops.first()
            && !first.is_def()
        {
            use_before_def.insert(blk);
        }
        if blk_ops.iter().any(|op| op.is_def()) {
            def_in_block.insert(blk);
        }
    }

    let mut live_in = use_before_def.clone();
    let mut changed = true;

    while changed {
        changed = false;
        for &blk in dom.rpo().iter().rev() {
            let out_live = cfg.succs(blk).iter().any(|succ| live_in.contains(succ));
            let in_live =
                use_before_def.contains(&blk) || (out_live && !def_in_block.contains(&blk));
            if in_live && live_in.insert(blk) {
                changed = true;
            }
        }
    }

    live_in
}

/// Sequentializes a parallel copy set `copies` of `(dst, src)` assignments
/// (`dst <- src`) into an equivalent sequence of sequential copies using at
/// most one scratch register `fresh_tmp` to break swap cycles.
///
/// Implements the Briggs (1998) / Rideau-Serpette-Leroy (2008) parallel-move
/// sequentialization algorithm:
/// - Trivial self-copies `(r, r)` are elided.
/// - Any pending copy `(dst, src)` whose `dst` is not needed as a `src` by any
///   remaining pending copy is emitted immediately.
/// - When all remaining pending copies form pure disjoint cycles, a cycle is
///   broken by emitting `(fresh_tmp, a)` and rewriting the unique copy reading
///   `a` to read `fresh_tmp`, after which the entire cycle drains cleanly and
///   `fresh_tmp` becomes free for any subsequent cycle.
///
/// Precondition: `fresh_tmp` does not appear as a destination or source in `copies`.
#[must_use]
pub fn sequentialize_parallel_copies(copies: &[(u32, u32)], fresh_tmp: u32) -> Vec<(u32, u32)> {
    let mut pending: BTreeMap<u32, u32> = BTreeMap::new();
    let mut src_count: BTreeMap<u32, usize> = BTreeMap::new();

    for &(dst, src) in copies {
        if dst == src {
            continue;
        }
        if let Some(prev_src) = pending.insert(dst, src)
            && let Some(cnt) = src_count.get_mut(&prev_src)
        {
            *cnt -= 1;
            if *cnt == 0 {
                src_count.remove(&prev_src);
            }
        }
        *src_count.entry(src).or_insert(0) += 1;
    }

    let mut ready: BTreeSet<u32> = pending
        .keys()
        .copied()
        .filter(|dst| !src_count.contains_key(dst))
        .collect();

    let mut result = Vec::with_capacity(pending.len() + 1);

    while !pending.is_empty() {
        while let Some(dst) = ready.pop_first() {
            if let Some(src) = pending.remove(&dst) {
                result.push((dst, src));
                if let Some(cnt) = src_count.get_mut(&src) {
                    *cnt -= 1;
                    if *cnt == 0 {
                        src_count.remove(&src);
                        if pending.contains_key(&src) {
                            ready.insert(src);
                        }
                    }
                }
            }
        }

        if pending.is_empty() {
            break;
        }

        // All remaining pending copies form a permutation (disjoint directed cycles),
        // where every remaining destination has `src_count == 1`.
        let cycle_dst = *pending.keys().next().expect("pending is non-empty");
        result.push((fresh_tmp, cycle_dst));

        let reader_dst = pending
            .iter()
            .find_map(|(&d, &s)| (s == cycle_dst).then_some(d))
            .expect("cycle member must be read by another pending copy");

        pending.insert(reader_dst, fresh_tmp);
        src_count.remove(&cycle_dst);
        *src_count.entry(fresh_tmp).or_insert(0) += 1;
        ready.insert(cycle_dst);
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(id: u32) -> BlockId {
        BlockId(id)
    }

    /// Simulates simultaneous parallel copy semantics on a register state map.
    fn eval_parallel(init: &BTreeMap<u32, i64>, copies: &[(u32, u32)]) -> BTreeMap<u32, i64> {
        let mut next = init.clone();
        for &(dst, src) in copies {
            let val = *init.get(&src).expect("source register initialized");
            next.insert(dst, val);
        }
        next
    }

    /// Simulates sequential copy execution on a register state map.
    fn eval_sequential(init: &BTreeMap<u32, i64>, seq: &[(u32, u32)]) -> BTreeMap<u32, i64> {
        let mut state = init.clone();
        for &(dst, src) in seq {
            let val = *state.get(&src).expect("source register initialized");
            state.insert(dst, val);
        }
        state
    }

    #[test]
    fn diamond_dominance_frontiers() {
        // 0 -> 1, 0 -> 2, 1 -> 3, 2 -> 3
        let mut cfg = CfgGraph::new(4, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(0), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(3));
        let dom = DomTree::compute(&cfg);

        let df = compute_dominance_frontiers(&cfg, &dom);
        assert!(df[0].is_empty());
        assert_eq!(df[1], BTreeSet::from([b(3)]));
        assert_eq!(df[2], BTreeSet::from([b(3)]));
        assert!(df[3].is_empty());

        // Cross-check against DomTree's internal dominance frontier table.
        for (idx, frontier) in df.iter().enumerate() {
            let blk = b(u32::try_from(idx).expect("small test CFG"));
            let expected: BTreeSet<BlockId> = dom.dominance_frontier(blk).iter().copied().collect();
            assert_eq!(frontier, &expected);
        }
    }

    #[test]
    fn loop_dominance_frontiers_and_idf() {
        // 0 (entry) -> 1 (header)
        // 1 -> 2 (body), 1 -> 3 (exit)
        // 2 -> 1 (back-edge)
        let mut cfg = CfgGraph::new(4, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(1), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(1));
        let dom = DomTree::compute(&cfg);

        let df = compute_dominance_frontiers(&cfg, &dom);
        assert!(df[0].is_empty());
        assert_eq!(df[1], BTreeSet::from([b(1)]));
        assert_eq!(df[2], BTreeSet::from([b(1)]));
        assert!(df[3].is_empty());

        // Def in body (2) requires a Phi at loop header (1).
        let idf = compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)]));
        assert_eq!(idf, BTreeSet::from([b(1)]));
    }

    #[test]
    fn nested_diamond_iterated_dominance_frontier() {
        // 0 -> 1, 0 -> 5
        // 1 -> 2, 1 -> 3
        // 2 -> 4, 3 -> 4
        // 4 -> 5
        let mut cfg = CfgGraph::new(6, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(0), b(5));
        cfg.add_edge(b(1), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(4));
        cfg.add_edge(b(3), b(4));
        cfg.add_edge(b(4), b(5));
        let dom = DomTree::compute(&cfg);

        let df = compute_dominance_frontiers(&cfg, &dom);
        assert_eq!(df[2], BTreeSet::from([b(4)]));
        assert_eq!(df[4], BTreeSet::from([b(5)]));

        // Def only in block 2 propagates through DF(2)={4} -> DF(4)={5}, so DF+({2}) = {4, 5}.
        let idf = compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)]));
        assert_eq!(idf, BTreeSet::from([b(4), b(5)]));
    }

    #[test]
    fn minimal_ssa_diamond_phi_and_renaming() {
        // Diamond: 0 -> 1, 0 -> 2, 1 -> 3, 2 -> 3
        // Variable 0:
        //   B0: def x (inst 0)       -> x_1
        //   B1: def x (inst 0)       -> x_2
        //   B2: use x (inst 0)       -> reads x_1
        //   B3: phi x = (B1: x_2, B2: x_1) -> x_3
        //   B3: use x (inst 0)       -> reads x_3
        let mut cfg = CfgGraph::new(4, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(0), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(3));
        let dom = DomTree::compute(&cfg);

        let mut vars = BTreeMap::new();
        vars.insert(
            0u32,
            vec![
                VarOp::def(b(0), 0),
                VarOp::def(b(1), 0),
                VarOp::use_at(b(2), 0),
                VarOp::use_at(b(3), 0),
            ],
        );

        let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
        assert_eq!(ssa.total_phis(), 1);
        assert_eq!(ssa.version_counts.get(&0), Some(&3));

        let b3_phis = ssa.phis_in(b(3));
        assert_eq!(b3_phis.len(), 1);
        assert_eq!(b3_phis[0].var, 0);
        assert_eq!(b3_phis[0].block, b(3));
        assert_eq!(b3_phis[0].incoming, vec![(b(1), 2), (b(2), 1)]);

        let phi_ver = b3_phis[0].result_version;
        assert_eq!(
            ssa.ops_in(b(0)),
            &[RenamedOp {
                var: 0,
                block: b(0),
                inst_idx: 0,
                is_def: true,
                version: 1,
            }]
        );
        assert_eq!(
            ssa.ops_in(b(1)),
            &[RenamedOp {
                var: 0,
                block: b(1),
                inst_idx: 0,
                is_def: true,
                version: 2,
            }]
        );
        assert_eq!(
            ssa.ops_in(b(2)),
            &[RenamedOp {
                var: 0,
                block: b(2),
                inst_idx: 0,
                is_def: false,
                version: 1,
            }]
        );
        assert_eq!(
            ssa.ops_in(b(3)),
            &[RenamedOp {
                var: 0,
                block: b(3),
                inst_idx: 0,
                is_def: false,
                version: phi_ver,
            }]
        );
    }

    #[test]
    fn minimal_ssa_loop_backedge_and_same_inst_use_before_def() {
        // Loop: 0 -> 1, 1 -> 2, 1 -> 3, 2 -> 1
        // Variable 7:
        //   B0: def i = 0 (inst 0)          -> i_1
        //   B1: phi i = (B0: i_1, B2: i_3)  -> i_2
        //   B1: use i (inst 0)              -> reads i_2
        //   B2: i = i + 1 (use & def @ 0)   -> reads i_2, defines i_3
        //   B3: use i (inst 0)              -> reads i_2
        let mut cfg = CfgGraph::new(4, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(1), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(1));
        let dom = DomTree::compute(&cfg);

        let mut vars = BTreeMap::new();
        vars.insert(
            7u32,
            vec![
                VarOp::def(b(0), 0),
                VarOp::use_at(b(1), 0),
                VarOp::def(b(2), 0),
                VarOp::use_at(b(2), 0),
                VarOp::use_at(b(3), 0),
            ],
        );

        let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
        assert_eq!(ssa.total_phis(), 1);
        let b1_phis = ssa.phis_in(b(1));
        assert_eq!(b1_phis.len(), 1);
        assert_eq!(b1_phis[0].result_version, 2);
        assert_eq!(b1_phis[0].incoming, vec![(b(0), 1), (b(2), 3)]);

        // In B2 at inst_idx 0, use must read i_2 before def creates i_3.
        assert_eq!(
            ssa.ops_in(b(2)),
            &[
                RenamedOp {
                    var: 7,
                    block: b(2),
                    inst_idx: 0,
                    is_def: false,
                    version: 2,
                },
                RenamedOp {
                    var: 7,
                    block: b(2),
                    inst_idx: 0,
                    is_def: true,
                    version: 3,
                },
            ]
        );
        assert_eq!(ssa.ops_in(b(3))[0].version, 2);
    }

    #[test]
    fn pruned_ssa_omits_dead_phi() {
        // Diamond: 0 -> 1, 0 -> 2, 1 -> 3, 2 -> 3
        // Variable 1 is defined in B1 and B2, but NEVER used in B3.
        // Minimal SSA places a Phi in B3; Pruned SSA omits it.
        let mut cfg = CfgGraph::new(4, b(0));
        cfg.add_edge(b(0), b(1));
        cfg.add_edge(b(0), b(2));
        cfg.add_edge(b(1), b(3));
        cfg.add_edge(b(2), b(3));
        let dom = DomTree::compute(&cfg);

        let mut vars = BTreeMap::new();
        vars.insert(1u32, vec![VarOp::def(b(1), 0), VarOp::def(b(2), 0)]);

        let minimal = construct_minimal_ssa(&cfg, &dom, &vars);
        assert_eq!(minimal.phis_in(b(3)).len(), 1);

        let pruned = construct_pruned_ssa(&cfg, &dom, &vars);
        assert_eq!(pruned.total_phis(), 0);
    }

    #[test]
    fn parallel_copy_two_cycle_swap() {
        // Swap: a <- b, b <- a using fresh_tmp = 99
        let copies = [(1, 2), (2, 1)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!(seq.len(), 3);
        assert_eq!(seq, vec![(99, 1), (1, 2), (2, 99)]);

        let init = BTreeMap::from([(1, 100), (2, 200)]);
        let expected = eval_parallel(&init, &copies);
        let actual = eval_sequential(&init, &seq);
        assert_eq!(actual.get(&1), expected.get(&1));
        assert_eq!(actual.get(&2), expected.get(&2));
    }

    #[test]
    fn parallel_copy_three_cycle_and_chain() {
        // 3-cycle: 1 <- 2, 2 <- 3, 3 <- 1 plus tail 4 <- 1 and self-copy 5 <- 5
        let copies = [(1, 2), (2, 3), (3, 1), (4, 1), (5, 5)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        // Tail (4, 1) emitted first without temp, then 3-cycle resolved in 4 moves = 5 total.
        assert_eq!(seq.len(), 5);
        assert_eq!(seq[0], (4, 1));

        let init = BTreeMap::from([(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)]);
        let expected = eval_parallel(&init, &copies);
        let actual = eval_sequential(&init, &seq);
        for r in 1..=5 {
            assert_eq!(actual.get(&r), expected.get(&r));
        }
    }

    #[test]
    fn parallel_copy_multiple_disjoint_cycles_reuse_single_tmp() {
        // Two independent swaps: (1 <-> 2) and (3 <-> 4), plus acyclic chain 5 <- 6 <- 7
        let copies = [(1, 2), (2, 1), (3, 4), (4, 3), (5, 6), (6, 7)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        // Acyclic chain: 2 moves; two 2-cycles: 3 + 3 = 6 moves -> 8 total, using only tmp 99.
        assert_eq!(seq.len(), 8);
        assert!(seq.iter().any(|&(d, _)| d == 99));

        let init = BTreeMap::from([
            (1, 11),
            (2, 22),
            (3, 33),
            (4, 44),
            (5, 55),
            (6, 66),
            (7, 77),
        ]);
        let expected = eval_parallel(&init, &copies);
        let actual = eval_sequential(&init, &seq);
        for r in 1..=7 {
            assert_eq!(actual.get(&r), expected.get(&r));
        }
    }

    #[test]
    fn parallel_copy_acyclic_needs_no_tmp() {
        // Reversed chain and fan-out: 3 <- 4, 2 <- 3, 1 <- 2, 10 <- 4
        let copies = [(3, 4), (2, 3), (1, 2), (10, 4)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!(seq.len(), 4);
        assert!(seq.iter().all(|&(d, s)| d != 99 && s != 99));

        let init = BTreeMap::from([(1, 1), (2, 2), (3, 3), (4, 4), (10, 10)]);
        let expected = eval_parallel(&init, &copies);
        let actual = eval_sequential(&init, &seq);
        for r in [1, 2, 3, 4, 10] {
            assert_eq!(actual.get(&r), expected.get(&r));
        }
    }
}
