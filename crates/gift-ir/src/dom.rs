//! `Hybrid-SemiNCA-BLT` dominator tree, dominance frontiers, Tarjan SCC, and
//! natural loop analysis over a `GPQ-SSA` control-flow graph (`CfgView`).
//!
//! Conforms to `Gift Core v1.0` Clean Spec (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md` §3.2):
//! - `|B| <= 4096`: Semi-NCA (Georgiadis 2005) for minimal constant overhead.
//! - `|B| > 4096`: Balanced Lengauer-Tarjan (BLT) for $O((V + E)\alpha(E, V))$ worst-case bound.
//! - Zero external dependencies, `#![forbid(unsafe_code)]`, and strictly deterministic
//!   (no randomized hash tables; all adjacency/frontier/SCC sets are integer-ordered).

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

    /// Builds a [`CfgView`] directly from a successor adjacency list, populating
    /// predecessor lists deterministically.
    #[must_use]
    pub fn from_succs(entry: BlockId, succs: Vec<Vec<BlockId>>) -> Self {
        let num_blocks = succs.len();
        let mut cfg = Self::new(num_blocks, entry);
        for (u_idx, outs) in succs.into_iter().enumerate() {
            let from = BlockId(u32::try_from(u_idx).expect("CFG block count overflow"));
            for to in outs {
                cfg.add_edge(from, to);
            }
        }
        cfg
    }

    /// Adds a directed edge `from -> to` if both blocks are in range and the edge
    /// is not already present.
    pub fn add_edge(&mut self, from: BlockId, to: BlockId) {
        if from.is_none() || to.is_none() {
            return;
        }
        let u = from.index();
        let v = to.index();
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

    /// Returns the total number of blocks in the CFG.
    #[must_use]
    pub fn num_blocks(&self) -> usize {
        self.succs.len()
    }

    /// Returns the entry [`BlockId`].
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        self.entry
    }

    /// Returns the successor slice for `block`.
    #[must_use]
    pub fn succs(&self, block: BlockId) -> &[BlockId] {
        if block.is_none() {
            return &[];
        }
        self.succs.get(block.index()).map_or(&[], Vec::as_slice)
    }

    /// Returns the predecessor slice for `block`.
    #[must_use]
    pub fn preds(&self, block: BlockId) -> &[BlockId] {
        if block.is_none() {
            return &[];
        }
        self.preds.get(block.index()).map_or(&[], Vec::as_slice)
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
    /// `dfs_num[block.index()]` is `0` if unreachable, else `1..=n`.
    dfs_num: Vec<u32>,
    /// `vertex[d]` (for `1..=n`) is the `BlockId` with DFS number `d`.
    vertex: Vec<BlockId>,
    /// `parent[d]` (for `1..=n`) is the DFS number of `vertex[d]`'s DFS parent (`0` for root).
    parent: Vec<u32>,
    /// Reverse postorder of reachable blocks.
    rpo: Vec<BlockId>,
}

impl DfsForest {
    fn compute(cfg: &CfgView) -> Self {
        let num_blocks = cfg.num_blocks();
        let mut dfs_num = vec![0u32; num_blocks];
        let mut vertex = vec![BlockId::NONE]; // 1-based sentinel at index 0
        let mut parent = vec![0u32]; // 1-based sentinel at index 0
        let mut postorder = Vec::new();

        if cfg.entry().is_some() && cfg.entry().index() < num_blocks {
            let entry = cfg.entry();
            dfs_num[entry.index()] = 1;
            vertex.push(entry);
            parent.push(0);

            // Explicit stack: (block, next_succ_idx)
            let mut stack: Vec<(BlockId, usize)> = vec![(entry, 0)];
            while let Some((u, next_idx)) = stack.last_mut() {
                let u_blk = *u;
                let succs = cfg.succs(u_blk);
                if *next_idx < succs.len() {
                    let v = succs[*next_idx];
                    *next_idx += 1;
                    if v.is_some() && v.index() < num_blocks && dfs_num[v.index()] == 0 {
                        let v_num =
                            u32::try_from(vertex.len()).expect("DFS block count overflow");
                        dfs_num[v.index()] = v_num;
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

    /// Computes the dominator tree with an explicitly forced [`DomStrategy`]
    /// (useful for differential testing and benchmarking).
    #[must_use]
    pub fn compute_with_strategy(cfg: &CfgView, strategy: DomStrategy) -> Self {
        let dfs = DfsForest::compute(cfg);
        Self::build_from_dfs(cfg, dfs, strategy)
    }

    fn build_from_dfs(cfg: &CfgView, dfs: DfsForest, strategy: DomStrategy) -> Self {
        let num_blocks = cfg.num_blocks();
        let n = dfs.reachable_count();

        let idom_dfs = match strategy {
            DomStrategy::SemiNca => compute_semi_nca(cfg, &dfs),
            DomStrategy::BalancedLengauerTarjan => compute_blt(cfg, &dfs),
        };

        let mut idom = vec![BlockId::NONE; num_blocks];
        let mut children = vec![Vec::new(); num_blocks];
        for w in 2..=n {
            let b = dfs.vertex[w];
            let d_dfs = idom_dfs[w] as usize;
            if d_dfs >= 1 && d_dfs <= n {
                let d_blk = dfs.vertex[d_dfs];
                idom[b.index()] = d_blk;
                children[d_blk.index()].push(b);
            }
        }
        for ch in &mut children {
            ch.sort_unstable();
        }

        // Compute Euler-tour timestamps on the dominator tree for O(1) dominance queries.
        let mut dom_in = vec![0u32; num_blocks];
        let mut dom_out = vec![0u32; num_blocks];
        if n > 0 {
            let entry = cfg.entry();
            let mut timer = 0u32;
            let mut stack: Vec<(BlockId, usize)> = vec![(entry, 0)];
            timer += 1;
            dom_in[entry.index()] = timer;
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

        // Compute dominance frontiers (Cooper-Harvey-Kennedy, handling entry back-edges).
        let mut df = vec![Vec::new(); num_blocks];
        for w in 1..=n {
            let b = dfs.vertex[w];
            let reachable_preds: Vec<BlockId> = cfg
                .preds(b)
                .iter()
                .copied()
                .filter(|p| p.is_some() && p.index() < num_blocks && dfs.dfs_num[p.index()] != 0)
                .collect();

            if reachable_preds.len() >= 2 || (b == cfg.entry() && !reachable_preds.is_empty()) {
                let stop = idom[b.index()];
                for p in reachable_preds {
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

    /// Returns the algorithm used to construct this dominator tree.
    #[must_use]
    pub const fn strategy(&self) -> DomStrategy {
        self.strategy
    }

    /// Returns the entry [`BlockId`].
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        self.entry
    }

    /// Returns the number of reachable blocks.
    #[must_use]
    pub const fn reachable_count(&self) -> usize {
        self.reachable_count
    }

    /// Returns `true` if `block` is reachable from the CFG entry.
    #[must_use]
    pub fn is_reachable(&self, block: BlockId) -> bool {
        block.is_some()
            && block.index() < self.dom_in.len()
            && self.dom_in[block.index()] != 0
    }

    /// Returns the immediate dominator of `block` (`BlockId::NONE` for entry or unreachable).
    #[must_use]
    pub fn idom(&self, block: BlockId) -> BlockId {
        if block.is_none() || block.index() >= self.idom.len() {
            return BlockId::NONE;
        }
        self.idom[block.index()]
    }

    /// Returns the full `idom` table indexed by `BlockId::index()`.
    #[must_use]
    pub fn idoms(&self) -> &[BlockId] {
        &self.idom
    }

    /// Returns the sorted dominator-tree children of `block`.
    #[must_use]
    pub fn dom_children(&self, block: BlockId) -> &[BlockId] {
        if block.is_none() {
            return &[];
        }
        self.children.get(block.index()).map_or(&[], Vec::as_slice)
    }

    /// Returns the sorted dominance frontier `DF(block)`.
    #[must_use]
    pub fn dominance_frontier(&self, block: BlockId) -> &[BlockId] {
        if block.is_none() {
            return &[];
        }
        self.df.get(block.index()).map_or(&[], Vec::as_slice)
    }

    /// Returns the reverse-postorder traversal of reachable blocks.
    #[must_use]
    pub fn rpo(&self) -> &[BlockId] {
        &self.rpo
    }

    /// Returns `true` if `a` dominates `b` (`a dom b`, reflexive) in $O(1)$ time.
    #[must_use]
    pub fn dominates(&self, a: BlockId, b: BlockId) -> bool {
        if !self.is_reachable(a) || !self.is_reachable(b) {
            return false;
        }
        let ai = a.index();
        let bi = b.index();
        self.dom_in[ai] <= self.dom_in[bi] && self.dom_out[bi] <= self.dom_out[ai]
    }

    /// Returns `true` if `a` strictly dominates `b` (`a sdom b`, irreflexive) in $O(1)$ time.
    #[must_use]
    pub fn strictly_dominates(&self, a: BlockId, b: BlockId) -> bool {
        a != b && self.dominates(a, b)
    }
}

/// Semi-NCA (Georgiadis 2005): computes 1-based `idom_dfs[1..=n]`.
fn compute_semi_nca(cfg: &CfgView, dfs: &DfsForest) -> Vec<u32> {
    let n = dfs.reachable_count();
    let mut idom = vec![0u32; n + 1];
    if n <= 1 {
        return idom;
    }

    let mut semi: Vec<u32> = (0..=n as u32).collect();
    let mut ancestor = vec![0u32; n + 1];
    let mut label: Vec<u32> = (0..=n as u32).collect();
    let mut path_buf: Vec<u32> = Vec::new();

    // Iterative path compression avoiding recursion stack limits.
    let eval = |v: u32,
                ancestor: &mut [u32],
                label: &mut [u32],
                semi: &[u32],
                path_buf: &mut Vec<u32>|
     -> u32 {
        if ancestor[v as usize] == 0 {
            return v;
        }
        path_buf.clear();
        let mut curr = v;
        while ancestor[ancestor[curr as usize] as usize] != 0 {
            path_buf.push(curr);
            curr = ancestor[curr as usize];
        }
        for &node in path_buf.iter().rev() {
            let anc = ancestor[node as usize];
            if semi[label[anc as usize] as usize] < semi[label[node as usize] as usize] {
                label[node as usize] = label[anc as usize];
            }
            ancestor[node as usize] = ancestor[anc as usize];
        }
        label[v as usize]
    };

    // Phase 1: Semidominators in reverse DFS order.
    for w in (2..=n).rev() {
        let w_u32 = w as u32;
        let w_blk = dfs.vertex[w];
        let mut s = dfs.parent[w];
        for &pred_blk in cfg.preds(w_blk) {
            if pred_blk.is_none() || pred_blk.index() >= dfs.dfs_num.len() {
                continue;
            }
            let v = dfs.dfs_num[pred_blk.index()];
            if v == 0 {
                continue;
            }
            let u = eval(v, &mut ancestor, &mut label, &semi, &mut path_buf);
            if semi[u as usize] < s {
                s = semi[u as usize];
            }
        }
        semi[w] = s;
        label[w] = w_u32;
        ancestor[w] = dfs.parent[w];
    }

    // Phase 2: Nearest Common Ancestor walk in forward DFS order.
    idom[1] = 0;
    for w in 2..=n {
        let mut d = dfs.parent[w];
        while d > semi[w] {
            d = idom[d as usize];
        }
        idom[w] = d;
    }

    idom
}

/// Balanced Lengauer-Tarjan (sophisticated LT with size-balanced linking and
/// iterative path compression): computes 1-based `idom_dfs[1..=n]`.
fn compute_blt(cfg: &CfgView, dfs: &DfsForest) -> Vec<u32> {
    let n = dfs.reachable_count();
    let mut idom = vec![0u32; n + 1];
    if n <= 1 {
        return idom;
    }

    let mut semi: Vec<u32> = (0..=n as u32).collect();
    let mut ancestor = vec![0u32; n + 1];
    let mut label: Vec<u32> = (0..=n as u32).collect();
    let mut size = vec![1u32; n + 1];
    let mut child = vec![0u32; n + 1];
    let mut bucket: Vec<Vec<u32>> = vec![Vec::new(); n + 1];
    let mut path_buf: Vec<u32> = Vec::new();

    // Sentinel 0 invariants required by Lengauer-Tarjan balanced linking.
    semi[0] = 0;
    size[0] = 0;
    label[0] = 0;

    let compress = |v: u32,
                    ancestor: &mut [u32],
                    label: &mut [u32],
                    semi: &[u32],
                    path_buf: &mut Vec<u32>| {
        path_buf.clear();
        let mut curr = v;
        while ancestor[ancestor[curr as usize] as usize] != 0 {
            path_buf.push(curr);
            curr = ancestor[curr as usize];
        }
        for &node in path_buf.iter().rev() {
            let anc = ancestor[node as usize];
            if semi[label[anc as usize] as usize] < semi[label[node as usize] as usize] {
                label[node as usize] = label[anc as usize];
            }
            ancestor[node as usize] = ancestor[anc as usize];
        }
    };

    let eval = |v: u32,
                ancestor: &mut [u32],
                label: &mut [u32],
                semi: &[u32],
                path_buf: &mut Vec<u32>|
     -> u32 {
        if ancestor[v as usize] == 0 {
            label[v as usize]
        } else {
            compress(v, ancestor, label, semi, path_buf);
            let anc = ancestor[v as usize];
            if semi[label[anc as usize] as usize] >= semi[label[v as usize] as usize] {
                label[v as usize]
            } else {
                label[anc as usize]
            }
        }
    };

    let link = |v: u32,
                w: u32,
                ancestor: &mut [u32],
                label: &mut [u32],
                semi: &[u32],
                size: &mut [u32],
                child: &mut [u32]| {
        let mut s = w;
        while semi[label[w as usize] as usize] < semi[label[child[s as usize] as usize] as usize] {
            if size[s as usize] + size[child[child[s as usize] as usize] as usize]
                >= 2 * size[child[s as usize] as usize]
            {
                ancestor[child[s as usize] as usize] = s;
                child[s as usize] = child[child[s as usize] as usize];
            } else {
                size[child[s as usize] as usize] = size[s as usize];
                ancestor[s as usize] = child[s as usize];
                s = ancestor[s as usize];
            }
        }
        label[s as usize] = label[w as usize];
        size[v as usize] += size[w as usize];
        let mut v_cur = v;
        if size[v_cur as usize] < 2 * size[w as usize] {
            core::mem::swap(&mut s, &mut child[v_cur as usize]);
        }
        while s != 0 {
            ancestor[s as usize] = v_cur;
            s = child[s as usize];
            v_cur = v;
        }
    };

    // Phase 1: Semidominators + bucket-based implicit idom computation.
    for w in (2..=n).rev() {
        let w_u32 = w as u32;
        let w_blk = dfs.vertex[w];
        for &pred_blk in cfg.preds(w_blk) {
            if pred_blk.is_none() || pred_blk.index() >= dfs.dfs_num.len() {
                continue;
            }
            let v = dfs.dfs_num[pred_blk.index()];
            if v == 0 {
                continue;
            }
            let u = eval(v, &mut ancestor, &mut label, &semi, &mut path_buf);
            if semi[u as usize] < semi[w] {
                semi[w] = semi[u as usize];
            }
        }
        let s_w = semi[w] as usize;
        bucket[s_w].push(w_u32);
        let p_w = dfs.parent[w];
        link(
            p_w,
            w_u32,
            &mut ancestor,
            &mut label,
            &semi,
            &mut size,
            &mut child,
        );

        let drained = core::mem::take(&mut bucket[p_w as usize]);
        for v in drained {
            let u = eval(v, &mut ancestor, &mut label, &semi, &mut path_buf);
            idom[v as usize] = if semi[u as usize] < semi[v as usize] {
                u
            } else {
                p_w
            };
        }
    }

    // Phase 2: Explicit idom adjustment in forward DFS order.
    idom[1] = 0;
    for w in 2..=n {
        if idom[w] != semi[w] {
            idom[w] = idom[idom[w] as usize];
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
    /// Sorted list of blocks in this SCC.
    pub blocks: Vec<BlockId>,
    /// `true` if `blocks.len() > 1` or the single block has a self-loop.
    pub is_cyclic: bool,
}

/// A natural loop identified by back-edges `u -> header` where `header dom u`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct NaturalLoop {
    /// Unique loop header dominating all blocks in `blocks`.
    pub header: BlockId,
    /// Sorted list of back-edge source blocks (`u` such that `u -> header` and `header dom u`).
    pub back_edges: Vec<BlockId>,
    /// Sorted list of all blocks belonging to this natural loop (including `header`).
    pub blocks: Vec<BlockId>,
    /// 1-based nesting depth (`1` = outermost loop).
    pub depth: u32,
    /// Immediate enclosing natural loop header (`BlockId::NONE` if outermost).
    pub parent_header: BlockId,
}

/// Combined Tarjan SCC decomposition and natural loop forest for a CFG.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LoopForest {
    /// All SCCs of reachable blocks in reverse-topological Tarjan emission order.
    pub sccs: Vec<Scc>,
    /// All natural loops sorted by `header`.
    pub loops: Vec<NaturalLoop>,
    /// Indices into `sccs` for cyclic SCCs with `>= 2` distinct entry blocks (irreducible).
    pub irreducible_sccs: Vec<usize>,
    /// Per-block natural loop nesting depth indexed by `BlockId::index()`.
    pub block_loop_depth: Vec<u32>,
}

impl LoopForest {
    /// Returns `true` if the CFG contains no irreducible multi-entry loops.
    #[must_use]
    pub fn is_reducible(&self) -> bool {
        self.irreducible_sccs.is_empty()
    }

    /// Returns the sorted list of all natural loop header [`BlockId`]s.
    #[must_use]
    pub fn loop_headers(&self) -> Vec<BlockId> {
        self.loops.iter().map(|l| l.header).collect()
    }

    /// Looks up the [`NaturalLoop`] headed by `header`, if any.
    #[must_use]
    pub fn loop_by_header(&self, header: BlockId) -> Option<&NaturalLoop> {
        self.loops.iter().find(|l| l.header == header)
    }

    /// Returns the natural loop nesting depth of `block` (`0` if outside all natural loops).
    #[must_use]
    pub fn loop_depth(&self, block: BlockId) -> u32 {
        if block.is_none() || block.index() >= self.block_loop_depth.len() {
            return 0;
        }
        self.block_loop_depth[block.index()]
    }
}

/// Computes strongly connected components of reachable blocks via iterative Tarjan SCC.
#[must_use]
pub fn compute_sccs(cfg: &CfgView) -> Vec<Scc> {
    let n = cfg.num_blocks();
    let mut index = vec![0u32; n];
    let mut lowlink = vec![0u32; n];
    let mut on_stack = vec![false; n];
    let mut tarjan_stack: Vec<BlockId> = Vec::new();
    let mut sccs: Vec<Scc> = Vec::new();
    let mut next_index = 1u32;

    if cfg.entry().is_none() || cfg.entry().index() >= n {
        return sccs;
    }

    // Explicit call stack: (node, next_succ_idx)
    let entry = cfg.entry();
    index[entry.index()] = next_index;
    lowlink[entry.index()] = next_index;
    next_index += 1;
    tarjan_stack.push(entry);
    on_stack[entry.index()] = true;

    let mut call_stack: Vec<(BlockId, usize)> = vec![(entry, 0)];
    while let Some((u, next_succ)) = call_stack.last_mut() {
        let u_blk = *u;
        let u_idx = u_blk.index();
        let succs = cfg.succs(u_blk);
        if *next_succ < succs.len() {
            let v = succs[*next_succ];
            *next_succ += 1;
            if v.is_none() || v.index() >= n {
                continue;
            }
            let v_idx = v.index();
            if index[v_idx] == 0 {
                index[v_idx] = next_index;
                lowlink[v_idx] = next_index;
                next_index += 1;
                tarjan_stack.push(v);
                on_stack[v_idx] = true;
                call_stack.push((v, 0));
            } else if on_stack[v_idx] && index[v_idx] < lowlink[u_idx] {
                lowlink[u_idx] = index[v_idx];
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
                let p_idx = parent.index();
                if lowlink[u_idx] < lowlink[p_idx] {
                    lowlink[p_idx] = lowlink[u_idx];
                }
            }
        }
    }

    sccs
}

/// Computes Tarjan SCCs, natural loops, loop nesting depths, and irreducible loop detection.
#[must_use]
pub fn compute_loops(cfg: &CfgView, dom: &DomTree) -> LoopForest {
    let n = cfg.num_blocks();
    let sccs = compute_sccs(cfg);

    // Collect back-edges grouped by header: header -> Vec<back_edge_src>.
    let mut header_back_edges: Vec<Vec<BlockId>> = vec![Vec::new(); n];
    for &u in dom.rpo() {
        for &h in cfg.succs(u) {
            if dom.dominates(h, u) {
                header_back_edges[h.index()].push(u);
            }
        }
    }

    // Build natural loop body for each header via backward DFS stopping at header.
    let mut loops: Vec<NaturalLoop> = Vec::new();
    let mut in_loop = vec![false; n];
    let mut worklist: Vec<BlockId> = Vec::new();

    for h_idx in 0..n {
        if header_back_edges[h_idx].is_empty() {
            continue;
        }
        let header = BlockId(u32::try_from(h_idx).expect("block index overflow"));
        let mut back_edges = core::mem::take(&mut header_back_edges[h_idx]);
        back_edges.sort_unstable();
        back_edges.dedup();

        let mut body = vec![header];
        in_loop[h_idx] = true;
        worklist.clear();

        for &src in &back_edges {
            if !in_loop[src.index()] {
                in_loop[src.index()] = true;
                body.push(src);
                worklist.push(src);
            }
        }

        while let Some(cur) = worklist.pop() {
            for &p in cfg.preds(cur) {
                if dom.is_reachable(p) && !in_loop[p.index()] {
                    in_loop[p.index()] = true;
                    body.push(p);
                    worklist.push(p);
                }
            }
        }

        for &b in &body {
            in_loop[b.index()] = false;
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

    // Compute nesting relationships: loop A is enclosed in loop B iff A.header != B.header
    // and B.blocks contains A.header (choose smallest enclosing B as immediate parent).
    let loop_count = loops.len();
    for i in 0..loop_count {
        let h_i = loops[i].header;
        let mut best_parent = BlockId::NONE;
        let mut best_size = usize::MAX;
        let mut depth = 1u32;
        for (j, other) in loops.iter().enumerate() {
            if i == j {
                continue;
            }
            if other.blocks.binary_search(&h_i).is_ok() {
                depth += 1;
                if other.blocks.len() < best_size {
                    best_size = other.blocks.len();
                    best_parent = other.header;
                }
            }
        }
        loops[i].depth = depth;
        loops[i].parent_header = best_parent;
    }

    let mut block_loop_depth = vec![0u32; n];
    for lp in &loops {
        for &b in &lp.blocks {
            if lp.depth > block_loop_depth[b.index()] {
                block_loop_depth[b.index()] = lp.depth;
            }
        }
    }

    // Detect irreducible SCCs: cyclic SCCs with >= 2 distinct entry blocks from outside the SCC.
    let mut irreducible_sccs = Vec::new();
    let mut in_scc = vec![false; n];
    for (scc_idx, scc) in sccs.iter().enumerate() {
        if !scc.is_cyclic {
            continue;
        }
        for &b in &scc.blocks {
            in_scc[b.index()] = true;
        }
        let mut entry_count = 0usize;
        for &b in &scc.blocks {
            let is_entry = b == cfg.entry()
                || cfg
                    .preds(b)
                    .iter()
                    .any(|&p| dom.is_reachable(p) && !in_scc[p.index()]);
            if is_entry {
                entry_count += 1;
            }
        }
        for &b in &scc.blocks {
            in_scc[b.index()] = false;
        }
        if entry_count >= 2 {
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

    fn assert_strategies_agree(cfg: &CfgView) -> DomTree {
        let semi = DomTree::compute_with_strategy(cfg, DomStrategy::SemiNca);
        let blt = DomTree::compute_with_strategy(cfg, DomStrategy::BalancedLengauerTarjan);
        assert_eq!(semi.idoms(), blt.idoms(), "Semi-NCA and BLT idom mismatch");
        for i in 0..cfg.num_blocks() {
            let b = BlockId(i as u32);
            assert_eq!(
                semi.dom_children(b),
                blt.dom_children(b),
                "dom_children mismatch at {b:?}"
            );
            assert_eq!(
                semi.dominance_frontier(b),
                blt.dominance_frontier(b),
                "dominance_frontier mismatch at {b:?}"
            );
        }
        DomTree::compute(cfg)
    }

    #[test]
    fn diamond_cfg_dom_and_frontiers() {
        // 0 -> {1, 2}, 1 -> 3, 2 -> 3
        let cfg = CfgView::from_succs(
            BlockId(0),
            vec![
                vec![BlockId(1), BlockId(2)],
                vec![BlockId(3)],
                vec![BlockId(3)],
                vec![],
            ],
        );
        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.strategy(), DomStrategy::SemiNca);
        assert_eq!(dom.idom(BlockId(0)), BlockId::NONE);
        assert_eq!(dom.idom(BlockId(1)), BlockId(0));
        assert_eq!(dom.idom(BlockId(2)), BlockId(0));
        assert_eq!(dom.idom(BlockId(3)), BlockId(0));
        assert_eq!(dom.dom_children(BlockId(0)), &[BlockId(1), BlockId(2), BlockId(3)]);

        assert!(dom.dominates(BlockId(0), BlockId(3)));
        assert!(!dom.dominates(BlockId(1), BlockId(3)));
        assert!(!dom.dominates(BlockId(2), BlockId(3)));

        assert_eq!(dom.dominance_frontier(BlockId(0)), &[]);
        assert_eq!(dom.dominance_frontier(BlockId(1)), &[BlockId(3)]);
        assert_eq!(dom.dominance_frontier(BlockId(2)), &[BlockId(3)]);
        assert_eq!(dom.dominance_frontier(BlockId(3)), &[]);

        let loops = compute_loops(&cfg, &dom);
        assert!(loops.is_reducible());
        assert!(loops.loop_headers().is_empty());
    }

    #[test]
    fn linear_chain_and_unreachable_block() {
        // 0 -> 1 -> 2 -> 3 -> 4; block 5 is unreachable (5 -> 3)
        let mut cfg = CfgView::new(6, BlockId(0));
        cfg.add_edge(BlockId(0), BlockId(1));
        cfg.add_edge(BlockId(1), BlockId(2));
        cfg.add_edge(BlockId(2), BlockId(3));
        cfg.add_edge(BlockId(3), BlockId(4));
        cfg.add_edge(BlockId(5), BlockId(3));

        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.reachable_count(), 5);
        assert!(!dom.is_reachable(BlockId(5)));
        assert_eq!(dom.idom(BlockId(5)), BlockId::NONE);

        for i in 1..5 {
            assert_eq!(dom.idom(BlockId(i)), BlockId(i - 1));
            assert!(dom.strictly_dominates(BlockId(0), BlockId(i)));
            assert_eq!(dom.dominance_frontier(BlockId(i)), &[]);
        }
        assert_eq!(dom.dominance_frontier(BlockId(0)), &[]);
    }

    #[test]
    fn nested_natural_loops_and_depths() {
        // 0 -> 1 (outer header)
        // 1 -> 2 (inner header), 1 -> 5 (exit)
        // 2 -> 3 (inner body), 2 -> 4 (outer latch)
        // 3 -> 2 (inner back-edge)
        // 4 -> 1 (outer back-edge)
        let cfg = CfgView::from_succs(
            BlockId(0),
            vec![
                vec![BlockId(1)],
                vec![BlockId(2), BlockId(5)],
                vec![BlockId(3), BlockId(4)],
                vec![BlockId(2)],
                vec![BlockId(1)],
                vec![],
            ],
        );
        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.idom(BlockId(1)), BlockId(0));
        assert_eq!(dom.idom(BlockId(2)), BlockId(1));
        assert_eq!(dom.idom(BlockId(3)), BlockId(2));
        assert_eq!(dom.idom(BlockId(4)), BlockId(2));
        assert_eq!(dom.idom(BlockId(5)), BlockId(1));

        // DF checks
        assert_eq!(dom.dominance_frontier(BlockId(1)), &[BlockId(1)]);
        assert_eq!(dom.dominance_frontier(BlockId(2)), &[BlockId(1), BlockId(2)]);
        assert_eq!(dom.dominance_frontier(BlockId(3)), &[BlockId(2)]);
        assert_eq!(dom.dominance_frontier(BlockId(4)), &[BlockId(1)]);

        let forest = compute_loops(&cfg, &dom);
        assert!(forest.is_reducible());
        assert_eq!(forest.loop_headers(), vec![BlockId(1), BlockId(2)]);

        let outer = forest.loop_by_header(BlockId(1)).expect("outer loop");
        assert_eq!(outer.depth, 1);
        assert_eq!(outer.parent_header, BlockId::NONE);
        assert_eq!(outer.blocks, vec![BlockId(1), BlockId(2), BlockId(3), BlockId(4)]);

        let inner = forest.loop_by_header(BlockId(2)).expect("inner loop");
        assert_eq!(inner.depth, 2);
        assert_eq!(inner.parent_header, BlockId(1));
        assert_eq!(inner.blocks, vec![BlockId(2), BlockId(3)]);

        assert_eq!(forest.loop_depth(BlockId(0)), 0);
        assert_eq!(forest.loop_depth(BlockId(1)), 1);
        assert_eq!(forest.loop_depth(BlockId(2)), 2);
        assert_eq!(forest.loop_depth(BlockId(3)), 2);
        assert_eq!(forest.loop_depth(BlockId(4)), 1);
        assert_eq!(forest.loop_depth(BlockId(5)), 0);
    }

    #[test]
    fn irreducible_two_entry_loop_detected() {
        // Classic irreducible CFG:
        // 0 -> {1, 2}, 1 -> {2, 3}, 2 -> {1, 3}
        let cfg = CfgView::from_succs(
            BlockId(0),
            vec![
                vec![BlockId(1), BlockId(2)],
                vec![BlockId(2), BlockId(3)],
                vec![BlockId(1), BlockId(3)],
                vec![],
            ],
        );
        let dom = assert_strategies_agree(&cfg);
        assert_eq!(dom.idom(BlockId(1)), BlockId(0));
        assert_eq!(dom.idom(BlockId(2)), BlockId(0));
        assert_eq!(dom.idom(BlockId(3)), BlockId(0));

        assert_eq!(dom.dominance_frontier(BlockId(1)), &[BlockId(2), BlockId(3)]);
        assert_eq!(dom.dominance_frontier(BlockId(2)), &[BlockId(1), BlockId(3)]);

        let forest = compute_loops(&cfg, &dom);
        assert!(!forest.is_reducible(), "two-entry cycle must be flagged irreducible");
        assert_eq!(forest.irreducible_sccs.len(), 1);
        assert!(forest.loop_headers().is_empty());
        let irr = &forest.sccs[forest.irreducible_sccs[0]];
        assert!(irr.is_cyclic);
        assert_eq!(irr.blocks, vec![BlockId(1), BlockId(2)]);
    }

    #[test]
    fn hybrid_threshold_switches_to_blt_above_4096() {
        // 4100-block chain with periodic cross-edges to exercise BLT linking + compression.
        let n = SEMI_NCA_THRESHOLD + 4;
        let mut cfg = CfgView::new(n, BlockId(0));
        for i in 0..(n - 1) {
            cfg.add_edge(BlockId(i as u32), BlockId((i + 1) as u32));
            if i + 2 < n && i % 64 == 0 {
                cfg.add_edge(BlockId(i as u32), BlockId((i + 2) as u32));
            }
        }
        let dom = DomTree::compute(&cfg);
        assert_eq!(dom.strategy(), DomStrategy::BalancedLengauerTarjan);
        assert_eq!(dom.reachable_count(), n);

        // Verify exact agreement with Semi-NCA on the same large graph.
        let semi = DomTree::compute_with_strategy(&cfg, DomStrategy::SemiNca);
        assert_eq!(dom.idoms(), semi.idoms());
    }
}
