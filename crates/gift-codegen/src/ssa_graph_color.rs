#![forbid(unsafe_code)]
//! SSA Chordal LexBFS-PEO Exact Coloring + George & Appel Iterated Register
//! Coalescing (IRC) Register Allocator for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! 1. **Exact Chordal Fast-Path (`O(|V| + |E|)`)**: LexBFS Perfect Elimination
//!    Ordering ([`lex_bfs_peo`]), linear-time chordality certification
//!    ([`is_perfect_elimination_order`]), and move-biased reverse-PEO coloring
//!    ([`color_chordal_ssa_peo`]), achieving exact `chi(G)` with zero heuristic
//!    spilling whenever `chi(G) <= K`.
//! 2. **George & Appel IRC Fallback**: Simplify / Coalesce (Briggs + George) /
//!    Freeze / PotentialSpill / Select for non-chordal or `chi(G) > K` graphs.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`; strictly deterministic.

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::liveness_layout::compute_liveness_and_last_uses;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, CALLEE_SAVED_REGS, Location};

/// Undirected SSA interference graph with move-affinity edges and static use counts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InterferenceGraph {
    /// All active value-producing SSA node IDs in ascending deterministic order.
    pub nodes: BTreeSet<u32>,
    /// Undirected interference adjacency sets (`u -> {v | u interferes with v}`).
    pub adj: BTreeMap<u32, BTreeSet<u32>>,
    /// Canonical undirected move-affinity pairs `(min(u, v), max(u, v))`.
    pub move_edges: BTreeSet<(u32, u32)>,
    /// Static operand use count per SSA node (for spill-cost `use_count / degree`).
    pub use_counts: BTreeMap<u32, u32>,
}

impl InterferenceGraph {
    /// Builds an exact [`InterferenceGraph`] for `arena`.
    #[must_use]
    pub fn build(arena: &UpqFunctionArena) -> Self { build_interference_graph(arena) }

    /// Registers `node` as a vertex in the interference graph.
    pub fn add_node(&mut self, node: u32) {
        self.nodes.insert(node);
        self.adj.entry(node).or_default();
        self.use_counts.entry(node).or_insert(0);
    }

    /// Adds an undirected interference edge between `u` and `v` (`u != v`).
    pub fn add_interference(&mut self, u: u32, v: u32) {
        if u != v {
            self.add_node(u);
            self.add_node(v);
            self.adj.entry(u).or_default().insert(v);
            self.adj.entry(v).or_default().insert(u);
        }
    }

    /// Adds a canonical undirected move-affinity edge `(min(u, v), max(u, v))` (`u != v`).
    pub fn add_move_edge(&mut self, u: u32, v: u32) {
        if u != v {
            self.add_node(u);
            self.add_node(v);
            self.move_edges.insert(if u < v { (u, v) } else { (v, u) });
        }
    }

    /// Returns `true` if `u` and `v` interfere in this graph.
    #[must_use]
    pub fn interferes(&self, u: u32, v: u32) -> bool {
        self.adj.get(&u).is_some_and(|nbrs| nbrs.contains(&v))
    }

    /// Returns the interference degree of `u`.
    #[must_use]
    pub fn degree(&self, u: u32) -> usize { self.adj.get(&u).map_or(0, BTreeSet::len) }

    /// Returns the total number of SSA value nodes in the graph.
    #[must_use]
    pub fn node_count(&self) -> usize { self.nodes.len() }

    /// Returns the total number of undirected interference edges in the graph.
    #[must_use]
    pub fn edge_count(&self) -> usize { self.adj.values().map(BTreeSet::len).sum::<usize>() / 2 }
}

/// Complete register-allocation plan produced by the chordal PEO / IRC allocator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrcAllocPlan {
    /// Dense 1:1 per-node assignment (`None` for non-value or dead/erased nodes).
    pub locations: Vec<Option<Location>>,
    /// Number of physical registers `K` targeted by the coloring pass.
    pub k_regs: usize,
    /// Total number of distinct spill slots allocated (`0..spill_slots`).
    pub spill_slots: u32,
    /// Unique callee-saved GPR encodings used in `locations`, in deterministic order.
    pub used_callee_saved: Vec<u8>,
    /// Number of value-producing nodes assigned to a physical register.
    pub register_assigned: usize,
    /// Total number of value-producing nodes considered by the allocator.
    pub total_values: usize,
    /// Number of move-affinity edges coalesced via PEO bias or Briggs/George criteria.
    pub moves_coalesced: usize,
    /// Number of move-affinity edges constrained by interference.
    pub moves_constrained: usize,
    /// Number of move-affinity edges frozen during coloring.
    pub moves_frozen: usize,
    /// Number of high-degree nodes pushed as potential spills before Select coloring.
    pub potential_spills: usize,
    /// Number of nodes actually assigned to spill slots during Select coloring.
    pub actual_spills: usize,
}

impl IrcAllocPlan {
    /// Returns the integer percentage (`0..=100`) of values assigned to hardware registers.
    #[must_use]
    pub fn register_hit_rate_pct(&self) -> u32 {
        if self.total_values == 0 {
            return 100;
        }
        u32::try_from(self.register_assigned.saturating_mul(100) / self.total_values).unwrap_or(100)
    }

    /// Returns the number of distinct physical registers used across `locations`.
    #[must_use]
    pub fn distinct_registers_used(&self) -> usize {
        let mut regs = BTreeSet::new();
        for loc in self.locations.iter().flatten() {
            if let Location::Reg(r) = *loc {
                regs.insert(r);
            }
        }
        regs.len()
    }
}

/// Builds the exact SSA interference graph and move-affinity edges for `arena`
/// from [`compute_liveness_and_last_uses`].
#[must_use]
pub fn build_interference_graph(arena: &UpqFunctionArena) -> InterferenceGraph {
    let mut graph = InterferenceGraph::default();
    let n = arena.nodes.len();
    if n == 0 {
        return graph;
    }

    let mut is_value = vec![false; n];
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
            && let Some(op) = node.opcode()
            && defines_value(op)
            && let Ok(id) = u32::try_from(idx)
        {
            is_value[idx] = true;
            graph.add_node(id);
        }
    }

    let is_live_val = |raw: u32| raw != NodeId::NONE.raw() && (raw as usize) < n && is_value[raw as usize];
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let (Some(op), Ok(id)) = (node.opcode(), u32::try_from(idx)) else { continue };
        if op == OpCode::Phi {
            visit_phi_operands(arena, node, |src| {
                if is_live_val(src) {
                    let c = graph.use_counts.entry(src).or_insert(0);
                    *c = c.saturating_add(1);
                    if is_value[idx] && src != id {
                        graph.add_move_edge(id, src);
                    }
                }
            });
            continue;
        }
        visit_non_phi_operands(arena, node, |src| {
            if is_live_val(src) {
                let c = graph.use_counts.entry(src).or_insert(0);
                *c = c.saturating_add(1);
            }
        });
        if is_value[idx] {
            let srcs: &[u32] = match op {
                OpCode::Select | OpCode::CtSelect => &[node.b, node.c],
                OpCode::SExt | OpCode::ZExt | OpCode::Trunc | OpCode::BitCast
                | OpCode::IntToFloat | OpCode::FloatToInt => &[node.a],
                _ => &[],
            };
            for &src in srcs {
                if is_live_val(src) && src != id {
                    graph.add_move_edge(id, src);
                }
            }
        }
    }

    let liveness = compute_liveness_and_last_uses(arena);
    for live_set in liveness.live_in.iter().chain(liveness.live_out.iter()) {
        let vals: Vec<u32> = live_set
            .iter()
            .copied()
            .filter(|&v| (v as usize) < n && is_value[v as usize])
            .collect();
        add_clique(&mut graph, &vals);
    }
    if arena.block_spans.is_empty() {
        scan_block_interference(&mut graph, arena, 0, n, &BTreeSet::new(), &is_value);
    } else {
        for (b_idx, span) in arena.block_spans.iter().enumerate() {
            let start = span.node_start as usize;
            if let Some(end) = start.checked_add(span.node_len as usize)
                && end <= n
            {
                let live_out = liveness.live_out.get(b_idx).cloned().unwrap_or_default();
                scan_block_interference(&mut graph, arena, start, end, &live_out, &is_value);
            }
        }
    }
    graph
}

// ============================================================================
// O(|V| + |E|) LexBFS-PEO Chordal Exact Coloring Fast-Path
// ============================================================================

struct DenseGraph {
    verts: Vec<u32>,
    adj: Vec<Vec<usize>>,
}

struct PClass {
    start: usize,
    end: usize,
    prev: Option<usize>,
    next: Option<usize>,
    epoch: usize,
    child: usize,
}

fn unlink_class(classes: &mut [PClass], head: &mut Option<usize>, idx: usize) {
    let (prev, next) = (classes[idx].prev, classes[idx].next);
    if let Some(p) = prev { classes[p].next = next; } else { *head = next; }
    if let Some(n) = next { classes[n].prev = prev; }
}

impl DenseGraph {
    fn from_graph(graph: &InterferenceGraph) -> Self {
        let verts: Vec<u32> = graph.nodes.iter().copied().collect();
        let mut adj = vec![Vec::new(); verts.len()];
        for (i, &u) in verts.iter().enumerate() {
            for &v in graph.adj.get(&u).into_iter().flatten() {
                if v != u && let Ok(j) = verts.binary_search(&v) {
                    adj[i].push(j);
                }
            }
        }
        Self { verts, adj }
    }

    /// Rose-Tarjan-Lueker `O(|V| + |E|)` partition-refinement LexBFS, reversed to a candidate PEO.
    fn lex_bfs_peo_idx(&self) -> Vec<usize> {
        let n = self.verts.len();
        if n == 0 {
            return Vec::new();
        }
        let mut order: Vec<usize> = (0..n).collect();
        let mut pos: Vec<usize> = (0..n).collect();
        let (mut class_of, mut visited) = (vec![0usize; n], vec![false; n]);
        let mut classes = Vec::with_capacity(n.saturating_mul(2));
        classes.push(PClass { start: 0, end: n, prev: None, next: None, epoch: 0, child: 0 });
        let (mut head, mut lex, mut touched) = (Some(0usize), Vec::with_capacity(n), Vec::new());

        for step in 1..=n {
            let Some(h) = head else { break };
            let v = order[classes[h].start];
            classes[h].start += 1;
            if classes[h].start == classes[h].end {
                unlink_class(&mut classes, &mut head, h);
            }
            visited[v] = true;
            lex.push(v);

            for &u in &self.adj[v] {
                if visited[u] { continue; }
                let c = class_of[u];
                if classes[c].epoch != step {
                    let (child, c_prev, c_start) = (classes.len(), classes[c].prev, classes[c].start);
                    classes.push(PClass { start: c_start, end: c_start, prev: c_prev, next: Some(c), epoch: 0, child: 0 });
                    if let Some(p) = c_prev { classes[p].next = Some(child); } else { head = Some(child); }
                    classes[c].prev = Some(child);
                    classes[c].epoch = step;
                    classes[c].child = child;
                    touched.push(c);
                }
                let (child, p, front) = (classes[c].child, pos[u], classes[c].start);
                let w = order[front];
                order.swap(p, front);
                pos[u] = front;
                pos[w] = p;
                classes[child].end += 1;
                classes[c].start += 1;
                class_of[u] = child;
            }
            for c in touched.drain(..) {
                if classes[c].start == classes[c].end {
                    unlink_class(&mut classes, &mut head, c);
                }
            }
        }
        lex.reverse();
        lex
    }

    /// `O(|V| + |E|)` Rose-Tarjan-Lueker PEO certification via earliest-later-neighbor checks.
    fn is_peo_idx(&self, peo: &[usize]) -> bool {
        let n = self.verts.len();
        if peo.len() != n {
            return false;
        }
        let mut rank = vec![usize::MAX; n];
        for (pos, &v) in peo.iter().enumerate() {
            if v >= n || rank[v] != usize::MAX { return false; }
            rank[v] = pos;
        }
        let mut deferred = vec![Vec::new(); n];
        for (i, &v) in peo.iter().enumerate() {
            if let Some(m) = self.adj[v].iter().map(|&w| rank[w]).filter(|&rw| rw > i).min() {
                for &w in &self.adj[v] {
                    if rank[w] > i && rank[w] != m {
                        deferred[m].push(w);
                    }
                }
            }
        }
        let mut stamp = vec![0usize; n];
        for (m, &v) in peo.iter().enumerate() {
            if deferred[m].is_empty() { continue; }
            let mark = m + 1;
            for &w in &self.adj[v] { stamp[w] = mark; }
            if deferred[m].iter().any(|&req| stamp[req] != mark) {
                return false;
            }
        }
        true
    }

    /// Computes exact `chi(G) == omega(G)` of a certified chordal graph in `O(|V| + |E|)`.
    fn chordal_chromatic_number(&self, peo: &[usize]) -> usize {
        let n = self.verts.len();
        if n == 0 {
            return 0;
        }
        let mut rank = vec![0usize; n];
        for (pos, &v) in peo.iter().enumerate() {
            rank[v] = pos;
        }
        let mut max_clique = 1usize;
        for (pos, &v) in peo.iter().enumerate() {
            let later_nbrs = self.adj[v].iter().filter(|&&w| rank[w] > pos).count();
            max_clique = max_clique.max(later_nbrs + 1);
        }
        max_clique
    }
}

/// Computes a deterministic candidate Perfect Elimination Ordering (PEO) of
/// `graph` in `O(|V| + |E|)` time using partition-refinement Lexicographic BFS.
#[must_use]
pub fn lex_bfs_peo(graph: &InterferenceGraph) -> Vec<u32> {
    let dense = DenseGraph::from_graph(graph);
    dense.lex_bfs_peo_idx().into_iter().map(|i| dense.verts[i]).collect()
}

/// Verifies in `O(|V| + |E|)` time whether `peo` is a valid Perfect Elimination
/// Ordering of `graph` (every vertex's later neighbors form a clique).
#[must_use]
pub fn is_perfect_elimination_order(graph: &InterferenceGraph, peo: &[u32]) -> bool {
    if peo.len() != graph.nodes.len() {
        return false;
    }
    let dense = DenseGraph::from_graph(graph);
    let mut peo_idx = Vec::with_capacity(peo.len());
    for &node in peo {
        let Ok(idx) = dense.verts.binary_search(&node) else { return false };
        peo_idx.push(idx);
    }
    dense.is_peo_idx(&peo_idx)
}

/// Extracts ABI-friendly color preferences for `Param` and `Return` values so
/// `Param(0)` and `Return` values prefer `ALLOCATABLE_REGS[0]` without extra copies.
fn collect_abi_preferences(
    arena: &UpqFunctionArena,
    graph: &InterferenceGraph,
    effective_k: usize,
) -> (BTreeMap<u32, usize>, Option<u32>) {
    let mut prefs = BTreeMap::new();
    let mut primary_param0 = None;
    let mut primary_ret = None;
    if effective_k == 0 {
        return (prefs, None);
    }
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        match op {
            OpCode::Param => {
                if let Ok(id) = u32::try_from(idx)
                    && graph.nodes.contains(&id)
                    && let Ok(param_idx) = usize::try_from(node.a)
                    && param_idx < effective_k
                {
                    prefs.insert(id, param_idx);
                    if param_idx == 0 && primary_param0.is_none() {
                        primary_param0 = Some(id);
                    }
                }
            }
            OpCode::Return => {
                let ret_val = node.a;
                if ret_val != NodeId::NONE.raw() && graph.nodes.contains(&ret_val) {
                    prefs.entry(ret_val).or_insert(0);
                    if primary_ret.is_none() {
                        primary_ret = Some(ret_val);
                    }
                }
            }
            _ => {}
        }
    }
    (prefs, primary_param0.or(primary_ret))
}

fn pick_chordal_color(
    v: usize,
    chromatic_number: usize,
    dense: &DenseGraph,
    move_adj: &[Vec<usize>],
    color_of: &[Option<usize>],
    dense_pref: &[Option<usize>],
) -> Option<usize> {
    let mut used = [false; ALLOCATABLE_REGS.len()];
    let mut reserved = [false; ALLOCATABLE_REGS.len()];
    for &w in &dense.adj[v] {
        if let Some(c) = color_of[w] {
            used[c] = true;
        } else if let Some(p) = dense_pref[w]
            && p < chromatic_number
        {
            reserved[p] = true;
        }
    }

    let mut move_votes = [0usize; ALLOCATABLE_REGS.len()];
    for &w in &move_adj[v] {
        if let Some(c) = color_of[w]
            && c < chromatic_number
            && !used[c]
        {
            move_votes[c] += 1;
        }
    }

    let pref = dense_pref[v].filter(|&p| p < chromatic_number && !used[p]);

    let mut best_move: Option<(usize, usize, bool)> = None;
    for (c, &votes) in move_votes[..chromatic_number].iter().enumerate() {
        if votes == 0 {
            continue;
        }
        let matches_pref = pref == Some(c);
        let better = match best_move {
            None => true,
            Some((_, best_votes, best_pref)) => {
                votes > best_votes || (votes == best_votes && matches_pref && !best_pref)
            }
        };
        if better {
            best_move = Some((c, votes, matches_pref));
        }
    }
    if let Some((c, _, _)) = best_move {
        return Some(c);
    }

    if let Some(p) = pref {
        return Some(p);
    }

    if let Some(c) = used[..chromatic_number]
        .iter()
        .enumerate()
        .find_map(|(c, &is_used)| (!is_used && !reserved[c]).then_some(c))
    {
        return Some(c);
    }

    used[..chromatic_number].iter().position(|&is_used| !is_used)
}

fn color_chordal_ssa_peo_with_prefs(
    graph: &InterferenceGraph,
    arena_node_count: usize,
    k_regs: usize,
    abi_prefs: &BTreeMap<u32, usize>,
    primary_abi_node: Option<u32>,
) -> Option<IrcAllocPlan> {
    let effective_k = k_regs.min(ALLOCATABLE_REGS.len());
    if graph.nodes.is_empty() {
        return Some(finalize_plan(vec![None; arena_node_count], effective_k, PlanStats::default()));
    }
    if effective_k == 0 {
        return None;
    }
    let dense = DenseGraph::from_graph(graph);
    let peo_idx = dense.lex_bfs_peo_idx();
    if !dense.is_peo_idx(&peo_idx) {
        return None;
    }
    let chromatic_number = dense.chordal_chromatic_number(&peo_idx);
    if chromatic_number > effective_k {
        return None;
    }

    let n = dense.verts.len();
    let (mut move_adj, mut active_moves, mut moves_constrained) = (vec![Vec::new(); n], Vec::new(), 0usize);
    for &(u, v) in &graph.move_edges {
        if u != v && let (Ok(iu), Ok(iv)) = (dense.verts.binary_search(&u), dense.verts.binary_search(&v)) {
            if graph.interferes(u, v) {
                moves_constrained += 1;
            } else {
                move_adj[iu].push(iv);
                move_adj[iv].push(iu);
                active_moves.push((iu, iv));
            }
        }
    }

    let mut dense_pref: Vec<Option<usize>> = vec![None; n];
    for (&node_id, &pref_color) in abi_prefs {
        if pref_color < chromatic_number && let Ok(idx) = dense.verts.binary_search(&node_id) {
            dense_pref[idx] = Some(pref_color);
        }
    }

    let mut color_of: Vec<Option<usize>> = vec![None; n];
    for &v in peo_idx.iter().rev() {
        color_of[v] = Some(pick_chordal_color(
            v,
            chromatic_number,
            &dense,
            &move_adj,
            &color_of,
            &dense_pref,
        )?);
    }

    if let Some(primary_id) = primary_abi_node
        && let Ok(p_idx) = dense.verts.binary_search(&primary_id)
        && let Some(p_color) = color_of[p_idx]
        && p_color != 0
    {
        for slot in &mut color_of {
            if *slot == Some(p_color) {
                *slot = Some(0);
            } else if *slot == Some(0) {
                *slot = Some(p_color);
            }
        }
    }

    let moves_coalesced = active_moves.iter().filter(|&&(u, v)| color_of[u] == color_of[v]).count();
    let moves_frozen = active_moves.len() - moves_coalesced;
    let palette = &ALLOCATABLE_REGS[..effective_k];
    let mut locations = vec![None; arena_node_count];
    for (i, &node_id) in dense.verts.iter().enumerate() {
        if let (Some(c), Some(slot)) = (color_of[i], locations.get_mut(node_id as usize)) {
            *slot = Some(Location::Reg(palette[c]));
        }
    }
    Some(finalize_plan(
        locations,
        effective_k,
        PlanStats {
            spill_slots: 0,
            total_values: n,
            moves_coalesced,
            moves_constrained,
            moves_frozen,
            potential_spills: 0,
            actual_spills: 0,
        },
    ))
}

/// Exact linear-time `O(|V| + |E|)` chordal SSA graph coloring via LexBFS-PEO
/// with max-gain move-affinity color biasing.
///
/// Returns `Some(plan)` with zero spills and exact chromatic number `chi(G)`
/// when `graph` is chordal and `chi(G) <= effective_k`; returns `None` for
/// non-chordal or spill-requiring (`chi(G) > effective_k`) graphs.
#[must_use]
pub fn color_chordal_ssa_peo(
    graph: &InterferenceGraph,
    arena_node_count: usize,
    k_regs: usize,
) -> Option<IrcAllocPlan> {
    color_chordal_ssa_peo_with_prefs(graph, arena_node_count, k_regs, &BTreeMap::new(), None)
}

/// Allocates physical registers from [`ALLOCATABLE_REGS`] for `arena` targeting
/// `k_regs` registers: runs exact `O(|V| + |E|)` LexBFS-PEO chordal coloring
/// with move-coalescing and `Param(0)`/`Return` ABI-register preferences when
/// `graph` is chordal and `chi(G) <= K`, falling back to George-Appel IRC.
#[must_use]
pub fn allocate_registers_irc(arena: &UpqFunctionArena, k_regs: usize) -> IrcAllocPlan {
    let graph = build_interference_graph(arena);
    let effective_k = k_regs.min(ALLOCATABLE_REGS.len());
    let (abi_prefs, primary_abi_node) = collect_abi_preferences(arena, &graph, effective_k);
    if let Some(plan) = color_chordal_ssa_peo_with_prefs(
        &graph,
        arena.nodes.len(),
        effective_k,
        &abi_prefs,
        primary_abi_node,
    ) {
        return plan;
    }
    let mut state = IrcState::new(&graph, effective_k);
    state.run();
    state.build_plan(arena.nodes.len(), effective_k)
}

/// Independently verifies that `plan` is a sound coloring of `graph`.
#[must_use]
pub fn verify_irc_coloring(graph: &InterferenceGraph, plan: &IrcAllocPlan) -> bool {
    let allowed = &ALLOCATABLE_REGS[..plan.k_regs.min(ALLOCATABLE_REGS.len())];
    for &u in &graph.nodes {
        let Some(Some(loc_u)) = plan.locations.get(u as usize) else { return false };
        if let Location::Reg(reg_u) = *loc_u && !allowed.contains(&reg_u) {
            return false;
        }
    }
    for (&u, nbrs) in &graph.adj {
        let Some(Some(Location::Reg(reg_u))) = plan.locations.get(u as usize) else { continue };
        if nbrs.iter().any(|&v| {
            u != v && matches!(plan.locations.get(v as usize), Some(Some(Location::Reg(r))) if *r == *reg_u)
        }) {
            return false;
        }
    }
    true
}

#[derive(Default)]
struct PlanStats {
    spill_slots: u32,
    total_values: usize,
    moves_coalesced: usize,
    moves_constrained: usize,
    moves_frozen: usize,
    potential_spills: usize,
    actual_spills: usize,
}

fn finalize_plan(locations: Vec<Option<Location>>, k_regs: usize, s: PlanStats) -> IrcAllocPlan {
    let register_assigned = locations.iter().filter(|l| matches!(l, Some(Location::Reg(_)))).count();
    let used_callee_saved = CALLEE_SAVED_REGS
        .iter()
        .copied()
        .filter(|&reg| locations.contains(&Some(Location::Reg(reg))))
        .collect();
    IrcAllocPlan {
        locations,
        k_regs,
        spill_slots: s.spill_slots,
        used_callee_saved,
        register_assigned,
        total_values: s.total_values,
        moves_coalesced: s.moves_coalesced,
        moves_constrained: s.moves_constrained,
        moves_frozen: s.moves_frozen,
        potential_spills: s.potential_spills,
        actual_spills: s.actual_spills,
    }
}

// ============================================================================
// George & Appel IRC Worklist Engine State Machine (Fallback)
// ============================================================================

#[derive(Default)]
struct IrcState {
    k: usize,
    all_nodes: BTreeSet<u32>,
    adj_list: BTreeMap<u32, BTreeSet<u32>>,
    degree: BTreeMap<u32, usize>,
    use_counts: BTreeMap<u32, u32>,
    simplify_worklist: BTreeSet<u32>,
    freeze_worklist: BTreeSet<u32>,
    spill_worklist: BTreeSet<u32>,
    coalesced_nodes: BTreeSet<u32>,
    select_stack: Vec<u32>,
    in_select_stack: BTreeSet<u32>,
    alias: BTreeMap<u32, u32>,
    moves: Vec<(u32, u32)>,
    move_list: BTreeMap<u32, BTreeSet<usize>>,
    worklist_moves: BTreeSet<usize>,
    active_moves: BTreeSet<usize>,
    coalesced_moves: BTreeSet<usize>,
    constrained_moves: BTreeSet<usize>,
    frozen_moves: BTreeSet<usize>,
    potential_spills: usize,
}

impl IrcState {
    fn new(graph: &InterferenceGraph, k: usize) -> Self {
        let mut s = Self {
            k,
            all_nodes: graph.nodes.clone(),
            select_stack: Vec::with_capacity(graph.nodes.len()),
            ..Self::default()
        };
        for &n in &graph.nodes {
            let nbrs = graph.adj.get(&n).cloned().unwrap_or_default();
            s.degree.insert(n, nbrs.len());
            s.adj_list.insert(n, nbrs);
            s.use_counts.insert(n, graph.use_counts.get(&n).copied().unwrap_or(0));
        }
        for &(u, v) in &graph.move_edges {
            if !graph.nodes.contains(&u) || !graph.nodes.contains(&v) || u == v { continue; }
            let m_idx = s.moves.len();
            s.moves.push((u, v));
            if graph.interferes(u, v) {
                s.constrained_moves.insert(m_idx);
            } else {
                s.move_list.entry(u).or_default().insert(m_idx);
                s.move_list.entry(v).or_default().insert(m_idx);
                s.worklist_moves.insert(m_idx);
            }
        }
        for n in s.all_nodes.iter().copied().collect::<Vec<_>>() {
            if s.deg(n) >= s.k { s.spill_worklist.insert(n); }
            else if s.move_related(n) { s.freeze_worklist.insert(n); }
            else { s.simplify_worklist.insert(n); }
        }
        s
    }

    fn deg(&self, n: u32) -> usize { self.degree.get(&n).copied().unwrap_or(0) }

    fn has_edge(&self, u: u32, v: u32) -> bool {
        self.adj_list.get(&u).is_some_and(|nbrs| nbrs.contains(&v))
    }

    fn run(&mut self) {
        while !self.simplify_worklist.is_empty()
            || !self.worklist_moves.is_empty()
            || !self.freeze_worklist.is_empty()
            || !self.spill_worklist.is_empty()
        {
            if let Some(n) = self.simplify_worklist.pop_first() {
                self.select_stack.push(n);
                self.in_select_stack.insert(n);
                for m in self.adjacent(n) { self.decrement_degree(m); }
            } else if !self.worklist_moves.is_empty() {
                self.coalesce();
            } else if let Some(u) = self.freeze_worklist.pop_first() {
                self.simplify_worklist.insert(u);
                self.freeze_moves(u);
            } else {
                self.select_spill();
            }
        }
    }

    fn adjacent(&self, n: u32) -> Vec<u32> {
        self.adj_list.get(&n).into_iter().flatten().copied()
            .filter(|t| !self.in_select_stack.contains(t) && !self.coalesced_nodes.contains(t))
            .collect()
    }

    fn node_moves(&self, n: u32) -> Vec<usize> {
        self.move_list.get(&n).into_iter().flatten().copied()
            .filter(|m| self.active_moves.contains(m) || self.worklist_moves.contains(m))
            .collect()
    }

    fn move_related(&self, n: u32) -> bool {
        self.move_list.get(&n).is_some_and(|ms| {
            ms.iter().any(|m| self.active_moves.contains(m) || self.worklist_moves.contains(m))
        })
    }

    fn get_alias(&self, mut n: u32) -> u32 {
        while self.coalesced_nodes.contains(&n) {
            match self.alias.get(&n) {
                Some(&p) if p != n => n = p,
                _ => break,
            }
        }
        n
    }

    fn add_edge(&mut self, u: u32, v: u32) {
        if u != v && self.adj_list.entry(u).or_default().insert(v) {
            self.adj_list.entry(v).or_default().insert(u);
            *self.degree.entry(u).or_insert(0) += 1;
            *self.degree.entry(v).or_insert(0) += 1;
        }
    }

    fn enable_moves(&mut self, nodes: &[u32]) {
        for &n in nodes {
            for m in self.node_moves(n) {
                if self.active_moves.remove(&m) { self.worklist_moves.insert(m); }
            }
        }
    }

    fn decrement_degree(&mut self, m: u32) {
        let d = self.deg(m);
        self.degree.insert(m, d.saturating_sub(1));
        if d == self.k {
            let mut to_enable = self.adjacent(m);
            to_enable.push(m);
            self.enable_moves(&to_enable);
            self.spill_worklist.remove(&m);
            if self.move_related(m) { self.freeze_worklist.insert(m); }
            else { self.simplify_worklist.insert(m); }
        }
    }

    fn add_worklist(&mut self, u: u32) {
        if !self.move_related(u) && self.deg(u) < self.k {
            self.freeze_worklist.remove(&u);
            self.simplify_worklist.insert(u);
        }
    }

    /// Briggs or symmetric George conservative coalescing criterion.
    fn can_coalesce(&self, u: u32, v: u32) -> bool {
        let (adj_u, adj_v) = (self.adjacent(u), self.adjacent(v));
        let george = |a: u32, nbrs: &[u32]| nbrs.iter().all(|&t| self.deg(t) < self.k || self.has_edge(a, t));
        if george(u, &adj_v) || george(v, &adj_u) {
            return true;
        }
        let combined: BTreeSet<u32> = adj_u.into_iter().chain(adj_v).collect();
        combined.into_iter().filter(|&t| self.deg(t) >= self.k).count() < self.k
    }

    fn coalesce(&mut self) {
        let Some(m) = self.worklist_moves.pop_first() else { return };
        let (rx, ry) = self.moves[m];
        let (x, y) = (self.get_alias(rx), self.get_alias(ry));
        let (u, v) = if x <= y { (x, y) } else { (y, x) };

        if u == v {
            self.coalesced_moves.insert(m);
            self.add_worklist(u);
        } else if self.has_edge(u, v) {
            self.constrained_moves.insert(m);
            self.add_worklist(u);
            self.add_worklist(v);
        } else if self.k > 0 && self.can_coalesce(u, v) {
            self.coalesced_moves.insert(m);
            self.combine(u, v);
            self.add_worklist(u);
        } else {
            self.active_moves.insert(m);
        }
    }

    fn combine(&mut self, u: u32, v: u32) {
        if !self.freeze_worklist.remove(&v) { self.spill_worklist.remove(&v); }
        self.coalesced_nodes.insert(v);
        self.alias.insert(v, u);
        let sum = self.use_counts.get(&u).copied().unwrap_or(0)
            .saturating_add(self.use_counts.get(&v).copied().unwrap_or(0));
        self.use_counts.insert(u, sum);
        let v_moves: Vec<usize> = self.move_list.get(&v).into_iter().flatten().copied().collect();
        self.move_list.entry(u).or_default().extend(v_moves);
        self.enable_moves(&[v]);
        for t in self.adjacent(v) {
            self.add_edge(t, u);
            self.decrement_degree(t);
        }
        if self.deg(u) >= self.k && self.freeze_worklist.remove(&u) {
            self.spill_worklist.insert(u);
        }
    }

    fn freeze_moves(&mut self, u: u32) {
        let u_alias = self.get_alias(u);
        for m in self.node_moves(u) {
            let (rx, ry) = self.moves[m];
            let (x, y) = (self.get_alias(rx), self.get_alias(ry));
            let v = if y == u_alias { x } else { y };
            self.active_moves.remove(&m);
            self.worklist_moves.remove(&m);
            self.frozen_moves.insert(m);
            if !self.move_related(v) && self.deg(v) < self.k && self.freeze_worklist.remove(&v) {
                self.simplify_worklist.insert(v);
            }
        }
    }

    fn select_spill(&mut self) {
        let victim = self.spill_worklist.iter().copied().min_by(|&a, &b| {
            let ua = u128::from(self.use_counts.get(&a).copied().unwrap_or(0));
            let da = u128::try_from(self.deg(a).max(1)).unwrap_or(1);
            let ub = u128::from(self.use_counts.get(&b).copied().unwrap_or(0));
            let db = u128::try_from(self.deg(b).max(1)).unwrap_or(1);
            ua.saturating_mul(db).cmp(&ub.saturating_mul(da)).then_with(|| a.cmp(&b))
        });
        if let Some(victim) = victim {
            self.spill_worklist.remove(&victim);
            self.simplify_worklist.insert(victim);
            self.freeze_moves(victim);
            self.potential_spills += 1;
        }
    }

    fn build_plan(mut self, arena_node_count: usize, k_regs: usize) -> IrcAllocPlan {
        let (mut colors, mut next_spill_slot, mut actual_spills) = (BTreeMap::new(), 0u32, 0usize);
        let palette = &ALLOCATABLE_REGS[..self.k];
        while let Some(n) = self.select_stack.pop() {
            let mut used = [false; ALLOCATABLE_REGS.len()];
            for &w in self.adj_list.get(&n).into_iter().flatten() {
                if let Some(Location::Reg(r)) = colors.get(&self.get_alias(w))
                    && let Some(pos) = palette.iter().position(|&cand| cand == *r)
                {
                    used[pos] = true;
                }
            }
            if let Some(pos) = used[..self.k].iter().position(|&u| !u) {
                colors.insert(n, Location::Reg(palette[pos]));
            } else {
                colors.insert(n, Location::SpillSlot(next_spill_slot));
                next_spill_slot = next_spill_slot.saturating_add(1);
                actual_spills += 1;
            }
        }
        for &n in &self.coalesced_nodes {
            if let Some(&loc) = colors.get(&self.get_alias(n)) { colors.insert(n, loc); }
        }
        let mut locations = vec![None; arena_node_count];
        for (&n, &loc) in &colors {
            if let Some(slot) = locations.get_mut(n as usize) { *slot = Some(loc); }
        }
        finalize_plan(
            locations,
            k_regs,
            PlanStats {
                spill_slots: next_spill_slot,
                total_values: self.all_nodes.len(),
                moves_coalesced: self.coalesced_moves.len(),
                moves_constrained: self.constrained_moves.len(),
                moves_frozen: self.frozen_moves.len(),
                potential_spills: self.potential_spills,
                actual_spills,
            },
        )
    }
}

// ============================================================================
// Block Interference Scanning & Operand Extraction Helpers
// ============================================================================

fn add_clique(graph: &mut InterferenceGraph, vals: &[u32]) {
    for (i, &u) in vals.iter().enumerate() {
        for &v in &vals[(i + 1)..] {
            graph.add_interference(u, v);
        }
    }
}

fn scan_block_interference(
    graph: &mut InterferenceGraph,
    arena: &UpqFunctionArena,
    start: usize,
    end: usize,
    live_out: &BTreeSet<u32>,
    is_value: &[bool],
) {
    let mut live_now: BTreeSet<u32> = live_out
        .iter()
        .copied()
        .filter(|&v| (v as usize) < is_value.len() && is_value[v as usize])
        .collect();
    let mut phi_defs = Vec::new();
    for idx in (start..end).rev() {
        let node = &arena.nodes[idx];
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 { continue; }
        let (Some(op), Ok(id)) = (node.opcode(), u32::try_from(idx)) else { continue };
        if op == OpCode::Phi {
            if is_value[idx] { phi_defs.push(id); }
            continue;
        }
        if is_value[idx] {
            for &live_val in &live_now { graph.add_interference(id, live_val); }
            live_now.remove(&id);
        }
        visit_non_phi_operands(arena, node, |src| {
            if (src as usize) < is_value.len() && is_value[src as usize] { live_now.insert(src); }
        });
    }
    for &p in &phi_defs {
        for &live_val in &live_now { graph.add_interference(p, live_val); }
    }
    add_clique(graph, &phi_defs);
}

const fn defines_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop | OpCode::Jump | OpCode::Branch | OpCode::Switch | OpCode::Return
            | OpCode::Trap | OpCode::Unreachable | OpCode::Store | OpCode::EndLoan | OpCode::Drop
            | OpCode::MemCopy | OpCode::Fence | OpCode::SliceSet | OpCode::EffAbort
            | OpCode::EvidencePush | OpCode::EvidencePop | OpCode::EpochBarrier | OpCode::Assert
            | OpCode::Assume | OpCode::ProofWitness | OpCode::GhostEval | OpCode::CostTick
            | OpCode::PotentialShift | OpCode::VecStore
    )
}

fn visit_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let n = arena.nodes.len();
    let mut emit = |raw: u32| {
        if raw != NodeId::NONE.raw() && (raw as usize) < n { visit(raw); }
    };
    if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
        if let Some(slice) = arena.ext_slice(node.a, node.b) {
            let (chunks, _) = slice.as_chunks::<2>();
            for chunk in chunks { emit(chunk[1]); }
        }
    } else {
        for raw in [node.a, node.b, node.c] { emit(raw); }
    }
}

fn visit_non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let Some(op) = node.opcode() else { return };
    let (enc, n) = (node.meta_decoded().operand_enc(), arena.nodes.len());
    let mut emit = |raw: u32| {
        if raw != NodeId::NONE.raw() && (raw as usize) < n { visit(raw); }
    };
    match op {
        OpCode::Nop | OpCode::Param | OpCode::Phi | OpCode::Jump | OpCode::Trap
        | OpCode::Unreachable | OpCode::ConstInt | OpCode::ConstFloat | OpCode::ConstBool
        | OpCode::ConstSym | OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot
        | OpCode::Fence | OpCode::EvidenceGet | OpCode::EvidencePop | OpCode::EpochBarrier
        | OpCode::CostTick | OpCode::PotentialShift => {}

        OpCode::Branch | OpCode::Switch | OpCode::Return | OpCode::SExt | OpCode::ZExt
        | OpCode::Trunc | OpCode::BitCast | OpCode::IntToFloat | OpCode::FloatToInt
        | OpCode::INeg | OpCode::FNeg | OpCode::BitNot | OpCode::Load | OpCode::FieldAddr
        | OpCode::BorrowShared | OpCode::BorrowMut | OpCode::EndLoan | OpCode::Alloc
        | OpCode::Dup | OpCode::Drop | OpCode::DropReuse | OpCode::CowCheck
        | OpCode::TupleProj | OpCode::StructProj | OpCode::EnumTag | OpCode::EnumPayload
        | OpCode::SliceLen | OpCode::EffResume | OpCode::EffAbort | OpCode::ClosureEnv
        | OpCode::Assert | OpCode::Assume | OpCode::ProofWitness | OpCode::GhostEval
        | OpCode::CtDeclassify | OpCode::ZoneBridge | OpCode::VecSplat | OpCode::VecLoad
        | OpCode::VecReduce => emit(node.a),

        OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS | OpCode::IDivU
        | OpCode::IRemS | OpCode::IRemU | OpCode::FAdd | OpCode::FSub | OpCode::FMul
        | OpCode::FDiv | OpCode::FRem | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor
        | OpCode::Shl | OpCode::ShrU | OpCode::ShrS | OpCode::ICmp | OpCode::FCmp
        | OpCode::Store | OpCode::IndexAddr | OpCode::SliceNew | OpCode::SliceGet
        | OpCode::EvidencePush | OpCode::VecStore | OpCode::VecBinOp | OpCode::VecShuffle => {
            emit(node.a);
            emit(node.b);
        }

        OpCode::Select | OpCode::CtSelect | OpCode::MemCopy | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            emit(node.a);
            emit(node.b);
            emit(node.c);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle
        | OpCode::CallIndirect => {
            if op == OpCode::CallIndirect { emit(node.a); }
            if enc == OperandEnc::ExtSlice {
                for &slot in arena.ext_slice(node.b, node.c).into_iter().flatten() { emit(slot); }
            } else if node.b != 0 || node.c != 0 {
                // Unused Inline3 Call/TailCall slots may be 0-padded; only emit 0 when
                // the paired slot is non-zero (e.g., NodeId::NONE sentinel or second arg).
                emit(node.b);
                if node.c != 0 {
                    emit(node.c);
                }
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew
        | OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                for &slot in arena.ext_slice(node.a, node.b).into_iter().flatten() { emit(slot); }
            } else if op == OpCode::EnumNew {
                emit(node.b);
            } else if node.b != 0 || node.c != 0 {
                // Inline3 StructNew/TupleNew/ArrayNew/ClosureNew store arity/type tag in `node.a`,
                // never a live NodeId operand.
                emit(node.b);
                if node.c != 0 {
                    emit(node.c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn meta(mult: MultGrade, enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, enc)
    }

    fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        let node = UpqNode::new(op, meta(MultGrade::Unrestricted, OperandEnc::Inline3), NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, c);
        cfg.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_const(cfg: &mut CfgBuilder, val: u64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val, 0,
        );
        cfg.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        let node = UpqNode::new(
            op, meta(MultGrade::Zero, OperandEnc::Inline3),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED), a, b, c,
        );
        cfg.emit(node, TY_UNIT, DebugSpan::DUMMY)
    }

    fn graph_from_edges(nodes: &[u32], edges: &[(u32, u32)]) -> InterferenceGraph {
        let mut g = InterferenceGraph::default();
        for &n in nodes { g.add_node(n); }
        for &(u, v) in edges { g.add_interference(u, v); }
        g
    }

    #[test]
    fn empty_arena_returns_empty_verified_plan() {
        let arena = UpqFunctionArena::new(1, 1);
        let graph = build_interference_graph(&arena);
        assert_eq!((graph.node_count(), graph.edge_count()), (0, 0));
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(plan.locations.is_empty());
        assert_eq!((plan.total_values, plan.spill_slots, plan.moves_coalesced, plan.register_hit_rate_pct()), (0, 0, 0, 100));
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn interference_free_k_coloring_on_low_pressure_function() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0);
        let (c1, c2) = (emit_const(&mut cfg, 10), emit_const(&mut cfg, 32));
        let sum = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), c1.raw(), 0);
        let prod = emit_pure(&mut cfg, OpCode::IMul, sum.raw(), c2.raw(), 0);
        let ret = emit_term(&mut cfg, OpCode::Return, prod.raw(), 0, 0);

        let arena = cfg.finish(10, 1);
        let graph = build_interference_graph(&arena);
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert_eq!((plan.total_values, plan.register_assigned, plan.spill_slots, plan.actual_spills), (5, 5, 0, 0));
        assert_eq!((plan.register_hit_rate_pct(), plan.locations[ret.index()]), (100, None));
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn briggs_george_coalesces_phi_and_cast_moves() {
        let mut cfg = CfgBuilder::new();
        let (b0, b1, b2, b3) = (cfg.new_block(), cfg.new_block(), cfg.new_block(), cfg.new_block());
        for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] { cfg.add_edge(src, dst); }
        cfg.switch_to_block(b0);
        let cond = emit_const(&mut cfg, 1);
        emit_term(&mut cfg, OpCode::Branch, cond.raw(), b1.raw(), b2.raw());
        cfg.switch_to_block(b1);
        let v_left = emit_const(&mut cfg, 100);
        emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
        cfg.switch_to_block(b2);
        let v_right = emit_const(&mut cfg, 200);
        emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
        cfg.switch_to_block(b3);
        let (phi_off, phi_len) = cfg.push_ext_operands(&[b1.raw(), v_left.raw(), b2.raw(), v_right.raw()]);
        let phi = cfg.emit(
            UpqNode::new(OpCode::Phi, meta(MultGrade::Unrestricted, OperandEnc::ExtSlice), NodeFlags::EMPTY.with(NodeFlags::IS_PURE), phi_off, phi_len, 0),
            TY_I64, DebugSpan::DUMMY,
        );
        let widened = emit_pure(&mut cfg, OpCode::SExt, phi.raw(), 0, 0);
        emit_term(&mut cfg, OpCode::Return, widened.raw(), 0, 0);

        let arena = cfg.finish(11, 1);
        let graph = build_interference_graph(&arena);
        assert!(graph.move_edges.len() >= 3);
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(plan.moves_coalesced > 0 && plan.spill_slots == 0);
        assert_eq!(plan.locations[v_left.index()], plan.locations[phi.index()]);
        assert_eq!(plan.locations[phi.index()], plan.locations[widened.index()]);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn select_and_bitcast_moves_coalesce_without_conflicts() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let (cond, a, b) = (emit_const(&mut cfg, 1), emit_const(&mut cfg, 7), emit_const(&mut cfg, 9));
        let sel = emit_pure(&mut cfg, OpCode::Select, cond.raw(), a.raw(), b.raw());
        let cast = emit_pure(&mut cfg, OpCode::BitCast, sel.raw(), 0, 0);
        emit_term(&mut cfg, OpCode::Return, cast.raw(), 0, 0);

        let arena = cfg.finish(12, 1);
        let graph = build_interference_graph(&arena);
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(plan.moves_coalesced > 0 && plan.spill_slots == 0);
        assert_eq!(plan.locations[sel.index()], plan.locations[cast.index()]);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn high_pressure_k12_clique_spills_deterministically_on_k9() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let vals: Vec<NodeId> = (1u64..=12).map(|i| emit_const(&mut cfg, i)).collect();
        let mut acc = vals[0];
        for &v in &vals[1..] { acc = emit_pure(&mut cfg, OpCode::IAdd, acc.raw(), v.raw(), 0); }
        emit_term(&mut cfg, OpCode::Return, acc.raw(), 0, 0);

        let arena = cfg.finish(13, 1);
        let graph = build_interference_graph(&arena);
        for (i, &u) in vals.iter().enumerate() {
            for &v in &vals[(i + 1)..] { assert!(graph.interferes(u.raw(), v.raw())); }
        }
        let plan = allocate_registers_irc(&arena, 9);
        assert_eq!(plan, allocate_registers_irc(&arena, 9));
        assert!(plan.spill_slots >= 3 && plan.actual_spills >= 3 && plan.potential_spills >= 3);
        assert_eq!(plan.register_assigned + plan.actual_spills, plan.total_values);
        assert_eq!(plan.used_callee_saved, CALLEE_SAVED_REGS.to_vec());
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn tight_budget_exercises_freeze_and_potential_spill_safely() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let v: Vec<NodeId> = (10u64..16).map(|i| emit_const(&mut cfg, i)).collect();
        let s0 = emit_pure(&mut cfg, OpCode::Select, v[0].raw(), v[1].raw(), v[2].raw());
        let s1 = emit_pure(&mut cfg, OpCode::Select, v[3].raw(), v[4].raw(), v[5].raw());
        let sum = emit_pure(&mut cfg, OpCode::IAdd, s0.raw(), s1.raw(), 0);
        emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);

        let arena = cfg.finish(14, 1);
        let graph = build_interference_graph(&arena);
        let plan = allocate_registers_irc(&arena, 3);
        assert!(plan.spill_slots >= 1);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn verifier_rejects_conflicting_register_assignment() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let (a, b) = (emit_const(&mut cfg, 1), emit_const(&mut cfg, 2));
        let sum = emit_pure(&mut cfg, OpCode::IAdd, a.raw(), b.raw(), 0);
        emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);

        let arena = cfg.finish(15, 1);
        let graph = build_interference_graph(&arena);
        let mut plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(verify_irc_coloring(&graph, &plan));
        plan.locations[b.index()] = plan.locations[a.index()];
        assert!(!verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn lex_bfs_peo_exact_coloring_on_chordal_ssa_graph() {
        let graph = graph_from_edges(&[0, 1, 2, 3, 4], &[(0, 1), (0, 2), (1, 2), (1, 3), (2, 3), (2, 4)]);
        let peo = lex_bfs_peo(&graph);
        assert_eq!(peo.len(), 5);
        assert!(is_perfect_elimination_order(&graph, &peo));
        let plan = color_chordal_ssa_peo(&graph, 5, 3).expect("chordal chi=3 fits k=3");
        assert_eq!((plan.spill_slots, plan.actual_spills, plan.register_assigned), (0, 0, 5));
        assert!(verify_irc_coloring(&graph, &plan));
        assert!(color_chordal_ssa_peo(&graph, 5, 2).is_none());
    }

    #[test]
    fn lex_bfs_peo_rejects_non_chordal_cycles_and_irc_falls_back() {
        let c4 = graph_from_edges(&[0, 1, 2, 3], &[(0, 1), (1, 2), (2, 3), (3, 0)]);
        assert!(!is_perfect_elimination_order(&c4, &lex_bfs_peo(&c4)));
        assert!(color_chordal_ssa_peo(&c4, 4, 4).is_none());

        let c5 = graph_from_edges(&[0, 1, 2, 3, 4], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 0)]);
        assert!(!is_perfect_elimination_order(&c5, &lex_bfs_peo(&c5)));
        assert!(color_chordal_ssa_peo(&c5, 5, 4).is_none());

        let mut irc = IrcState::new(&c5, 3);
        irc.run();
        let plan = irc.build_plan(5, 3);
        assert_eq!(plan.spill_slots, 0);
        assert!(verify_irc_coloring(&c5, &plan));
    }

    #[test]
    fn chordal_peo_achieves_exact_chromatic_number_and_coalesces_moves() {
        let mut p4 = graph_from_edges(&[0, 1, 2, 3], &[(0, 2), (2, 3), (3, 1)]);
        p4.add_move_edge(0, 3);
        assert!(is_perfect_elimination_order(&p4, &lex_bfs_peo(&p4)));
        let plan = color_chordal_ssa_peo(&p4, 4, 2).expect("P_4 has chi=2");
        assert_eq!((plan.spill_slots, plan.moves_coalesced), (0, 1));
        assert_eq!(plan.locations[0], plan.locations[3]);
        assert!(verify_irc_coloring(&p4, &plan));
    }

    #[test]
    fn chordal_clique_exceeding_k_triggers_none_for_irc_fallback() {
        let mut k5 = InterferenceGraph::default();
        for u in 0u32..5 {
            for v in (u + 1)..5 { k5.add_interference(u, v); }
        }
        assert!(is_perfect_elimination_order(&k5, &lex_bfs_peo(&k5)));
        assert!(color_chordal_ssa_peo(&k5, 5, 4).is_none());
        let exact = color_chordal_ssa_peo(&k5, 5, 5).expect("K_5 fits k=5");
        assert_eq!((exact.spill_slots, exact.register_assigned), (0, 5));
        assert!(verify_irc_coloring(&k5, &exact));
    }

    #[test]
    fn allocate_registers_irc_uses_chordal_fast_path_with_abi_coalescing() {
        let mut cfg = CfgBuilder::new();
        let (b0, b1, b2, b3) = (cfg.new_block(), cfg.new_block(), cfg.new_block(), cfg.new_block());
        for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] {
            cfg.add_edge(src, dst);
        }
        cfg.switch_to_block(b0);
        let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0);
        let cond = emit_const(&mut cfg, 1);
        emit_term(&mut cfg, OpCode::Branch, cond.raw(), b1.raw(), b2.raw());

        cfg.switch_to_block(b1);
        let k1 = emit_const(&mut cfg, 7);
        let v1 = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), k1.raw(), 0);
        emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);

        cfg.switch_to_block(b2);
        let k2 = emit_const(&mut cfg, 9);
        let v2 = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), k2.raw(), 0);
        emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);

        cfg.switch_to_block(b3);
        let (phi_off, phi_len) = cfg.push_ext_operands(&[b1.raw(), v1.raw(), b2.raw(), v2.raw()]);
        let phi = cfg.emit(
            UpqNode::new(
                OpCode::Phi,
                meta(MultGrade::Unrestricted, OperandEnc::ExtSlice),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                phi_off,
                phi_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_term(&mut cfg, OpCode::Return, phi.raw(), 0, 0);

        let arena = cfg.finish(16, 1);
        let graph = build_interference_graph(&arena);
        assert!(is_perfect_elimination_order(&graph, &lex_bfs_peo(&graph)));

        for k in [ALLOCATABLE_REGS.len(), 2] {
            let plan = allocate_registers_irc(&arena, k);
            assert_eq!(
                (plan.spill_slots, plan.actual_spills, plan.potential_spills),
                (0, 0, 0)
            );
            assert_eq!(plan.register_assigned, plan.total_values);
            assert_eq!(plan.register_hit_rate_pct(), 100);
            assert_eq!(plan.distinct_registers_used(), 2);
            assert_eq!(plan.moves_coalesced, 2);
            assert_eq!(plan.locations[p0.index()], Some(Location::Reg(ALLOCATABLE_REGS[0])));
            assert_eq!(plan.locations[phi.index()], Some(Location::Reg(ALLOCATABLE_REGS[0])));
            assert_eq!(plan.locations[v1.index()], plan.locations[phi.index()]);
            assert_eq!(plan.locations[v2.index()], plan.locations[phi.index()]);
            assert!(verify_irc_coloring(&graph, &plan));
        }
    }

    #[test]
    fn operand_extraction_ignores_inline_agg_tag_and_unused_call_zero_slots() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        // Node 0 is a constant; we will emit an Inline3 0-arg Call(callee=5, 0, 0)
        // and an Inline3 StructNew(tag=0, v1, 0) where node.a=0 is a tag, NOT NodeId(0).
        let n0 = emit_const(&mut cfg, 11);
        let n1 = emit_const(&mut cfg, 22);
        let call0 = cfg.emit(
            UpqNode::new(OpCode::Call, meta(MultGrade::Unrestricted, OperandEnc::Inline3), NodeFlags::EMPTY, 5, 0, 0),
            TY_I64, DebugSpan::DUMMY,
        );
        let agg = cfg.emit(
            UpqNode::new(OpCode::StructNew, meta(MultGrade::Unrestricted, OperandEnc::Inline3), NodeFlags::EMPTY.with(NodeFlags::IS_PURE), 0, n1.raw(), 0),
            TY_I64, DebugSpan::DUMMY,
        );
        let sum = emit_pure(&mut cfg, OpCode::IAdd, call0.raw(), agg.raw(), 0);
        emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);

        let arena = cfg.finish(99, 1);
        let graph = build_interference_graph(&arena);
        // Node 0 (n0) must have 0 uses — neither Call(5, 0, 0) nor StructNew(0, n1, 0) uses it.
        assert_eq!(graph.use_counts.get(&n0.raw()).copied().unwrap_or(0), 0);
        // Node 1 (n1) IS used once by StructNew(0, n1, 0).
        assert_eq!(graph.use_counts.get(&n1.raw()).copied().unwrap_or(0), 1);
    }
}
