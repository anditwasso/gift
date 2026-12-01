//! Cytron dominance frontiers, minimal/pruned SSA construction, and
//! Briggs/Rideau Out-of-SSA parallel-copy sequentialization.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::dom::{CfgView, DomTree};
use crate::upq::BlockId;

/// Control-flow graph type used by Cytron SSA construction passes.
pub type CfgGraph = CfgView;

/// A single variable definition or use occurring in a basic block prior to SSA renaming.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum VarOp {
    Use { block: BlockId, inst_idx: u32 },
    Def { block: BlockId, inst_idx: u32 },
}

impl VarOp {
    #[must_use]
    pub const fn def(block: BlockId, inst_idx: u32) -> Self {
        Self::Def { block, inst_idx }
    }
    #[must_use]
    pub const fn use_at(block: BlockId, inst_idx: u32) -> Self {
        Self::Use { block, inst_idx }
    }
    #[must_use]
    pub const fn is_def(self) -> bool {
        matches!(self, Self::Def { .. })
    }

    #[must_use]
    pub const fn block(self) -> BlockId {
        match self {
            Self::Def { block, .. } | Self::Use { block, .. } => block,
        }
    }

    #[must_use]
    pub const fn inst_idx(self) -> u32 {
        match self {
            Self::Def { inst_idx, .. } | Self::Use { inst_idx, .. } => inst_idx,
        }
    }
}

/// An SSA `Phi` node placed at a join block's iterated dominance frontier.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PhiNode {
    pub var: u32,
    pub block: BlockId,
    pub result_version: u32,
    pub incoming: Vec<(BlockId, u32)>,
}

/// A renamed variable definition or use produced by SSA construction.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RenamedOp {
    pub var: u32,
    pub block: BlockId,
    pub inst_idx: u32,
    pub is_def: bool,
    pub version: u32,
}

/// Output of minimal or pruned SSA construction and dominator-tree preorder renaming.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SsaConstructionResult {
    pub dominance_frontiers: Vec<BTreeSet<BlockId>>,
    pub phis: BTreeMap<BlockId, Vec<PhiNode>>,
    pub renamed_ops: BTreeMap<BlockId, Vec<RenamedOp>>,
    pub version_counts: BTreeMap<u32, u32>,
}

impl SsaConstructionResult {
    #[must_use]
    pub fn phis_in(&self, block: BlockId) -> &[PhiNode] {
        self.phis.get(&block).map_or(&[], Vec::as_slice)
    }
    #[must_use]
    pub fn ops_in(&self, block: BlockId) -> &[RenamedOp] {
        self.renamed_ops.get(&block).map_or(&[], Vec::as_slice)
    }
    #[must_use]
    pub fn total_phis(&self) -> usize {
        self.phis.values().map(Vec::len).sum()
    }
}

/// Computes exact dominance frontiers `DF(b)` for all blocks in `cfg`.
#[must_use]
pub fn compute_dominance_frontiers(cfg: &CfgGraph, dom: &DomTree) -> Vec<BTreeSet<BlockId>> {
    let mut df = vec![BTreeSet::new(); cfg.num_blocks()];
    for b_idx in 0..cfg.num_blocks() {
        let b = BlockId(u32::try_from(b_idx).expect("CFG block count overflow"));
        if !dom.is_reachable(b) {
            continue;
        }
        let preds: Vec<BlockId> = cfg
            .preds(b)
            .iter()
            .copied()
            .filter(|&p| dom.is_reachable(p))
            .collect();
        if preds.len() >= 2 || (b == cfg.entry() && !preds.is_empty()) {
            let stop = dom.idom(b);
            for p in preds {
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

/// Computes the iterated dominance frontier `DF+(S)` using a deterministic FIFO worklist.
#[must_use]
pub fn compute_iterated_dominance_frontier(
    df: &[BTreeSet<BlockId>],
    def_blocks: &BTreeSet<BlockId>,
) -> BTreeSet<BlockId> {
    let mut idf = BTreeSet::new();
    let mut worklist: VecDeque<BlockId> = def_blocks.iter().copied().collect();
    let mut in_worklist = def_blocks.clone();
    while let Some(x) = worklist.pop_front() {
        if x.is_some()
            && let Some(frontier) = df.get(x.index())
        {
            for &y in frontier {
                if idf.insert(y) && in_worklist.insert(y) {
                    worklist.push_back(y);
                }
            }
        }
    }
    idf
}

/// Constructs minimal SSA form by inserting `Phi` nodes at `DF+(Defs(v))` and renaming.
#[must_use]
pub fn construct_minimal_ssa(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
) -> SsaConstructionResult {
    construct_ssa_impl(cfg, dom, vars, false)
}

/// Constructs pruned SSA form by restricting `Phi` placement to live-in blocks in `DF+(Defs(v))`.
#[must_use]
pub fn construct_pruned_ssa(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
) -> SsaConstructionResult {
    construct_ssa_impl(cfg, dom, vars, true)
}

fn top_ver(stacks: &BTreeMap<u32, Vec<u32>>, var: u32) -> u32 {
    stacks
        .get(&var)
        .and_then(|s| s.last().copied())
        .unwrap_or(0)
}

struct RenameCtx<'a> {
    cfg: &'a CfgGraph,
    phis: BTreeMap<BlockId, Vec<PhiNode>>,
    block_ops: BTreeMap<BlockId, Vec<(u32, VarOp)>>,
    version_counts: BTreeMap<u32, u32>,
    stacks: BTreeMap<u32, Vec<u32>>,
    renamed_ops: BTreeMap<BlockId, Vec<RenamedOp>>,
}

impl RenameCtx<'_> {
    fn fresh_ver(&mut self, var: u32, pushed: &mut Vec<u32>) -> u32 {
        let counter = self.version_counts.entry(var).or_insert(0);
        *counter += 1;
        let ver = *counter;
        self.stacks.entry(var).or_default().push(ver);
        pushed.push(var);
        ver
    }

    fn enter(&mut self, block: BlockId) -> Vec<u32> {
        let mut pushed = Vec::new();
        let phi_vars: Vec<u32> = self
            .phis
            .get(&block)
            .map_or_else(Vec::new, |v| v.iter().map(|p| p.var).collect());
        let phi_vers: Vec<u32> = phi_vars
            .into_iter()
            .map(|var| self.fresh_ver(var, &mut pushed))
            .collect();
        if let Some(block_phis) = self.phis.get_mut(&block) {
            for (phi, ver) in block_phis.iter_mut().zip(phi_vers) {
                phi.result_version = ver;
            }
        }
        if let Some(ops) = self.block_ops.get(&block).cloned() {
            let mut out = Vec::with_capacity(ops.len());
            for (var, op) in ops {
                let version = if op.is_def() {
                    self.fresh_ver(var, &mut pushed)
                } else {
                    top_ver(&self.stacks, var)
                };
                out.push(RenamedOp {
                    var,
                    block: op.block(),
                    inst_idx: op.inst_idx(),
                    is_def: op.is_def(),
                    version,
                });
            }
            self.renamed_ops.entry(block).or_default().extend(out);
        }
        for &succ in self.cfg.succs(block) {
            if let Some(succ_phis) = self.phis.get_mut(&succ) {
                for phi in succ_phis {
                    phi.incoming.push((block, top_ver(&self.stacks, phi.var)));
                }
            }
        }
        pushed
    }
}

fn construct_ssa_impl(
    cfg: &CfgGraph,
    dom: &DomTree,
    vars: &BTreeMap<u32, Vec<VarOp>>,
    pruned: bool,
) -> SsaConstructionResult {
    let dominance_frontiers = compute_dominance_frontiers(cfg, dom);
    let mut ctx = RenameCtx {
        cfg,
        phis: BTreeMap::new(),
        block_ops: BTreeMap::new(),
        version_counts: BTreeMap::new(),
        stacks: BTreeMap::new(),
        renamed_ops: BTreeMap::new(),
    };

    for (&var, ops) in vars {
        ctx.version_counts.insert(var, 0);
        let mut def_blocks = BTreeSet::new();
        for &op in ops {
            if dom.is_reachable(op.block()) {
                ctx.block_ops.entry(op.block()).or_default().push((var, op));
                if op.is_def() {
                    def_blocks.insert(op.block());
                }
            }
        }
        let live_in = pruned.then(|| compute_var_live_in(cfg, dom, ops));
        for blk in compute_iterated_dominance_frontier(&dominance_frontiers, &def_blocks) {
            if dom.is_reachable(blk) && live_in.as_ref().is_none_or(|live| live.contains(&blk)) {
                ctx.phis.entry(blk).or_default().push(PhiNode {
                    var,
                    block: blk,
                    result_version: 0,
                    incoming: Vec::new(),
                });
            }
        }
    }

    for ops in ctx.block_ops.values_mut() {
        ops.sort_unstable_by_key(|&(var, op)| (op.inst_idx(), op.is_def(), var));
    }

    let entry = cfg.entry();
    if dom.is_reachable(entry) {
        let mut rename_stack = vec![(entry, 0usize, ctx.enter(entry))];
        while let Some((curr, next_child_idx, _)) = rename_stack.last_mut() {
            let children = dom.dom_children(*curr);
            if *next_child_idx < children.len() {
                let child = children[*next_child_idx];
                *next_child_idx += 1;
                let pushed = ctx.enter(child);
                rename_stack.push((child, 0, pushed));
            } else if let Some((_, _, pushed)) = rename_stack.pop() {
                for var in pushed {
                    if let Some(ver_stack) = ctx.stacks.get_mut(&var) {
                        ver_stack.pop();
                    }
                }
            }
        }
    }

    for block_phis in ctx.phis.values_mut() {
        for phi in block_phis {
            phi.incoming.sort_unstable_by_key(|&(pred, _)| pred);
        }
    }
    SsaConstructionResult {
        dominance_frontiers,
        phis: ctx.phis,
        renamed_ops: ctx.renamed_ops,
        version_counts: ctx.version_counts,
    }
}

fn compute_var_live_in(cfg: &CfgGraph, dom: &DomTree, ops: &[VarOp]) -> BTreeSet<BlockId> {
    let mut per_block: BTreeMap<BlockId, Vec<VarOp>> = BTreeMap::new();
    for &op in ops {
        if dom.is_reachable(op.block()) {
            per_block.entry(op.block()).or_default().push(op);
        }
    }

    let (mut use_before_def, mut def_in_block) = (BTreeSet::new(), BTreeSet::new());
    for (blk, mut blk_ops) in per_block {
        blk_ops.sort_unstable_by_key(|op| (op.inst_idx(), op.is_def()));
        if blk_ops.first().is_some_and(|op| !op.is_def()) {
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
            if (use_before_def.contains(&blk) || (out_live && !def_in_block.contains(&blk)))
                && live_in.insert(blk)
            {
                changed = true;
            }
        }
    }
    live_in
}

fn dec_src_count(src_count: &mut BTreeMap<u32, usize>, src: u32) -> bool {
    if let Some(cnt) = src_count.get_mut(&src) {
        *cnt -= 1;
        if *cnt == 0 {
            src_count.remove(&src);
            return true;
        }
    }
    false
}

/// Sequentializes a parallel copy set `(dst, src)` using at most one scratch register `fresh_tmp`
/// (Briggs 1998 / Rideau-Serpette-Leroy 2008).
#[must_use]
pub fn sequentialize_parallel_copies(copies: &[(u32, u32)], fresh_tmp: u32) -> Vec<(u32, u32)> {
    let (mut pending, mut src_count) = (BTreeMap::new(), BTreeMap::new());
    for &(dst, src) in copies {
        if dst == src {
            continue;
        }
        if let Some(prev_src) = pending.insert(dst, src) {
            dec_src_count(&mut src_count, prev_src);
        }
        *src_count.entry(src).or_insert(0) += 1;
    }

    let mut ready: BTreeSet<u32> = pending
        .keys()
        .copied()
        .filter(|d| !src_count.contains_key(d))
        .collect();
    let mut result = Vec::with_capacity(pending.len() + 1);

    while !pending.is_empty() {
        while let Some(dst) = ready.pop_first() {
            if let Some(src) = pending.remove(&dst) {
                result.push((dst, src));
                if dec_src_count(&mut src_count, src) && pending.contains_key(&src) {
                    ready.insert(src);
                }
            }
        }
        if pending.is_empty() {
            break;
        }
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

    const DIAMOND: &[(u32, u32)] = &[(0, 1), (0, 2), (1, 3), (2, 3)];
    const LOOP: &[(u32, u32)] = &[(0, 1), (1, 2), (1, 3), (2, 1)];

    fn b(id: u32) -> BlockId {
        BlockId(id)
    }

    fn mk_cfg(n: usize, edges: &[(u32, u32)]) -> (CfgGraph, DomTree) {
        let mut cfg = CfgGraph::new(n, b(0));
        for &(u, v) in edges {
            cfg.add_edge(b(u), b(v));
        }
        let dom = DomTree::compute(&cfg);
        (cfg, dom)
    }

    fn rop(var: u32, blk: u32, inst_idx: u32, is_def: bool, version: u32) -> RenamedOp {
        RenamedOp {
            var,
            block: b(blk),
            inst_idx,
            is_def,
            version,
        }
    }

    fn check_par_copy(copies: &[(u32, u32)], seq: &[(u32, u32)], init_pairs: &[(u32, i64)]) {
        let init: BTreeMap<u32, i64> = init_pairs.iter().copied().collect();
        let mut expected = init.clone();
        for &(dst, src) in copies {
            expected.insert(dst, *init.get(&src).expect("source initialized"));
        }
        let mut actual = init;
        for &(dst, src) in seq {
            let val = *actual.get(&src).expect("source initialized");
            actual.insert(dst, val);
        }
        for &(r, _) in init_pairs {
            assert_eq!(actual.get(&r), expected.get(&r));
        }
    }

    #[test]
    fn diamond_dominance_frontiers() {
        let (cfg, dom) = mk_cfg(4, DIAMOND);
        let df = compute_dominance_frontiers(&cfg, &dom);
        assert!(df[0].is_empty() && df[3].is_empty());
        assert_eq!(
            (&df[1], &df[2]),
            (&BTreeSet::from([b(3)]), &BTreeSet::from([b(3)]))
        );
        for (idx, frontier) in df.iter().enumerate() {
            let blk = b(u32::try_from(idx).expect("small test CFG"));
            let expected: BTreeSet<BlockId> = dom.dominance_frontier(blk).iter().copied().collect();
            assert_eq!(frontier, &expected);
        }
    }

    #[test]
    fn loop_dominance_frontiers_and_idf() {
        let (cfg, dom) = mk_cfg(4, LOOP);
        let df = compute_dominance_frontiers(&cfg, &dom);
        assert!(df[0].is_empty() && df[3].is_empty());
        assert_eq!(
            (&df[1], &df[2]),
            (&BTreeSet::from([b(1)]), &BTreeSet::from([b(1)]))
        );
        assert_eq!(
            compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)])),
            BTreeSet::from([b(1)])
        );
    }

    #[test]
    fn nested_diamond_iterated_dominance_frontier() {
        let (cfg, dom) = mk_cfg(6, &[(0, 1), (0, 5), (1, 2), (1, 3), (2, 4), (3, 4), (4, 5)]);
        let df = compute_dominance_frontiers(&cfg, &dom);
        assert_eq!(
            (&df[2], &df[4]),
            (&BTreeSet::from([b(4)]), &BTreeSet::from([b(5)]))
        );
        assert_eq!(
            compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)])),
            BTreeSet::from([b(4), b(5)])
        );
    }

    #[test]
    fn minimal_ssa_diamond_phi_and_renaming() {
        let (cfg, dom) = mk_cfg(4, DIAMOND);
        let vars = BTreeMap::from([(
            0u32,
            vec![
                VarOp::def(b(0), 0),
                VarOp::def(b(1), 0),
                VarOp::use_at(b(2), 0),
                VarOp::use_at(b(3), 0),
            ],
        )]);
        let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
        assert_eq!(
            (ssa.total_phis(), ssa.version_counts.get(&0)),
            (1, Some(&3))
        );
        let b3_phis = ssa.phis_in(b(3));
        assert_eq!(b3_phis.len(), 1);
        assert_eq!((b3_phis[0].var, b3_phis[0].block), (0, b(3)));
        assert_eq!(b3_phis[0].incoming, vec![(b(1), 2), (b(2), 1)]);
        let phi_ver = b3_phis[0].result_version;
        assert_eq!(ssa.ops_in(b(0)), &[rop(0, 0, 0, true, 1)]);
        assert_eq!(ssa.ops_in(b(1)), &[rop(0, 1, 0, true, 2)]);
        assert_eq!(ssa.ops_in(b(2)), &[rop(0, 2, 0, false, 1)]);
        assert_eq!(ssa.ops_in(b(3)), &[rop(0, 3, 0, false, phi_ver)]);
    }

    #[test]
    fn minimal_ssa_loop_backedge_and_same_inst_use_before_def() {
        let (cfg, dom) = mk_cfg(4, LOOP);
        let vars = BTreeMap::from([(
            7u32,
            vec![
                VarOp::def(b(0), 0),
                VarOp::use_at(b(1), 0),
                VarOp::def(b(2), 0),
                VarOp::use_at(b(2), 0),
                VarOp::use_at(b(3), 0),
            ],
        )]);
        let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
        assert_eq!(ssa.total_phis(), 1);
        let b1_phis = ssa.phis_in(b(1));
        assert_eq!((b1_phis.len(), b1_phis[0].result_version), (1, 2));
        assert_eq!(b1_phis[0].incoming, vec![(b(0), 1), (b(2), 3)]);
        assert_eq!(
            ssa.ops_in(b(2)),
            &[rop(7, 2, 0, false, 2), rop(7, 2, 0, true, 3)]
        );
        assert_eq!(ssa.ops_in(b(3))[0].version, 2);
    }

    #[test]
    fn pruned_ssa_omits_dead_phi() {
        let (cfg, dom) = mk_cfg(4, DIAMOND);
        let vars = BTreeMap::from([(1u32, vec![VarOp::def(b(1), 0), VarOp::def(b(2), 0)])]);
        assert_eq!(
            construct_minimal_ssa(&cfg, &dom, &vars).phis_in(b(3)).len(),
            1
        );
        assert_eq!(construct_pruned_ssa(&cfg, &dom, &vars).total_phis(), 0);
    }

    #[test]
    fn parallel_copy_two_cycle_swap() {
        let copies = [(1, 2), (2, 1)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!(seq, vec![(99, 1), (1, 2), (2, 99)]);
        check_par_copy(&copies, &seq, &[(1, 100), (2, 200)]);
    }

    #[test]
    fn parallel_copy_three_cycle_and_chain() {
        let copies = [(1, 2), (2, 3), (3, 1), (4, 1), (5, 5)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!((seq.len(), seq[0]), (5, (4, 1)));
        check_par_copy(
            &copies,
            &seq,
            &[(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)],
        );
    }

    #[test]
    fn parallel_copy_multiple_disjoint_cycles_reuse_single_tmp() {
        let copies = [(1, 2), (2, 1), (3, 4), (4, 3), (5, 6), (6, 7)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!(seq.len(), 8);
        assert!(seq.iter().any(|&(d, _)| d == 99));
        check_par_copy(
            &copies,
            &seq,
            &[
                (1, 11),
                (2, 22),
                (3, 33),
                (4, 44),
                (5, 55),
                (6, 66),
                (7, 77),
            ],
        );
    }

    #[test]
    fn parallel_copy_acyclic_needs_no_tmp() {
        let copies = [(3, 4), (2, 3), (1, 2), (10, 4)];
        let seq = sequentialize_parallel_copies(&copies, 99);
        assert_eq!(seq.len(), 4);
        assert!(seq.iter().all(|&(d, s)| d != 99 && s != 99));
        check_par_copy(&copies, &seq, &[(1, 1), (2, 2), (3, 3), (4, 4), (10, 10)]);
    }
}
