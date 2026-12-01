//! Cliff Click's Global Code Motion (GCM) — Schedule-Early / Schedule-Late /
//! Minimum-Loop-Depth Optimal Placement over [`UpqFunctionArena`].
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::dom::{CfgView, DomTree};
use crate::module::UpqModule;
use crate::unified_kernel::node_operand_ids;
use crate::upq::{
    BlockId, BlockSpan, NodeFlags, NodeId, OpCode, OperandEnc, SpanId, UpqFunctionArena, UpqNode,
};

/// Final placement plan and movement statistics produced by [`run_gcm`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct GcmPlan {
    /// Final scheduled `BlockId::raw()` for every node (`BlockId::NONE.raw()` if unassigned).
    pub placement: Vec<u32>,
    /// Floating nodes hoisted to a block with strictly lower `loop_depth`.
    pub hoisted_out_of_loops: usize,
    /// Floating nodes sunk into a strictly dominated block at the same `loop_depth`.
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
    /// Total floating pure nodes hoisted to a strictly lower loop depth.
    pub hoisted_out_of_loops: usize,
    /// Total floating pure nodes sunk into a strictly dominated branch.
    pub sunk_into_branches: usize,
    /// `true` iff every scheduled function passed [`verify_gcm_dominance_soundness`]
    /// and [`UpqFunctionArena::validate`].
    pub soundness_verified: bool,
}

impl GcmStats {
    fn single(
        hoisted_out_of_loops: usize,
        sunk_into_branches: usize,
        soundness_verified: bool,
    ) -> Self {
        Self {
            functions_scheduled: 1,
            hoisted_out_of_loops,
            sunk_into_branches,
            soundness_verified,
        }
    }

    /// Accumulates statistics from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.functions_scheduled += other.functions_scheduled;
        self.hoisted_out_of_loops += other.hoisted_out_of_loops;
        self.sunk_into_branches += other.sunk_into_branches;
        self.soundness_verified = self.soundness_verified && other.soundness_verified;
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct UseSite {
    user_node: u32,
    phi_pred_block: BlockId,
}

impl UseSite {
    fn block(self, user_block: impl FnOnce(usize) -> BlockId) -> BlockId {
        if self.phi_pred_block.is_some() {
            self.phi_pred_block
        } else {
            user_block(self.user_node as usize)
        }
    }
}

struct GcmAnalysis {
    cfg: CfgView,
    dom: DomTree,
    dom_depth: Vec<u32>,
    loop_depth: Vec<u32>,
    orig_block: Vec<BlockId>,
}

impl GcmAnalysis {
    fn build(arena: &UpqFunctionArena) -> Self {
        let cfg = build_cfg_from_arena(arena);
        let dom = DomTree::compute(&cfg);
        let dom_depth = compute_dom_depths(&dom, arena.block_count());
        let loop_depth = compute_natural_loop_depths(&cfg, &dom);
        let orig_block = map_nodes_to_blocks(arena);
        Self {
            cfg,
            dom,
            dom_depth,
            loop_depth,
            orig_block,
        }
    }

    fn node_pinned(&self, orig: BlockId, node: &UpqNode) -> bool {
        orig.is_none() || !self.dom.is_reachable(orig) || is_pinned(node)
    }
}

/// Returns `true` if `node` is pinned to its original basic block and must not
/// be freely rescheduled by Global Code Motion.
#[must_use]
pub fn is_pinned(node: &UpqNode) -> bool {
    const PINNED_FLAGS: u16 = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::IS_CT_SECRET
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK
        | NodeFlags::HAS_PROOF_OBL
        | NodeFlags::HAS_RES_CONS
        | NodeFlags::IS_DEAD_OR_ERASED;
    let Some(op) = node.opcode() else { return true };
    (node.flags & PINNED_FLAGS) != 0
        || op.is_terminator()
        || !op.is_pure()
        || matches!(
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
    let mut stack = vec![(entry, 0u32)];
    while let Some((blk, depth)) = stack.pop() {
        depths[blk.index()] = depth;
        let next = depth.saturating_add(1);
        stack.extend(
            dom.dom_children(blk)
                .iter()
                .copied()
                .filter(|c| c.is_some() && c.index() < num_blocks)
                .map(|c| (c, next)),
        );
    }
    depths
}

/// Computes the exact natural loop nesting depth (`loop_depth[block.index()]`)
/// for every block in `cfg` via back-edge natural loop body discovery.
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
    let mut body = Vec::new();
    for (h_idx, back_edges) in header_back_edges.iter().enumerate() {
        if back_edges.is_empty() {
            continue;
        }
        let Ok(h_raw) = u32::try_from(h_idx) else {
            break;
        };
        body.clear();
        in_loop[h_idx] = true;
        body.push(BlockId(h_raw));

        for &src in back_edges {
            if src.is_some() && src.index() < num_blocks && !in_loop[src.index()] {
                in_loop[src.index()] = true;
                body.push(src);
            }
        }
        let mut wi = 1;
        while wi < body.len() {
            let cur = body[wi];
            wi += 1;
            for &pred in cfg.preds(cur) {
                if dom.is_reachable(pred)
                    && pred.is_some()
                    && pred.index() < num_blocks
                    && !in_loop[pred.index()]
                {
                    in_loop[pred.index()] = true;
                    body.push(pred);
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
    while a != b {
        match dom_depth[a.index()].cmp(&dom_depth[b.index()]) {
            Ordering::Greater => a = dom.idom(a),
            Ordering::Less => b = dom.idom(b),
            Ordering::Equal => (a, b) = (dom.idom(a), dom.idom(b)),
        }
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
    if num_nodes == 0 || arena.block_count() == 0 {
        return GcmPlan {
            placement: vec![BlockId::NONE.raw(); num_nodes],
            pinned_nodes: num_nodes,
            ..GcmPlan::default()
        };
    }
    run_gcm_with(arena, &GcmAnalysis::build(arena))
}

fn run_gcm_with(arena: &UpqFunctionArena, ctx: &GcmAnalysis) -> GcmPlan {
    let num_nodes = arena.node_count();
    let pinned: Vec<bool> = ctx
        .orig_block
        .iter()
        .zip(&arena.nodes)
        .map(|(&b, n)| ctx.node_pinned(b, n))
        .collect();
    let pinned_nodes = pinned.iter().filter(|&&p| p).count();
    let floating_nodes = num_nodes - pinned_nodes;

    // Phase 1: Schedule-Early (deepest dominating operand definition).
    let mut early_block = ctx.orig_block.clone();
    let entry_blk = ctx.dom.entry();
    let (mut dep_buf, mut fin_buf) = (Vec::new(), Vec::new());
    postorder_floating(
        &pinned,
        |n_idx, deps| {
            collect_non_phi_operands(arena, &arena.nodes[n_idx], &mut dep_buf);
            deps.extend(dep_buf.iter().map(|&raw| raw as usize));
        },
        |n_idx| {
            let mut deepest = entry_blk;
            collect_non_phi_operands(arena, &arena.nodes[n_idx], &mut fin_buf);
            for &op_raw in &fin_buf {
                let op_blk = early_block[op_raw as usize];
                if ctx.dom.is_reachable(op_blk)
                    && ctx.dom_depth[op_blk.index()] > ctx.dom_depth[deepest.index()]
                {
                    deepest = op_blk;
                }
            }
            early_block[n_idx] = deepest;
        },
    );

    // Phase 2: Build use-lists (attributing Phi uses to predecessor blocks).
    let mut uses: Vec<Vec<UseSite>> = vec![Vec::new(); num_nodes];
    for_each_reachable_use(arena, &ctx.cfg, &ctx.dom, |site, val_raw| {
        uses[val_raw as usize].push(site)
    });

    // Phase 3: Schedule-Late & minimum-loop-depth best-block selection.
    let mut best_block = ctx.orig_block.clone();
    postorder_floating(
        &pinned,
        |n_idx, deps| {
            deps.extend(
                uses[n_idx]
                    .iter()
                    .filter(|s| s.phi_pred_block.is_none())
                    .map(|s| s.user_node as usize),
            );
        },
        |n_idx| {
            let mut lca = BlockId::NONE;
            for &site in &uses[n_idx] {
                let use_blk = site.block(|u| best_block[u]);
                if ctx.dom.is_reachable(use_blk) {
                    lca = dom_lca(&ctx.dom, &ctx.dom_depth, lca, use_blk);
                }
            }
            let early = early_block[n_idx];
            best_block[n_idx] = if lca.is_none() || !ctx.dom.dominates(early, lca) {
                ctx.orig_block[n_idx]
            } else {
                select_best_block(&ctx.dom, &ctx.loop_depth, early, lca)
            };
        },
    );

    // Phase 4: Collect placement vector and movement counters.
    let mut placement = Vec::with_capacity(num_nodes);
    let (mut hoisted_out_of_loops, mut sunk_into_branches) = (0usize, 0usize);
    for ((&is_pin, &orig), &placed) in pinned.iter().zip(&ctx.orig_block).zip(&best_block) {
        placement.push(placed.raw());
        if !is_pin && orig.is_some() && placed.is_some() && placed != orig {
            if ctx.loop_depth[placed.index()] < ctx.loop_depth[orig.index()] {
                hoisted_out_of_loops += 1;
            } else if ctx.dom.strictly_dominates(orig, placed) {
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

/// Independently verifies dominance soundness of `plan` against `arena`.
#[must_use]
pub fn verify_gcm_dominance_soundness(arena: &UpqFunctionArena, plan: &GcmPlan) -> bool {
    if plan.placement.len() != arena.node_count() {
        return false;
    }
    if arena.block_count() == 0 {
        return plan.placement.iter().all(|&b| b == BlockId::NONE.raw());
    }
    verify_with(arena, plan, &GcmAnalysis::build(arena))
}

fn verify_with(arena: &UpqFunctionArena, plan: &GcmPlan, ctx: &GcmAnalysis) -> bool {
    let num_nodes = arena.node_count();
    if plan.placement.len() != num_nodes {
        return false;
    }

    let mut is_floating = vec![false; num_nodes];
    for (((slot, &orig), &placed_raw), node) in is_floating
        .iter_mut()
        .zip(&ctx.orig_block)
        .zip(&plan.placement)
        .zip(&arena.nodes)
    {
        let placed = BlockId(placed_raw);
        if ctx.node_pinned(orig, node) {
            if placed != orig {
                return false;
            }
        } else if !ctx.dom.is_reachable(placed) {
            return false;
        } else {
            *slot = true;
        }
    }

    // 1. Every floating node must be dominated by all of its operand definitions.
    let mut operand_buf = Vec::new();
    for ((&is_float, &placed_raw), node) in
        is_floating.iter().zip(&plan.placement).zip(&arena.nodes)
    {
        if !is_float {
            continue;
        }
        let node_blk = BlockId(placed_raw);
        collect_non_phi_operands(arena, node, &mut operand_buf);
        if operand_buf.iter().any(|&op_raw| {
            !ctx.dom
                .dominates(BlockId(plan.placement[op_raw as usize]), node_blk)
        }) {
            return false;
        }
    }

    // 2. Every floating node must dominate all of its uses (including Phi pred edges).
    let mut valid = true;
    for_each_reachable_use(arena, &ctx.cfg, &ctx.dom, |site, val_raw| {
        let val_idx = val_raw as usize;
        if is_floating[val_idx] {
            valid &= ctx.dom.dominates(
                BlockId(plan.placement[val_idx]),
                site.block(|u| BlockId(plan.placement[u])),
            );
        }
    });
    valid
}

/// Computes Cliff Click's Global Code Motion schedule ([`GcmPlan`]) over `arena`.
#[must_use]
pub fn schedule_gcm(arena: &UpqFunctionArena) -> GcmPlan {
    run_gcm(arena)
}

/// Runs Global Code Motion on `arena`, verifies dominance soundness, and safely
/// applies the verified schedule while preserving CFG structure and validation.
pub fn apply_gcm_to_function(arena: &mut UpqFunctionArena) -> GcmStats {
    if arena.node_count() == 0 || arena.block_count() == 0 {
        return GcmStats::single(0, 0, arena.validate());
    }
    let ctx = GcmAnalysis::build(arena);
    let plan = run_gcm_with(arena, &ctx);
    if !verify_with(arena, &plan, &ctx) || !arena.validate() {
        return GcmStats::single(0, 0, false);
    }
    if (plan.hoisted_out_of_loops > 0 || plan.sunk_into_branches > 0)
        && let Some(candidate) = try_apply_gcm_reorder(arena, &plan, &ctx)
        && candidate.validate()
    {
        *arena = candidate;
        return GcmStats::single(plan.hoisted_out_of_loops, plan.sunk_into_branches, true);
    }
    update_block_metadata_and_flags(arena, &plan, &ctx);
    GcmStats::single(0, 0, arena.validate())
}

/// Applies Global Code Motion to every function arena in `module`.
pub fn apply_gcm_to_module(module: &mut UpqModule) -> GcmStats {
    let mut total = GcmStats {
        soundness_verified: true,
        ..GcmStats::default()
    };
    for func in &mut module.functions {
        total.merge(apply_gcm_to_function(func));
    }
    total
}

// ============================================================================
// Internal Scheduling, Reordering & Operand Remapping Helpers
// ============================================================================

fn postorder_floating(
    pinned: &[bool],
    mut push_deps: impl FnMut(usize, &mut Vec<usize>),
    mut on_finish: impl FnMut(usize),
) {
    let mut state: Vec<u8> = pinned.iter().map(|&p| u8::from(p) * 2).collect();
    let (mut stack, mut deps) = (Vec::new(), Vec::new());

    for start_idx in 0..pinned.len() {
        if state[start_idx] != 0 {
            continue;
        }
        stack.push((start_idx, false));
        while let Some((n_idx, expanded)) = stack.pop() {
            if expanded {
                on_finish(n_idx);
                state[n_idx] = 2;
            } else if state[n_idx] == 0 {
                state[n_idx] = 1;
                stack.push((n_idx, true));
                deps.clear();
                push_deps(n_idx, &mut deps);
                stack.extend(deps.iter().filter(|&&d| state[d] == 0).map(|&d| (d, false)));
            }
        }
    }
}

fn select_best_block(dom: &DomTree, loop_depth: &[u32], early: BlockId, lca: BlockId) -> BlockId {
    let (mut best, mut cur) = (lca, lca);
    while cur.is_some() {
        if loop_depth[cur.index()] < loop_depth[best.index()] {
            best = cur;
        }
        if cur == early {
            break;
        }
        cur = dom.idom(cur);
    }
    best
}

fn is_terminator_node(node: &UpqNode) -> bool {
    (node.flags & NodeFlags::IS_TERMINATOR) != 0 || node.opcode().is_some_and(OpCode::is_terminator)
}

fn remap_node_id(raw: u32, old_to_new: &[u32]) -> u32 {
    if raw == NodeId::NONE.raw() {
        raw
    } else {
        old_to_new.get(raw as usize).copied().unwrap_or(raw)
    }
}

fn remap_ext_pair(
    old_ext: &[u32],
    new_ext: &mut Vec<u32>,
    off: &mut u32,
    len: &mut u32,
    old_to_new: &[u32],
    phi_pairs: bool,
) -> Option<()> {
    let start = *off as usize;
    let slice = old_ext.get(start..start.checked_add(*len as usize)?)?;
    *off = u32::try_from(new_ext.len()).ok()?;
    *len = u32::try_from(slice.len()).ok()?;
    if phi_pairs {
        let (pairs, rem) = slice.as_chunks::<2>();
        for &[pred_raw, val_raw] in pairs {
            new_ext.extend_from_slice(&[pred_raw, remap_node_id(val_raw, old_to_new)]);
        }
        new_ext.extend_from_slice(rem);
    } else {
        new_ext.extend(slice.iter().map(|&raw| remap_node_id(raw, old_to_new)));
    }
    Some(())
}

fn remap_node_operands(
    node: &mut UpqNode,
    old_ext: &[u32],
    new_ext: &mut Vec<u32>,
    old_to_new: &[u32],
) -> Option<()> {
    use OpCode as O;
    const A: u8 = 1;
    const B: u8 = 2;
    const C: u8 = 4;
    const EXT_AB: u8 = 8;
    const EXT_BC: u8 = 16;
    const PHI_EXT: u8 = 32;

    let Some(op) = node.opcode() else {
        return Some(());
    };
    let enc = node.meta_decoded().operand_enc();
    if enc == OperandEnc::Imm64 {
        return Some(());
    }
    let ext = enc == OperandEnc::ExtSlice;
    let mask = match op {
        O::Nop
        | O::Param
        | O::Jump
        | O::Trap
        | O::Unreachable
        | O::ConstInt
        | O::ConstFloat
        | O::ConstBool
        | O::ConstSym
        | O::ConstUnit
        | O::ZeroInit
        | O::StackSlot
        | O::Fence
        | O::EvidenceGet
        | O::EvidencePop
        | O::EpochBarrier
        | O::CostTick
        | O::PotentialShift => 0,

        O::Branch
        | O::Switch
        | O::Return
        | O::SExt
        | O::ZExt
        | O::Trunc
        | O::BitCast
        | O::IntToFloat
        | O::FloatToInt
        | O::INeg
        | O::FNeg
        | O::BitNot
        | O::Load
        | O::FieldAddr
        | O::BorrowShared
        | O::BorrowMut
        | O::EndLoan
        | O::Alloc
        | O::Dup
        | O::Drop
        | O::DropReuse
        | O::CowCheck
        | O::TupleProj
        | O::StructProj
        | O::EnumTag
        | O::EnumPayload
        | O::SliceLen
        | O::EffResume
        | O::EffAbort
        | O::ClosureEnv
        | O::Assert
        | O::Assume
        | O::ProofWitness
        | O::GhostEval
        | O::CtDeclassify
        | O::ZoneBridge
        | O::VecSplat
        | O::VecLoad
        | O::VecReduce => A,

        O::IAdd
        | O::ISub
        | O::IMul
        | O::IDivS
        | O::IDivU
        | O::IRemS
        | O::IRemU
        | O::FAdd
        | O::FSub
        | O::FMul
        | O::FDiv
        | O::FRem
        | O::BitAnd
        | O::BitOr
        | O::BitXor
        | O::Shl
        | O::ShrU
        | O::ShrS
        | O::ICmp
        | O::FCmp
        | O::Store
        | O::IndexAddr
        | O::SliceNew
        | O::SliceGet
        | O::EvidencePush
        | O::VecStore
        | O::VecBinOp
        | O::VecShuffle => A | B,

        O::Select | O::CtSelect | O::MemCopy | O::ReuseConstruct | O::SliceSet => A | B | C,
        O::Phi => {
            if ext {
                PHI_EXT
            } else {
                A | B | C
            }
        }
        O::Call | O::TailCall | O::EffPerform | O::EffHandle => {
            if ext {
                EXT_BC
            } else {
                B | C
            }
        }
        O::CallIndirect => A | if ext { EXT_BC } else { B | C },
        O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew => {
            if ext {
                EXT_AB
            } else {
                A | B | C
            }
        }
        O::EnumNew => {
            if ext {
                EXT_AB
            } else {
                B
            }
        }
    };

    if (mask & A) != 0 {
        node.a = remap_node_id(node.a, old_to_new);
    }
    if (mask & B) != 0 {
        node.b = remap_node_id(node.b, old_to_new);
    }
    if (mask & C) != 0 {
        node.c = remap_node_id(node.c, old_to_new);
    }
    if (mask & EXT_AB) != 0 {
        remap_ext_pair(
            old_ext,
            new_ext,
            &mut node.a,
            &mut node.b,
            old_to_new,
            false,
        )?;
    }
    if (mask & EXT_BC) != 0 {
        remap_ext_pair(
            old_ext,
            new_ext,
            &mut node.b,
            &mut node.c,
            old_to_new,
            false,
        )?;
    }
    if (mask & PHI_EXT) != 0 {
        remap_ext_pair(old_ext, new_ext, &mut node.a, &mut node.b, old_to_new, true)?;
    }
    Some(())
}

fn topo_sort_block_body(arena: &UpqFunctionArena, body: &[usize]) -> Option<Vec<usize>> {
    let m = body.len();
    if m <= 1 {
        return Some(body.to_vec());
    }

    let local_pos: BTreeMap<usize, usize> = body
        .iter()
        .enumerate()
        .map(|(pos, &idx)| (idx, pos))
        .collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut in_deg = vec![0usize; m];
    let mut operand_buf = Vec::new();
    let mut prev_pinned: Option<usize> = None;
    let mut add_edge = |u: usize, v: usize| {
        adj[u].push(v);
        in_deg[v] += 1;
    };

    for (pos, &old_idx) in body.iter().enumerate() {
        let node = &arena.nodes[old_idx];
        collect_non_phi_operands(arena, node, &mut operand_buf);
        for &op_raw in &operand_buf {
            if let Some(&def_pos) = local_pos.get(&(op_raw as usize))
                && def_pos != pos
            {
                add_edge(def_pos, pos);
            }
        }
        if is_pinned(node) {
            if let Some(prev) = prev_pinned {
                add_edge(prev, pos);
            }
            prev_pinned = Some(pos);
        }
    }

    let mut ready: BTreeSet<usize> = in_deg
        .iter()
        .enumerate()
        .filter_map(|(pos, &deg)| (deg == 0).then_some(pos))
        .collect();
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
    (ordered.len() == m).then_some(ordered)
}

fn stamp_block_meta(span: &mut BlockSpan, b_idx: usize, dom: &DomTree, loop_depth: &[u32]) {
    if let Ok(b_raw) = u32::try_from(b_idx) {
        span.idom = dom.idom(BlockId(b_raw));
    }
    let depth_u16 = u16::try_from(loop_depth[b_idx]).unwrap_or(u16::MAX);
    span.loop_depth_and_flags = (span.loop_depth_and_flags & 0xFFFF_0000) | u32::from(depth_u16);
}

fn mark_hoisted_if_needed(node: &mut UpqNode, orig: BlockId, placed: BlockId, loop_depth: &[u32]) {
    if !is_pinned(node)
        && orig.is_some()
        && placed.is_some()
        && loop_depth[placed.index()] < loop_depth[orig.index()]
    {
        node.flags = (node.flags | NodeFlags::IS_LOOP_INVARIANT) & NodeFlags::VALID_MASK;
    }
}

fn remap_cloned<T: Clone>(src: &[T], f: impl FnMut(&mut T)) -> Vec<T> {
    let mut out = src.to_vec();
    out.iter_mut().for_each(f);
    out
}

fn try_apply_gcm_reorder(
    arena: &UpqFunctionArena,
    plan: &GcmPlan,
    ctx: &GcmAnalysis,
) -> Option<UpqFunctionArena> {
    let (num_nodes, num_blocks) = (arena.node_count(), arena.block_count());
    if plan.placement.len() != num_nodes
        || plan.placement.iter().any(|&b| (b as usize) >= num_blocks)
        || arena
            .nodes
            .iter()
            .any(|n| n.meta_decoded().operand_enc() == OperandEnc::VecDesc)
    {
        return None;
    }

    let mut coverage = vec![0u8; num_nodes];
    for span in &arena.block_spans {
        let start = span.node_start as usize;
        let end = start.checked_add(span.node_len as usize)?;
        if end > num_nodes || coverage[start..end].contains(&1) {
            return None;
        }
        coverage[start..end].fill(1);
    }
    if coverage.contains(&0) {
        return None;
    }

    let [mut prologues, mut bodies, mut terminators] =
        std::array::from_fn(|_| vec![Vec::new(); num_blocks]);
    for (idx, node) in arena.nodes.iter().enumerate() {
        let b = plan.placement[idx] as usize;
        if matches!(node.opcode(), Some(OpCode::Param | OpCode::Phi)) {
            prologues[b].push(idx);
        } else if is_terminator_node(node) {
            terminators[b].push(idx);
        } else {
            bodies[b].push(idx);
        }
    }

    let (mut new_order, mut new_block_spans) = (
        Vec::with_capacity(num_nodes),
        Vec::with_capacity(num_blocks),
    );
    for b_idx in 0..num_blocks {
        let node_start = u32::try_from(new_order.len()).ok()?;
        new_order.extend_from_slice(&prologues[b_idx]);
        new_order.extend_from_slice(&topo_sort_block_body(arena, &bodies[b_idx])?);
        new_order.extend_from_slice(&terminators[b_idx]);
        let mut span = arena.block_spans[b_idx];
        span.node_start = node_start;
        span.node_len = u32::try_from(new_order.len() - node_start as usize).ok()?;
        stamp_block_meta(&mut span, b_idx, &ctx.dom, &ctx.loop_depth);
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
    let mut new_ext_operands = arena.ext_operands.clone();
    for &old_idx in &new_order {
        let mut node = arena.nodes[old_idx];
        remap_node_operands(
            &mut node,
            &arena.ext_operands,
            &mut new_ext_operands,
            &old_to_new,
        )?;
        mark_hoisted_if_needed(
            &mut node,
            ctx.orig_block[old_idx],
            BlockId(plan.placement[old_idx]),
            &ctx.loop_depth,
        );
        new_nodes.push(node);
    }

    let remap_id = |id: NodeId| NodeId(remap_node_id(id.raw(), &old_to_new));
    Some(UpqFunctionArena {
        spine_epoch: arena.spine_epoch.saturating_add(1),
        fn_def_id: arena.fn_def_id,
        nodes: new_nodes,
        ext_operands: new_ext_operands,
        block_spans: new_block_spans,
        types: new_order.iter().map(|&i| arena.types[i]).collect(),
        quant_weights: remap_cloned(&arena.quant_weights, |w| w.node = remap_id(w.node)),
        res_cons: remap_cloned(&arena.res_cons, |r| r.node = remap_id(r.node)),
        debug_spans: new_order.iter().map(|&i| arena.debug_spans[i]).collect(),
        proof_obls: remap_cloned(&arena.proof_obls, |p| p.node = remap_id(p.node)),
        unwind_edges: remap_cloned(&arena.unwind_edges, |u| {
            u.node = remap_id(u.node);
            if u.handler_node.is_some() {
                u.handler_node = remap_id(u.handler_node);
            }
        }),
        cov_hooks: remap_cloned(&arena.cov_hooks, |c| {
            c.node = remap_id(c.node);
            if c.span_id.is_some() {
                c.span_id = SpanId(remap_node_id(c.span_id.raw(), &old_to_new));
            }
        }),
    })
}

fn update_block_metadata_and_flags(
    arena: &mut UpqFunctionArena,
    plan: &GcmPlan,
    ctx: &GcmAnalysis,
) {
    for (b_idx, span) in arena.block_spans.iter_mut().enumerate() {
        stamp_block_meta(span, b_idx, &ctx.dom, &ctx.loop_depth);
    }
    for ((node, &orig), &placed_raw) in arena
        .nodes
        .iter_mut()
        .zip(&ctx.orig_block)
        .zip(&plan.placement)
    {
        mark_hoisted_if_needed(node, orig, BlockId(placed_raw), &ctx.loop_depth);
    }
}

// ============================================================================
// Internal CFG, Block-Mapping, and Operand Extraction Helpers
// ============================================================================

fn iter_blocks(arena: &UpqFunctionArena) -> impl Iterator<Item = (BlockId, &BlockSpan)> {
    arena
        .block_spans
        .iter()
        .enumerate()
        .map_while(|(i, s)| u32::try_from(i).ok().map(|r| (BlockId(r), s)))
}

fn block_range(span: &BlockSpan, num_nodes: usize) -> Range<usize> {
    let start = (span.node_start as usize).min(num_nodes);
    start..start.saturating_add(span.node_len as usize).min(num_nodes)
}

fn map_nodes_to_blocks(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let num_nodes = arena.node_count();
    let mut orig_block = vec![BlockId::NONE; num_nodes];
    for (b_id, span) in iter_blocks(arena) {
        orig_block[block_range(span, num_nodes)].fill(b_id);
    }
    orig_block
}

fn build_cfg_from_arena(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_count();
    let mut cfg = CfgView::new(
        num_blocks,
        if num_blocks > 0 {
            BlockId(0)
        } else {
            BlockId::NONE
        },
    );

    for (src, span) in iter_blocks(arena) {
        if span.succ_len > 0 {
            if let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len) {
                for &dst in succs.iter().filter(|&&d| (d as usize) < num_blocks) {
                    cfg.add_edge(src, BlockId(dst));
                }
            }
        } else if let Some(nodes) = arena.block_nodes(src)
            && let Some(term) = nodes.last()
            && let Some(op) = term.opcode()
        {
            let targets = match op {
                OpCode::Jump => [Some(term.a), None],
                OpCode::Branch => [Some(term.b), Some(term.c)],
                _ => [None, None],
            };
            for dst in targets
                .into_iter()
                .flatten()
                .filter(|&d| (d as usize) < num_blocks)
            {
                cfg.add_edge(src, BlockId(dst));
            }
        }
    }
    cfg
}

fn visit_phi_incoming(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    phi_block: BlockId,
    node: &UpqNode,
    mut visit: impl FnMut(BlockId, u32),
) {
    let (num_blocks, num_nodes) = (arena.block_count(), arena.node_count());
    if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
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
            if raw != NodeId::NONE.raw() && (raw as usize) < num_nodes {
                visit(preds.get(slot_idx).copied().unwrap_or(phi_block), raw);
            }
        }
    }
}

fn collect_non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, out: &mut Vec<u32>) {
    if node.opcode() == Some(OpCode::Phi) {
        out.clear();
        return;
    }
    node_operand_ids(arena, node, out);
    let num_nodes = arena.nodes.len();
    out.retain(|&raw| (raw as usize) < num_nodes);
}

fn for_each_reachable_use(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
    mut on_use: impl FnMut(UseSite, u32),
) {
    let num_nodes = arena.node_count();
    let mut operand_buf = Vec::new();
    for (b_id, span) in iter_blocks(arena).filter(|&(b, _)| dom.is_reachable(b)) {
        let range = block_range(span, num_nodes);
        for (offset, node) in arena.nodes[range.clone()].iter().enumerate() {
            let Some(op) = node.opcode() else { continue };
            if op == OpCode::Nop || (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let Ok(user_node) = u32::try_from(range.start + offset) else {
                continue;
            };
            if op == OpCode::Phi {
                visit_phi_incoming(arena, cfg, b_id, node, |pred_blk, val_raw| {
                    if dom.is_reachable(pred_blk) {
                        on_use(
                            UseSite {
                                user_node,
                                phi_pred_block: pred_blk,
                            },
                            val_raw,
                        );
                    }
                });
            } else {
                collect_non_phi_operands(arena, node, &mut operand_buf);
                for &val_raw in &operand_buf {
                    on_use(
                        UseSite {
                            user_node,
                            phi_pred_block: BlockId::NONE,
                        },
                        val_raw,
                    );
                }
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
    const B0: BlockId = BlockId(0);
    const B1: BlockId = BlockId(1);
    const B2: BlockId = BlockId(2);
    const B3: BlockId = BlockId(3);

    struct TestBuilder {
        arena: UpqFunctionArena,
    }

    impl TestBuilder {
        fn new(fn_id: u32) -> Self {
            Self {
                arena: UpqFunctionArena::new(u64::from(fn_id), 1),
            }
        }

        fn push_op(
            &mut self,
            op: OpCode,
            mult: MultGrade,
            enc: OperandEnc,
            flags: u16,
            a: u32,
            b: u32,
            c: u32,
            ty: TypeId,
        ) -> NodeId {
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, enc);
            self.arena.push_node(
                UpqNode::new(op, meta, NodeFlags::EMPTY.with(flags), a, b, c),
                ty,
                DebugSpan::DUMMY,
            )
        }

        fn op(&mut self, op: OpCode, flags: u16, a: u32, b: u32, ty: TypeId) -> NodeId {
            self.push_op(
                op,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
                flags,
                a,
                b,
                0,
                ty,
            )
        }

        fn param(&mut self, idx: u32, ty: TypeId) -> NodeId {
            self.op(OpCode::Param, NodeFlags::IS_PURE, idx, 0, ty)
        }

        fn const_i64(&mut self, val: u64) -> NodeId {
            let n = UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val,
                0,
            );
            self.arena.push_node(n, TY_I64, DebugSpan::DUMMY)
        }

        fn bin_flags(&mut self, op: OpCode, a: NodeId, b: NodeId, flags: u16) -> NodeId {
            self.op(op, flags, a.raw(), b.raw(), TY_I64)
        }
        fn bin(&mut self, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
            self.bin_flags(op, a, b, NodeFlags::IS_PURE)
        }
        fn load(&mut self, addr: NodeId) -> NodeId {
            self.op(OpCode::Load, 0, addr.raw(), 0, TY_I64)
        }
        fn store(&mut self, addr: NodeId, val: NodeId) -> NodeId {
            self.op(OpCode::Store, 0, addr.raw(), val.raw(), TY_UNIT)
        }

        fn term(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
            self.push_op(
                op,
                MultGrade::Zero,
                OperandEnc::Inline3,
                NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED,
                a,
                b,
                c,
                TY_UNIT,
            )
        }

        fn phi(&mut self, incoming: &[(BlockId, NodeId)], ty: TypeId) -> NodeId {
            let flat: Vec<u32> = incoming
                .iter()
                .flat_map(|&(p, v)| [p.raw(), v.raw()])
                .collect();
            let (off, len) = self.arena.push_ext_operands(&flat);
            self.push_op(
                OpCode::Phi,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
                NodeFlags::IS_PURE,
                off,
                len,
                0,
                ty,
            )
        }

        fn block<R>(
            &mut self,
            succs: &[BlockId],
            preds: &[BlockId],
            body: impl FnOnce(&mut Self) -> R,
        ) -> R {
            let node_start = self.arena.node_count();
            let res = body(self);
            let node_len = self.arena.node_count() - node_start;
            let push = |arena: &mut UpqFunctionArena, blks: &[BlockId]| {
                if blks.is_empty() {
                    (0, 0)
                } else {
                    let raw: Vec<u32> = blks.iter().map(|b| b.raw()).collect();
                    arena.push_ext_operands(&raw)
                }
            };
            let (succ_start, succ_len) = push(&mut self.arena, succs);
            let (pred_start, pred_len) = push(&mut self.arena, preds);
            let mut span = BlockSpan::new(node_start as u32, node_len as u32);
            (
                span.succ_start,
                span.succ_len,
                span.pred_start,
                span.pred_len,
            ) = (succ_start, succ_len, pred_start, pred_len);
            self.arena.push_block(span);
            res
        }
    }

    fn verified_plan(arena: &UpqFunctionArena) -> GcmPlan {
        let plan = run_gcm(arena);
        assert!(verify_gcm_dominance_soundness(arena, &plan));
        plan
    }

    fn build_loop_fn<R>(
        fn_id: u32,
        body_fn: impl FnOnce(&mut TestBuilder, NodeId, NodeId, NodeId) -> R,
    ) -> (UpqFunctionArena, R) {
        let mut b = TestBuilder::new(fn_id);
        let (p0, p1, cond) = b.block(&[B1], &[], |b| {
            let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
            b.term(OpCode::Jump, B1.raw(), 0, 0);
            (p0, p1, c)
        });
        b.block(&[B2, B3], &[B0, B2], |b| {
            b.term(OpCode::Branch, cond.raw(), B2.raw(), B3.raw());
        });
        let res = b.block(&[B1], &[B1], |b| {
            let r = body_fn(b, p0, p1, cond);
            b.term(OpCode::Jump, B1.raw(), 0, 0);
            r
        });
        b.block(&[], &[B1], |b| {
            b.term(OpCode::Return, p0.raw(), 0, 0);
        });
        (b.arena, res)
    }

    fn build_hoist_loop_fn(fn_id: u32) -> (UpqFunctionArena, (NodeId, NodeId, NodeId)) {
        build_loop_fn(fn_id, |b, p0, p1, _| {
            let inv1 = b.bin(OpCode::IAdd, p0, p1);
            let inv2 = b.bin(OpCode::IMul, inv1, p0);
            (inv1, inv2, b.store(p1, inv2))
        })
    }

    fn build_diamond_sink_fn(fn_id: u32, op: OpCode) -> (UpqFunctionArena, NodeId, NodeId, NodeId) {
        let mut b = TestBuilder::new(fn_id);
        let (p0, expr) = b.block(&[B1, B2], &[], |b| {
            let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
            let expr = b.bin(op, p0, p1);
            b.term(OpCode::Branch, c.raw(), B1.raw(), B2.raw());
            (p0, expr)
        });
        let st = b.block(&[B3], &[B0], |b| {
            let st = b.store(p0, expr);
            b.term(OpCode::Jump, B3.raw(), 0, 0);
            st
        });
        b.block(&[B3], &[B0], |b| {
            b.term(OpCode::Jump, B3.raw(), 0, 0);
        });
        b.block(&[], &[B1, B2], |b| {
            b.term(OpCode::Return, p0.raw(), 0, 0);
        });
        (b.arena, p0, expr, st)
    }

    fn build_phi_diamond_fn(fn_id: u32) -> (UpqFunctionArena, NodeId, NodeId, NodeId) {
        let mut b = TestBuilder::new(fn_id);
        let (p0, only_b1, both_preds) = b.block(&[B1, B2], &[], |b| {
            let (p0, p1, c) = (b.param(0, TY_I64), b.param(1, TY_I64), b.param(2, TY_BOOL));
            let (only_b1, both_preds) = (b.bin(OpCode::IAdd, p0, p1), b.bin(OpCode::IMul, p0, p1));
            b.term(OpCode::Branch, c.raw(), B1.raw(), B2.raw());
            (p0, only_b1, both_preds)
        });
        b.block(&[B3], &[B0], |b| {
            b.term(OpCode::Jump, B3.raw(), 0, 0);
        });
        b.block(&[B3], &[B0], |b| {
            b.term(OpCode::Jump, B3.raw(), 0, 0);
        });
        let sum = b.block(&[], &[B1, B2], |b| {
            let phi1 = b.phi(&[(B1, only_b1), (B2, p0)], TY_I64);
            let phi2 = b.phi(&[(B1, both_preds), (B2, both_preds)], TY_I64);
            let sum = b.bin(OpCode::IAdd, phi1, phi2);
            b.term(OpCode::Return, sum.raw(), 0, 0);
            sum
        });
        (b.arena, only_b1, both_preds, sum)
    }

    #[test]
    fn gcm_hoists_loop_invariant_pure_chain_out_of_loop() {
        let (arena, (inv1, inv2, st)) = build_hoist_loop_fn(1);
        let cfg = build_cfg_from_arena(&arena);
        assert_eq!(
            compute_natural_loop_depths(&cfg, &DomTree::compute(&cfg)),
            vec![0, 1, 1, 0]
        );
        let plan = verified_plan(&arena);
        assert_eq!(
            (
                plan.placement[inv1.index()],
                plan.placement[inv2.index()],
                plan.placement[st.index()]
            ),
            (B0.raw(), B0.raw(), B2.raw())
        );
        assert_eq!(
            (
                plan.hoisted_out_of_loops,
                plan.sunk_into_branches,
                plan.floating_nodes
            ),
            (2, 0, 2)
        );
    }

    #[test]
    fn gcm_sinks_pure_expression_into_colder_branch() {
        let (arena, _, cold_expr, st) = build_diamond_sink_fn(2, OpCode::IMul);
        let plan = verified_plan(&arena);
        assert_eq!(
            (
                plan.placement[cold_expr.index()],
                plan.placement[st.index()]
            ),
            (B1.raw(), B1.raw())
        );
        assert_eq!((plan.hoisted_out_of_loops, plan.sunk_into_branches), (0, 1));
    }

    #[test]
    fn gcm_phi_predecessor_lca_sinks_single_pred_and_keeps_multi_pred_at_lca() {
        let (arena, only_b1, both_preds, sum) = build_phi_diamond_fn(3);
        let plan = verified_plan(&arena);
        assert_eq!(
            (
                plan.placement[only_b1.index()],
                plan.placement[both_preds.index()],
                plan.placement[sum.index()]
            ),
            (B1.raw(), B0.raw(), B3.raw())
        );
        assert_eq!((plan.sunk_into_branches, plan.hoisted_out_of_loops), (1, 0));
    }

    #[test]
    fn gcm_respects_pinned_nodes_and_security_or_unwind_flags() {
        let (arena, (pinned_ids, floating)) = build_loop_fn(4, |b, p0, p1, _| {
            let ld = b.load(p0);
            let [ct, uw, cp] = [
                NodeFlags::IS_CT_SECRET,
                NodeFlags::HAS_UNWIND_EDGE,
                NodeFlags::IS_CFG_PINNED,
            ]
            .map(|f| b.bin_flags(OpCode::IAdd, p0, p1, NodeFlags::IS_PURE | f));
            let fl = b.bin(OpCode::IAdd, p0, p1);
            for n in [ld, ct, uw, cp, fl] {
                b.store(p0, n);
            }
            ([ld, ct, uw, cp], fl)
        });
        assert!(
            pinned_ids
                .iter()
                .all(|&id| is_pinned(&arena.nodes[id.index()]))
        );
        assert!(!is_pinned(&arena.nodes[floating.index()]));
        let plan = verified_plan(&arena);
        assert!(
            pinned_ids
                .iter()
                .all(|&id| plan.placement[id.index()] == B2.raw())
        );
        assert_eq!(
            (plan.placement[floating.index()], plan.hoisted_out_of_loops),
            (B0.raw(), 1)
        );
    }

    #[test]
    fn gcm_nested_loops_hoist_to_exact_outermost_valid_depth() {
        let mut b = TestBuilder::new(5);
        let (p0, p1, cond, c1) = b.block(&[B1], &[], |b| {
            let (p0, p1, c, c1) = (
                b.param(0, TY_I64),
                b.param(1, TY_I64),
                b.param(2, TY_BOOL),
                b.const_i64(1),
            );
            b.term(OpCode::Jump, B1.raw(), 0, 0);
            (p0, p1, c, c1)
        });
        let outer_ld = b.block(&[B2, B3], &[B0, B2], |b| {
            let ld = b.load(p0);
            b.term(OpCode::Branch, cond.raw(), B2.raw(), B3.raw());
            ld
        });
        let (outer_inv, inner_inv) = b.block(&[B2, B1], &[B1, B2], |b| {
            let (outer_inv, inner_inv) = (
                b.bin(OpCode::IAdd, p0, c1),
                b.bin(OpCode::IMul, outer_ld, p1),
            );
            b.store(p0, outer_inv);
            b.store(p1, inner_inv);
            b.term(OpCode::Branch, cond.raw(), B2.raw(), B1.raw());
            (outer_inv, inner_inv)
        });
        b.block(&[], &[B1], |b| {
            b.term(OpCode::Return, p0.raw(), 0, 0);
        });
        let arena = b.arena;

        let cfg = build_cfg_from_arena(&arena);
        assert_eq!(
            compute_natural_loop_depths(&cfg, &DomTree::compute(&cfg)),
            vec![0, 1, 2, 0]
        );
        let plan = verified_plan(&arena);
        assert_eq!(
            (
                plan.placement[outer_inv.index()],
                plan.placement[inner_inv.index()],
                plan.hoisted_out_of_loops
            ),
            (B0.raw(), B1.raw(), 2)
        );
    }

    #[test]
    fn verify_gcm_dominance_soundness_detects_invalid_placements() {
        let (arena, p0, expr, _) = build_diamond_sink_fn(6, OpCode::IAdd);
        let valid_plan = verified_plan(&arena);
        for (idx, blk) in [(expr.index(), B2.raw()), (p0.index(), B1.raw())] {
            let mut bad = valid_plan.clone();
            bad.placement[idx] = blk;
            assert!(!verify_gcm_dominance_soundness(&arena, &bad));
        }
        let mut bad_len = valid_plan;
        bad_len.placement.pop();
        assert!(!verify_gcm_dominance_soundness(&arena, &bad_len));
    }

    #[test]
    fn apply_gcm_to_module_hoists_sinks_and_preserves_validity() {
        let mut module = UpqModule::new("gcm_module_test");
        module.functions.push(build_hoist_loop_fn(10).0);
        module
            .functions
            .push(build_diamond_sink_fn(11, OpCode::IMul).0);

        assert_eq!(
            apply_gcm_to_module(&mut module),
            GcmStats {
                functions_scheduled: 2,
                hoisted_out_of_loops: 2,
                sunk_into_branches: 1,
                soundness_verified: true
            }
        );
        assert!(module.functions[0].validate() && module.functions[1].validate());

        assert_eq!(
            (
                module.functions[0].block_spans[0].node_len,
                module.functions[0].block_spans[2].node_len
            ),
            (6, 2)
        );
        let b0_nodes = module.functions[0].block_nodes(B0).expect("B0 exists");
        assert_eq!(
            (
                b0_nodes[3].opcode(),
                b0_nodes[4].opcode(),
                b0_nodes[5].opcode()
            ),
            (Some(OpCode::IAdd), Some(OpCode::IMul), Some(OpCode::Jump))
        );
        assert_ne!(b0_nodes[3].flags & NodeFlags::IS_LOOP_INVARIANT, 0);
        assert_ne!(b0_nodes[4].flags & NodeFlags::IS_LOOP_INVARIANT, 0);

        assert_eq!(
            (
                module.functions[1].block_spans[0].node_len,
                module.functions[1].block_spans[1].node_len
            ),
            (4, 3)
        );
        let s1_nodes = module.functions[1].block_nodes(B1).expect("B1 exists");
        assert_eq!(
            (
                s1_nodes[0].opcode(),
                s1_nodes[1].opcode(),
                s1_nodes[2].opcode()
            ),
            (Some(OpCode::IMul), Some(OpCode::Store), Some(OpCode::Jump))
        );

        assert_eq!(
            apply_gcm_to_module(&mut module),
            GcmStats {
                functions_scheduled: 2,
                soundness_verified: true,
                ..GcmStats::default()
            }
        );
        assert!(module.functions[0].validate() && module.functions[1].validate());
    }

    #[test]
    fn apply_gcm_to_function_remaps_phi_ext_slice_and_stays_valid() {
        let (mut arena, _, _, _) = build_phi_diamond_fn(12);
        assert_eq!(
            apply_gcm_to_function(&mut arena),
            GcmStats::single(0, 1, true)
        );
        assert!(arena.validate());

        let b1_nodes = arena.block_nodes(B1).expect("B1 exists");
        assert_eq!(b1_nodes.len(), 2);
        assert_eq!(
            (b1_nodes[0].opcode(), b1_nodes[1].opcode()),
            (Some(OpCode::IAdd), Some(OpCode::Jump))
        );

        let recheck = schedule_gcm(&arena);
        assert!(verify_gcm_dominance_soundness(&arena, &recheck));
        assert_eq!(
            (recheck.hoisted_out_of_loops, recheck.sunk_into_branches),
            (0, 0)
        );
    }

    #[test]
    fn apply_gcm_metadata_fallback_reports_zero_hoisted_and_sunk() {
        let mut b = TestBuilder::new(99);
        let (p0, cond) = b.block(&[B1], &[], |b| {
            let (p0, cond) = (b.param(0, TY_I64), b.param(1, TY_BOOL));
            // VecDesc node forces try_apply_gcm_reorder to fall back to metadata-only.
            b.push_op(
                OpCode::VecSplat,
                MultGrade::Unrestricted,
                OperandEnc::VecDesc,
                NodeFlags::IS_PURE,
                p0.raw(),
                0,
                0,
                TY_I64,
            );
            b.term(OpCode::Jump, B1.raw(), 0, 0);
            (p0, cond)
        });
        let inv = b.block(&[B1, B2], &[B0, B1], |b| {
            let inv = b.bin(OpCode::IAdd, p0, p0);
            b.term(OpCode::Branch, cond.raw(), B1.raw(), B2.raw());
            inv
        });
        b.block(&[], &[B1], |b| {
            b.term(OpCode::Return, inv.raw(), 0, 0);
        });

        let mut arena = b.arena;
        assert!(arena.validate());
        assert!(
            run_gcm(&arena).hoisted_out_of_loops > 0,
            "plan should identify hoistable node"
        );
        assert_eq!(
            apply_gcm_to_function(&mut arena),
            GcmStats::single(0, 0, true)
        );
    }
}
