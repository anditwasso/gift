//! Tier-1 compiler liveness, basic-block layout, and cache-line record packing
//! passes for `GPQ-SSA` (`gift-ir`):
//! 1. Sparse backward liveness & last-use move downgrade ([`compute_liveness_and_last_uses`]).
//! 2. Pettis-Hansen basic block chain merging ([`plan_pettis_hansen_layout`]).
//! 3. Cache-line affinity & natural-alignment struct packer ([`pack_record_layout`]).
//!
//! Zero external dependencies, `#![forbid(unsafe_code)]`, strictly deterministic.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;

use crate::dom::{CfgView, DomTree, compute_loops};
use crate::unified_kernel::{UnionFind, node_operand_ids};
use crate::upq::{BlockId, NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Standard CPU L1 cache-line size in bytes.
pub const CACHE_LINE_BYTES: u32 = 64;
/// Spatial-prefetcher false-sharing isolation boundary in bytes (2 × 64B).
pub const FALSE_SHARING_ISOLATION_BYTES: u32 = 128;
/// Static edge weight assigned to cold `Trap`/`Unreachable`/`EffAbort` edges.
pub const WEIGHT_COLD_EDGE: u64 = 1;
/// Base static edge weight for a normal conditional branch edge.
pub const WEIGHT_NORMAL_BRANCH_EDGE: u64 = 20;
/// Base static edge weight for an unconditional single-successor edge.
pub const WEIGHT_UNCONDITIONAL_EDGE: u64 = 50;
/// Base static edge weight for a hot branch whose sibling target is a cold block.
pub const WEIGHT_LIKELY_BRANCH_EDGE: u64 = 80;
/// Base static edge weight for a natural loop back-edge.
pub const WEIGHT_LOOP_BACK_EDGE: u64 = 1_000;

// --- Shared CFG & Block Helpers ---

fn block_id(idx: usize) -> Option<BlockId> {
    u32::try_from(idx).ok().map(BlockId)
}

fn build_cfg_from_arena(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_count();
    let entry = if num_blocks > 0 {
        BlockId(0)
    } else {
        BlockId::NONE
    };
    let mut cfg = CfgView::new(num_blocks, entry);

    let mut add_targets = |src: BlockId, targets: &[u32]| {
        for &dst in targets {
            if (dst as usize) < num_blocks {
                cfg.add_edge(src, BlockId(dst));
            }
        }
    };

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Some(src) = block_id(b_idx) else {
            break;
        };
        if span.succ_len > 0 {
            if let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len) {
                add_targets(src, succs);
            }
        } else if let Some(term) = arena.block_nodes(src).and_then(<[UpqNode]>::last) {
            match term.opcode() {
                Some(OpCode::Jump) => add_targets(src, &[term.a]),
                Some(OpCode::Branch) => add_targets(src, &[term.b, term.c]),
                _ => {}
            }
        }
    }
    cfg
}

fn is_cold_block(arena: &UpqFunctionArena, block: BlockId) -> bool {
    arena.block_nodes(block).is_some_and(|nodes| {
        nodes
            .iter()
            .rev()
            .filter_map(|n| n.opcode())
            .find(|&op| op != OpCode::Nop)
            .is_some_and(|op| matches!(op, OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort))
    })
}

fn rpo_positions(dom: &DomTree, num_blocks: usize) -> Vec<usize> {
    let mut pos = vec![usize::MAX; num_blocks];
    for (rank, &blk) in dom.rpo().iter().enumerate() {
        if let Some(slot) = pos.get_mut(blk.index()) {
            *slot = rank;
        }
    }
    pos
}

fn valid_block_range(node_start: u32, node_len: u32, num_nodes: usize) -> Option<Range<usize>> {
    let start = node_start as usize;
    let end = start.checked_add(node_len as usize)?;
    (end <= num_nodes).then_some(start..end)
}

fn is_active_non_phi(node: &UpqNode) -> bool {
    node.opcode()
        .is_some_and(|op| op != OpCode::Nop && op != OpCode::Phi)
        && (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
}

fn collect_valid_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    self_id: u32,
    buf: &mut Vec<u32>,
) {
    node_operand_ids(arena, node, buf);
    let num_nodes = arena.nodes.len();
    buf.retain(|&raw| raw != self_id && (raw as usize) < num_nodes);
}

// --- Algorithm 1: Sparse Backward Liveness & Last-Use Move Downgrade ---

/// Result of sparse backward liveness analysis and last-use `.clone() -> move`
/// downgrade analysis over a [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct LivenessResult {
    /// Values live on entry to each basic block (indexed by `BlockId::index()`).
    pub live_in: Vec<BTreeSet<u32>>,
    /// Values live on exit from each basic block (indexed by `BlockId::index()`).
    pub live_out: Vec<BTreeSet<u32>>,
    /// Maps `value_node_id -> last_consuming_node_id` for values NOT live across any loop back-edge.
    pub last_use_nodes: BTreeMap<u32, u32>,
    /// All killing-use nodes per value across mutually exclusive CFG branches.
    pub branch_last_uses: BTreeMap<u32, BTreeSet<u32>>,
    /// Values live across at least one loop back-edge (ineligible for move downgrade).
    pub loop_carried_values: BTreeSet<u32>,
    /// Number of bounded worklist iterations executed.
    pub iterations: usize,
    /// `true` if the backward dataflow fixed point converged within the budget.
    pub converged: bool,
}

impl LivenessResult {
    /// Returns `true` if `val` can safely be moved at consuming instruction `user`.
    #[must_use]
    pub fn can_move_at(&self, val: u32, user: u32) -> bool {
        if self.loop_carried_values.contains(&val) {
            return false;
        }
        self.last_use_nodes.get(&val).copied() == Some(user)
            || self
                .branch_last_uses
                .get(&val)
                .is_some_and(|users| users.contains(&user))
    }
}

/// Computes exact per-block `live_in` / `live_out` sets via bounded worklist
/// fixed-point iteration and identifies last-use `.clone() -> move` downgrade
/// sites for values not live across loop back-edges.
#[must_use]
pub fn compute_liveness_and_last_uses(arena: &UpqFunctionArena) -> LivenessResult {
    let (num_blocks, num_nodes) = (arena.block_count(), arena.nodes.len());
    if num_blocks == 0 {
        return LivenessResult {
            converged: true,
            ..LivenessResult::default()
        };
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let loops = compute_loops(&cfg, &dom);

    let mut block_use = vec![BTreeSet::new(); num_blocks];
    let mut block_defs = vec![BTreeSet::new(); num_blocks];
    let mut phi_edge_uses: BTreeMap<(usize, usize), BTreeSet<u32>> = BTreeMap::new();
    let mut operand_buf = Vec::new();

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Some(range) = valid_block_range(span.node_start, span.node_len, num_nodes) else {
            continue;
        };
        let Some(b_id) = block_id(b_idx) else {
            continue;
        };
        let mut seen_defs = BTreeSet::new();

        // Pass 1: Phi definitions and predecessor-edge Phi uses.
        for pos in range.clone() {
            let node = &arena.nodes[pos];
            if node.opcode() != Some(OpCode::Phi)
                || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0
            {
                continue;
            }
            let Ok(node_id) = u32::try_from(pos) else {
                continue;
            };
            seen_defs.insert(node_id);
            block_defs[b_idx].insert(node_id);

            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &[pred_u32, val] in slice.as_chunks::<2>().0 {
                        let pred = pred_u32 as usize;
                        if pred < num_blocks
                            && val != NodeId::NONE.raw()
                            && (val as usize) < num_nodes
                        {
                            phi_edge_uses.entry((pred, b_idx)).or_default().insert(val);
                        }
                    }
                }
            } else {
                let preds = cfg.preds(b_id);
                for raw in [node.a, node.b, node.c] {
                    if raw == NodeId::NONE.raw() || (raw as usize) >= num_nodes {
                        continue;
                    }
                    if preds.is_empty() {
                        block_use[b_idx].insert(raw);
                    } else {
                        for &pred in preds {
                            phi_edge_uses
                                .entry((pred.index(), b_idx))
                                .or_default()
                                .insert(raw);
                        }
                    }
                }
            }
        }

        // Pass 2: non-Phi definitions and upward-exposed uses.
        for pos in range {
            let node = &arena.nodes[pos];
            if !is_active_non_phi(node) {
                continue;
            }
            let Ok(node_id) = u32::try_from(pos) else {
                continue;
            };
            collect_valid_operands(arena, node, node_id, &mut operand_buf);
            block_use[b_idx].extend(
                operand_buf
                    .iter()
                    .copied()
                    .filter(|v| !seen_defs.contains(v)),
            );
            seen_defs.insert(node_id);
            block_defs[b_idx].insert(node_id);
        }
    }

    // Bounded backward worklist fixed-point iteration seeded in postorder.
    let mut live_in = vec![BTreeSet::new(); num_blocks];
    let mut live_out = vec![BTreeSet::new(); num_blocks];
    let mut worklist = VecDeque::with_capacity(num_blocks);
    let mut in_worklist = vec![false; num_blocks];
    let enqueue = |idx: usize, wl: &mut VecDeque<usize>, in_wl: &mut [bool]| {
        if let Some(flag) = in_wl.get_mut(idx)
            && !*flag
        {
            *flag = true;
            wl.push_back(idx);
        }
    };
    for &blk in dom.rpo().iter().rev() {
        enqueue(blk.index(), &mut worklist, &mut in_worklist);
    }
    for idx in (0..num_blocks).rev() {
        enqueue(idx, &mut worklist, &mut in_worklist);
    }

    let max_iterations = num_blocks
        .saturating_mul(num_nodes.saturating_add(2))
        .max(64);
    let mut iterations = 0usize;

    while let Some(b_idx) = worklist.pop_front() {
        if iterations >= max_iterations {
            break;
        }
        iterations += 1;
        in_worklist[b_idx] = false;
        let Some(b_id) = block_id(b_idx) else {
            continue;
        };

        let mut new_out = BTreeSet::new();
        for &succ in cfg.succs(b_id) {
            let s_idx = succ.index();
            if s_idx < num_blocks {
                new_out.extend(live_in[s_idx].iter().copied());
                if let Some(phi_vals) = phi_edge_uses.get(&(b_idx, s_idx)) {
                    new_out.extend(phi_vals.iter().copied());
                }
            }
        }
        let mut new_in = block_use[b_idx].clone();
        new_in.extend(new_out.difference(&block_defs[b_idx]).copied());

        if new_out != live_out[b_idx] || new_in != live_in[b_idx] {
            live_out[b_idx] = new_out;
            live_in[b_idx] = new_in;
            for &pred in cfg.preds(b_id) {
                enqueue(pred.index(), &mut worklist, &mut in_worklist);
            }
        }
    }
    let converged = worklist.is_empty();

    // Values live across natural loop back-edges or cyclic SCC retreating edges.
    let rpo_pos = rpo_positions(&dom, num_blocks);
    let mut cyclic_scc = vec![false; num_blocks];
    for blk in loops
        .sccs
        .iter()
        .filter(|s| s.is_cyclic)
        .flat_map(|s| &s.blocks)
    {
        if let Some(slot) = cyclic_scc.get_mut(blk.index()) {
            *slot = true;
        }
    }

    let mut loop_carried_values = BTreeSet::new();
    for (u_idx, out_set) in live_out.iter().enumerate() {
        let Some(u_blk) = block_id(u_idx) else {
            continue;
        };
        for &h_blk in cfg.succs(u_blk) {
            let h_idx = h_blk.index();
            if h_idx < num_blocks
                && (dom.dominates(h_blk, u_blk)
                    || (cyclic_scc[u_idx] && cyclic_scc[h_idx] && rpo_pos[h_idx] <= rpo_pos[u_idx]))
            {
                loop_carried_values.extend(out_set.intersection(&live_in[h_idx]).copied());
            }
        }
    }

    // Backward intra-block scan for exact last-use consuming nodes.
    let mut last_use_nodes: BTreeMap<u32, u32> = BTreeMap::new();
    let mut branch_last_uses: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Some(range) = valid_block_range(span.node_start, span.node_len, num_nodes) else {
            continue;
        };
        let mut live_after = live_out[b_idx].clone();
        for pos in range.rev() {
            let node = &arena.nodes[pos];
            if !is_active_non_phi(node) {
                continue;
            }
            let Ok(user_id) = u32::try_from(pos) else {
                continue;
            };
            collect_valid_operands(arena, node, user_id, &mut operand_buf);
            for &val in &operand_buf {
                if !live_after.contains(&val) && !loop_carried_values.contains(&val) {
                    branch_last_uses.entry(val).or_default().insert(user_id);
                    last_use_nodes
                        .entry(val)
                        .and_modify(|cur| *cur = (*cur).max(user_id))
                        .or_insert(user_id);
                }
            }
            live_after.extend(operand_buf.iter().copied());
            live_after.remove(&user_id);
        }
    }

    LivenessResult {
        live_in,
        live_out,
        last_use_nodes,
        branch_last_uses,
        loop_carried_values,
        iterations,
        converged,
    }
}

// --- Algorithm 2: Pettis-Hansen Basic Block Chain Merging ---

/// Deterministic basic-block linear layout plan produced by Pettis-Hansen
/// chain merging ([`plan_pettis_hansen_layout`]).
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct BlockLayoutPlan {
    /// Final linear emission order of basic block IDs (hot chains first, cold blocks at tail).
    pub ordered_blocks: Vec<u32>,
    /// Cold basic block IDs (`Trap`/`Unreachable`/`EffAbort`) sunk to the tail.
    pub cold_blocks: Vec<u32>,
    /// Number of CFG edges `u -> v` realized as sequential fall-throughs.
    pub fallthrough_edges: usize,
}

fn emit_chains(
    heads: &[usize],
    next_in_chain: &[Option<usize>],
    max_steps: usize,
    ordered: &mut Vec<u32>,
    mut cold: Option<&mut Vec<u32>>,
) {
    for &head in heads {
        let mut cur = Some(head);
        let mut steps = 0usize;
        while let Some(b_idx) = cur
            && steps < max_steps
        {
            steps += 1;
            if let Ok(raw) = u32::try_from(b_idx) {
                ordered.push(raw);
                if let Some(cold_out) = cold.as_mut() {
                    cold_out.push(raw);
                }
            }
            cur = next_in_chain[b_idx];
        }
    }
}

/// Computes a deterministic basic-block emission order via Pettis-Hansen chain
/// merging with static loop/branch/cold-block edge weights.
#[must_use]
pub fn plan_pettis_hansen_layout(arena: &UpqFunctionArena) -> BlockLayoutPlan {
    let num_blocks = arena.block_count();
    if num_blocks == 0 {
        return BlockLayoutPlan::default();
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let loops = compute_loops(&cfg, &dom);
    let cold_flags: Vec<bool> = (0..num_blocks)
        .map(|idx| block_id(idx).is_some_and(|blk| is_cold_block(arena, blk)))
        .collect();

    let mut weighted_edges: Vec<(u64, u32, u32)> = Vec::new();
    for (src_idx, &src_cold) in cold_flags.iter().enumerate() {
        let Some(src_blk) = block_id(src_idx) else {
            continue;
        };
        let succs = cfg.succs(src_blk);
        let has_cold_sibling = succs
            .iter()
            .any(|&s| cold_flags.get(s.index()).copied().unwrap_or(false));
        let src_depth = u64::from(loops.loop_depth(src_blk).min(8));

        for &dst_blk in succs {
            let dst_idx = dst_blk.index();
            if dst_idx >= num_blocks || dst_idx == src_idx {
                continue;
            }
            let weight = if src_cold || cold_flags[dst_idx] {
                WEIGHT_COLD_EDGE
            } else if dom.dominates(dst_blk, src_blk) {
                WEIGHT_LOOP_BACK_EDGE.saturating_mul(src_depth.max(1))
            } else if succs.len() == 1 {
                WEIGHT_UNCONDITIONAL_EDGE.saturating_mul(src_depth.saturating_add(1))
            } else if has_cold_sibling {
                WEIGHT_LIKELY_BRANCH_EDGE.saturating_mul(src_depth.saturating_add(1))
            } else {
                WEIGHT_NORMAL_BRANCH_EDGE.saturating_mul(src_depth.saturating_add(1))
            };
            weighted_edges.push((weight, src_blk.raw(), dst_blk.raw()));
        }
    }

    weighted_edges.sort_by_key(|&edge| Reverse(edge));

    // Pettis-Hansen chain merging backed by `unified_kernel::UnionFind`.
    let mut uf = UnionFind::new(num_blocks);
    let mut chain_head: Vec<usize> = (0..num_blocks).collect();
    let mut chain_tail: Vec<usize> = (0..num_blocks).collect();
    let mut next_in_chain: Vec<Option<usize>> = vec![None; num_blocks];

    for &(_weight, src_raw, dst_raw) in &weighted_edges {
        let (src_idx, dst_idx) = (src_raw as usize, dst_raw as usize);
        if dst_idx == 0 || cold_flags[src_idx] != cold_flags[dst_idx] {
            continue;
        }
        let (r_src, r_dst) = (uf.find(src_raw) as usize, uf.find(dst_raw) as usize);
        if r_src != r_dst && chain_tail[r_src] == src_idx && chain_head[r_dst] == dst_idx {
            let (merged_head, merged_tail) = (chain_head[r_src], chain_tail[r_dst]);
            next_in_chain[src_idx] = Some(dst_idx);
            let root = uf.union(src_raw, dst_raw) as usize;
            chain_head[root] = merged_head;
            chain_tail[root] = merged_tail;
        }
    }

    let rpo_rank = rpo_positions(&dom, num_blocks);
    let mut seen_roots = vec![false; num_blocks];
    let (mut hot_heads, mut cold_heads) = (Vec::new(), Vec::new());

    for idx in 0..num_blocks {
        let Ok(raw) = u32::try_from(idx) else {
            break;
        };
        let root = uf.find(raw) as usize;
        if !seen_roots[root] {
            seen_roots[root] = true;
            let head = chain_head[root];
            if cold_flags[head] {
                cold_heads.push(head);
            } else {
                hot_heads.push(head);
            }
        }
    }

    hot_heads.sort_by_key(|&h| (h != 0, rpo_rank[h], h));
    cold_heads.sort_by_key(|&h| (rpo_rank[h], h));

    let mut ordered_blocks = Vec::with_capacity(num_blocks);
    let mut cold_blocks = Vec::new();
    emit_chains(
        &hot_heads,
        &next_in_chain,
        num_blocks,
        &mut ordered_blocks,
        None,
    );
    emit_chains(
        &cold_heads,
        &next_in_chain,
        num_blocks,
        &mut ordered_blocks,
        Some(&mut cold_blocks),
    );

    let fallthrough_edges = ordered_blocks
        .windows(2)
        .filter(|pair| cfg.succs(BlockId(pair[0])).contains(&BlockId(pair[1])))
        .count();

    BlockLayoutPlan {
        ordered_blocks,
        cold_blocks,
        fallthrough_edges,
    }
}

// --- Algorithm 3: Cache-Line Affinity & Natural-Alignment Zero-Padding Packer ---

/// Input field specification for [`pack_record_layout`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FieldSpec {
    /// Field name.
    pub name: String,
    /// Size of the field in bytes.
    pub size_bytes: u32,
    /// Required natural alignment in bytes (normalized to a power of two `>= 1`).
    pub align_bytes: u32,
    /// Static or profile-guided hotness weight (higher = hotter).
    pub hot_weight: u32,
    /// If `true`, isolate this field on a 128-byte boundary to avoid false sharing.
    pub concurrent_write: bool,
}

/// A placed field within a [`PackedRecordLayout`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PackedField {
    /// Original declaration index in the input slice.
    pub original_index: usize,
    /// Field name.
    pub name: String,
    /// Byte offset from the start of the record.
    pub offset: u32,
    /// Size of the field in bytes.
    pub size_bytes: u32,
    /// Effective alignment in bytes used for placement.
    pub align_bytes: u32,
    /// Zero-based 64-byte cache-line index (`offset / 64`).
    pub cache_line: u32,
    /// Whether this field was isolated on a 128-byte boundary.
    pub concurrent_write: bool,
}

/// Packed struct/record layout returned by [`pack_record_layout`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct PackedRecordLayout {
    /// Placed fields in ascending memory-offset order.
    pub fields: Vec<PackedField>,
    /// Total record size in bytes (aligned up to a multiple of `total_align`).
    pub total_size: u32,
    /// Overall record alignment requirement in bytes.
    pub total_align: u32,
    /// Total internal + trailing padding bytes.
    pub padding_bytes: u32,
    /// Number of 64-byte cache lines spanned by `total_size`.
    pub cache_lines: u32,
}

fn normalize_align(align: u32) -> u32 {
    align
        .max(1)
        .checked_next_power_of_two()
        .unwrap_or(1u32 << 31)
}

fn align_up(offset: u32, align: u32) -> u32 {
    let mask = normalize_align(align) - 1;
    offset.saturating_add(mask) & !mask
}

fn pick_best<K: Ord>(
    candidates: &[usize],
    placed: &[bool],
    mut score: impl FnMut(usize) -> Option<K>,
) -> Option<usize> {
    let mut best: Option<(usize, K)> = None;
    for &idx in candidates {
        if !placed[idx]
            && let Some(key) = score(idx)
            && best.as_ref().is_none_or(|(_, prev)| key > *prev)
        {
            best = Some((idx, key));
        }
    }
    best.map(|(idx, _)| idx)
}

/// Packs struct/record fields respecting natural alignment descending
/// (eliminating internal padding), grouping high-affinity hot fields into the
/// same 64-byte cache line, isolating `concurrent_write` fields on 128-byte
/// boundaries, and preserving declaration order for ties.
#[must_use]
pub fn pack_record_layout(
    fields: &[FieldSpec],
    affinity_edges: &[(usize, usize, u32)],
) -> PackedRecordLayout {
    let n = fields.len();
    if n == 0 {
        return PackedRecordLayout {
            total_align: 1,
            ..PackedRecordLayout::default()
        };
    }

    let norm_aligns: Vec<u32> = fields
        .iter()
        .map(|f| normalize_align(f.align_bytes))
        .collect();
    let mut adj: Vec<BTreeMap<usize, u64>> = vec![BTreeMap::new(); n];
    let mut total_affinity = vec![0u64; n];
    let mut has_any_affinity = false;

    for &(u, v, w) in affinity_edges {
        if u < n && v < n && u != v && w > 0 {
            let weight = u64::from(w);
            *adj[u].entry(v).or_insert(0) += weight;
            *adj[v].entry(u).or_insert(0) += weight;
            total_affinity[u] = total_affinity[u].saturating_add(weight);
            total_affinity[v] = total_affinity[v].saturating_add(weight);
            has_any_affinity = true;
        }
    }

    let (mut concurrent_indices, regular_indices): (Vec<usize>, Vec<usize>) =
        (0..n).partition(|&i| fields[i].concurrent_write);

    let has_varied_hotness = regular_indices.first().is_some_and(|&first| {
        regular_indices
            .iter()
            .any(|&i| fields[i].hot_weight != fields[first].hot_weight)
    });

    let ordered_regular: Vec<usize> = if !has_any_affinity && !has_varied_hotness {
        let mut sorted = regular_indices;
        sorted.sort_by_key(|&i| (Reverse(norm_aligns[i]), i));
        sorted
    } else {
        let mut result = Vec::with_capacity(regular_indices.len());
        let mut placed = vec![false; n];
        let mut remaining = regular_indices.len();

        while remaining > 0 {
            let Some(seed) = pick_best(&regular_indices, &placed, |idx| {
                let unplaced_aff: u64 = adj[idx]
                    .iter()
                    .filter(|&(&nbr, _)| !placed[nbr] && !fields[nbr].concurrent_write)
                    .map(|(_, &w)| w)
                    .sum();
                Some((
                    fields[idx].hot_weight,
                    unplaced_aff,
                    norm_aligns[idx],
                    Reverse(idx),
                ))
            }) else {
                break;
            };
            placed[seed] = true;
            remaining -= 1;
            let mut group = vec![seed];
            let mut group_bytes = fields[seed].size_bytes;

            // Phase A (affinity pull) then Phase B (remaining 64B line fill).
            for affinity_only in [true, false] {
                while group_bytes < CACHE_LINE_BYTES && remaining > 0 {
                    let Some(chosen) = pick_best(&regular_indices, &placed, |idx| {
                        let next = group_bytes.checked_add(fields[idx].size_bytes)?;
                        if next > CACHE_LINE_BYTES {
                            return None;
                        }
                        if affinity_only {
                            let aff: u64 = group
                                .iter()
                                .filter_map(|&m| adj[m].get(&idx).copied())
                                .sum();
                            (aff > 0).then_some((
                                aff,
                                fields[idx].hot_weight,
                                u64::from(norm_aligns[idx]),
                                Reverse(idx),
                            ))
                        } else {
                            Some((
                                u64::from(norm_aligns[idx]),
                                fields[idx].hot_weight,
                                total_affinity[idx],
                                Reverse(idx),
                            ))
                        }
                    }) else {
                        break;
                    };
                    placed[chosen] = true;
                    remaining -= 1;
                    group_bytes = group_bytes.saturating_add(fields[chosen].size_bytes);
                    group.push(chosen);
                }
            }

            group.sort_by_key(|&i| (Reverse(norm_aligns[i]), Reverse(fields[i].hot_weight), i));
            result.extend(group);
        }
        result
    };

    concurrent_indices
        .sort_by_key(|&i| (Reverse(fields[i].hot_weight), Reverse(norm_aligns[i]), i));

    let mut placed_fields = Vec::with_capacity(n);
    let (mut cursor, mut total_align, mut raw_data_bytes) = (0u32, 1u32, 0u32);
    let mut place = |idx: usize, align: u32, bump_zero: bool, concurrent_write: bool| {
        let spec = &fields[idx];
        let min_cursor = if bump_zero {
            cursor.saturating_add(1)
        } else {
            cursor
        };
        let offset = align_up(min_cursor, align);
        cursor = offset.saturating_add(spec.size_bytes);
        total_align = total_align.max(align);
        raw_data_bytes = raw_data_bytes.saturating_add(spec.size_bytes);
        placed_fields.push(PackedField {
            original_index: idx,
            name: spec.name.clone(),
            offset,
            size_bytes: spec.size_bytes,
            align_bytes: align,
            cache_line: offset / CACHE_LINE_BYTES,
            concurrent_write,
        });
    };

    for idx in ordered_regular {
        place(idx, norm_aligns[idx], false, false);
    }
    for (pos, idx) in concurrent_indices.into_iter().enumerate() {
        let align = norm_aligns[idx].max(FALSE_SHARING_ISOLATION_BYTES);
        place(idx, align, pos > 0 && fields[idx].size_bytes == 0, true);
    }

    let total_size = align_up(cursor, total_align);
    PackedRecordLayout {
        fields: placed_fields,
        total_size,
        total_align,
        padding_bytes: total_size.saturating_sub(raw_data_bytes),
        cache_lines: total_size.div_ceil(CACHE_LINE_BYTES),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

    struct TestCfg(CfgBuilder);

    impl TestCfg {
        fn new() -> Self {
            Self(CfgBuilder::new())
        }
        fn blocks<const N: usize>(&mut self) -> [BlockId; N] {
            std::array::from_fn(|_| self.0.new_block())
        }
        fn at(&mut self, b: BlockId) {
            self.0.switch_to_block(b);
        }
        fn edges(&mut self, es: &[(BlockId, BlockId)]) {
            for &(s, d) in es {
                self.0.add_edge(s, d);
            }
        }
        fn finish(self, id: u32) -> UpqFunctionArena {
            self.0.finish(u64::from(id), 1)
        }

        fn pure(&mut self, op: OpCode, a: u32, b: u32, ty: TypeId) -> NodeId {
            let m = NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            );
            self.0.emit(
                UpqNode::new(op, m, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, 0),
                ty,
                DebugSpan::DUMMY,
            )
        }

        fn term(&mut self, op: OpCode, unwind: UnwindTier, a: u32, b: u32, c: u32) -> NodeId {
            let m = NodeMeta::pack(ZoneTag::ZoneA, unwind, MultGrade::Zero, OperandEnc::Inline3);
            let f = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
            self.0
                .emit(UpqNode::new(op, m, f, a, b, c), TY_UNIT, DebugSpan::DUMMY)
        }

        fn param(&mut self, idx: u32, ty: TypeId) -> NodeId {
            self.pure(OpCode::Param, idx, 0, ty)
        }
        fn iadd(&mut self, a: NodeId, b: NodeId) -> NodeId {
            self.pure(OpCode::IAdd, a.raw(), b.raw(), TY_I64)
        }
        fn ret(&mut self, val: NodeId) -> NodeId {
            self.term(OpCode::Return, UnwindTier::NoUnwind, val.raw(), 0, 0)
        }
        fn jump(&mut self, target: BlockId) {
            self.term(OpCode::Jump, UnwindTier::NoUnwind, target.raw(), 0, 0);
        }
        fn branch(&mut self, c: NodeId, t: BlockId, f: BlockId) -> NodeId {
            self.term(
                OpCode::Branch,
                UnwindTier::NoUnwind,
                c.raw(),
                t.raw(),
                f.raw(),
            )
        }
        fn i64(&mut self, val: u64) -> NodeId {
            let node = UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val,
                0,
            );
            self.0.emit(node, TY_I64, DebugSpan::DUMMY)
        }
    }

    fn field(
        name: &str,
        size_bytes: u32,
        align_bytes: u32,
        hot_weight: u32,
        cw: bool,
    ) -> FieldSpec {
        FieldSpec {
            name: String::from(name),
            size_bytes,
            align_bytes,
            hot_weight,
            concurrent_write: cw,
        }
    }

    #[test]
    fn liveness_straight_line_identifies_exact_last_use_for_move() {
        let mut g = TestCfg::new();
        let [b0] = g.blocks();
        g.at(b0);
        let (p0, c1) = (g.param(0, TY_I64), g.i64(1));
        let u1 = g.iadd(p0, c1);
        let u2 = g.iadd(p0, u1);
        let ret = g.ret(u2);

        let res = compute_liveness_and_last_uses(&g.finish(1));
        assert!(res.converged && res.live_in[0].is_empty() && res.live_out[0].is_empty());
        assert!(res.loop_carried_values.is_empty());
        assert!(!res.can_move_at(p0.raw(), u1.raw()));
        assert!(res.can_move_at(p0.raw(), u2.raw()));
        assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(u2.raw()));
        assert!(res.can_move_at(c1.raw(), u1.raw()));
        assert!(res.can_move_at(u1.raw(), u2.raw()));
        assert!(res.can_move_at(u2.raw(), ret.raw()));
    }

    #[test]
    fn liveness_diamond_cfg_propagates_live_in_out_and_last_use() {
        let mut g = TestCfg::new();
        let [b0, b1, b2, b3] = g.blocks();
        g.at(b0);
        let (p0, cond) = (g.param(0, TY_I64), g.param(1, TY_BOOL));
        let br = g.branch(cond, b1, b2);
        g.at(b1);
        let c1 = g.i64(10);
        let x1 = g.iadd(p0, c1);
        g.jump(b3);
        g.at(b2);
        g.i64(20);
        g.jump(b3);
        g.at(b3);
        let c3 = g.i64(30);
        let y = g.iadd(p0, c3);
        g.ret(y);
        g.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

        let res = compute_liveness_and_last_uses(&g.finish(2));
        assert!(res.converged);
        for set in [
            &res.live_out[b0.index()],
            &res.live_in[b1.index()],
            &res.live_out[b1.index()],
            &res.live_in[b2.index()],
            &res.live_out[b2.index()],
            &res.live_in[b3.index()],
        ] {
            assert!(set.contains(&p0.raw()));
        }
        assert!(res.can_move_at(cond.raw(), br.raw()));
        assert!(!res.can_move_at(p0.raw(), x1.raw()));
        assert!(res.can_move_at(p0.raw(), y.raw()));
        assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(y.raw()));
    }

    #[test]
    fn liveness_blocks_move_for_value_live_across_loop_back_edge() {
        let mut g = TestCfg::new();
        let [b0, b1, b2] = g.blocks();
        g.at(b0);
        let (p0, cond) = (g.param(0, TY_I64), g.param(1, TY_BOOL));
        g.jump(b1);
        g.at(b1);
        let local_c = g.i64(7);
        let tmp = g.iadd(p0, local_c);
        let loop_br = g.branch(cond, b1, b2);
        g.at(b2);
        let ret = g.ret(tmp);
        g.edges(&[(b0, b1), (b1, b1), (b1, b2)]);

        let res = compute_liveness_and_last_uses(&g.finish(3));
        assert!(res.converged);
        assert!(res.loop_carried_values.contains(&p0.raw()));
        assert!(res.loop_carried_values.contains(&cond.raw()));
        assert!(!res.loop_carried_values.contains(&local_c.raw()));
        assert!(!res.can_move_at(p0.raw(), tmp.raw()));
        assert!(!res.can_move_at(cond.raw(), loop_br.raw()));
        assert!(!res.last_use_nodes.contains_key(&p0.raw()));
        assert!(res.can_move_at(local_c.raw(), tmp.raw()));
        assert!(res.can_move_at(tmp.raw(), ret.raw()));
    }

    #[test]
    fn pettis_hansen_sinks_cold_trap_blocks_and_chains_hot_fallthroughs() {
        let mut g = TestCfg::new();
        let [b0, b1, b2, b3] = g.blocks();
        g.at(b0);
        let cond = g.param(0, TY_BOOL);
        g.branch(cond, b1, b2);
        g.at(b1);
        g.term(OpCode::Trap, UnwindTier::BoundedAbort, 0, 0, 0);
        g.at(b2);
        let v = g.i64(42);
        g.jump(b3);
        g.at(b3);
        g.ret(v);
        g.edges(&[(b0, b1), (b0, b2), (b2, b3)]);

        let plan = plan_pettis_hansen_layout(&g.finish(10));
        assert_eq!(plan.ordered_blocks, vec![0, 2, 3, 1]);
        assert_eq!(plan.cold_blocks, vec![1]);
        assert_eq!(plan.fallthrough_edges, 2);
    }

    #[test]
    fn pettis_hansen_prioritizes_loop_body_chain_over_cold_error_exit() {
        let mut g = TestCfg::new();
        let [b0, b1, b2, b3, b4] = g.blocks();
        g.at(b0);
        let cond = g.param(0, TY_BOOL);
        g.jump(b1);
        g.at(b1);
        g.branch(cond, b2, b3);
        g.at(b2);
        g.term(OpCode::Unreachable, UnwindTier::NoUnwind, 0, 0, 0);
        g.at(b3);
        let res_val = g.i64(1);
        g.branch(cond, b1, b4);
        g.at(b4);
        g.ret(res_val);
        g.edges(&[(b0, b1), (b1, b2), (b1, b3), (b3, b1), (b3, b4)]);

        let arena = g.finish(11);
        let plan = plan_pettis_hansen_layout(&arena);
        assert_eq!(plan.ordered_blocks.first().copied(), Some(0));
        assert_eq!(plan.ordered_blocks.last().copied(), Some(2));
        assert_eq!(plan.cold_blocks, vec![2]);
        assert!(plan.fallthrough_edges >= 1);
        assert_eq!(plan, plan_pettis_hansen_layout(&arena));
    }

    #[test]
    fn pack_record_eliminates_internal_padding_and_preserves_ties() {
        let specs = [
            field("flag_a", 1, 1, 10, false),
            field("id_first", 8, 8, 10, false),
            field("tag", 2, 2, 10, false),
            field("count", 4, 4, 10, false),
            field("id_second", 8, 8, 10, false),
            field("flag_b", 1, 1, 10, false),
        ];
        let layout = pack_record_layout(&specs, &[]);
        let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        let offsets: Vec<u32> = layout.fields.iter().map(|f| f.offset).collect();
        assert_eq!(
            names,
            vec!["id_first", "id_second", "count", "tag", "flag_a", "flag_b"]
        );
        assert_eq!(offsets, vec![0, 8, 16, 20, 22, 23]);
        assert_eq!(
            (
                layout.total_size,
                layout.total_align,
                layout.padding_bytes,
                layout.cache_lines
            ),
            (24, 8, 0, 1)
        );
    }

    #[test]
    fn pack_record_groups_high_affinity_hot_fields_in_same_cache_line() {
        let specs: Vec<FieldSpec> = (0..10u32)
            .map(|i| {
                field(
                    &format!("f{i}"),
                    8,
                    8,
                    if i == 0 || i == 9 { 100 } else { 5 },
                    false,
                )
            })
            .collect();
        let layout = pack_record_layout(&specs, &[(0, 9, 500)]);
        assert_eq!(
            (
                layout.total_size,
                layout.total_align,
                layout.padding_bytes,
                layout.cache_lines
            ),
            (80, 8, 0, 2)
        );
        let line_of = |name: &str| {
            layout
                .fields
                .iter()
                .find(|f| f.name == name)
                .map(|f| f.cache_line)
        };
        assert_eq!(line_of("f0"), Some(0));
        assert_eq!(line_of("f9"), Some(0));
    }

    #[test]
    fn pack_record_isolates_concurrent_write_fields_on_128_byte_boundaries() {
        let specs = [
            field("read_mostly_id", 8, 8, 50, false),
            field("writer_a_seq", 8, 8, 100, true),
            field("writer_b_seq", 8, 8, 100, true),
        ];
        let layout = pack_record_layout(&specs, &[]);
        assert_eq!(layout.total_align, FALSE_SHARING_ISOLATION_BYTES);
        assert_eq!(
            (layout.fields[0].name.as_str(), layout.fields[0].offset),
            ("read_mostly_id", 0)
        );
        for (i, (name, expected_off)) in [("writer_a_seq", 128), ("writer_b_seq", 256)]
            .into_iter()
            .enumerate()
        {
            let f = &layout.fields[i + 1];
            assert_eq!((f.name.as_str(), f.offset), (name, expected_off));
            assert!(f.offset.is_multiple_of(128) && f.concurrent_write);
        }
        assert_eq!((layout.total_size, layout.cache_lines), (384, 6));
    }

    #[test]
    fn empty_inputs_handled_deterministically() {
        let empty = UpqFunctionArena::new(99, 1);
        let liveness = compute_liveness_and_last_uses(&empty);
        assert!(
            liveness.converged
                && liveness.live_in.is_empty()
                && liveness.live_out.is_empty()
                && liveness.last_use_nodes.is_empty()
        );

        let plan = plan_pettis_hansen_layout(&empty);
        assert!(
            plan.ordered_blocks.is_empty()
                && plan.cold_blocks.is_empty()
                && plan.fallthrough_edges == 0
        );

        let layout = pack_record_layout(&[], &[]);
        assert!(layout.fields.is_empty());
        assert_eq!(
            (
                layout.total_size,
                layout.total_align,
                layout.padding_bytes,
                layout.cache_lines
            ),
            (0, 1, 0, 0)
        );
    }
}
