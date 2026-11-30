//! Tier-1 compiler liveness, basic-block layout, and cache-line record packing
//! passes for `GPQ-SSA` (`gift-ir`).
//!
//! Implements the three deterministic layout and liveness algorithms specified in
//! `docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`:
//! 1. **Sparse Backward Liveness & Last-Use Move Downgrade**
//!    ([`compute_liveness_and_last_uses`]): bounded worklist fixed-point liveness
//!    over the CFG with exact `.clone() -> move` downgrade eligibility for values
//!    not live across loop back-edges.
//! 2. **Pettis-Hansen Basic Block Chain Merging**
//!    ([`plan_pettis_hansen_layout`]): deterministic static edge weighting,
//!    descending edge sort, and Union-Find chain merging that turns hot paths
//!    into sequential fall-throughs and sinks cold `Trap`/`Unreachable` blocks
//!    to the tail.
//! 3. **Cache-Line Affinity & Natural-Alignment Zero-Padding Struct Packer**
//!    ([`pack_record_layout`]): groups high-affinity hot fields into shared
//!    64-byte cache lines while respecting natural alignment descending,
//!    isolates `concurrent_write` fields on 128-byte boundaries, and preserves
//!    declaration order for ties.
//!
//! Zero external dependencies, `#![forbid(unsafe_code)]`, strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::dom::{CfgView, DomTree, compute_loops};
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

// ============================================================================
// Shared CFG & Operand Extraction Helpers
// ============================================================================

/// Builds a [`CfgView`] directly from an [`UpqFunctionArena`].
///
/// Prefers explicit `BlockSpan::succ_start`/`succ_len` edge slices in
/// `ext_operands`, falling back to `Jump`/`Branch` terminator operands when a
/// block span has `succ_len == 0`.
fn build_cfg_from_arena(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_count();
    let entry = if num_blocks > 0 {
        BlockId(0)
    } else {
        BlockId::NONE
    };
    let mut cfg = CfgView::new(num_blocks, entry);

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(src_raw) = u32::try_from(b_idx) else {
            break;
        };
        let src = BlockId(src_raw);

        if span.succ_len > 0 {
            if let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len) {
                for &dst_raw in succs {
                    if (dst_raw as usize) < num_blocks {
                        cfg.add_edge(src, BlockId(dst_raw));
                    }
                }
            }
            continue;
        }

        if let Some(nodes) = arena.block_nodes(src)
            && let Some(term) = nodes.last()
            && let Some(op) = term.opcode()
        {
            match op {
                OpCode::Jump => {
                    if (term.a as usize) < num_blocks {
                        cfg.add_edge(src, BlockId(term.a));
                    }
                }
                OpCode::Branch => {
                    if (term.b as usize) < num_blocks {
                        cfg.add_edge(src, BlockId(term.b));
                    }
                    if (term.c as usize) < num_blocks {
                        cfg.add_edge(src, BlockId(term.c));
                    }
                }
                _ => {}
            }
        }
    }

    cfg
}

/// Visits every SSA value operand referenced by `node` (excluding `OpCode::Phi`,
/// whose incoming operands are bound to predecessor CFG edges).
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

/// Returns `true` if `block` terminates with a cold error/abort opcode
/// (`Trap`, `Unreachable`, or `EffAbort`).
fn is_cold_block(arena: &UpqFunctionArena, block: BlockId) -> bool {
    let Some(nodes) = arena.block_nodes(block) else {
        return false;
    };
    for node in nodes.iter().rev() {
        let Some(op) = node.opcode() else {
            continue;
        };
        if op == OpCode::Nop {
            continue;
        }
        return matches!(op, OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort);
    }
    false
}

// ============================================================================
// Algorithm 1: Sparse Backward Liveness & Last-Use Move Downgrade
// ============================================================================

/// Result of sparse backward liveness analysis and last-use `.clone() -> move`
/// downgrade analysis over a [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct LivenessResult {
    /// Values live on entry to each basic block (indexed by `BlockId::index()`).
    pub live_in: Vec<BTreeSet<u32>>,
    /// Values live on exit from each basic block (indexed by `BlockId::index()`).
    pub live_out: Vec<BTreeSet<u32>>,
    /// Maps `value_node_id -> last_consuming_node_id` for values NOT live
    /// across any loop back-edge.
    pub last_use_nodes: BTreeMap<u32, u32>,
    /// All killing-use nodes per value across mutually exclusive CFG branches
    /// (for values NOT live across any loop back-edge).
    pub branch_last_uses: BTreeMap<u32, BTreeSet<u32>>,
    /// Values live across at least one loop back-edge (ineligible for move downgrade).
    pub loop_carried_values: BTreeSet<u32>,
    /// Number of bounded worklist iterations executed.
    pub iterations: usize,
    /// `true` if the backward dataflow fixed point converged within the budget.
    pub converged: bool,
}

impl LivenessResult {
    /// Returns `true` if `val` can safely be moved (downgrading `.clone()` to
    /// ownership move) at consuming instruction `user`.
    ///
    /// A value is eligible only if it is NOT live across any loop back-edge and
    /// `user` is a last consuming instruction for `val`.
    #[must_use]
    pub fn can_move_at(&self, val: u32, user: u32) -> bool {
        if self.loop_carried_values.contains(&val) {
            return false;
        }
        if self.last_use_nodes.get(&val).copied() == Some(user) {
            return true;
        }
        self.branch_last_uses
            .get(&val)
            .is_some_and(|users| users.contains(&user))
    }
}

/// Computes exact per-block `live_in` / `live_out` sets via bounded worklist
/// fixed-point iteration and identifies last-use `.clone() -> move` downgrade
/// sites for values not live across loop back-edges.
#[must_use]
pub fn compute_liveness_and_last_uses(arena: &UpqFunctionArena) -> LivenessResult {
    let num_blocks = arena.block_count();
    let num_nodes = arena.nodes.len();
    if num_blocks == 0 {
        return LivenessResult {
            converged: true,
            ..LivenessResult::default()
        };
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let loops = compute_loops(&cfg, &dom);

    // Per-block upward-exposed uses (`block_use`), definitions (`block_defs`),
    // and edge-bound Phi incoming uses (`phi_edge_uses[(pred, succ)]`).
    let mut block_use: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); num_blocks];
    let mut block_defs: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); num_blocks];
    let mut phi_edge_uses: BTreeMap<(usize, usize), BTreeSet<u32>> = BTreeMap::new();

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        if end > num_nodes {
            continue;
        }

        let mut seen_defs: BTreeSet<u32> = BTreeSet::new();
        let Ok(b_raw) = u32::try_from(b_idx) else {
            continue;
        };
        let b_id = BlockId(b_raw);

        // Pass 1: collect Phi definitions and predecessor-edge Phi uses.
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let Some(op) = node.opcode() else {
                continue;
            };
            if op != OpCode::Phi || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let Ok(node_id) = u32::try_from(start + offset) else {
                continue;
            };
            seen_defs.insert(node_id);
            block_defs[b_idx].insert(node_id);

            let enc = node.meta_decoded().operand_enc();
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    let mut idx = 0usize;
                    while idx + 1 < slice.len() {
                        let pred_raw = slice[idx] as usize;
                        let val_raw = slice[idx + 1];
                        if pred_raw < num_blocks
                            && val_raw != NodeId::NONE.raw()
                            && (val_raw as usize) < num_nodes
                        {
                            phi_edge_uses
                                .entry((pred_raw, b_idx))
                                .or_default()
                                .insert(val_raw);
                        }
                        idx = idx.saturating_add(2);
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

        // Pass 2: collect non-Phi definitions and upward-exposed uses.
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Nop
                || op == OpCode::Phi
                || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0
            {
                continue;
            }
            let Ok(node_id) = u32::try_from(start + offset) else {
                continue;
            };

            visit_non_phi_operands(arena, node, |val_raw| {
                if val_raw != node_id && !seen_defs.contains(&val_raw) {
                    block_use[b_idx].insert(val_raw);
                }
            });

            seen_defs.insert(node_id);
            block_defs[b_idx].insert(node_id);
        }
    }

    // Bounded backward worklist fixed-point iteration.
    let mut live_in: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); num_blocks];
    let mut live_out: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); num_blocks];
    let mut worklist: VecDeque<usize> = VecDeque::with_capacity(num_blocks);
    let mut in_worklist = vec![false; num_blocks];

    // Seed worklist in postorder (reverse of RPO) for fast backward convergence.
    for &blk in dom.rpo().iter().rev() {
        let idx = blk.index();
        if idx < num_blocks && !in_worklist[idx] {
            in_worklist[idx] = true;
            worklist.push_back(idx);
        }
    }
    for idx in (0..num_blocks).rev() {
        if !in_worklist[idx] {
            in_worklist[idx] = true;
            worklist.push_back(idx);
        }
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

        let Ok(b_raw) = u32::try_from(b_idx) else {
            continue;
        };
        let b_id = BlockId(b_raw);

        // live_out[b] = Union_{s in succs(b)} (live_in[s] U phi_edge_uses(b -> s))
        let mut new_out: BTreeSet<u32> = BTreeSet::new();
        for &succ in cfg.succs(b_id) {
            let s_idx = succ.index();
            if s_idx < num_blocks {
                for &v in &live_in[s_idx] {
                    new_out.insert(v);
                }
                if let Some(phi_vals) = phi_edge_uses.get(&(b_idx, s_idx)) {
                    for &v in phi_vals {
                        new_out.insert(v);
                    }
                }
            }
        }

        // live_in[b] = block_use[b] U (live_out[b] \ block_defs[b])
        let mut new_in = block_use[b_idx].clone();
        for &v in &new_out {
            if !block_defs[b_idx].contains(&v) {
                new_in.insert(v);
            }
        }

        let changed = new_out != live_out[b_idx] || new_in != live_in[b_idx];
        if changed {
            live_out[b_idx] = new_out;
            live_in[b_idx] = new_in;
            for &pred in cfg.preds(b_id) {
                let p_idx = pred.index();
                if p_idx < num_blocks && !in_worklist[p_idx] {
                    in_worklist[p_idx] = true;
                    worklist.push_back(p_idx);
                }
            }
        }
    }

    let converged = worklist.is_empty();

    // Identify values live across any natural loop back-edge (or cyclic SCC
    // retreating edge in irreducible CFGs, fail-closed).
    let mut rpo_pos = vec![usize::MAX; num_blocks];
    for (pos, &blk) in dom.rpo().iter().enumerate() {
        if blk.index() < num_blocks {
            rpo_pos[blk.index()] = pos;
        }
    }

    let mut cyclic_scc_blocks = vec![false; num_blocks];
    for scc in &loops.sccs {
        if scc.is_cyclic {
            for &blk in &scc.blocks {
                if blk.index() < num_blocks {
                    cyclic_scc_blocks[blk.index()] = true;
                }
            }
        }
    }

    let mut loop_carried_values: BTreeSet<u32> = BTreeSet::new();
    for u_idx in 0..num_blocks {
        let Ok(u_raw) = u32::try_from(u_idx) else {
            continue;
        };
        let u_blk = BlockId(u_raw);
        for &h_blk in cfg.succs(u_blk) {
            let h_idx = h_blk.index();
            if h_idx >= num_blocks {
                continue;
            }
            let is_back_edge = dom.dominates(h_blk, u_blk);
            let is_irreducible_retreat = cyclic_scc_blocks[u_idx]
                && cyclic_scc_blocks[h_idx]
                && rpo_pos[h_idx] <= rpo_pos[u_idx];

            if is_back_edge || is_irreducible_retreat {
                for &v in &live_out[u_idx] {
                    if live_in[h_idx].contains(&v) {
                        loop_carried_values.insert(v);
                    }
                }
            }
        }
    }

    // Backward intra-block scan to identify exact last-use consuming nodes.
    let mut last_use_nodes: BTreeMap<u32, u32> = BTreeMap::new();
    let mut branch_last_uses: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        if end > num_nodes {
            continue;
        }

        let mut live_after = live_out[b_idx].clone();

        for pos in (start..end).rev() {
            let node = &arena.nodes[pos];
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Nop
                || op == OpCode::Phi
                || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0
            {
                continue;
            }
            let Ok(user_id) = u32::try_from(pos) else {
                continue;
            };

            let mut operands_here: BTreeSet<u32> = BTreeSet::new();
            visit_non_phi_operands(arena, node, |val_raw| {
                if val_raw != user_id {
                    operands_here.insert(val_raw);
                }
            });

            for &val_raw in &operands_here {
                if !live_after.contains(&val_raw) && !loop_carried_values.contains(&val_raw) {
                    branch_last_uses.entry(val_raw).or_default().insert(user_id);
                    last_use_nodes
                        .entry(val_raw)
                        .and_modify(|existing| {
                            if user_id > *existing {
                                *existing = user_id;
                            }
                        })
                        .or_insert(user_id);
                }
            }

            for val_raw in operands_here {
                live_after.insert(val_raw);
            }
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

// ============================================================================
// Algorithm 2: Pettis-Hansen Basic Block Chain Merging
// ============================================================================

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

/// Deterministic Union-Find with path halving for Pettis-Hansen chain merging.
struct ChainUnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
    chain_head: Vec<usize>,
    chain_tail: Vec<usize>,
    next_in_chain: Vec<Option<usize>>,
}

impl ChainUnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
            chain_head: (0..n).collect(),
            chain_tail: (0..n).collect(),
            next_in_chain: vec![None; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let grand = self.parent[self.parent[x]];
            self.parent[x] = grand;
            x = grand;
        }
        x
    }

    /// Merges the chain ending at `src` with the chain starting at `dst` if valid.
    fn try_merge(&mut self, src: usize, dst: usize) -> bool {
        let r_src = self.find(src);
        let r_dst = self.find(dst);
        if r_src == r_dst {
            return false;
        }
        if self.chain_tail[r_src] != src || self.chain_head[r_dst] != dst {
            return false;
        }

        let merged_head = self.chain_head[r_src];
        let merged_tail = self.chain_tail[r_dst];
        self.next_in_chain[src] = Some(dst);

        let root = if self.rank[r_src] < self.rank[r_dst] {
            self.parent[r_src] = r_dst;
            r_dst
        } else if self.rank[r_src] > self.rank[r_dst] {
            self.parent[r_dst] = r_src;
            r_src
        } else {
            self.parent[r_dst] = r_src;
            self.rank[r_src] = self.rank[r_src].saturating_add(1);
            r_src
        };

        self.chain_head[root] = merged_head;
        self.chain_tail[root] = merged_tail;
        true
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

    let mut cold_flags = vec![false; num_blocks];
    for (idx, flag) in cold_flags.iter_mut().enumerate() {
        if let Ok(raw) = u32::try_from(idx) {
            *flag = is_cold_block(arena, BlockId(raw));
        }
    }

    // Assign deterministic static edge weights: (weight, src_block, dst_block).
    let mut weighted_edges: Vec<(u64, u32, u32)> = Vec::new();
    for src_idx in 0..num_blocks {
        let Ok(src_raw) = u32::try_from(src_idx) else {
            continue;
        };
        let src_blk = BlockId(src_raw);
        let succs = cfg.succs(src_blk);
        let has_cold_sibling = succs
            .iter()
            .any(|&s| s.index() < num_blocks && cold_flags[s.index()]);
        let src_depth = u64::from(loops.loop_depth(src_blk).min(8));

        for &dst_blk in succs {
            let dst_idx = dst_blk.index();
            if dst_idx >= num_blocks || dst_idx == src_idx {
                continue;
            }
            let dst_raw = dst_blk.raw();

            let weight = if cold_flags[src_idx] || cold_flags[dst_idx] {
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

            weighted_edges.push((weight, src_raw, dst_raw));
        }
    }

    // Sort by descending (weight, src_block, dst_block).
    weighted_edges.sort_by(|a, b| b.cmp(a));

    // Perform Pettis-Hansen Union-Find chain merging.
    let mut uf = ChainUnionFind::new(num_blocks);
    for &(_weight, src_raw, dst_raw) in &weighted_edges {
        let src_idx = src_raw as usize;
        let dst_idx = dst_raw as usize;
        // Keep entry block (0) at the head of its chain, and keep hot/cold
        // chains strictly partitioned so cold blocks sink cleanly to the tail.
        if dst_idx == 0 || cold_flags[src_idx] != cold_flags[dst_idx] {
            continue;
        }
        uf.try_merge(src_idx, dst_idx);
    }

    // Compute RPO rank for deterministic ordering of independent chains.
    let mut rpo_rank = vec![usize::MAX; num_blocks];
    for (rank, &blk) in dom.rpo().iter().enumerate() {
        if blk.index() < num_blocks {
            rpo_rank[blk.index()] = rank;
        }
    }

    let mut seen_roots = vec![false; num_blocks];
    let mut hot_heads: Vec<usize> = Vec::new();
    let mut cold_heads: Vec<usize> = Vec::new();

    for idx in 0..num_blocks {
        let root = uf.find(idx);
        if !seen_roots[root] {
            seen_roots[root] = true;
            let head = uf.chain_head[root];
            if cold_flags[head] {
                cold_heads.push(head);
            } else {
                hot_heads.push(head);
            }
        }
    }

    // Entry chain (head == 0) comes first, then RPO rank, then ascending block ID.
    hot_heads.sort_by_key(|&head| (head != 0, rpo_rank[head], head));
    cold_heads.sort_by_key(|&head| (rpo_rank[head], head));

    let mut ordered_blocks: Vec<u32> = Vec::with_capacity(num_blocks);
    let mut cold_blocks: Vec<u32> = Vec::new();

    for head in hot_heads {
        let mut cur = Some(head);
        let mut steps = 0usize;
        while let Some(b_idx) = cur {
            if steps >= num_blocks {
                break;
            }
            steps += 1;
            if let Ok(raw) = u32::try_from(b_idx) {
                ordered_blocks.push(raw);
            }
            cur = uf.next_in_chain[b_idx];
        }
    }

    for head in cold_heads {
        let mut cur = Some(head);
        let mut steps = 0usize;
        while let Some(b_idx) = cur {
            if steps >= num_blocks {
                break;
            }
            steps += 1;
            if let Ok(raw) = u32::try_from(b_idx) {
                ordered_blocks.push(raw);
                cold_blocks.push(raw);
            }
            cur = uf.next_in_chain[b_idx];
        }
    }

    let mut fallthrough_edges = 0usize;
    for pair in ordered_blocks.windows(2) {
        let src = BlockId(pair[0]);
        let dst = BlockId(pair[1]);
        if cfg.succs(src).contains(&dst) {
            fallthrough_edges += 1;
        }
    }

    BlockLayoutPlan {
        ordered_blocks,
        cold_blocks,
        fallthrough_edges,
    }
}

// ============================================================================
// Algorithm 3: Cache-Line Affinity & Natural-Alignment Zero-Padding Packer
// ============================================================================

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

/// Normalizes an alignment to a valid power of two `>= 1`.
fn normalize_align(align: u32) -> u32 {
    let clamped = align.max(1);
    clamped.checked_next_power_of_two().unwrap_or(1u32 << 31)
}

/// Rounds `offset` up to the next multiple of power-of-two `align`.
fn align_up(offset: u32, align: u32) -> u32 {
    let a = normalize_align(align);
    let mask = a - 1;
    offset.saturating_add(mask) & !mask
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
            fields: Vec::new(),
            total_size: 0,
            total_align: 1,
            padding_bytes: 0,
            cache_lines: 0,
        };
    }

    let norm_aligns: Vec<u32> = fields
        .iter()
        .map(|f| normalize_align(f.align_bytes))
        .collect();

    // Build symmetric deterministic affinity adjacency list.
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

    let mut regular_indices: Vec<usize> = Vec::new();
    let mut concurrent_indices: Vec<usize> = Vec::new();
    for (idx, field) in fields.iter().enumerate() {
        if field.concurrent_write {
            concurrent_indices.push(idx);
        } else {
            regular_indices.push(idx);
        }
    }

    let has_varied_hotness = regular_indices.first().is_some_and(|&first| {
        let first_w = fields[first].hot_weight;
        regular_indices
            .iter()
            .any(|&i| fields[i].hot_weight != first_w)
    });

    let ordered_regular: Vec<usize> = if !has_any_affinity && !has_varied_hotness {
        // Pure natural-alignment descending with declaration-order tie-breaking.
        let mut sorted = regular_indices;
        sorted.sort_by_key(|&i| (Reverse(norm_aligns[i]), i));
        sorted
    } else {
        // Cache-line affinity grouping: pack hot/high-affinity clusters into
        // 64-byte cache lines while sorting each line by natural alignment
        // descending so internal padding is eliminated.
        let mut result = Vec::with_capacity(regular_indices.len());
        let mut placed = vec![false; n];
        let mut remaining = regular_indices.len();

        while remaining > 0 {
            // Select the hottest / highest-affinity unplaced seed.
            let mut best_seed: Option<(usize, (u32, u64, u32, Reverse<usize>))> = None;
            for &idx in &regular_indices {
                if placed[idx] {
                    continue;
                }
                let unplaced_aff: u64 = adj[idx]
                    .iter()
                    .filter(|&(&nbr, _)| !placed[nbr] && !fields[nbr].concurrent_write)
                    .map(|(_, &w)| w)
                    .sum();
                let key = (
                    fields[idx].hot_weight,
                    unplaced_aff,
                    norm_aligns[idx],
                    Reverse(idx),
                );
                if best_seed.is_none_or(|(_, prev_key)| key > prev_key) {
                    best_seed = Some((idx, key));
                }
            }

            let Some((seed, _)) = best_seed else {
                break;
            };
            placed[seed] = true;
            remaining -= 1;

            let mut group = vec![seed];
            let mut group_bytes = fields[seed].size_bytes;

            // Phase A: greedily pull unplaced fields with positive affinity to
            // the current cache-line group while fitting within 64 bytes.
            while group_bytes < CACHE_LINE_BYTES && remaining > 0 {
                let mut best_cand: Option<(usize, (u64, u32, u32, Reverse<usize>))> = None;
                for &idx in &regular_indices {
                    if placed[idx] {
                        continue;
                    }
                    let Some(next_bytes) = group_bytes.checked_add(fields[idx].size_bytes) else {
                        continue;
                    };
                    if next_bytes > CACHE_LINE_BYTES {
                        continue;
                    }
                    let aff_to_group: u64 = group
                        .iter()
                        .filter_map(|&member| adj[member].get(&idx).copied())
                        .sum();
                    if aff_to_group == 0 {
                        continue;
                    }
                    let key = (
                        aff_to_group,
                        fields[idx].hot_weight,
                        norm_aligns[idx],
                        Reverse(idx),
                    );
                    if best_cand.is_none_or(|(_, prev_key)| key > prev_key) {
                        best_cand = Some((idx, key));
                    }
                }

                let Some((chosen, _)) = best_cand else {
                    break;
                };
                placed[chosen] = true;
                remaining -= 1;
                group_bytes = group_bytes.saturating_add(fields[chosen].size_bytes);
                group.push(chosen);
            }

            // Phase B: fill remaining capacity in this 64-byte cache line with
            // compatible-alignment hot fields so hot data packs tightly without
            // introducing unnecessary alignment holes.
            while group_bytes < CACHE_LINE_BYTES && remaining > 0 {
                let mut best_fill: Option<(usize, (u32, u32, u64, Reverse<usize>))> = None;
                for &idx in &regular_indices {
                    if placed[idx] {
                        continue;
                    }
                    let Some(next_bytes) = group_bytes.checked_add(fields[idx].size_bytes) else {
                        continue;
                    };
                    if next_bytes > CACHE_LINE_BYTES {
                        continue;
                    }
                    let key = (
                        norm_aligns[idx],
                        fields[idx].hot_weight,
                        total_affinity[idx],
                        Reverse(idx),
                    );
                    if best_fill.is_none_or(|(_, prev_key)| key > prev_key) {
                        best_fill = Some((idx, key));
                    }
                }

                let Some((chosen, _)) = best_fill else {
                    break;
                };
                placed[chosen] = true;
                remaining -= 1;
                group_bytes = group_bytes.saturating_add(fields[chosen].size_bytes);
                group.push(chosen);
            }

            // Sort fields within the cache-line group by natural alignment
            // descending (eliminating internal padding), then hotness, then
            // declaration order.
            group.sort_by_key(|&i| (Reverse(norm_aligns[i]), Reverse(fields[i].hot_weight), i));
            result.extend(group);
        }

        result
    };

    // Sort concurrent-write fields deterministically (hotness, alignment, declaration order).
    concurrent_indices
        .sort_by_key(|&i| (Reverse(fields[i].hot_weight), Reverse(norm_aligns[i]), i));

    let mut placed_fields: Vec<PackedField> = Vec::with_capacity(n);
    let mut cursor = 0u32;
    let mut total_align = 1u32;
    let mut raw_data_bytes = 0u32;

    for idx in ordered_regular {
        let spec = &fields[idx];
        let align = norm_aligns[idx];
        let offset = align_up(cursor, align);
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
            concurrent_write: false,
        });
    }

    for (pos, idx) in concurrent_indices.into_iter().enumerate() {
        let spec = &fields[idx];
        let align = norm_aligns[idx].max(FALSE_SHARING_ISOLATION_BYTES);
        let min_cursor = if pos > 0 && spec.size_bytes == 0 {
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
            concurrent_write: true,
        });
    }

    let total_size = align_up(cursor, total_align);
    let padding_bytes = total_size.saturating_sub(raw_data_bytes);
    let cache_lines = if total_size == 0 {
        0
    } else {
        total_size.div_ceil(CACHE_LINE_BYTES)
    };

    PackedRecordLayout {
        fields: placed_fields,
        total_size,
        total_align,
        padding_bytes,
        cache_lines,
    }
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn pure_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn term_meta() -> NodeMeta {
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

    fn param_node(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
        )
    }

    fn iadd_node(a: NodeId, b: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::IAdd,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a.raw(),
            b.raw(),
            0,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn jump_node(target: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Jump,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
        )
    }

    fn branch_node(cond: NodeId, t_blk: BlockId, f_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            t_blk.raw(),
            f_blk.raw(),
        )
    }

    fn trap_node() -> UpqNode {
        UpqNode::new(
            OpCode::Trap,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::BoundedAbort,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            0,
            0,
            0,
        )
    }

    // ------------------------------------------------------------------------
    // Algorithm 1 Tests: Sparse Backward Liveness & Last-Use Move Downgrade
    // ------------------------------------------------------------------------

    #[test]
    fn liveness_straight_line_identifies_exact_last_use_for_move() {
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        builder.switch_to_block(b0);

        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let c1 = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let u1 = builder.emit(iadd_node(p0, c1), TY_I64, DebugSpan::DUMMY);
        let u2 = builder.emit(iadd_node(p0, u1), TY_I64, DebugSpan::DUMMY);
        let ret = builder.emit(ret_node(u2), TY_UNIT, DebugSpan::DUMMY);

        let arena = builder.finish(1, 1);
        let res = compute_liveness_and_last_uses(&arena);

        assert!(res.converged);
        assert!(res.live_in[0].is_empty());
        assert!(res.live_out[0].is_empty());
        assert!(res.loop_carried_values.is_empty());

        // `p0` is used by `u1` and `u2`; only `u2` is its last use.
        assert!(!res.can_move_at(p0.raw(), u1.raw()));
        assert!(res.can_move_at(p0.raw(), u2.raw()));
        assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(u2.raw()));

        // `c1` is last used at `u1`, `u1` at `u2`, `u2` at `ret`.
        assert!(res.can_move_at(c1.raw(), u1.raw()));
        assert!(res.can_move_at(u1.raw(), u2.raw()));
        assert!(res.can_move_at(u2.raw(), ret.raw()));
    }

    #[test]
    fn liveness_diamond_cfg_propagates_live_in_out_and_last_use() {
        // b0: p0, cond -> branch(b1, b2)
        // b1: x1 = p0 + c1 -> jump b3
        // b2: x2 = c2 -> jump b3
        // b3: y = p0 + c3; return y
        // `p0` is still live in b3, so b1 MUST NOT move `p0`; only b3's `y` can.
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();
        let b3 = builder.new_block();

        builder.switch_to_block(b0);
        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let cond = builder.emit(param_node(1), TY_BOOL, DebugSpan::DUMMY);
        let br = builder.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b1);
        let c1 = builder.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let x1 = builder.emit(iadd_node(p0, c1), TY_I64, DebugSpan::DUMMY);
        builder.emit(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b2);
        let _c2 = builder.emit(const_i64(20), TY_I64, DebugSpan::DUMMY);
        builder.emit(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b3);
        let c3 = builder.emit(const_i64(30), TY_I64, DebugSpan::DUMMY);
        let y = builder.emit(iadd_node(p0, c3), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(y), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(b0, b1);
        builder.add_edge(b0, b2);
        builder.add_edge(b1, b3);
        builder.add_edge(b2, b3);

        let arena = builder.finish(2, 1);
        let res = compute_liveness_and_last_uses(&arena);

        assert!(res.converged);
        assert!(res.live_out[b0.index()].contains(&p0.raw()));
        assert!(res.live_in[b1.index()].contains(&p0.raw()));
        assert!(res.live_out[b1.index()].contains(&p0.raw()));
        assert!(res.live_in[b2.index()].contains(&p0.raw()));
        assert!(res.live_out[b2.index()].contains(&p0.raw()));
        assert!(res.live_in[b3.index()].contains(&p0.raw()));

        // `cond` dies at `br`.
        assert!(res.can_move_at(cond.raw(), br.raw()));
        // `p0` CANNOT be moved in `b1` because it is still needed in `b3`.
        assert!(!res.can_move_at(p0.raw(), x1.raw()));
        // `p0` CAN be moved at `y` in `b3`.
        assert!(res.can_move_at(p0.raw(), y.raw()));
        assert_eq!(res.last_use_nodes.get(&p0.raw()).copied(), Some(y.raw()));
    }

    #[test]
    fn liveness_blocks_move_for_value_live_across_loop_back_edge() {
        // b0: p0 (outer value), cond -> jump b1
        // b1 (loop header): tmp = p0 + local_c; branch(cond, b1, b2)
        // b2 (exit): return tmp
        // `p0` and `cond` are live across back-edge b1 -> b1, so neither may be moved.
        // `local_c` is defined inside b1 and dies at `tmp`, so `local_c` CAN be moved.
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();

        builder.switch_to_block(b0);
        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let cond = builder.emit(param_node(1), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b1);
        let local_c = builder.emit(const_i64(7), TY_I64, DebugSpan::DUMMY);
        let tmp = builder.emit(iadd_node(p0, local_c), TY_I64, DebugSpan::DUMMY);
        let loop_br = builder.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b2);
        let ret = builder.emit(ret_node(tmp), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(b0, b1);
        builder.add_edge(b1, b1);
        builder.add_edge(b1, b2);

        let arena = builder.finish(3, 1);
        let res = compute_liveness_and_last_uses(&arena);

        assert!(res.converged);
        assert!(res.loop_carried_values.contains(&p0.raw()));
        assert!(res.loop_carried_values.contains(&cond.raw()));
        assert!(!res.loop_carried_values.contains(&local_c.raw()));

        // Loop-carried values MUST NOT be downgraded to move.
        assert!(!res.can_move_at(p0.raw(), tmp.raw()));
        assert!(!res.can_move_at(cond.raw(), loop_br.raw()));
        assert!(!res.last_use_nodes.contains_key(&p0.raw()));

        // Iteration-local values NOT live across the back-edge remain movable.
        assert!(res.can_move_at(local_c.raw(), tmp.raw()));
        assert!(res.can_move_at(tmp.raw(), ret.raw()));
    }

    // ------------------------------------------------------------------------
    // Algorithm 2 Tests: Pettis-Hansen Basic Block Chain Merging
    // ------------------------------------------------------------------------

    #[test]
    fn pettis_hansen_sinks_cold_trap_blocks_and_chains_hot_fallthroughs() {
        // b0 -> branch(b1 [Trap], b2 [Hot])
        // b2 -> jump b3 [Hot Return]
        // Expected: b0 -> b2 -> b3 chained as fall-throughs; b1 sunk to tail.
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();
        let b3 = builder.new_block();

        builder.switch_to_block(b0);
        let cond = builder.emit(param_node(0), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b1);
        builder.emit(trap_node(), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b2);
        let v = builder.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
        builder.emit(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b3);
        builder.emit(ret_node(v), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(b0, b1);
        builder.add_edge(b0, b2);
        builder.add_edge(b2, b3);

        let arena = builder.finish(10, 1);
        let plan = plan_pettis_hansen_layout(&arena);

        assert_eq!(plan.ordered_blocks, vec![0, 2, 3, 1]);
        assert_eq!(plan.cold_blocks, vec![1]);
        assert_eq!(plan.fallthrough_edges, 2);
    }

    #[test]
    fn pettis_hansen_prioritizes_loop_body_chain_over_cold_error_exit() {
        // b0 (entry) -> b1 (header)
        // b1 (header) -> b2 (cold Unreachable) | b3 (loop body)
        // b3 (loop body) -> b1 (back-edge) | b4 (exit Return)
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();
        let b3 = builder.new_block();
        let b4 = builder.new_block();

        builder.switch_to_block(b0);
        let cond = builder.emit(param_node(0), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b1);
        builder.emit(branch_node(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b2);
        builder.emit(
            UpqNode::new(
                OpCode::Unreachable,
                term_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        builder.switch_to_block(b3);
        let res_val = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        builder.emit(branch_node(cond, b1, b4), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b4);
        builder.emit(ret_node(res_val), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(b0, b1);
        builder.add_edge(b1, b2);
        builder.add_edge(b1, b3);
        builder.add_edge(b3, b1);
        builder.add_edge(b3, b4);

        let arena = builder.finish(11, 1);
        let plan = plan_pettis_hansen_layout(&arena);

        // Cold block b2 MUST be sunk to the very end, entry b0 first.
        assert_eq!(plan.ordered_blocks.first().copied(), Some(0));
        assert_eq!(plan.ordered_blocks.last().copied(), Some(2));
        assert_eq!(plan.cold_blocks, vec![2]);
        assert!(plan.fallthrough_edges >= 1);
        // Verify deterministic idempotence across repeated invocations.
        assert_eq!(plan, plan_pettis_hansen_layout(&arena));
    }

    // ------------------------------------------------------------------------
    // Algorithm 3 Tests: Cache-Line Affinity & Natural-Alignment Struct Packer
    // ------------------------------------------------------------------------

    #[test]
    fn pack_record_eliminates_internal_padding_and_preserves_ties() {
        let specs = vec![
            FieldSpec {
                name: String::from("flag_a"),
                size_bytes: 1,
                align_bytes: 1,
                hot_weight: 10,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("id_first"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: 10,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("tag"),
                size_bytes: 2,
                align_bytes: 2,
                hot_weight: 10,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("count"),
                size_bytes: 4,
                align_bytes: 4,
                hot_weight: 10,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("id_second"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: 10,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("flag_b"),
                size_bytes: 1,
                align_bytes: 1,
                hot_weight: 10,
                concurrent_write: false,
            },
        ];

        let layout = pack_record_layout(&specs, &[]);

        // Descending alignment: [8, 8, 4, 2, 1, 1] with declaration order on ties.
        let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["id_first", "id_second", "count", "tag", "flag_a", "flag_b"]
        );
        let offsets: Vec<u32> = layout.fields.iter().map(|f| f.offset).collect();
        assert_eq!(offsets, vec![0, 8, 16, 20, 22, 23]);
        assert_eq!(layout.total_size, 24);
        assert_eq!(layout.total_align, 8);
        assert_eq!(layout.padding_bytes, 0);
        assert_eq!(layout.cache_lines, 1);
    }

    #[test]
    fn pack_record_groups_high_affinity_hot_fields_in_same_cache_line() {
        // 10 u64 fields (80 bytes total = 2 cache lines).
        // Fields 0 and 9 are hot and strongly co-accessed; they MUST share cache line 0.
        let mut specs = Vec::new();
        for i in 0..10u32 {
            specs.push(FieldSpec {
                name: format!("f{i}"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: if i == 0 || i == 9 { 100 } else { 5 },
                concurrent_write: false,
            });
        }

        let affinity = vec![(0usize, 9usize, 500u32)];
        let layout = pack_record_layout(&specs, &affinity);

        assert_eq!(layout.total_size, 80);
        assert_eq!(layout.total_align, 8);
        assert_eq!(layout.padding_bytes, 0);
        assert_eq!(layout.cache_lines, 2);

        let mut line_of_f0 = None;
        let mut line_of_f9 = None;
        for f in &layout.fields {
            if f.name == "f0" {
                line_of_f0 = Some(f.cache_line);
            } else if f.name == "f9" {
                line_of_f9 = Some(f.cache_line);
            }
        }
        assert_eq!(line_of_f0, Some(0));
        assert_eq!(line_of_f9, Some(0));
    }

    #[test]
    fn pack_record_isolates_concurrent_write_fields_on_128_byte_boundaries() {
        let specs = vec![
            FieldSpec {
                name: String::from("read_mostly_id"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: 50,
                concurrent_write: false,
            },
            FieldSpec {
                name: String::from("writer_a_seq"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: 100,
                concurrent_write: true,
            },
            FieldSpec {
                name: String::from("writer_b_seq"),
                size_bytes: 8,
                align_bytes: 8,
                hot_weight: 100,
                concurrent_write: true,
            },
        ];

        let layout = pack_record_layout(&specs, &[]);

        assert_eq!(layout.total_align, FALSE_SHARING_ISOLATION_BYTES);
        assert_eq!(layout.fields[0].name, "read_mostly_id");
        assert_eq!(layout.fields[0].offset, 0);

        assert_eq!(layout.fields[1].name, "writer_a_seq");
        assert_eq!(layout.fields[1].offset, 128);
        assert_eq!(layout.fields[1].offset % 128, 0);
        assert!(layout.fields[1].concurrent_write);

        assert_eq!(layout.fields[2].name, "writer_b_seq");
        assert_eq!(layout.fields[2].offset, 256);
        assert_eq!(layout.fields[2].offset % 128, 0);
        assert!(layout.fields[2].concurrent_write);

        assert_eq!(layout.total_size, 384);
        assert_eq!(layout.cache_lines, 6);
    }

    #[test]
    fn empty_inputs_handled_deterministically() {
        let empty_arena = UpqFunctionArena::new(99, 1);
        let liveness = compute_liveness_and_last_uses(&empty_arena);
        assert!(liveness.converged);
        assert!(liveness.live_in.is_empty());
        assert!(liveness.live_out.is_empty());
        assert!(liveness.last_use_nodes.is_empty());

        let plan = plan_pettis_hansen_layout(&empty_arena);
        assert!(plan.ordered_blocks.is_empty());
        assert!(plan.cold_blocks.is_empty());
        assert_eq!(plan.fallthrough_edges, 0);

        let layout = pack_record_layout(&[], &[]);
        assert!(layout.fields.is_empty());
        assert_eq!(layout.total_size, 0);
        assert_eq!(layout.total_align, 1);
        assert_eq!(layout.padding_bytes, 0);
        assert_eq!(layout.cache_lines, 0);
    }
}
