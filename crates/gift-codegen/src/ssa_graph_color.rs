#![forbid(unsafe_code)]
//! George & Appel Iterated Register Coalescing (IRC) Graph-Coloring Register Allocator
//! for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! Builds an exact SSA interference graph from sparse backward CFG liveness
//! (`gift_ir::liveness_layout::compute_liveness_and_last_uses`) together with
//! move-affinity edges from `Phi`, `Select`/`CtSelect`, and scalar cast
//! instructions, then runs the full five-phase IRC worklist engine:
//! 1. **Simplify**: removes low-degree (`deg < K`) non-move-related nodes.
//! 2. **Coalesce**: conservatively merges non-interfering move-related pairs
//!    satisfying either the **Briggs** or **George** criterion.
//! 3. **Freeze**: freezes move edges on a low-degree move-related node when
//!    neither simplify nor coalesce applies.
//! 4. **PotentialSpill**: pushes the minimum spill-cost (`use_count / degree`)
//!    high-degree node onto the select stack.
//! 5. **Select**: pops nodes in LIFO order and assigns the lowest available
//!    register from [`ALLOCATABLE_REGS`], or a deterministic
//!    [`Location::SpillSlot`] when all `K` colors are occupied.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only).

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
    /// Canonical undirected move-affinity pairs `(min(u, v), max(u, v))` extracted
    /// from `Phi` copies, `Select`/`CtSelect`, and scalar cast instructions.
    pub move_edges: BTreeSet<(u32, u32)>,
    /// Static operand use count per SSA node (used for spill-cost `use_count / degree`).
    pub use_counts: BTreeMap<u32, u32>,
}

impl InterferenceGraph {
    /// Builds an exact [`InterferenceGraph`] for `arena` using
    /// [`compute_liveness_and_last_uses`].
    #[must_use]
    pub fn build(arena: &UpqFunctionArena) -> Self {
        build_interference_graph(arena)
    }

    /// Registers `node` as a vertex in the interference graph.
    pub fn add_node(&mut self, node: u32) {
        self.nodes.insert(node);
        self.adj.entry(node).or_default();
        self.use_counts.entry(node).or_insert(0);
    }

    /// Adds an undirected interference edge between `u` and `v` (`u != v`).
    pub fn add_interference(&mut self, u: u32, v: u32) {
        if u == v {
            return;
        }
        self.add_node(u);
        self.add_node(v);
        self.adj.entry(u).or_default().insert(v);
        self.adj.entry(v).or_default().insert(u);
    }

    /// Adds a canonical undirected move-affinity edge `(min(u, v), max(u, v))` (`u != v`).
    pub fn add_move_edge(&mut self, u: u32, v: u32) {
        if u == v {
            return;
        }
        self.add_node(u);
        self.add_node(v);
        let pair = if u < v { (u, v) } else { (v, u) };
        self.move_edges.insert(pair);
    }

    /// Returns `true` if `u` and `v` interfere in this graph.
    #[must_use]
    pub fn interferes(&self, u: u32, v: u32) -> bool {
        self.adj.get(&u).is_some_and(|nbrs| nbrs.contains(&v))
    }

    /// Returns the interference degree of `u`.
    #[must_use]
    pub fn degree(&self, u: u32) -> usize {
        self.adj.get(&u).map_or(0, BTreeSet::len)
    }

    /// Returns the total number of SSA value nodes in the graph.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the total number of undirected interference edges in the graph.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        let directed: usize = self.adj.values().map(BTreeSet::len).sum();
        directed / 2
    }
}

/// Complete register-allocation plan produced by the George & Appel IRC allocator.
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
    /// Number of move-affinity edges coalesced via Briggs/George criteria.
    pub moves_coalesced: usize,
    /// Number of move-affinity edges constrained by interference.
    pub moves_constrained: usize,
    /// Number of move-affinity edges frozen during IRC.
    pub moves_frozen: usize,
    /// Number of high-degree nodes pushed as potential spills before Select coloring.
    pub potential_spills: usize,
    /// Number of nodes actually assigned to spill slots during Select coloring.
    pub actual_spills: usize,
}

impl IrcAllocPlan {
    /// Returns the integer percentage (`0..=100`) of values assigned to hardware registers.
    ///
    /// Returns `100` when `total_values == 0`.
    #[must_use]
    pub fn register_hit_rate_pct(&self) -> u32 {
        if self.total_values == 0 {
            return 100;
        }
        let scaled = self.register_assigned.saturating_mul(100) / self.total_values;
        u32::try_from(scaled).unwrap_or(100)
    }
}

/// Builds the exact SSA interference graph and move-affinity edges for `arena`
/// from [`compute_liveness_and_last_uses`].
#[must_use]
pub fn build_interference_graph(arena: &UpqFunctionArena) -> InterferenceGraph {
    let mut graph = InterferenceGraph::default();
    let num_nodes = arena.nodes.len();
    if num_nodes == 0 {
        return graph;
    }

    let mut is_value = vec![false; num_nodes];
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        if let Some(op) = node.opcode()
            && defines_value(op)
            && let Ok(raw_id) = u32::try_from(idx)
        {
            is_value[idx] = true;
            graph.add_node(raw_id);
        }
    }

    // Collect static use counts and move-affinity edges across all live instructions.
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };
        let Ok(node_id) = u32::try_from(idx) else {
            continue;
        };

        if op == OpCode::Phi {
            visit_phi_operands(arena, node, |src| {
                if (src as usize) < num_nodes && is_value[src as usize] {
                    let count = graph.use_counts.entry(src).or_insert(0);
                    *count = count.saturating_add(1);
                    if is_value[idx] && src != node_id {
                        graph.add_move_edge(node_id, src);
                    }
                }
            });
            continue;
        }

        visit_non_phi_operands(arena, node, |src| {
            if (src as usize) < num_nodes && is_value[src as usize] {
                let count = graph.use_counts.entry(src).or_insert(0);
                *count = count.saturating_add(1);
            }
        });

        if is_value[idx] {
            match op {
                OpCode::Select | OpCode::CtSelect => {
                    for src in [node.b, node.c] {
                        if src != NodeId::NONE.raw()
                            && (src as usize) < num_nodes
                            && is_value[src as usize]
                            && src != node_id
                        {
                            graph.add_move_edge(node_id, src);
                        }
                    }
                }
                OpCode::SExt
                | OpCode::ZExt
                | OpCode::Trunc
                | OpCode::BitCast
                | OpCode::IntToFloat
                | OpCode::FloatToInt => {
                    let src = node.a;
                    if src != NodeId::NONE.raw()
                        && (src as usize) < num_nodes
                        && is_value[src as usize]
                        && src != node_id
                    {
                        graph.add_move_edge(node_id, src);
                    }
                }
                _ => {}
            }
        }
    }

    let liveness = compute_liveness_and_last_uses(arena);

    // Add pairwise interference across overlapping block live-in and live-out sets.
    for live_set in liveness.live_in.iter().chain(liveness.live_out.iter()) {
        add_clique_for_live_set(&mut graph, live_set, &is_value);
    }

    if arena.block_spans.is_empty() {
        // Fallback for flat arenas without block spans: backward scan over 0..num_nodes.
        let empty_live = BTreeSet::new();
        scan_block_interference(&mut graph, arena, 0, num_nodes, &empty_live, &is_value);
        return graph;
    }

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        if end > num_nodes {
            continue;
        }
        let live_out = liveness
            .live_out
            .get(b_idx)
            .cloned()
            .unwrap_or_default();
        scan_block_interference(&mut graph, arena, start, end, &live_out, &is_value);
    }

    graph
}

/// Runs the George & Appel Iterated Register Coalescing (IRC) graph-coloring
/// allocator over `arena` targeting `k_regs` physical registers from
/// [`ALLOCATABLE_REGS`].
#[must_use]
pub fn allocate_registers_irc(arena: &UpqFunctionArena, k_regs: usize) -> IrcAllocPlan {
    let graph = build_interference_graph(arena);
    let effective_k = k_regs.min(ALLOCATABLE_REGS.len());
    let mut state = IrcState::new(&graph, effective_k);
    state.run();
    state.build_plan(arena.nodes.len(), effective_k)
}

/// Independently verifies that `plan` is a sound coloring of `graph`:
/// every value node in `graph` has an assigned location, every hardware register
/// lies within `ALLOCATABLE_REGS[..k]`, and no two interfering nodes share the
/// same [`Location::Reg`].
#[must_use]
pub fn verify_irc_coloring(graph: &InterferenceGraph, plan: &IrcAllocPlan) -> bool {
    let effective_k = plan.k_regs.min(ALLOCATABLE_REGS.len());
    let allowed_regs = &ALLOCATABLE_REGS[..effective_k];

    for &u in &graph.nodes {
        let Some(Some(loc_u)) = plan.locations.get(u as usize) else {
            return false;
        };
        if let Location::Reg(reg_u) = *loc_u
            && !allowed_regs.contains(&reg_u)
        {
            return false;
        }
    }

    for (&u, nbrs) in &graph.adj {
        let Some(Some(Location::Reg(reg_u))) = plan.locations.get(u as usize) else {
            continue;
        };
        for &v in nbrs {
            if u == v {
                continue;
            }
            if let Some(Some(Location::Reg(reg_v))) = plan.locations.get(v as usize)
                && reg_u == reg_v
            {
                return false;
            }
        }
    }

    true
}

// ============================================================================
// IRC Worklist Engine State Machine
// ============================================================================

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
        let mut adj_list = BTreeMap::new();
        let mut degree = BTreeMap::new();
        let mut use_counts = BTreeMap::new();
        let mut move_list: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();

        for &n in &graph.nodes {
            let nbrs = graph.adj.get(&n).cloned().unwrap_or_default();
            degree.insert(n, nbrs.len());
            adj_list.insert(n, nbrs);
            use_counts.insert(n, graph.use_counts.get(&n).copied().unwrap_or(0));
            move_list.insert(n, BTreeSet::new());
        }

        let mut moves = Vec::new();
        let mut worklist_moves = BTreeSet::new();
        let mut constrained_moves = BTreeSet::new();

        for &(u, v) in &graph.move_edges {
            if !graph.nodes.contains(&u) || !graph.nodes.contains(&v) || u == v {
                continue;
            }
            let m_idx = moves.len();
            moves.push((u, v));
            if graph.interferes(u, v) {
                constrained_moves.insert(m_idx);
            } else {
                move_list.entry(u).or_default().insert(m_idx);
                move_list.entry(v).or_default().insert(m_idx);
                worklist_moves.insert(m_idx);
            }
        }

        let mut state = Self {
            k,
            all_nodes: graph.nodes.clone(),
            adj_list,
            degree,
            use_counts,
            simplify_worklist: BTreeSet::new(),
            freeze_worklist: BTreeSet::new(),
            spill_worklist: BTreeSet::new(),
            coalesced_nodes: BTreeSet::new(),
            select_stack: Vec::with_capacity(graph.nodes.len()),
            in_select_stack: BTreeSet::new(),
            alias: BTreeMap::new(),
            moves,
            move_list,
            worklist_moves,
            active_moves: BTreeSet::new(),
            coalesced_moves: BTreeSet::new(),
            constrained_moves,
            frozen_moves: BTreeSet::new(),
            potential_spills: 0,
        };

        state.make_worklist();
        state
    }

    fn make_worklist(&mut self) {
        let nodes: Vec<u32> = self.all_nodes.iter().copied().collect();
        for n in nodes {
            let deg = self.degree.get(&n).copied().unwrap_or(0);
            if deg >= self.k {
                self.spill_worklist.insert(n);
            } else if self.move_related(n) {
                self.freeze_worklist.insert(n);
            } else {
                self.simplify_worklist.insert(n);
            }
        }
    }

    fn run(&mut self) {
        while !self.simplify_worklist.is_empty()
            || !self.worklist_moves.is_empty()
            || !self.freeze_worklist.is_empty()
            || !self.spill_worklist.is_empty()
        {
            if !self.simplify_worklist.is_empty() {
                self.simplify();
            } else if !self.worklist_moves.is_empty() {
                self.coalesce();
            } else if !self.freeze_worklist.is_empty() {
                self.freeze();
            } else if !self.spill_worklist.is_empty() {
                self.select_spill();
            }
        }
    }

    fn adjacent(&self, n: u32) -> Vec<u32> {
        let Some(nbrs) = self.adj_list.get(&n) else {
            return Vec::new();
        };
        nbrs.iter()
            .copied()
            .filter(|t| !self.in_select_stack.contains(t) && !self.coalesced_nodes.contains(t))
            .collect()
    }

    fn node_moves(&self, n: u32) -> Vec<usize> {
        let Some(ms) = self.move_list.get(&n) else {
            return Vec::new();
        };
        ms.iter()
            .copied()
            .filter(|m| self.active_moves.contains(m) || self.worklist_moves.contains(m))
            .collect()
    }

    fn move_related(&self, n: u32) -> bool {
        let Some(ms) = self.move_list.get(&n) else {
            return false;
        };
        ms.iter()
            .any(|m| self.active_moves.contains(m) || self.worklist_moves.contains(m))
    }

    fn get_alias(&self, mut n: u32) -> u32 {
        while self.coalesced_nodes.contains(&n) {
            if let Some(&parent) = self.alias.get(&n) {
                if parent == n {
                    break;
                }
                n = parent;
            } else {
                break;
            }
        }
        n
    }

    fn add_edge(&mut self, u: u32, v: u32) {
        if u == v {
            return;
        }
        let inserted = self.adj_list.entry(u).or_default().insert(v);
        if inserted {
            self.adj_list.entry(v).or_default().insert(u);
            *self.degree.entry(u).or_insert(0) += 1;
            *self.degree.entry(v).or_insert(0) += 1;
        }
    }

    fn enable_moves(&mut self, nodes: &[u32]) {
        for &n in nodes {
            for m in self.node_moves(n) {
                if self.active_moves.remove(&m) {
                    self.worklist_moves.insert(m);
                }
            }
        }
    }

    fn decrement_degree(&mut self, m: u32) {
        let d = self.degree.get(&m).copied().unwrap_or(0);
        self.degree.insert(m, d.saturating_sub(1));
        if d == self.k {
            let mut to_enable = self.adjacent(m);
            to_enable.push(m);
            self.enable_moves(&to_enable);
            self.spill_worklist.remove(&m);
            if self.move_related(m) {
                self.freeze_worklist.insert(m);
            } else {
                self.simplify_worklist.insert(m);
            }
        }
    }

    fn simplify(&mut self) {
        let Some(n) = self.simplify_worklist.pop_first() else {
            return;
        };
        self.select_stack.push(n);
        self.in_select_stack.insert(n);
        let nbrs = self.adjacent(n);
        for m in nbrs {
            self.decrement_degree(m);
        }
    }

    fn add_worklist(&mut self, u: u32) {
        let deg = self.degree.get(&u).copied().unwrap_or(0);
        if !self.move_related(u) && deg < self.k {
            self.freeze_worklist.remove(&u);
            self.simplify_worklist.insert(u);
        }
    }

    /// Briggs conservative coalescing criterion: the number of distinct active
    /// neighbors in `adjacent(u) U adjacent(v)` with `degree >= K` is strictly `< K`.
    fn briggs_ok(&self, u: u32, v: u32) -> bool {
        let mut combined = BTreeSet::new();
        for t in self.adjacent(u) {
            combined.insert(t);
        }
        for t in self.adjacent(v) {
            combined.insert(t);
        }
        let mut high_deg_count = 0usize;
        for t in combined {
            if self.degree.get(&t).copied().unwrap_or(0) >= self.k {
                high_deg_count += 1;
            }
        }
        high_deg_count < self.k
    }

    /// George conservative coalescing criterion: every active neighbor `t` of `v`
    /// either already interferes with `u` or has insignificant degree (`deg(t) < K`).
    fn george_ok(&self, u: u32, v: u32) -> bool {
        let u_nbrs = self.adj_list.get(&u);
        for t in self.adjacent(v) {
            let deg_t = self.degree.get(&t).copied().unwrap_or(0);
            let already_interferes = u_nbrs.is_some_and(|nbrs| nbrs.contains(&t));
            if deg_t >= self.k && !already_interferes {
                return false;
            }
        }
        true
    }

    fn coalesce(&mut self) {
        let Some(m) = self.worklist_moves.pop_first() else {
            return;
        };
        let (raw_x, raw_y) = self.moves[m];
        let x = self.get_alias(raw_x);
        let y = self.get_alias(raw_y);
        let (u, v) = if x <= y { (x, y) } else { (y, x) };

        if u == v {
            self.coalesced_moves.insert(m);
            self.add_worklist(u);
        } else if self
            .adj_list
            .get(&u)
            .is_some_and(|nbrs| nbrs.contains(&v))
        {
            self.constrained_moves.insert(m);
            self.add_worklist(u);
            self.add_worklist(v);
        } else if self.k > 0
            && (self.briggs_ok(u, v) || self.george_ok(u, v) || self.george_ok(v, u))
        {
            self.coalesced_moves.insert(m);
            self.combine(u, v);
            self.add_worklist(u);
        } else {
            self.active_moves.insert(m);
        }
    }

    fn combine(&mut self, u: u32, v: u32) {
        if !self.freeze_worklist.remove(&v) {
            self.spill_worklist.remove(&v);
        }
        self.coalesced_nodes.insert(v);
        self.alias.insert(v, u);

        let v_uses = self.use_counts.get(&v).copied().unwrap_or(0);
        let u_uses = self.use_counts.get(&u).copied().unwrap_or(0);
        self.use_counts.insert(u, u_uses.saturating_add(v_uses));

        let v_moves: Vec<usize> = self
            .move_list
            .get(&v)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();
        self.move_list.entry(u).or_default().extend(v_moves);
        self.enable_moves(&[v]);

        let v_adj = self.adjacent(v);
        for t in v_adj {
            self.add_edge(t, u);
            self.decrement_degree(t);
        }

        let deg_u = self.degree.get(&u).copied().unwrap_or(0);
        if deg_u >= self.k && self.freeze_worklist.remove(&u) {
            self.spill_worklist.insert(u);
        }
    }

    fn freeze(&mut self) {
        let Some(u) = self.freeze_worklist.pop_first() else {
            return;
        };
        self.simplify_worklist.insert(u);
        self.freeze_moves(u);
    }

    fn freeze_moves(&mut self, u: u32) {
        let u_alias = self.get_alias(u);
        for m in self.node_moves(u) {
            let (raw_x, raw_y) = self.moves[m];
            let x = self.get_alias(raw_x);
            let y = self.get_alias(raw_y);
            let v = if y == u_alias { x } else { y };

            self.active_moves.remove(&m);
            self.worklist_moves.remove(&m);
            self.frozen_moves.insert(m);

            let deg_v = self.degree.get(&v).copied().unwrap_or(0);
            if !self.move_related(v) && deg_v < self.k && self.freeze_worklist.remove(&v) {
                self.simplify_worklist.insert(v);
            }
        }
    }

    fn select_spill(&mut self) {
        // Choose high-degree node minimizing `use_count / degree` via exact
        // integer cross-multiplication, breaking ties by lowest node ID.
        let mut best: Option<(u32, u128, u128)> = None;
        for &n in &self.spill_worklist {
            let uses = u128::from(self.use_counts.get(&n).copied().unwrap_or(0));
            let deg = u128::try_from(self.degree.get(&n).copied().unwrap_or(0).max(1))
                .unwrap_or(1);
            let replace = match best {
                None => true,
                Some((best_n, best_uses, best_deg)) => {
                    let lhs = uses.saturating_mul(best_deg);
                    let rhs = best_uses.saturating_mul(deg);
                    lhs < rhs || (lhs == rhs && n < best_n)
                }
            };
            if replace {
                best = Some((n, uses, deg));
            }
        }

        let Some((victim, _, _)) = best else {
            return;
        };
        self.spill_worklist.remove(&victim);
        self.simplify_worklist.insert(victim);
        self.freeze_moves(victim);
        self.potential_spills += 1;
    }

    fn build_plan(mut self, arena_node_count: usize, k_regs: usize) -> IrcAllocPlan {
        let mut locations: Vec<Option<Location>> = vec![None; arena_node_count];
        let mut colors: BTreeMap<u32, Location> = BTreeMap::new();
        let mut next_spill_slot: u32 = 0;
        let mut actual_spills: usize = 0;
        let palette = &ALLOCATABLE_REGS[..self.k];

        while let Some(n) = self.select_stack.pop() {
            let mut used_regs = [false; ALLOCATABLE_REGS.len()];
            if let Some(nbrs) = self.adj_list.get(&n) {
                for &w in nbrs {
                    let rep = self.get_alias(w);
                    if let Some(Location::Reg(r)) = colors.get(&rep)
                        && let Some(pos) = palette.iter().position(|&cand| cand == *r)
                    {
                        used_regs[pos] = true;
                    }
                }
            }

            if let Some(pos) = used_regs[..self.k].iter().position(|&used| !used) {
                colors.insert(n, Location::Reg(palette[pos]));
            } else {
                colors.insert(n, Location::SpillSlot(next_spill_slot));
                next_spill_slot = next_spill_slot.saturating_add(1);
                actual_spills += 1;
            }
        }

        // Propagate representative color (or spill slot) to all coalesced nodes.
        for &n in &self.coalesced_nodes {
            let rep = self.get_alias(n);
            if let Some(&loc) = colors.get(&rep) {
                colors.insert(n, loc);
            }
        }

        for (&n, &loc) in &colors {
            if let Some(slot) = locations.get_mut(n as usize) {
                *slot = Some(loc);
            }
        }

        let register_assigned = locations
            .iter()
            .filter(|loc| matches!(loc, Some(Location::Reg(_))))
            .count();

        let mut used_callee_saved = Vec::with_capacity(CALLEE_SAVED_REGS.len());
        for &reg in &CALLEE_SAVED_REGS {
            if locations.contains(&Some(Location::Reg(reg))) {
                used_callee_saved.push(reg);
            }
        }

        IrcAllocPlan {
            locations,
            k_regs,
            spill_slots: next_spill_slot,
            used_callee_saved,
            register_assigned,
            total_values: self.all_nodes.len(),
            moves_coalesced: self.coalesced_moves.len(),
            moves_constrained: self.constrained_moves.len(),
            moves_frozen: self.frozen_moves.len(),
            potential_spills: self.potential_spills,
            actual_spills,
        }
    }
}

// ============================================================================
// Block Interference Scanning & Operand Extraction Helpers
// ============================================================================

fn add_clique_for_live_set(
    graph: &mut InterferenceGraph,
    live_set: &BTreeSet<u32>,
    is_value: &[bool],
) {
    let vals: Vec<u32> = live_set
        .iter()
        .copied()
        .filter(|&v| (v as usize) < is_value.len() && is_value[v as usize])
        .collect();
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

    let mut phi_defs: Vec<u32> = Vec::new();

    for idx in (start..end).rev() {
        let node = &arena.nodes[idx];
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };
        let Ok(node_id) = u32::try_from(idx) else {
            continue;
        };

        if op == OpCode::Phi {
            if is_value[idx] {
                phi_defs.push(node_id);
            }
            continue;
        }

        if is_value[idx] {
            for &live_val in &live_now {
                if live_val != node_id {
                    graph.add_interference(node_id, live_val);
                }
            }
            live_now.remove(&node_id);
        }

        visit_non_phi_operands(arena, node, |src| {
            if (src as usize) < is_value.len() && is_value[src as usize] {
                live_now.insert(src);
            }
        });
    }

    // All Phi definitions at a block entry are defined simultaneously and
    // interfere with each other as well as every value live immediately after them.
    for (i, &p) in phi_defs.iter().enumerate() {
        for &live_val in &live_now {
            if live_val != p {
                graph.add_interference(p, live_val);
            }
        }
        for &other in &phi_defs[(i + 1)..] {
            graph.add_interference(p, other);
        }
    }
}

/// Returns `true` if `op` produces a runtime SSA value requiring a register or spill slot.
const fn defines_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::Store
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::MemCopy
            | OpCode::Fence
            | OpCode::SliceSet
            | OpCode::EffAbort
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::EpochBarrier
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::VecStore
    )
}

/// Visits every incoming SSA value operand of an `OpCode::Phi` node.
fn visit_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let num_nodes = arena.nodes.len();
    let enc = node.meta_decoded().operand_enc();
    if enc == OperandEnc::ExtSlice {
        if let Some(slice) = arena.ext_slice(node.a, node.b) {
            let (chunks, _) = slice.as_chunks::<2>();
            for chunk in chunks {
                let val_raw = chunk[1];
                if val_raw != NodeId::NONE.raw() && (val_raw as usize) < num_nodes {
                    visit(val_raw);
                }
            }
        }
    } else {
        for raw in [node.a, node.b, node.c] {
            if raw != NodeId::NONE.raw() && (raw as usize) < num_nodes {
                visit(raw);
            }
        }
    }
}

/// Visits every SSA value operand referenced by a non-`Phi` node.
fn visit_non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    let num_nodes = arena.nodes.len();
    let mut emit = |raw: u32| {
        if raw != NodeId::NONE.raw() && (raw as usize) < num_nodes {
            visit(raw);
        }
    };

    match op {
        OpCode::Nop
        | OpCode::Param
        | OpCode::Phi
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Fence
        | OpCode::EvidenceGet
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::CostTick
        | OpCode::PotentialShift => {}

        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Alloc
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::EffResume
        | OpCode::EffAbort
        | OpCode::ClosureEnv
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => {
            emit(node.a);
        }

        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::Store
        | OpCode::IndexAddr
        | OpCode::SliceNew
        | OpCode::SliceGet
        | OpCode::EvidencePush
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            emit(node.a);
            emit(node.b);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            emit(node.a);
            emit(node.b);
            emit(node.c);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::CallIndirect => {
            emit(node.a);
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.a);
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockId, MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn pure_inline_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn terminator_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        )
    }

    fn const_i64(val: u64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val,
            0,
        )
    }

    fn binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            pure_inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            0,
        )
    }

    fn unop(op: OpCode, src: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            pure_inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            src.raw(),
            0,
            0,
        )
    }

    fn select_node(cond: NodeId, t_val: NodeId, f_val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Select,
            pure_inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            cond.raw(),
            t_val.raw(),
            f_val.raw(),
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            terminator_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn jump_node(target: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Jump,
            terminator_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
        )
    }

    fn branch_node(cond: NodeId, t_blk: BlockId, f_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            terminator_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            t_blk.raw(),
            f_blk.raw(),
        )
    }

    #[test]
    fn empty_arena_returns_empty_verified_plan() {
        let arena = UpqFunctionArena::new(1, 1);
        let graph = build_interference_graph(&arena);
        assert_eq!(graph.node_count(), 0);
        assert_eq!(graph.edge_count(), 0);

        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(plan.locations.is_empty());
        assert_eq!(plan.total_values, 0);
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(plan.moves_coalesced, 0);
        assert_eq!(plan.register_hit_rate_pct(), 100);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn interference_free_k_coloring_on_low_pressure_function() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let p0 = cfg.emit(
            UpqNode::new(
                OpCode::Param,
                pure_inline_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c1 = cfg.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c2 = cfg.emit(const_i64(32), TY_I64, DebugSpan::DUMMY);
        let sum = cfg.emit(binop(OpCode::IAdd, p0, c1), TY_I64, DebugSpan::DUMMY);
        let prod = cfg.emit(binop(OpCode::IMul, sum, c2), TY_I64, DebugSpan::DUMMY);
        let ret = cfg.emit(ret_node(prod), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(10, 1);
        let graph = build_interference_graph(&arena);
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());

        assert_eq!(plan.total_values, 5);
        assert_eq!(plan.register_assigned, 5);
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(plan.actual_spills, 0);
        assert_eq!(plan.register_hit_rate_pct(), 100);
        assert_eq!(plan.locations[ret.index()], None);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn briggs_george_coalesces_phi_and_cast_moves() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        let b1 = cfg.new_block();
        let b2 = cfg.new_block();
        let b3 = cfg.new_block();

        cfg.add_edge(b0, b1);
        cfg.add_edge(b0, b2);
        cfg.add_edge(b1, b3);
        cfg.add_edge(b2, b3);

        cfg.switch_to_block(b0);
        let cond = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        cfg.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        cfg.switch_to_block(b1);
        let v_left = cfg.emit(const_i64(100), TY_I64, DebugSpan::DUMMY);
        cfg.emit(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);

        cfg.switch_to_block(b2);
        let v_right = cfg.emit(const_i64(200), TY_I64, DebugSpan::DUMMY);
        cfg.emit(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);

        cfg.switch_to_block(b3);
        let (phi_off, phi_len) =
            cfg.push_ext_operands(&[b1.raw(), v_left.raw(), b2.raw(), v_right.raw()]);
        let phi = cfg.emit(
            UpqNode::new(
                OpCode::Phi,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::ExtSlice,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                phi_off,
                phi_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let widened = cfg.emit(unop(OpCode::SExt, phi), TY_I64, DebugSpan::DUMMY);
        cfg.emit(ret_node(widened), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(11, 1);
        let graph = build_interference_graph(&arena);
        assert!(
            graph.move_edges.len() >= 3,
            "expected Phi + SExt move-affinity edges, got {}",
            graph.move_edges.len()
        );

        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(
            plan.moves_coalesced > 0,
            "expected Briggs/George coalescing on Phi/SExt moves"
        );
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(
            plan.locations[v_left.index()],
            plan.locations[phi.index()],
            "non-interfering Phi incoming value should coalesce with Phi"
        );
        assert_eq!(
            plan.locations[phi.index()],
            plan.locations[widened.index()],
            "non-interfering SExt source should coalesce with SExt result"
        );
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn select_and_bitcast_moves_coalesce_without_conflicts() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let cond = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let a = cfg.emit(const_i64(7), TY_I64, DebugSpan::DUMMY);
        let b = cfg.emit(const_i64(9), TY_I64, DebugSpan::DUMMY);
        let sel = cfg.emit(select_node(cond, a, b), TY_I64, DebugSpan::DUMMY);
        let cast = cfg.emit(unop(OpCode::BitCast, sel), TY_I64, DebugSpan::DUMMY);
        cfg.emit(ret_node(cast), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(12, 1);
        let graph = build_interference_graph(&arena);
        let plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());

        assert!(plan.moves_coalesced > 0);
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(plan.locations[sel.index()], plan.locations[cast.index()]);
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn high_pressure_k12_clique_spills_deterministically_on_k9() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        // Define 12 constants all simultaneously live until summed together:
        // forms a K_12 interference clique requiring at least 3 spills on K=9.
        let mut vals = Vec::with_capacity(12);
        for i in 0u64..12 {
            vals.push(cfg.emit(const_i64(i + 1), TY_I64, DebugSpan::DUMMY));
        }

        let mut acc = vals[0];
        for &v in vals.iter().skip(1) {
            acc = cfg.emit(binop(OpCode::IAdd, acc, v), TY_I64, DebugSpan::DUMMY);
        }
        cfg.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(13, 1);
        let graph = build_interference_graph(&arena);

        // Verify the 12 constants indeed form a K_12 clique in the interference graph.
        for (i, &u) in vals.iter().enumerate() {
            for &v in &vals[(i + 1)..] {
                assert!(
                    graph.interferes(u.raw(), v.raw()),
                    "expected clique edge between {} and {}",
                    u.raw(),
                    v.raw()
                );
            }
        }

        let plan = allocate_registers_irc(&arena, 9);
        let plan_repeat = allocate_registers_irc(&arena, 9);
        assert_eq!(plan, plan_repeat, "IRC allocation must be deterministic");

        assert!(
            plan.spill_slots >= 3,
            "expected at least 3 spills for K_12 on K=9, got {}",
            plan.spill_slots
        );
        assert!(plan.actual_spills >= 3);
        assert!(plan.potential_spills >= 3);
        assert_eq!(plan.register_assigned + plan.actual_spills, plan.total_values);
        assert_eq!(plan.used_callee_saved, CALLEE_SAVED_REGS.to_vec());
        assert!(verify_irc_coloring(&graph, &plan));
    }

    #[test]
    fn tight_budget_exercises_freeze_and_potential_spill_safely() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let mut vals = Vec::with_capacity(6);
        for i in 0u64..6 {
            vals.push(cfg.emit(const_i64(i + 10), TY_I64, DebugSpan::DUMMY));
        }
        let s0 = cfg.emit(select_node(vals[0], vals[1], vals[2]), TY_I64, DebugSpan::DUMMY);
        let s1 = cfg.emit(select_node(vals[3], vals[4], vals[5]), TY_I64, DebugSpan::DUMMY);
        let sum = cfg.emit(binop(OpCode::IAdd, s0, s1), TY_I64, DebugSpan::DUMMY);
        cfg.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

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

        let a = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let b = cfg.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
        let sum = cfg.emit(binop(OpCode::IAdd, a, b), TY_I64, DebugSpan::DUMMY);
        cfg.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(15, 1);
        let graph = build_interference_graph(&arena);
        let mut plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
        assert!(verify_irc_coloring(&graph, &plan));

        // Intentionally assign interfering nodes `a` and `b` to the same register.
        plan.locations[b.index()] = plan.locations[a.index()];
        assert!(
            !verify_irc_coloring(&graph, &plan),
            "verifier must detect register conflict on interfering pair"
        );
    }
}
