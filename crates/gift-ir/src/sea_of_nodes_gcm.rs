//! Cliff Click's Global Code Motion (GCM) — Schedule-Early / Schedule-Late /
//! Minimum-Loop-Depth Optimal Placement over [`UpqFunctionArena`].
//!
//! Implements the classic Sea-of-Nodes GCM pass (Click, PLDI 1995):
//! 1. Computes the exact dominator tree ([`DomTree`]), per-block dominator
//!    depths ([`compute_dom_depths`]), and exact natural loop nesting depths
//!    ([`compute_natural_loop_depths`]) via back-edge natural loop body
//!    discovery.
//! 2. Classifies every node as pinned ([`is_pinned`]) or floating pure.
//! 3. **Schedule-Early**: places every floating pure node at the deepest
//!    dominating block among all of its operand definitions.
//! 4. **Schedule-Late**: computes the exact dominator-tree lowest common
//!    ancestor ([`dom_lca`]) across all uses of each floating node, attributing
//!    `Phi` uses to their corresponding predecessor basic block.
//! 5. **Best-Block Selection**: walks from `late_block` up the immediate
//!    dominator chain to `early_block`, selecting the block with strictly
//!    minimum `loop_depth` — simultaneously hoisting loop-invariant pure
//!    expressions out of loops and sinking expressions into colder branches
//!    when all uses lie inside one branch.
//! 6. Provides an independent soundness verifier
//!    ([`verify_gcm_dominance_soundness`]) that checks every floating node is
//!    dominated by all operand definitions and dominates all of its uses.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet};

use crate::dom::{CfgView, DomTree};
use crate::module::UpqModule;
use crate::upq::{
    BlockId, BlockSpan, NodeFlags, NodeId, OpCode, OperandEnc, SpanId, UpqFunctionArena, UpqNode,
};

/// Final placement plan and movement statistics produced by [`run_gcm`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct GcmPlan {
    /// Final scheduled `BlockId::raw()` for every node in `arena.nodes`
    /// (`BlockId::NONE.raw()` if a node does not belong to any basic block).
    pub placement: Vec<u32>,
    /// Number of floating nodes hoisted to a block with strictly lower
    /// `loop_depth` than their original block.
    pub hoisted_out_of_loops: usize,
    /// Number of floating nodes sunk into a strictly dominated block at the
    /// same `loop_depth` as their original block.
    pub sunk_into_branches: usize,
    /// Number of pinned (fixed-block) nodes.
    pub pinned_nodes: usize,
    /// Number of floating (schedulable pure) nodes.
    pub floating_nodes: usize,
}

/// Deterministic summary statistics returned by [`apply_gcm_to_function`] and
/// [`apply_gcm_to_module`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct GcmStats {
    /// Number of functions scheduled by Global Code Motion.
    pub functions_scheduled: usize,
    /// Total number of floating pure nodes hoisted to a strictly lower loop depth.
    pub hoisted_out_of_loops: usize,
    /// Total number of floating pure nodes sunk into a strictly dominated branch.
    pub sunk_into_branches: usize,
    /// `true` iff every scheduled function passed [`verify_gcm_dominance_soundness`]
    /// and [`UpqFunctionArena::validate`].
    pub soundness_verified: bool,
}

impl GcmStats {
    /// Accumulates statistics from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.functions_scheduled += other.functions_scheduled;
        self.hoisted_out_of_loops += other.hoisted_out_of_loops;
        self.sunk_into_branches += other.sunk_into_branches;
        self.soundness_verified = self.soundness_verified && other.soundness_verified;
    }
}

/// Directed use edge recorded during Schedule-Late def-use graph construction.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct UseSite {
    /// Index of the using node in `arena.nodes`.
    user_node: u32,
    /// For `OpCode::Phi` uses, the incoming predecessor block on which the
    /// value is consumed; `BlockId::NONE` for all non-`Phi` uses.
    phi_pred_block: BlockId,
}

/// Returns `true` if `node` is pinned to its original basic block and must not
/// be freely rescheduled by Global Code Motion.
///
/// Pinned nodes include:
/// - invalid/unknown opcodes (fail-closed)
/// - terminators (`OpCode::is_terminator` or `NodeFlags::IS_TERMINATOR`)
/// - SSA/control anchors (`Phi`, `Param`, `Nop`)
/// - non-pure / trapping / memory / effect operations (`!OpCode::is_pure`,
///   `EvidenceGet`, `ProofWitness`, `GhostEval`, `CtSelect`)
/// - nodes carrying `IS_CFG_PINNED`, `HAS_UNWIND_EDGE`, `IS_CT_SECRET`,
///   `HAS_COV_HOOK`, `HAS_PROOF_OBL`, `HAS_RES_CONS`, or `IS_DEAD_OR_ERASED`.
#[must_use]
pub fn is_pinned(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return true;
    };
    const PINNED_FLAGS: u16 = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::IS_CT_SECRET
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK
        | NodeFlags::HAS_PROOF_OBL
        | NodeFlags::HAS_RES_CONS
        | NodeFlags::IS_DEAD_OR_ERASED;
    if (node.flags & PINNED_FLAGS) != 0 {
        return true;
    }
    if op.is_terminator() || !op.is_pure() {
        return true;
    }
    matches!(
        op,
        OpCode::Nop
            | OpCode::Param
            | OpCode::Phi
            | OpCode::EvidenceGet
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CtSelect
    )
}

/// Computes the depth of every basic block in `dom` (`dom_depth[entry] == 0`),
/// indexed by `BlockId::index()`. Unreachable blocks receive depth `0`.
#[must_use]
pub fn compute_dom_depths(dom: &DomTree, num_blocks: usize) -> Vec<u32> {
    let mut depths = vec![0u32; num_blocks];
    let entry = dom.entry();
    if !dom.is_reachable(entry) || entry.index() >= num_blocks {
        return depths;
    }

    let mut stack: Vec<(BlockId, u32)> = vec![(entry, 0)];
    while let Some((blk, depth)) = stack.pop() {
        depths[blk.index()] = depth;
        let next_depth = depth.saturating_add(1);
        for &child in dom.dom_children(blk) {
            if child.is_some() && child.index() < num_blocks {
                stack.push((child, next_depth));
            }
        }
    }
    depths
}

/// Computes the exact natural loop nesting depth (`loop_depth[block.index()]`)
/// for every block in `cfg` via back-edge natural loop body discovery.
///
/// For each back-edge `u -> h` where `dom.dominates(h, u)`, all back-edges
/// targeting the same header `h` are merged into one natural loop body via
/// backward predecessor search stopping at `h`, incrementing `loop_depth` for
/// every block in that body.
#[must_use]
pub fn compute_natural_loop_depths(cfg: &CfgView, dom: &DomTree) -> Vec<u32> {
    let num_blocks = cfg.num_blocks();
    let mut loop_depth = vec![0u32; num_blocks];
    if num_blocks == 0 {
        return loop_depth;
    }

    let mut header_back_edges: Vec<Vec<BlockId>> = vec![Vec::new(); num_blocks];
    for &u in dom.rpo() {
        for &h in cfg.succs(u) {
            if dom.dominates(h, u) {
                header_back_edges[h.index()].push(u);
            }
        }
    }

    let mut in_loop = vec![false; num_blocks];
    let mut body: Vec<BlockId> = Vec::new();
    let mut worklist: Vec<BlockId> = Vec::new();

    for (h_idx, back_edges) in header_back_edges.iter().enumerate() {
        if back_edges.is_empty() {
            continue;
        }
        let Ok(h_raw) = u32::try_from(h_idx) else {
            break;
        };
        let header = BlockId(h_raw);

        body.clear();
        worklist.clear();
        in_loop[h_idx] = true;
        body.push(header);

        for &src in back_edges {
            if src.is_some() && src.index() < num_blocks && !in_loop[src.index()] {
                in_loop[src.index()] = true;
                body.push(src);
                worklist.push(src);
            }
        }

        while let Some(cur) = worklist.pop() {
            for &pred in cfg.preds(cur) {
                if dom.is_reachable(pred)
                    && pred.index() < num_blocks
                    && !in_loop[pred.index()]
                {
                    in_loop[pred.index()] = true;
                    body.push(pred);
                    worklist.push(pred);
                }
            }
        }

        for &blk in &body {
            loop_depth[blk.index()] = loop_depth[blk.index()].saturating_add(1);
            in_loop[blk.index()] = false;
        }
    }

    loop_depth
}

/// Computes the exact dominator-tree lowest common ancestor (LCA) of `a` and `b`.
///
/// Treats `BlockId::NONE` as the identity element (`dom_lca(NONE, b) == b`).
#[must_use]
pub fn dom_lca(dom: &DomTree, dom_depth: &[u32], mut a: BlockId, mut b: BlockId) -> BlockId {
    if a.is_none() {
        return b;
    }
    if b.is_none() {
        return a;
    }
    if !dom.is_reachable(a) || !dom.is_reachable(b) {
        return BlockId::NONE;
    }

    while dom_depth[a.index()] > dom_depth[b.index()] {
        a = dom.idom(a);
        if a.is_none() {
            return BlockId::NONE;
        }
    }
    while dom_depth[b.index()] > dom_depth[a.index()] {
        b = dom.idom(b);
        if b.is_none() {
            return BlockId::NONE;
        }
    }
    while a != b {
        a = dom.idom(a);
        b = dom.idom(b);
        if a.is_none() || b.is_none() {
            return BlockId::NONE;
        }
    }
    a
}

/// Runs Cliff Click's Global Code Motion (Schedule-Early, Schedule-Late, and
/// Minimum-Loop-Depth Optimal Placement) over `arena` and returns a [`GcmPlan`].
#[must_use]
pub fn run_gcm(arena: &UpqFunctionArena) -> GcmPlan {
    let num_nodes = arena.node_count();
    let num_blocks = arena.block_count();
    if num_nodes == 0 || num_blocks == 0 {
        return GcmPlan {
            placement: vec![BlockId::NONE.raw(); num_nodes],
            hoisted_out_of_loops: 0,
            sunk_into_branches: 0,
            pinned_nodes: num_nodes,
            floating_nodes: 0,
        };
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let dom_depth = compute_dom_depths(&dom, num_blocks);
    let loop_depth = compute_natural_loop_depths(&cfg, &dom);
    let orig_block = map_nodes_to_blocks(arena);

    let mut pinned = vec![true; num_nodes];
    let mut pinned_nodes = 0usize;
    let mut floating_nodes = 0usize;

    for ((is_pin_slot, &blk), node) in pinned
        .iter_mut()
        .zip(&orig_block)
        .zip(&arena.nodes)
    {
        let node_is_pinned = blk.is_none() || !dom.is_reachable(blk) || is_pinned(node);
        *is_pin_slot = node_is_pinned;
        if node_is_pinned {
            pinned_nodes += 1;
        } else {
            floating_nodes += 1;
        }
    }

    // ------------------------------------------------------------------------
    // Phase 1: Schedule-Early (iterative postorder over def-operand edges)
    // ------------------------------------------------------------------------
    let mut early_block = orig_block.clone();
    // 0 = unvisited, 1 = on stack, 2 = finalized
    let mut early_state = vec![0u8; num_nodes];
    for (state, &is_pin) in early_state.iter_mut().zip(&pinned) {
        if is_pin {
            *state = 2;
        }
    }

    let mut early_stack: Vec<(usize, bool)> = Vec::new();
    let mut operand_buf: Vec<u32> = Vec::new();
    let entry_blk = dom.entry();

    for start_idx in 0..num_nodes {
        if early_state[start_idx] != 0 {
            continue;
        }
        early_stack.push((start_idx, false));
        while let Some((n_idx, expanded)) = early_stack.pop() {
            if expanded {
                let mut deepest = entry_blk;
                operand_buf.clear();
                visit_non_phi_operands(arena, &arena.nodes[n_idx], |op_raw| {
                    operand_buf.push(op_raw);
                });
                for &op_raw in &operand_buf {
                    let op_blk = early_block[op_raw as usize];
                    if dom.is_reachable(op_blk)
                        && dom_depth[op_blk.index()] > dom_depth[deepest.index()]
                    {
                        deepest = op_blk;
                    }
                }
                early_block[n_idx] = deepest;
                early_state[n_idx] = 2;
                continue;
            }

            if early_state[n_idx] != 0 {
                continue;
            }
            early_state[n_idx] = 1;
            early_stack.push((n_idx, true));

            operand_buf.clear();
            visit_non_phi_operands(arena, &arena.nodes[n_idx], |op_raw| {
                operand_buf.push(op_raw);
            });
            for &op_raw in &operand_buf {
                let dep = op_raw as usize;
                if early_state[dep] == 0 {
                    early_stack.push((dep, false));
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Phase 2: Build Use-Lists (attributing Phi uses to predecessor blocks)
    // ------------------------------------------------------------------------
    let mut uses: Vec<Vec<UseSite>> = vec![Vec::new(); num_nodes];
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(b_raw) = u32::try_from(b_idx) else {
            break;
        };
        let b_id = BlockId(b_raw);
        if !dom.is_reachable(b_id) {
            continue;
        }
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(num_nodes);
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Nop || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let Ok(user_raw) = u32::try_from(start + offset) else {
                continue;
            };
            if op == OpCode::Phi {
                visit_phi_incoming(arena, &cfg, b_id, node, |pred_blk, val_raw| {
                    if dom.is_reachable(pred_blk) {
                        uses[val_raw as usize].push(UseSite {
                            user_node: user_raw,
                            phi_pred_block: pred_blk,
                        });
                    }
                });
            } else {
                visit_non_phi_operands(arena, node, |val_raw| {
                    uses[val_raw as usize].push(UseSite {
                        user_node: user_raw,
                        phi_pred_block: BlockId::NONE,
                    });
                });
            }
        }
    }

    // ------------------------------------------------------------------------
    // Phase 3: Schedule-Late & Best-Block Selection (users before defs)
    // ------------------------------------------------------------------------
    let mut best_block = orig_block.clone();
    let mut late_state = vec![0u8; num_nodes];
    for (state, &is_pin) in late_state.iter_mut().zip(&pinned) {
        if is_pin {
            *state = 2;
        }
    }

    let mut late_stack: Vec<(usize, bool)> = Vec::new();
    for start_idx in 0..num_nodes {
        if late_state[start_idx] != 0 {
            continue;
        }
        late_stack.push((start_idx, false));
        while let Some((n_idx, expanded)) = late_stack.pop() {
            if expanded {
                let mut lca = BlockId::NONE;
                for &use_site in &uses[n_idx] {
                    let use_blk = if use_site.phi_pred_block.is_some() {
                        use_site.phi_pred_block
                    } else {
                        best_block[use_site.user_node as usize]
                    };
                    if dom.is_reachable(use_blk) {
                        lca = dom_lca(&dom, &dom_depth, lca, use_blk);
                    }
                }

                let early = early_block[n_idx];
                if lca.is_none() || !dom.dominates(early, lca) {
                    // Unused pure expression or non-dominating malformed IR: keep original.
                    best_block[n_idx] = orig_block[n_idx];
                } else {
                    // Walk from `lca` up the immediate-dominator chain to `early`,
                    // picking the block with strictly minimum `loop_depth`.
                    // Because updates require strict `<`, ties remain at the deepest
                    // (latest) block, sinking into colder branches automatically.
                    let mut best = lca;
                    let mut cur = lca;
                    loop {
                        if loop_depth[cur.index()] < loop_depth[best.index()] {
                            best = cur;
                        }
                        if cur == early {
                            break;
                        }
                        let parent = dom.idom(cur);
                        if parent.is_none() {
                            break;
                        }
                        cur = parent;
                    }
                    best_block[n_idx] = best;
                }
                late_state[n_idx] = 2;
                continue;
            }

            if late_state[n_idx] != 0 {
                continue;
            }
            late_state[n_idx] = 1;
            late_stack.push((n_idx, true));

            for &use_site in &uses[n_idx] {
                if use_site.phi_pred_block.is_none() {
                    let user = use_site.user_node as usize;
                    if late_state[user] == 0 {
                        late_stack.push((user, false));
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Phase 4: Collect Placement Vector & Movement Counters
    // ------------------------------------------------------------------------
    let mut placement = Vec::with_capacity(num_nodes);
    let mut hoisted_out_of_loops = 0usize;
    let mut sunk_into_branches = 0usize;

    for ((&is_pin, &orig), &placed) in pinned.iter().zip(&orig_block).zip(&best_block) {
        placement.push(placed.raw());

        if !is_pin && orig.is_some() && placed.is_some() && placed != orig {
            if loop_depth[placed.index()] < loop_depth[orig.index()] {
                hoisted_out_of_loops += 1;
            } else if dom.strictly_dominates(orig, placed) {
                sunk_into_branches += 1;
            }
        }
    }

    GcmPlan {
        placement,
        hoisted_out_of_loops,
        sunk_into_branches,
        pinned_nodes,
        floating_nodes,
    }
}

/// Independently verifies dominance soundness of `plan` against `arena`:
/// - `plan.placement.len() == arena.node_count()`
/// - Every pinned or unreachable node stays in its original block
/// - Every reachable floating node is placed in a reachable block
/// - Every reachable floating node is dominated by all of its operand
///   definitions (in their planned blocks)
/// - Every reachable floating node dominates all of its uses (using the
///   corresponding predecessor block for `Phi` uses and the user's planned
///   block for all non-`Phi` uses).
#[must_use]
pub fn verify_gcm_dominance_soundness(arena: &UpqFunctionArena, plan: &GcmPlan) -> bool {
    let num_nodes = arena.node_count();
    if plan.placement.len() != num_nodes {
        return false;
    }
    if arena.block_count() == 0 {
        return plan.placement.iter().all(|&b| b == BlockId::NONE.raw());
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let orig_block = map_nodes_to_blocks(arena);

    let mut is_floating_reachable = vec![false; num_nodes];

    for (((is_float_slot, &orig), &placed_raw), node) in is_floating_reachable
        .iter_mut()
        .zip(&orig_block)
        .zip(&plan.placement)
        .zip(&arena.nodes)
    {
        let placed = BlockId(placed_raw);
        if orig.is_none() || !dom.is_reachable(orig) {
            if placed != orig {
                return false;
            }
            continue;
        }
        if !dom.is_reachable(placed) {
            return false;
        }
        if is_pinned(node) {
            if placed != orig {
                return false;
            }
        } else {
            *is_float_slot = true;
        }
    }

    // 1. Every floating node must be dominated by all of its operand defs.
    for ((&is_float, &placed_raw), node) in is_floating_reachable
        .iter()
        .zip(&plan.placement)
        .zip(&arena.nodes)
    {
        if !is_float {
            continue;
        }
        let node_blk = BlockId(placed_raw);
        let mut all_defs_dominate = true;
        visit_non_phi_operands(arena, node, |op_raw| {
            let def_blk = BlockId(plan.placement[op_raw as usize]);
            if !dom.dominates(def_blk, node_blk) {
                all_defs_dominate = false;
            }
        });
        if !all_defs_dominate {
            return false;
        }
    }

    // 2. Every floating node must dominate all of its uses (including Phi pred edges).
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(b_raw) = u32::try_from(b_idx) else {
            break;
        };
        let b_id = BlockId(b_raw);
        if !dom.is_reachable(b_id) {
            continue;
        }
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(num_nodes);
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Nop || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let user_idx = start + offset;
            let mut valid = true;
            if op == OpCode::Phi {
                visit_phi_incoming(arena, &cfg, b_id, node, |pred_blk, val_raw| {
                    let val_idx = val_raw as usize;
                    if is_floating_reachable[val_idx] && dom.is_reachable(pred_blk) {
                        let def_blk = BlockId(plan.placement[val_idx]);
                        if !dom.dominates(def_blk, pred_blk) {
                            valid = false;
                        }
                    }
                });
            } else {
                let user_blk = BlockId(plan.placement[user_idx]);
                visit_non_phi_operands(arena, node, |val_raw| {
                    let val_idx = val_raw as usize;
                    if is_floating_reachable[val_idx] {
                        let def_blk = BlockId(plan.placement[val_idx]);
                        if !dom.dominates(def_blk, user_blk) {
                            valid = false;
                        }
                    }
                });
            }
            if !valid {
                return false;
            }
        }
    }

    true
}

/// Computes Cliff Click's Global Code Motion schedule ([`GcmPlan`]) over
/// `arena` without mutating it.
#[must_use]
pub fn schedule_gcm(arena: &UpqFunctionArena) -> GcmPlan {
    run_gcm(arena)
}

/// Runs Global Code Motion ([`schedule_gcm`]) on `arena`, verifies dominance
/// soundness via [`verify_gcm_dominance_soundness`], and safely applies the
/// verified schedule to `arena` (reordering floating pure nodes within and
/// across blocks in topological def-before-use order and marking hoisted nodes
/// with [`NodeFlags::IS_LOOP_INVARIANT`]) while preserving CFG structure and
/// [`UpqFunctionArena::validate`].
pub fn apply_gcm_to_function(arena: &mut UpqFunctionArena) -> GcmStats {
    let plan = schedule_gcm(arena);
    let soundness_verified = verify_gcm_dominance_soundness(arena, &plan);
    if !soundness_verified || !arena.validate() {
        return GcmStats {
            functions_scheduled: 1,
            hoisted_out_of_loops: 0,
            sunk_into_branches: 0,
            soundness_verified: false,
        };
    }

    let num_nodes = arena.node_count();
    let num_blocks = arena.block_count();
    if num_nodes == 0 || num_blocks == 0 {
        return GcmStats {
            functions_scheduled: 1,
            hoisted_out_of_loops: 0,
            sunk_into_branches: 0,
            soundness_verified: true,
        };
    }

    let cfg = build_cfg_from_arena(arena);
    let dom = DomTree::compute(&cfg);
    let loop_depth = compute_natural_loop_depths(&cfg, &dom);
    let orig_block = map_nodes_to_blocks(arena);

    let any_moved = plan.hoisted_out_of_loops > 0 || plan.sunk_into_branches > 0;
    if any_moved
        && let Some(candidate) =
            try_apply_gcm_reorder(arena, &plan, &dom, &loop_depth, &orig_block)
        && candidate.validate()
    {
        *arena = candidate;
        return GcmStats {
            functions_scheduled: 1,
            hoisted_out_of_loops: plan.hoisted_out_of_loops,
            sunk_into_branches: plan.sunk_into_branches,
            soundness_verified: true,
        };
    }

    update_block_metadata_and_flags(arena, &plan, &dom, &loop_depth, &orig_block);

    GcmStats {
        functions_scheduled: 1,
        hoisted_out_of_loops: plan.hoisted_out_of_loops,
        sunk_into_branches: plan.sunk_into_branches,
        soundness_verified: arena.validate(),
    }
}

/// Applies Global Code Motion ([`apply_gcm_to_function`]) to every function
/// arena in `module` and returns aggregated deterministic [`GcmStats`].
pub fn apply_gcm_to_module(module: &mut UpqModule) -> GcmStats {
    let mut total = GcmStats {
        functions_scheduled: 0,
        hoisted_out_of_loops: 0,
        sunk_into_branches: 0,
        soundness_verified: true,
    };
    for func in &mut module.functions {
        let stats = apply_gcm_to_function(func);
        total.merge(stats);
    }
    total
}

// ============================================================================
// Internal IR Reordering & Operand Remapping Helpers
// ============================================================================

fn is_terminator_node(node: &UpqNode) -> bool {
    (node.flags & NodeFlags::IS_TERMINATOR) != 0
        || node.opcode().is_some_and(OpCode::is_terminator)
}

fn remap_node_id(raw: u32, old_to_new: &[u32]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    old_to_new.get(raw as usize).copied().unwrap_or(raw)
}

fn append_remapped_ext_slice(
    old_ext: &[u32],
    new_ext: &mut Vec<u32>,
    offset: u32,
    len: u32,
    old_to_new: &[u32],
) -> Option<(u32, u32)> {
    let start = offset as usize;
    let end = start.checked_add(len as usize)?;
    let slice = old_ext.get(start..end)?;
    let new_off = u32::try_from(new_ext.len()).ok()?;
    let new_len = u32::try_from(slice.len()).ok()?;
    new_ext.extend(slice.iter().map(|&raw| remap_node_id(raw, old_to_new)));
    Some((new_off, new_len))
}

fn remap_node_operands(
    node: &mut UpqNode,
    old_ext: &[u32],
    new_ext: &mut Vec<u32>,
    old_to_new: &[u32],
) -> Option<()> {
    let Some(op) = node.opcode() else {
        return Some(());
    };
    let enc = node.meta_decoded().operand_enc();
    if enc == OperandEnc::Imm64 {
        return Some(());
    }

    match op {
        OpCode::Nop
        | OpCode::Param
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

        OpCode::Phi => {
            if enc == OperandEnc::ExtSlice {
                let start = node.a as usize;
                let end = start.checked_add(node.b as usize)?;
                let slice = old_ext.get(start..end)?;
                let new_off = u32::try_from(new_ext.len()).ok()?;
                let new_len = u32::try_from(slice.len()).ok()?;
                let (pairs, rem) = slice.as_chunks::<2>();
                for &[pred_raw, val_raw] in pairs {
                    new_ext.push(pred_raw);
                    new_ext.push(remap_node_id(val_raw, old_to_new));
                }
                new_ext.extend_from_slice(rem);
                node.a = new_off;
                node.b = new_len;
            } else {
                node.a = remap_node_id(node.a, old_to_new);
                node.b = remap_node_id(node.b, old_to_new);
                node.c = remap_node_id(node.c, old_to_new);
            }
        }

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
            node.a = remap_node_id(node.a, old_to_new);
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
            node.a = remap_node_id(node.a, old_to_new);
            node.b = remap_node_id(node.b, old_to_new);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            node.a = remap_node_id(node.a, old_to_new);
            node.b = remap_node_id(node.b, old_to_new);
            node.c = remap_node_id(node.c, old_to_new);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                let (new_off, new_len) =
                    append_remapped_ext_slice(old_ext, new_ext, node.b, node.c, old_to_new)?;
                node.b = new_off;
                node.c = new_len;
            } else {
                node.b = remap_node_id(node.b, old_to_new);
                node.c = remap_node_id(node.c, old_to_new);
            }
        }

        OpCode::CallIndirect => {
            node.a = remap_node_id(node.a, old_to_new);
            if enc == OperandEnc::ExtSlice {
                let (new_off, new_len) =
                    append_remapped_ext_slice(old_ext, new_ext, node.b, node.c, old_to_new)?;
                node.b = new_off;
                node.c = new_len;
            } else {
                node.b = remap_node_id(node.b, old_to_new);
                node.c = remap_node_id(node.c, old_to_new);
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                let (new_off, new_len) =
                    append_remapped_ext_slice(old_ext, new_ext, node.a, node.b, old_to_new)?;
                node.a = new_off;
                node.b = new_len;
            } else {
                node.a = remap_node_id(node.a, old_to_new);
                node.b = remap_node_id(node.b, old_to_new);
                node.c = remap_node_id(node.c, old_to_new);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                let (new_off, new_len) =
                    append_remapped_ext_slice(old_ext, new_ext, node.a, node.b, old_to_new)?;
                node.a = new_off;
                node.b = new_len;
            } else {
                node.b = remap_node_id(node.b, old_to_new);
            }
        }
    }

    Some(())
}

/// Topologically orders the non-prologue, non-terminator nodes assigned to a
/// single basic block so that every intra-block SSA def precedes its uses and
/// all pinned nodes retain their original relative order.
fn topo_sort_block_body(arena: &UpqFunctionArena, body: &[usize]) -> Option<Vec<usize>> {
    let m = body.len();
    if m <= 1 {
        return Some(body.to_vec());
    }

    let mut local_pos: BTreeMap<usize, usize> = BTreeMap::new();
    for (pos, &old_idx) in body.iter().enumerate() {
        local_pos.insert(old_idx, pos);
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut in_deg: Vec<usize> = vec![0; m];

    for (pos, &old_idx) in body.iter().enumerate() {
        visit_non_phi_operands(arena, &arena.nodes[old_idx], |op_raw| {
            if let Some(&def_pos) = local_pos.get(&(op_raw as usize))
                && def_pos != pos
            {
                adj[def_pos].push(pos);
                in_deg[pos] += 1;
            }
        });
    }

    let mut prev_pinned: Option<usize> = None;
    for (pos, &old_idx) in body.iter().enumerate() {
        if is_pinned(&arena.nodes[old_idx]) {
            if let Some(prev) = prev_pinned {
                adj[prev].push(pos);
                in_deg[pos] += 1;
            }
            prev_pinned = Some(pos);
        }
    }

    let mut ready: BTreeSet<usize> = BTreeSet::new();
    for (pos, &deg) in in_deg.iter().enumerate() {
        if deg == 0 {
            ready.insert(pos);
        }
    }

    let mut ordered = Vec::with_capacity(m);
    while let Some(pos) = ready.pop_first() {
        ordered.push(body[pos]);
        for &next in &adj[pos] {
            in_deg[next] -= 1;
            if in_deg[next] == 0 {
                ready.insert(next);
            }
        }
    }

    if ordered.len() == m {
        Some(ordered)
    } else {
        None
    }
}

/// Transactionally builds a reordered [`UpqFunctionArena`] according to `plan`,
/// returning `None` if any structural precondition fails.
fn try_apply_gcm_reorder(
    arena: &UpqFunctionArena,
    plan: &GcmPlan,
    dom: &DomTree,
    loop_depth: &[u32],
    orig_block: &[BlockId],
) -> Option<UpqFunctionArena> {
    let num_nodes = arena.node_count();
    let num_blocks = arena.block_count();
    if plan.placement.len() != num_nodes {
        return None;
    }
    if plan.placement.iter().any(|&b| (b as usize) >= num_blocks) {
        return None;
    }
    if arena
        .nodes
        .iter()
        .any(|n| n.meta_decoded().operand_enc() == OperandEnc::VecDesc)
    {
        return None;
    }

    // Verify block spans cleanly partition `0..num_nodes`.
    let mut coverage = vec![0u8; num_nodes];
    for span in &arena.block_spans {
        let start = span.node_start as usize;
        let end = start.checked_add(span.node_len as usize)?;
        if end > num_nodes {
            return None;
        }
        for slot in &mut coverage[start..end] {
            if *slot != 0 {
                return None;
            }
            *slot = 1;
        }
    }
    if coverage.contains(&0) {
        return None;
    }

    let mut prologues: Vec<Vec<usize>> = vec![Vec::new(); num_blocks];
    let mut bodies: Vec<Vec<usize>> = vec![Vec::new(); num_blocks];
    let mut terminators: Vec<Vec<usize>> = vec![Vec::new(); num_blocks];

    for (idx, node) in arena.nodes.iter().enumerate() {
        let target_b = plan.placement[idx] as usize;
        if matches!(node.opcode(), Some(OpCode::Param | OpCode::Phi)) {
            prologues[target_b].push(idx);
        } else if is_terminator_node(node) {
            terminators[target_b].push(idx);
        } else {
            bodies[target_b].push(idx);
        }
    }

    let mut new_order: Vec<usize> = Vec::with_capacity(num_nodes);
    let mut new_block_spans: Vec<BlockSpan> = Vec::with_capacity(num_blocks);

    for b_idx in 0..num_blocks {
        let node_start = u32::try_from(new_order.len()).ok()?;
        new_order.extend_from_slice(&prologues[b_idx]);
        let sorted_body = topo_sort_block_body(arena, &bodies[b_idx])?;
        new_order.extend_from_slice(&sorted_body);
        new_order.extend_from_slice(&terminators[b_idx]);
        let node_len = u32::try_from(new_order.len() - node_start as usize).ok()?;

        let mut span = arena.block_spans[b_idx];
        span.node_start = node_start;
        span.node_len = node_len;
        let b_raw = u32::try_from(b_idx).ok()?;
        span.idom = dom.idom(BlockId(b_raw));
        let depth_u16 = u16::try_from(loop_depth[b_idx]).unwrap_or(u16::MAX);
        span.loop_depth_and_flags =
            (span.loop_depth_and_flags & 0xFFFF_0000) | u32::from(depth_u16);
        new_block_spans.push(span);
    }

    if new_order.len() != num_nodes {
        return None;
    }

    let mut old_to_new = vec![NodeId::NONE.raw(); num_nodes];
    for (new_idx, &old_idx) in new_order.iter().enumerate() {
        old_to_new[old_idx] = u32::try_from(new_idx).ok()?;
    }

    let mut new_nodes = Vec::with_capacity(num_nodes);
    let mut new_types = Vec::with_capacity(num_nodes);
    let mut new_debug_spans = Vec::with_capacity(num_nodes);
    let mut new_ext_operands = arena.ext_operands.clone();

    for &old_idx in &new_order {
        let mut node = arena.nodes[old_idx];
        remap_node_operands(
            &mut node,
            &arena.ext_operands,
            &mut new_ext_operands,
            &old_to_new,
        )?;

        let orig = orig_block[old_idx];
        let placed = BlockId(plan.placement[old_idx]);
        if !is_pinned(&node)
            && orig.is_some()
            && placed.is_some()
            && loop_depth[placed.index()] < loop_depth[orig.index()]
        {
            node.flags = (node.flags | NodeFlags::IS_LOOP_INVARIANT) & NodeFlags::VALID_MASK;
        }

        new_nodes.push(node);
        new_types.push(arena.types[old_idx]);
        new_debug_spans.push(arena.debug_spans[old_idx]);
    }

    let mut new_quant_weights = arena.quant_weights.clone();
    for w in &mut new_quant_weights {
        w.node = NodeId(remap_node_id(w.node.raw(), &old_to_new));
    }
    let mut new_res_cons = arena.res_cons.clone();
    for r in &mut new_res_cons {
        r.node = NodeId(remap_node_id(r.node.raw(), &old_to_new));
    }
    let mut new_proof_obls = arena.proof_obls.clone();
    for p in &mut new_proof_obls {
        p.node = NodeId(remap_node_id(p.node.raw(), &old_to_new));
    }
    let mut new_unwind_edges = arena.unwind_edges.clone();
    for u in &mut new_unwind_edges {
        u.node = NodeId(remap_node_id(u.node.raw(), &old_to_new));
        if u.handler_node.is_some() {
            u.handler_node = NodeId(remap_node_id(u.handler_node.raw(), &old_to_new));
        }
    }
    let mut new_cov_hooks = arena.cov_hooks.clone();
    for c in &mut new_cov_hooks {
        c.node = NodeId(remap_node_id(c.node.raw(), &old_to_new));
        if c.span_id.is_some() {
            c.span_id = SpanId(remap_node_id(c.span_id.raw(), &old_to_new));
        }
    }

    Some(UpqFunctionArena {
        spine_epoch: arena.spine_epoch.saturating_add(1),
        fn_def_id: arena.fn_def_id,
        nodes: new_nodes,
        ext_operands: new_ext_operands,
        block_spans: new_block_spans,
        types: new_types,
        quant_weights: new_quant_weights,
        res_cons: new_res_cons,
        debug_spans: new_debug_spans,
        proof_obls: new_proof_obls,
        unwind_edges: new_unwind_edges,
        cov_hooks: new_cov_hooks,
    })
}

fn update_block_metadata_and_flags(
    arena: &mut UpqFunctionArena,
    plan: &GcmPlan,
    dom: &DomTree,
    loop_depth: &[u32],
    orig_block: &[BlockId],
) {
    for (b_idx, span) in arena.block_spans.iter_mut().enumerate() {
        if let Ok(b_raw) = u32::try_from(b_idx) {
            span.idom = dom.idom(BlockId(b_raw));
        }
        let depth_u16 = u16::try_from(loop_depth[b_idx]).unwrap_or(u16::MAX);
        span.loop_depth_and_flags =
            (span.loop_depth_and_flags & 0xFFFF_0000) | u32::from(depth_u16);
    }
    for ((node, &orig), &placed_raw) in arena
        .nodes
        .iter_mut()
        .zip(orig_block)
        .zip(&plan.placement)
    {
        let placed = BlockId(placed_raw);
        if !is_pinned(node)
            && orig.is_some()
            && placed.is_some()
            && loop_depth[placed.index()] < loop_depth[orig.index()]
        {
            node.flags = (node.flags | NodeFlags::IS_LOOP_INVARIANT) & NodeFlags::VALID_MASK;
        }
    }
}

// ============================================================================
// Internal CFG, Block-Mapping, and Operand Extraction Helpers
// ============================================================================

/// Maps every node index in `arena.nodes` to its owning [`BlockId`].
fn map_nodes_to_blocks(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let num_nodes = arena.node_count();
    let mut orig_block = vec![BlockId::NONE; num_nodes];
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(b_raw) = u32::try_from(b_idx) else {
            break;
        };
        let b_id = BlockId(b_raw);
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(num_nodes);
        for slot in &mut orig_block[start..end] {
            *slot = b_id;
        }
    }
    orig_block
}

/// Builds a [`CfgView`] directly from `arena.block_spans`, preferring explicit
/// `succ_start`/`succ_len` slices in `ext_operands` and falling back to
/// `Jump`/`Branch` terminator operands when `succ_len == 0`.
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

/// Visits every `(pred_block, value_node_raw)` incoming pair of an `OpCode::Phi`.
fn visit_phi_incoming(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    phi_block: BlockId,
    node: &UpqNode,
    mut visit: impl FnMut(BlockId, u32),
) {
    let num_blocks = arena.block_count();
    let num_nodes = arena.node_count();
    let enc = node.meta_decoded().operand_enc();

    if enc == OperandEnc::ExtSlice {
        if let Some(slice) = arena.ext_slice(node.a, node.b) {
            for &[pred_raw, val_raw] in slice.as_chunks::<2>().0 {
                if (pred_raw as usize) < num_blocks
                    && val_raw != NodeId::NONE.raw()
                    && (val_raw as usize) < num_nodes
                {
                    visit(BlockId(pred_raw), val_raw);
                }
            }
        }
    } else {
        let preds = cfg.preds(phi_block);
        for (slot_idx, raw) in [node.a, node.b, node.c].into_iter().enumerate() {
            if raw == NodeId::NONE.raw() || (raw as usize) >= num_nodes {
                continue;
            }
            let pred_blk = preds.get(slot_idx).copied().unwrap_or(phi_block);
            visit(pred_blk, raw);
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
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

    const TY_I64: TypeId = TypeId(1);
    const TY_BOOL: TypeId = TypeId(2);
    const TY_UNIT: TypeId = TypeId::UNIT;

    fn inline_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn ext_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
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

    fn param_node(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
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

    fn bin_pure(op: OpCode, a: NodeId, b: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a.raw(),
            b.raw(),
            0,
        )
    }

    fn store_node(addr: NodeId, val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Store,
            inline_meta(),
            NodeFlags::EMPTY,
            addr.raw(),
            val.raw(),
            0,
        )
    }

    fn load_node(addr: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Load,
            inline_meta(),
            NodeFlags::EMPTY,
            addr.raw(),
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

    fn push_phi_ext(
        arena: &mut UpqFunctionArena,
        incoming: &[(BlockId, NodeId)],
        ty: TypeId,
    ) -> NodeId {
        let mut flat = Vec::with_capacity(incoming.len() * 2);
        for &(pred, val) in incoming {
            flat.push(pred.raw());
            flat.push(val.raw());
        }
        let (off, len) = arena.push_ext_operands(&flat);
        let node = UpqNode::new(
            OpCode::Phi,
            ext_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            off,
            len,
            0,
        );
        arena.push_node(node, ty, DebugSpan::DUMMY)
    }

    fn finalize_block(
        arena: &mut UpqFunctionArena,
        node_start: usize,
        succs: &[BlockId],
        preds: &[BlockId],
    ) -> BlockId {
        let node_len = arena.node_count() - node_start;
        let (succ_start, succ_len) = if succs.is_empty() {
            (0, 0)
        } else {
            let raw: Vec<u32> = succs.iter().map(|b| b.raw()).collect();
            arena.push_ext_operands(&raw)
        };
        let (pred_start, pred_len) = if preds.is_empty() {
            (0, 0)
        } else {
            let raw: Vec<u32> = preds.iter().map(|b| b.raw()).collect();
            arena.push_ext_operands(&raw)
        };
        let mut span = BlockSpan::new(node_start as u32, node_len as u32);
        span.succ_start = succ_start;
        span.succ_len = succ_len;
        span.pred_start = pred_start;
        span.pred_len = pred_len;
        arena.push_block(span)
    }

    #[test]
    fn gcm_hoists_loop_invariant_pure_chain_out_of_loop() {
        // CFG:
        //   B0 (preheader, depth 0) -> B1 (header, depth 1)
        //   B1 -> B2 (body, depth 1), B3 (exit, depth 0)
        //   B2 -> B1 (back-edge)
        let mut arena = UpqFunctionArena::new(1, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        arena.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1], &[]);

        let b1_start = arena.node_count();
        arena.push_node(branch_node(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b2, b3], &[b0, b2]);

        let b2_start = arena.node_count();
        let inv1 = arena.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let inv2 = arena.push_node(bin_pure(OpCode::IMul, inv1, p0), TY_I64, DebugSpan::DUMMY);
        let st = arena.push_node(store_node(p1, inv2), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b1], &[b1]);

        let b3_start = arena.node_count();
        arena.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1]);

        let cfg = build_cfg_from_arena(&arena);
        let dom = DomTree::compute(&cfg);
        let depths = compute_natural_loop_depths(&cfg, &dom);
        assert_eq!(depths, vec![0, 1, 1, 0]);

        let plan = run_gcm(&arena);
        assert_eq!(plan.placement[inv1.index()], b0.raw());
        assert_eq!(plan.placement[inv2.index()], b0.raw());
        assert_eq!(plan.placement[st.index()], b2.raw());
        assert_eq!(plan.hoisted_out_of_loops, 2);
        assert_eq!(plan.sunk_into_branches, 0);
        assert_eq!(plan.floating_nodes, 2);
        assert!(verify_gcm_dominance_soundness(&arena, &plan));
    }

    #[test]
    fn gcm_sinks_pure_expression_into_colder_branch() {
        // CFG: Diamond B0 -> {B1, B2} -> B3
        let mut arena = UpqFunctionArena::new(2, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        // B0 defines `cold_expr` which is ONLY used inside B1.
        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let cold_expr = arena.push_node(bin_pure(OpCode::IMul, p0, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1, b2], &[]);

        // B1 (only consumer of `cold_expr`)
        let b1_start = arena.node_count();
        let st = arena.push_node(store_node(p0, cold_expr), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b3], &[b0]);

        // B2 (does not use `cold_expr`)
        let b2_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b3], &[b0]);

        // B3
        let b3_start = arena.node_count();
        arena.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1, b2]);

        let plan = run_gcm(&arena);
        assert_eq!(plan.placement[cold_expr.index()], b1.raw());
        assert_eq!(plan.placement[st.index()], b1.raw());
        assert_eq!(plan.hoisted_out_of_loops, 0);
        assert_eq!(plan.sunk_into_branches, 1);
        assert!(verify_gcm_dominance_soundness(&arena, &plan));
    }

    #[test]
    fn gcm_phi_predecessor_lca_sinks_single_pred_and_keeps_multi_pred_at_lca() {
        // CFG: Diamond B0 -> {B1, B2} -> B3
        //   - `only_b1` defined in B0, used ONLY by Phi in B3 along edge B1 -> B3
        //     => must sink to B1 (predecessor block, NOT B3!).
        //   - `both_preds` defined in B0, used by Phi in B3 along BOTH B1 -> B3 and B2 -> B3
        //     => dom_lca(B1, B2) == B0, so must remain in B0!
        let mut arena = UpqFunctionArena::new(3, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let only_b1 = arena.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let both_preds = arena.push_node(bin_pure(OpCode::IMul, p0, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1, b2], &[]);

        let b1_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b3], &[b0]);

        let b2_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b3], &[b0]);

        let b3_start = arena.node_count();
        let phi1 = push_phi_ext(&mut arena, &[(b1, only_b1), (b2, p0)], TY_I64);
        let phi2 = push_phi_ext(&mut arena, &[(b1, both_preds), (b2, both_preds)], TY_I64);
        let sum = arena.push_node(bin_pure(OpCode::IAdd, phi1, phi2), TY_I64, DebugSpan::DUMMY);
        arena.push_node(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1, b2]);

        let plan = run_gcm(&arena);
        assert_eq!(plan.placement[only_b1.index()], b1.raw());
        assert_eq!(plan.placement[both_preds.index()], b0.raw());
        assert_eq!(plan.placement[sum.index()], b3.raw());
        assert_eq!(plan.sunk_into_branches, 1);
        assert_eq!(plan.hoisted_out_of_loops, 0);
        assert!(verify_gcm_dominance_soundness(&arena, &plan));
    }

    #[test]
    fn gcm_respects_pinned_nodes_and_security_or_unwind_flags() {
        let mut arena = UpqFunctionArena::new(4, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        arena.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1], &[]);

        let b1_start = arena.node_count();
        arena.push_node(branch_node(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b2, b3], &[b0, b2]);

        let b2_start = arena.node_count();
        let ld = arena.push_node(load_node(p0), TY_I64, DebugSpan::DUMMY);
        let ct_secret_add = arena.push_node(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_CT_SECRET),
                p0.raw(),
                p1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let unwind_add = arena.push_node(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::HAS_UNWIND_EDGE),
                p0.raw(),
                p1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cfg_pinned_add = arena.push_node(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_CFG_PINNED),
                p0.raw(),
                p1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let floating_add =
            arena.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, ld), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, ct_secret_add), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, unwind_add), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, cfg_pinned_add), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, floating_add), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b1], &[b1]);

        let b3_start = arena.node_count();
        arena.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1]);

        assert!(is_pinned(&arena.nodes[ld.index()]));
        assert!(is_pinned(&arena.nodes[ct_secret_add.index()]));
        assert!(is_pinned(&arena.nodes[unwind_add.index()]));
        assert!(is_pinned(&arena.nodes[cfg_pinned_add.index()]));
        assert!(!is_pinned(&arena.nodes[floating_add.index()]));

        let plan = run_gcm(&arena);
        assert_eq!(plan.placement[ld.index()], b2.raw());
        assert_eq!(plan.placement[ct_secret_add.index()], b2.raw());
        assert_eq!(plan.placement[unwind_add.index()], b2.raw());
        assert_eq!(plan.placement[cfg_pinned_add.index()], b2.raw());
        assert_eq!(plan.placement[floating_add.index()], b0.raw());
        assert_eq!(plan.hoisted_out_of_loops, 1);
        assert!(verify_gcm_dominance_soundness(&arena, &plan));
    }

    #[test]
    fn gcm_nested_loops_hoist_to_exact_outermost_valid_depth() {
        // CFG:
        //   B0 (depth 0) -> B1 (outer header, depth 1)
        //   B1 -> B2 (inner header/body, depth 2), B3 (exit, depth 0)
        //   B2 -> B2 (inner back-edge), B1 (outer back-edge)
        let mut arena = UpqFunctionArena::new(5, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let c1 = arena.push_node(const_i64(1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1], &[]);

        let b1_start = arena.node_count();
        let outer_ld = arena.push_node(load_node(p0), TY_I64, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b2, b3], &[b0, b2]);

        let b2_start = arena.node_count();
        // Depends only on B0 params/const -> hoists from depth 2 to B0 (depth 0).
        let outer_inv = arena.push_node(bin_pure(OpCode::IAdd, p0, c1), TY_I64, DebugSpan::DUMMY);
        // Depends on `outer_ld` pinned in B1 -> hoists from depth 2 to B1 (depth 1).
        let inner_inv =
            arena.push_node(bin_pure(OpCode::IMul, outer_ld, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(store_node(p0, outer_inv), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(store_node(p1, inner_inv), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b2, b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b2, b1], &[b1, b2]);

        let b3_start = arena.node_count();
        arena.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1]);

        let cfg = build_cfg_from_arena(&arena);
        let dom = DomTree::compute(&cfg);
        let depths = compute_natural_loop_depths(&cfg, &dom);
        assert_eq!(depths, vec![0, 1, 2, 0]);

        let plan = run_gcm(&arena);
        assert_eq!(plan.placement[outer_inv.index()], b0.raw());
        assert_eq!(plan.placement[inner_inv.index()], b1.raw());
        assert_eq!(plan.hoisted_out_of_loops, 2);
        assert!(verify_gcm_dominance_soundness(&arena, &plan));
    }

    #[test]
    fn verify_gcm_dominance_soundness_detects_invalid_placements() {
        let mut arena = UpqFunctionArena::new(6, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let expr = arena.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1, b2], &[]);

        let b1_start = arena.node_count();
        arena.push_node(store_node(p0, expr), TY_UNIT, DebugSpan::DUMMY);
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b3], &[b0]);

        let b2_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b3], &[b0]);

        let b3_start = arena.node_count();
        arena.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1, b2]);

        let valid_plan = run_gcm(&arena);
        assert!(verify_gcm_dominance_soundness(&arena, &valid_plan));

        // Tamper 1: move `expr` into sibling branch B2 (does not dominate use in B1).
        let mut bad_use_dom = valid_plan.clone();
        bad_use_dom.placement[expr.index()] = b2.raw();
        assert!(!verify_gcm_dominance_soundness(&arena, &bad_use_dom));

        // Tamper 2: move pinned `Param` p0 into B1.
        let mut bad_pinned = valid_plan.clone();
        bad_pinned.placement[p0.index()] = b1.raw();
        assert!(!verify_gcm_dominance_soundness(&arena, &bad_pinned));

        // Tamper 3: wrong placement vector length.
        let mut bad_len = valid_plan;
        bad_len.placement.pop();
        assert!(!verify_gcm_dominance_soundness(&arena, &bad_len));
    }

    #[test]
    fn apply_gcm_to_module_hoists_sinks_and_preserves_validity() {
        // Function 1: loop-invariant pure chain in B2 hoisted to preheader B0.
        let mut fn_hoist = UpqFunctionArena::new(10, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = fn_hoist.node_count();
        let p0 = fn_hoist.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = fn_hoist.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = fn_hoist.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        fn_hoist.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_hoist, b0_start, &[b1], &[]);

        let b1_start = fn_hoist.node_count();
        fn_hoist.push_node(branch_node(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_hoist, b1_start, &[b2, b3], &[b0, b2]);

        let b2_start = fn_hoist.node_count();
        let inv1 = fn_hoist.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let inv2 = fn_hoist.push_node(bin_pure(OpCode::IMul, inv1, p0), TY_I64, DebugSpan::DUMMY);
        fn_hoist.push_node(store_node(p1, inv2), TY_UNIT, DebugSpan::DUMMY);
        fn_hoist.push_node(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_hoist, b2_start, &[b1], &[b1]);

        let b3_start = fn_hoist.node_count();
        fn_hoist.push_node(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_hoist, b3_start, &[], &[b1]);

        // Function 2: cold expression in B0 sunk into single-consumer branch B1.
        let mut fn_sink = UpqFunctionArena::new(11, 1);
        let s0_start = fn_sink.node_count();
        let sp0 = fn_sink.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let sp1 = fn_sink.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let scond = fn_sink.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let cold_expr =
            fn_sink.push_node(bin_pure(OpCode::IMul, sp0, sp1), TY_I64, DebugSpan::DUMMY);
        fn_sink.push_node(branch_node(scond, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_sink, s0_start, &[b1, b2], &[]);

        let s1_start = fn_sink.node_count();
        fn_sink.push_node(store_node(sp0, cold_expr), TY_UNIT, DebugSpan::DUMMY);
        fn_sink.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_sink, s1_start, &[b3], &[b0]);

        let s2_start = fn_sink.node_count();
        fn_sink.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_sink, s2_start, &[b3], &[b0]);

        let s3_start = fn_sink.node_count();
        fn_sink.push_node(ret_node(sp0), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut fn_sink, s3_start, &[], &[b1, b2]);

        let mut module = UpqModule::new("gcm_module_test");
        module.functions.push(fn_hoist);
        module.functions.push(fn_sink);

        let stats = apply_gcm_to_module(&mut module);
        assert_eq!(stats.functions_scheduled, 2);
        assert_eq!(stats.hoisted_out_of_loops, 2);
        assert_eq!(stats.sunk_into_branches, 1);
        assert!(stats.soundness_verified);

        assert!(module.functions[0].validate());
        assert!(module.functions[1].validate());

        // Function 0: B0 grew from 4 to 6 nodes (inv1, inv2 hoisted before Jump); B2 shrank to 2.
        assert_eq!(module.functions[0].block_spans[0].node_len, 6);
        assert_eq!(module.functions[0].block_spans[2].node_len, 2);
        let b0_nodes = module.functions[0].block_nodes(b0).expect("B0 exists");
        assert_eq!(b0_nodes[3].opcode(), Some(OpCode::IAdd));
        assert_eq!(b0_nodes[4].opcode(), Some(OpCode::IMul));
        assert_ne!(b0_nodes[3].flags & NodeFlags::IS_LOOP_INVARIANT, 0);
        assert_ne!(b0_nodes[4].flags & NodeFlags::IS_LOOP_INVARIANT, 0);
        assert_eq!(b0_nodes[5].opcode(), Some(OpCode::Jump));

        // Function 1: B0 shrank from 5 to 4 nodes; B1 grew from 2 to 3 with IMul before Store.
        assert_eq!(module.functions[1].block_spans[0].node_len, 4);
        assert_eq!(module.functions[1].block_spans[1].node_len, 3);
        let s1_nodes = module.functions[1].block_nodes(b1).expect("B1 exists");
        assert_eq!(s1_nodes[0].opcode(), Some(OpCode::IMul));
        assert_eq!(s1_nodes[1].opcode(), Some(OpCode::Store));
        assert_eq!(s1_nodes[2].opcode(), Some(OpCode::Jump));

        // Idempotence: a second module-wide GCM pass moves 0 nodes and stays valid.
        let second = apply_gcm_to_module(&mut module);
        assert_eq!(second.functions_scheduled, 2);
        assert_eq!(second.hoisted_out_of_loops, 0);
        assert_eq!(second.sunk_into_branches, 0);
        assert!(second.soundness_verified);
        assert!(module.functions[0].validate());
        assert!(module.functions[1].validate());
    }

    #[test]
    fn apply_gcm_to_function_remaps_phi_ext_slice_and_stays_valid() {
        let mut arena = UpqFunctionArena::new(12, 1);
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        let b2 = BlockId(2);
        let b3 = BlockId(3);

        let b0_start = arena.node_count();
        let p0 = arena.push_node(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = arena.push_node(param_node(1), TY_I64, DebugSpan::DUMMY);
        let cond = arena.push_node(param_node(2), TY_BOOL, DebugSpan::DUMMY);
        let only_b1 = arena.push_node(bin_pure(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let both_preds = arena.push_node(bin_pure(OpCode::IMul, p0, p1), TY_I64, DebugSpan::DUMMY);
        arena.push_node(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b0_start, &[b1, b2], &[]);

        let b1_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b1_start, &[b3], &[b0]);

        let b2_start = arena.node_count();
        arena.push_node(jump_node(b3), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b2_start, &[b3], &[b0]);

        let b3_start = arena.node_count();
        let phi1 = push_phi_ext(&mut arena, &[(b1, only_b1), (b2, p0)], TY_I64);
        let phi2 = push_phi_ext(&mut arena, &[(b1, both_preds), (b2, both_preds)], TY_I64);
        let sum = arena.push_node(bin_pure(OpCode::IAdd, phi1, phi2), TY_I64, DebugSpan::DUMMY);
        arena.push_node(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
        finalize_block(&mut arena, b3_start, &[], &[b1, b2]);

        let stats = apply_gcm_to_function(&mut arena);
        assert_eq!(stats.functions_scheduled, 1);
        assert_eq!(stats.hoisted_out_of_loops, 0);
        assert_eq!(stats.sunk_into_branches, 1);
        assert!(stats.soundness_verified);
        assert!(arena.validate());

        // B1 now contains the sunk IAdd followed by Jump.
        let b1_nodes = arena.block_nodes(b1).expect("B1 exists");
        assert_eq!(b1_nodes.len(), 2);
        assert_eq!(b1_nodes[0].opcode(), Some(OpCode::IAdd));
        assert_eq!(b1_nodes[1].opcode(), Some(OpCode::Jump));

        let recheck = schedule_gcm(&arena);
        assert!(verify_gcm_dominance_soundness(&arena, &recheck));
        assert_eq!(recheck.hoisted_out_of_loops, 0);
        assert_eq!(recheck.sunk_into_branches, 0);
    }
}
