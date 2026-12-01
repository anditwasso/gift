//! `Hybrid-SemiNCA-BLT` dominator tree, dominance frontiers, Tarjan SCC, and
//! natural loop analysis over a `GPQ-SSA` control-flow graph (`CfgView`).
//!
//! Conforms to `Gift Core v1.0` Clean Spec (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md` §3.2):
//! - `|B| <= 4096`: Semi-NCA (Georgiadis 2005) for minimal constant overhead.
//! - `|B| > 4096`: Balanced Lengauer-Tarjan (BLT) for $O((V + E)\alpha(E, V))$ worst-case bound.
//! - Zero external dependencies, `#![forbid(unsafe_code)]`, and strictly deterministic.

use crate::upq::BlockId;

/// Reachable-block threshold switching from Semi-NCA to Balanced Lengauer-Tarjan.
pub const SEMI_NCA_THRESHOLD: usize = 4096;

/// Algorithm selected by [`DomTree::compute`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum DomStrategy {
    /// Semi-NCA (fast path for `|B| <= 4096`).
    SemiNca,
    /// Balanced Lengauer-Tarjan (near-linear worst-case path for `|B| > 4096`).
    BalancedLengauerTarjan,
}

fn block_slice(table: &[Vec<BlockId>], block: BlockId) -> &[BlockId] {
    if block.is_none() {
        &[]
    } else {
        table.get(block.index()).map_or(&[], Vec::as_slice)
    }
}

fn block_get<T: Copy>(table: &[T], block: BlockId, default: T) -> T {
    if block.is_none() {
        default
    } else {
        table.get(block.index()).copied().unwrap_or(default)
    }
}

/// Adjacency-list view of a function's control-flow graph indexed by [`BlockId`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CfgView {
    entry: BlockId,
    succs: Vec<Vec<BlockId>>,
    preds: Vec<Vec<BlockId>>,
}

impl CfgView {
    /// Creates a CFG with `num_blocks` basic blocks (`0..num_blocks`) and the given `entry`.
    #[must_use]
    pub fn new(num_blocks: usize, entry: BlockId) -> Self {
        Self {
            entry,
            succs: vec![Vec::new(); num_blocks],
            preds: vec![Vec::new(); num_blocks],
        }
    }

    /// Builds a [`CfgView`] directly from a successor adjacency list, populating predecessors.
    #[must_use]
    pub fn from_succs(entry: BlockId, succs: Vec<Vec<BlockId>>) -> Self {
        let mut cfg = Self::new(succs.len(), entry);
        for (u_idx, outs) in succs.into_iter().enumerate() {
            let from = BlockId(u32::try_from(u_idx).expect("CFG block count overflow"));
            for to in outs {
                cfg.add_edge(from, to);
            }
        }
        cfg
    }

    /// Adds a directed edge `from -> to` if both blocks are in range and not already present.
    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        if from.is_none() || to.is_none() {
            return;
        }
        let (u, v) = (from.index(), to.index());
        if u >= self.succs.len() || v >= self.succs.len() {
            return;
        }
        if !self.succs[u].contains(&to) {
            self.succs[u].push(to);
        }
        if !self.preds[v].contains(&from) {
            self.preds[v].push(from);
        }
    }

    #[must_use]
    pub fn num_blocks(&self) -> usize {
        self.succs.len()
    }
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        self.entry
    }
    #[must_use]
    pub fn succs(&self, block: BlockId) -> &[BlockId] {
        block_slice(&self.succs, block)
    }
    #[must_use]
    pub fn preds(&self, block: BlockId) -> &[BlockId] {
        block_slice(&self.preds, block)
    }
}

/// Dominator tree, Euler-tour dominance timestamps, and dominance frontiers.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DomTree {
    entry: BlockId,
    strategy: DomStrategy,
    idom: Vec<BlockId>,
    children: Vec<Vec<BlockId>>,
    df: Vec<Vec<BlockId>>,
    dom_in: Vec<u32>,
    dom_out: Vec<u32>,
    rpo: Vec<BlockId>,
    reachable_count: usize,
}

/// Internal iterative DFS tree representation (1-based DFS numbering: `1..=n`).
struct DfsForest {
    dfs_num: Vec<u32>,
    vertex: Vec<BlockId>,
    parent: Vec<u32>,
    rpo: Vec<BlockId>,
}

impl DfsForest {
    fn compute(cfg: &CfgView) -> Self {
        let (num_blocks, entry) = (cfg.num_blocks(), cfg.entry());
        let (mut dfs_num, mut vertex, mut parent) =
            (vec![0u32; num_blocks], vec![BlockId::NONE], vec![0u32]);
        let mut postorder = Vec::new();

        if entry.is_some() && entry.index() < num_blocks {
            dfs_num[entry.index()] = 1;
            vertex.push(entry);
            parent.push(0);
            let mut stack = vec![(entry, 0usize)];
            while let Some((u, next_idx)) = stack.last_mut() {
                let (u_blk, succs) = (*u, cfg.succs(*u));
                if *next_idx < succs.len() {
                    let v = succs[*next_idx];
                    *next_idx += 1;
                    if v.is_some() && v.index() < num_blocks && dfs_num[v.index()] == 0 {
                        dfs_num[v.index()] =
                            u32::try_from(vertex.len()).expect("DFS block count overflow");
                        vertex.push(v);
                        parent.push(dfs_num[u_blk.index()]);
                        stack.push((v, 0));
                    }
                } else {
                    postorder.push(u_blk);
                    stack.pop();
                }
            }
        }
        postorder.reverse();
        Self {
            dfs_num,
            vertex,
            parent,
            rpo: postorder,
        }
    }

    fn reachable_count(&self) -> usize {
        self.vertex.len() - 1
    }
    fn dfs_of(&self, block: BlockId) -> u32 {
        block_get(&self.dfs_num, block, 0)
    }
}

impl DomTree {
    /// Computes the dominator tree and dominance frontiers using the hybrid policy
    /// (`SemiNca` for `|B| <= 4096`, `BalancedLengauerTarjan` for `|B| > 4096`).
    #[must_use]
    pub fn compute(cfg: &CfgView) -> Self {
        let dfs = DfsForest::compute(cfg);
        let strategy = if dfs.reachable_count() <= SEMI_NCA_THRESHOLD {
            DomStrategy::SemiNca
        } else {
            DomStrategy::BalancedLengauerTarjan
        };
        Self::build_from_dfs(cfg, dfs, strategy)
    }

    /// Computes the dominator tree with an explicitly forced [`DomStrategy`].
    #[must_use]
    pub fn compute_with_strategy(cfg: &CfgView, strategy: DomStrategy) -> Self {
        Self::build_from_dfs(cfg, DfsForest::compute(cfg), strategy)
    }

    fn build_from_dfs(cfg: &CfgView, dfs: DfsForest, strategy: DomStrategy) -> Self {
        let (num_blocks, n) = (cfg.num_blocks(), dfs.reachable_count());
        let idom_dfs = compute_idoms(cfg, &dfs, strategy);
        let (mut idom, mut children) = (
            vec![BlockId::NONE; num_blocks],
            vec![Vec::new(); num_blocks],
        );

        for w in 2..=n {
            let (b, d_dfs) = (dfs.vertex[w], idom_dfs[w] as usize);
            if (1..=n).contains(&d_dfs) {
                let d_blk = dfs.vertex[d_dfs];
                idom[b.index()] = d_blk;
                children[d_blk.index()].push(b);
            }
        }
        for ch in &mut children {
            ch.sort_unstable();
        }

        // Euler-tour timestamps on the dominator tree for O(1) dominance queries.
        let (mut dom_in, mut dom_out) = (vec![0u32; num_blocks], vec![0u32; num_blocks]);
        if n > 0 {
            let (entry, mut timer) = (cfg.entry(), 1u32);
            dom_in[entry.index()] = timer;
            let mut stack = vec![(entry, 0usize)];
            while let Some((u, next_idx)) = stack.last_mut() {
                let u_idx = u.index();
                if *next_idx < children[u_idx].len() {
                    let c = children[u_idx][*next_idx];
                    *next_idx += 1;
                    timer += 1;
                    dom_in[c.index()] = timer;
                    stack.push((c, 0));
                } else {
                    timer += 1;
                    dom_out[u_idx] = timer;
                    stack.pop();
                }
            }
        }

        // Dominance frontiers (Cooper-Harvey-Kennedy, handling entry back-edges).
        let mut df = vec![Vec::new(); num_blocks];
        for w in 1..=n {
            let b = dfs.vertex[w];
            let preds: Vec<BlockId> = cfg
                .preds(b)
                .iter()
                .copied()
                .filter(|&p| dfs.dfs_of(p) != 0)
                .collect();
            if preds.len() >= 2 || (b == cfg.entry() && !preds.is_empty()) {
                let stop = idom[b.index()];
                for p in preds {
                    let mut runner = p;
                    while runner.is_some() && runner != stop {
                        df[runner.index()].push(b);
                        runner = idom[runner.index()];
                    }
                }
            }
        }
        for frontier in &mut df {
            frontier.sort_unstable();
            frontier.dedup();
        }

        Self {
            entry: cfg.entry(),
            strategy,
            idom,
            children,
            df,
            dom_in,
            dom_out,
            rpo: dfs.rpo,
            reachable_count: n,
        }
    }

    #[must_use]
    pub const fn strategy(&self) -> DomStrategy {
        self.strategy
    }
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        self.entry
    }
    #[must_use]
    pub const fn reachable_count(&self) -> usize {
        self.reachable_count
    }
    #[must_use]
    pub fn is_reachable(&self, block: BlockId) -> bool {
        block_get(&self.dom_in, block, 0) != 0
    }
    #[must_use]
    pub fn idom(&self, block: BlockId) -> BlockId {
        block_get(&self.idom, block, BlockId::NONE)
    }
    #[must_use]
    pub fn idoms(&self) -> &[BlockId] {
        &self.idom
    }
    #[must_use]
    pub fn dom_children(&self, block: BlockId) -> &[BlockId] {
        block_slice(&self.children, block)
    }
    #[must_use]
    pub fn dominance_frontier(&self, block: BlockId) -> &[BlockId] {
        block_slice(&self.df, block)
    }
    #[must_use]
    pub fn rpo(&self) -> &[BlockId] {
        &self.rpo
    }

    /// Returns `true` if `a` dominates `b` (`a dom b`, reflexive) in $O(1)$ time.
    #[must_use]
    pub fn dominates(&self, a: BlockId, b: BlockId) -> bool {
        self.is_reachable(a)
            && self.is_reachable(b)
            && self.dom_in[a.index()] <= self.dom_in[b.index()]
            && self.dom_out[b.index()] <= self.dom_out[a.index()]
    }

    /// Returns `true` if `a` strictly dominates `b` (`a sdom b`, irreflexive) in $O(1)$ time.
    #[must_use]
    pub fn strictly_dominates(&self, a: BlockId, b: BlockId) -> bool {
        a != b && self.dominates(a, b)
    }
}

/// Shared iterative path-compression state for Semi-NCA and Balanced Lengauer-Tarjan.
struct DsuState {
    semi: Vec<u32>,
    ancestor: Vec<u32>,
    label: Vec<u32>,
    path_buf: Vec<u32>,
}

impl DsuState {
    fn new(n: usize) -> Self {
        Self {
            semi: (0..=n as u32).collect(),
            ancestor: vec![0u32; n + 1],
            label: (0..=n as u32).collect(),
            path_buf: Vec::new(),
        }
    }

    fn compress(&mut self, v: u32) {
        self.path_buf.clear();
        let mut curr = v;
        while self.ancestor[self.ancestor[curr as usize] as usize] != 0 {
            self.path_buf.push(curr);
            curr = self.ancestor[curr as usize];
        }
        for &node in self.path_buf.iter().rev() {
            let anc = self.ancestor[node as usize];
            if self.semi[self.label[anc as usize] as usize]
                < self.semi[self.label[node as usize] as usize]
            {
                self.label[node as usize] = self.label[anc as usize];
            }
            self.ancestor[node as usize] = self.ancestor[anc as usize];
        }
    }

    fn eval(&mut self, v: u32, balanced: bool) -> u32 {
        if self.ancestor[v as usize] == 0 {
            return if balanced { self.label[v as usize] } else { v };
        }
        self.compress(v);
        if !balanced {
            return self.label[v as usize];
        }
        let anc = self.ancestor[v as usize];
        let (lv, la) = (self.label[v as usize], self.label[anc as usize]);
        if self.semi[la as usize] >= self.semi[lv as usize] {
            lv
        } else {
            la
        }
    }

    fn link_balanced(&mut self, v: u32, w: u32, size: &mut [u32], child: &mut [u32]) {
        let (mut s, sw) = (w, self.semi[self.label[w as usize] as usize]);
        while sw < self.semi[self.label[child[s as usize] as usize] as usize] {
            let cs = child[s as usize] as usize;
            if size[s as usize] + size[child[cs] as usize] >= 2 * size[cs] {
                self.ancestor[cs] = s;
                child[s as usize] = child[cs];
            } else {
                size[cs] = size[s as usize];
                self.ancestor[s as usize] = cs as u32;
                s = cs as u32;
            }
        }
        self.label[s as usize] = self.label[w as usize];
        size[v as usize] += size[w as usize];
        if size[v as usize] < 2 * size[w as usize] {
            core::mem::swap(&mut s, &mut child[v as usize]);
        }
        while s != 0 {
            self.ancestor[s as usize] = v;
            s = child[s as usize];
        }
    }
}

/// Computes 1-based `idom_dfs[1..=n]` via Semi-NCA or Balanced Lengauer-Tarjan.
fn compute_idoms(cfg: &CfgView, dfs: &DfsForest, strategy: DomStrategy) -> Vec<u32> {
    let n = dfs.reachable_count();
    let mut idom = vec![0u32; n + 1];
    if n <= 1 {
        return idom;
    }

    let mut dsu = DsuState::new(n);
    let balanced = strategy == DomStrategy::BalancedLengauerTarjan;
    let (mut size, mut child, mut bucket) = if balanced {
        let mut sz = vec![1u32; n + 1];
        sz[0] = 0;
        (sz, vec![0u32; n + 1], vec![Vec::new(); n + 1])
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };

    // Phase 1: Semidominators in reverse DFS order.
    for w in (2..=n).rev() {
        let mut s = if balanced { dsu.semi[w] } else { dfs.parent[w] };
        for &pred_blk in cfg.preds(dfs.vertex[w]) {
            let v = dfs.dfs_of(pred_blk);
            if v != 0 {
                let u = dsu.eval(v, balanced);
                s = s.min(dsu.semi[u as usize]);
            }
        }
        dsu.semi[w] = s;

        let p_w = dfs.parent[w];
        if balanced {
            bucket[s as usize].push(w as u32);
            dsu.link_balanced(p_w, w as u32, &mut size, &mut child);
            for v in core::mem::take(&mut bucket[p_w as usize]) {
                let u = dsu.eval(v, true);
                idom[v as usize] = if dsu.semi[u as usize] < dsu.semi[v as usize] {
                    u
                } else {
                    p_w
                };
            }
        } else {
            dsu.label[w] = w as u32;
            dsu.ancestor[w] = p_w;
        }
    }

    // Phase 2: Explicit idom adjustment (NCA walk for Semi-NCA, bucket resolution for BLT).
    for w in 2..=n {
        if balanced {
            if idom[w] != dsu.semi[w] {
                idom[w] = idom[idom[w] as usize];
            }
        } else {
            let mut d = dfs.parent[w];
            while d > dsu.semi[w] {
                d = idom[d as usize];
            }
            idom[w] = d;
        }
    }
    idom
}

// ============================================================================
// Tarjan Strongly Connected Components & Natural Loop Detection
// ============================================================================

/// A strongly connected component discovered by Tarjan's algorithm.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Scc {
    pub blocks: Vec<BlockId>,
    pub is_cyclic: bool,
}

/// A natural loop identified by back-edges `u -> header` where `header dom u`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct NaturalLoop {
    pub header: BlockId,
    pub back_edges: Vec<BlockId>,
    pub blocks: Vec<BlockId>,
    pub depth: u32,
    pub parent_header: BlockId,
}

/// Combined Tarjan SCC decomposition and natural loop forest for a CFG.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LoopForest {
    pub sccs: Vec<Scc>,
    pub loops: Vec<NaturalLoop>,
    pub irreducible_sccs: Vec<usize>,
    pub block_loop_depth: Vec<u32>,
}

impl LoopForest {
    #[must_use]
    pub fn is_reducible(&self) -> bool {
        self.irreducible_sccs.is_empty()
    }
    #[must_use]
    pub fn loop_headers(&self) -> Vec<BlockId> {
        self.loops.iter().map(|l| l.header).collect()
    }
    #[must_use]
    pub fn loop_by_header(&self, header: BlockId) -> Option<&NaturalLoop> {
        self.loops.iter().find(|l| l.header == header)
    }
    #[must_use]
    pub fn loop_depth(&self, block: BlockId) -> u32 {
        block_get(&self.block_loop_depth, block, 0)
    }
}

/// Computes strongly connected components of reachable blocks via iterative Tarjan SCC.
#[must_use]
pub fn compute_sccs(cfg: &CfgView) -> Vec<Scc> {
    let (n, entry) = (cfg.num_blocks(), cfg.entry());
    if entry.is_none() || entry.index() >= n {
        return Vec::new();
    }

    let (mut index, mut lowlink, mut on_stack) = (vec![0u32; n], vec![0u32; n], vec![false; n]);
    let (mut tarjan_stack, mut sccs, mut call_stack) =
        (vec![entry], Vec::new(), vec![(entry, 0usize)]);
    let mut next_index = 2u32;
    (
        index[entry.index()],
        lowlink[entry.index()],
        on_stack[entry.index()],
    ) = (1, 1, true);

    while let Some((u, next_succ)) = call_stack.last_mut() {
        let (u_blk, u_idx) = (*u, u.index());
        let succs = cfg.succs(u_blk);
        if *next_succ < succs.len() {
            let v = succs[*next_succ];
            *next_succ += 1;
            if v.is_none() || v.index() >= n {
                continue;
            }
            let v_idx = v.index();
            if index[v_idx] == 0 {
                (index[v_idx], lowlink[v_idx], on_stack[v_idx]) = (next_index, next_index, true);
                next_index += 1;
                tarjan_stack.push(v);
                call_stack.push((v, 0));
            } else if on_stack[v_idx] {
                lowlink[u_idx] = lowlink[u_idx].min(index[v_idx]);
            }
        } else {
            if lowlink[u_idx] == index[u_idx] {
                let mut blocks = Vec::new();
                while let Some(w) = tarjan_stack.pop() {
                    on_stack[w.index()] = false;
                    blocks.push(w);
                    if w == u_blk {
                        break;
                    }
                }
                blocks.sort_unstable();
                let is_cyclic = blocks.len() > 1
                    || (blocks.len() == 1 && cfg.succs(blocks[0]).contains(&blocks[0]));
                sccs.push(Scc { blocks, is_cyclic });
            }
            call_stack.pop();
            if let Some((parent, _)) = call_stack.last() {
                lowlink[parent.index()] = lowlink[parent.index()].min(lowlink[u_idx]);
            }
        }
    }
    sccs
}

/// Computes Tarjan SCCs, natural loops, loop nesting depths, and irreducible loop detection.
#[must_use]
pub fn compute_loops(cfg: &CfgView, dom: &DomTree) -> LoopForest {
    let (n, sccs) = (cfg.num_blocks(), compute_sccs(cfg));
    let mut header_back_edges: Vec<Vec<BlockId>> = vec![Vec::new(); n];
    for &u in dom.rpo() {
        for &h in cfg.succs(u) {
            if dom.dominates(h, u) {
                header_back_edges[h.index()].push(u);
            }
        }
    }

    let (mut loops, mut mark, mut worklist) = (Vec::new(), vec![false; n], Vec::new());
    for (h_idx, mut back_edges) in header_back_edges.into_iter().enumerate() {
        if back_edges.is_empty() {
            continue;
        }
        let header = BlockId(u32::try_from(h_idx).expect("block index overflow"));
        back_edges.sort_unstable();
        back_edges.dedup();

        let mut body = vec![header];
        mark[h_idx] = true;
        worklist.clear();
        for &src in &back_edges {
            if !mark[src.index()] {
                mark[src.index()] = true;
                body.push(src);
                worklist.push(src);
            }
        }
        while let Some(cur) = worklist.pop() {
            for &p in cfg.preds(cur) {
                if dom.is_reachable(p) && !mark[p.index()] {
                    mark[p.index()] = true;
                    body.push(p);
                    worklist.push(p);
                }
            }
        }
        for &b in &body {
            mark[b.index()] = false;
        }
        body.sort_unstable();
        loops.push(NaturalLoop {
            header,
            back_edges,
            blocks: body,
            depth: 1,
            parent_header: BlockId::NONE,
        });
    }

    for i in 0..loops.len() {
        let h_i = loops[i].header;
        let (mut depth, mut best_size, mut best_parent) = (1u32, usize::MAX, BlockId::NONE);
        for (j, other) in loops.iter().enumerate() {
            if i != j && other.blocks.binary_search(&h_i).is_ok() {
                depth += 1;
                if other.blocks.len() < best_size {
                    (best_size, best_parent) = (other.blocks.len(), other.header);
                }
            }
        }
        (loops[i].depth, loops[i].parent_header) = (depth, best_parent);
    }

    let mut block_loop_depth = vec![0u32; n];
    for lp in &loops {
        for &b in &lp.blocks {
            block_loop_depth[b.index()] = block_loop_depth[b.index()].max(lp.depth);
        }
    }

    let mut irreducible_sccs = Vec::new();
    for (scc_idx, scc) in sccs.iter().enumerate() {
        if !scc.is_cyclic {
            continue;
        }
        for &b in &scc.blocks {
            mark[b.index()] = true;
        }
        let entries = scc
            .blocks
            .iter()
            .filter(|&&b| {
                b == cfg.entry()
                    || cfg
                        .preds(b)
                        .iter()
                        .any(|&p| dom.is_reachable(p) && !mark[p.index()])
            })
            .count();
        for &b in &scc.blocks {
            mark[b.index()] = false;
        }
        if entries >= 2 {
            irreducible_sccs.push(scc_idx);
        }
    }

    LoopForest {
        sccs,
        loops,
        irreducible_sccs,
        block_loop_depth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn b(id: u32) -> BlockId {
        BlockId(id)
    }
    fn ids(xs: &[u32]) -> Vec<BlockId> {
        xs.iter().map(|&x| b(x)).collect()
    }
    fn cfg_from(adj: &[&[u32]]) -> CfgView {
        CfgView::from_succs(b(0), adj.iter().map(|s| ids(s)).collect())
    }

    fn assert_strategies_agree(cfg: &CfgView) -> DomTree {
        let semi = DomTree::compute_with_strategy(cfg, DomStrategy::SemiNca);
        let blt = DomTree::compute_with_strategy(cfg, DomStrategy::BalancedLengauerTarjan);
        assert_eq!(semi.idoms(), blt.idoms(), "Semi-NCA and BLT idom mismatch");
        for i in 0..cfg.num_blocks() {
            let blk = b(i as u32);
            assert_eq!(
                semi.dom_children(blk),
                blt.dom_children(blk),
                "dom_children mismatch at {blk:?}"
            );
            assert_eq!(
                semi.dominance_frontier(blk),
                blt.dominance_frontier(blk),
                "df mismatch at {blk:?}"
            );
        }
        DomTree::compute(cfg)
    }

    fn check_idoms(dom: &DomTree, pairs: &[(u32, u32)]) {
        for &(blk, parent) in pairs {
            assert_eq!(dom.idom(b(blk)), b(parent));
        }
    }

    fn check_df(dom: &DomTree, pairs: &[(u32, &[u32])]) {
        for &(blk, df) in pairs {
            assert_eq!(dom.dominance_frontier(b(blk)), ids(df));
        }
    }

    #[test]
    fn diamond_cfg_dom_and_frontiers() {
        let cfg = cfg_from(&[&[1, 2], &[3], &[3], &[]]);
        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.strategy(), DomStrategy::SemiNca);
        assert_eq!(dom.idom(b(0)), BlockId::NONE);
        check_idoms(&dom, &[(1, 0), (2, 0), (3, 0)]);
        assert_eq!(dom.dom_children(b(0)), ids(&[1, 2, 3]));
        assert!(
            dom.dominates(b(0), b(3)) && !dom.dominates(b(1), b(3)) && !dom.dominates(b(2), b(3))
        );
        check_df(&dom, &[(0, &[]), (1, &[3]), (2, &[3]), (3, &[])]);
        let loops = compute_loops(&cfg, &dom);
        assert!(loops.is_reducible() && loops.loop_headers().is_empty());
    }

    #[test]
    fn linear_chain_and_unreachable_block() {
        let mut cfg = CfgView::new(6, b(0));
        for (u, v) in [(0, 1), (1, 2), (2, 3), (3, 4), (5, 3)] {
            cfg.add_edge(b(u), b(v));
        }
        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.reachable_count(), 5);
        assert!(!dom.is_reachable(b(5)) && dom.idom(b(5)) == BlockId::NONE);
        for i in 1..5 {
            assert_eq!(dom.idom(b(i)), b(i - 1));
            assert!(dom.strictly_dominates(b(0), b(i)));
            assert_eq!(dom.dominance_frontier(b(i)), &[]);
        }
        assert_eq!(dom.dominance_frontier(b(0)), &[]);
    }

    #[test]
    fn nested_natural_loops_and_depths() {
        let cfg = cfg_from(&[&[1], &[2, 5], &[3, 4], &[2], &[1], &[]]);
        let dom = assert_strategies_agree(&cfg);
        check_idoms(&dom, &[(1, 0), (2, 1), (3, 2), (4, 2), (5, 1)]);
        check_df(&dom, &[(1, &[1]), (2, &[1, 2]), (3, &[2]), (4, &[1])]);
        let forest = compute_loops(&cfg, &dom);
        assert!(forest.is_reducible() && forest.loop_headers() == ids(&[1, 2]));
        let outer = forest.loop_by_header(b(1)).expect("outer loop");
        assert_eq!(
            (outer.depth, outer.parent_header, &outer.blocks),
            (1, BlockId::NONE, &ids(&[1, 2, 3, 4]))
        );
        let inner = forest.loop_by_header(b(2)).expect("inner loop");
        assert_eq!(
            (inner.depth, inner.parent_header, &inner.blocks),
            (2, b(1), &ids(&[2, 3]))
        );
        for (blk, depth) in [(0, 0), (1, 1), (2, 2), (3, 2), (4, 1), (5, 0)] {
            assert_eq!(forest.loop_depth(b(blk)), depth);
        }
    }

    #[test]
    fn irreducible_two_entry_loop_detected() {
        let cfg = cfg_from(&[&[1, 2], &[2, 3], &[1, 3], &[]]);
        let dom = assert_strategies_agree(&cfg);
        check_idoms(&dom, &[(1, 0), (2, 0), (3, 0)]);
        check_df(&dom, &[(1, &[2, 3]), (2, &[1, 3])]);
        let forest = compute_loops(&cfg, &dom);
        assert!(
            !forest.is_reducible(),
            "two-entry cycle must be flagged irreducible"
        );
        assert_eq!(forest.irreducible_sccs.len(), 1);
        assert!(forest.loop_headers().is_empty());
        let irr = &forest.sccs[forest.irreducible_sccs[0]];
        assert!(irr.is_cyclic && irr.blocks == ids(&[1, 2]));
    }

    #[test]
    fn hybrid_threshold_switches_to_blt_above_4096() {
        let n = SEMI_NCA_THRESHOLD + 4;
        let mut cfg = CfgView::new(n, b(0));
        for i in 0..(n - 1) {
            cfg.add_edge(b(i as u32), b((i + 1) as u32));
            if i + 2 < n && i % 64 == 0 {
                cfg.add_edge(b(i as u32), b((i + 2) as u32));
            }
        }
        let dom = DomTree::compute(&cfg);
        assert_eq!(dom.strategy(), DomStrategy::BalancedLengauerTarjan);
        assert_eq!(dom.reachable_count(), n);
        assert_eq!(
            dom.idoms(),
            DomTree::compute_with_strategy(&cfg, DomStrategy::SemiNca).idoms()
        );
    }
}
