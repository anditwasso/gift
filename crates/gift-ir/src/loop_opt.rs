//! Deterministic loop optimization, static branch-probability / block-frequency
//! estimation, Scalar Evolution (SCEV), Loop Strength Reduction (LSR), bounded
//! loop unroll planning, and Tail-Call Optimization (TCO) detection over
//! [`UpqFunctionArena`].
//!
//! 1. **Wu-Larus Static Branch Probability & Block Frequency**
//!    ([`estimate_wu_larus_frequencies`]): assigns deterministic integer basis-point
//!    probabilities (`0..=10_000 bps`, zero floating-point arithmetic) using the
//!    Wu-Larus heuristics (loop back-edges `8800 bps`, trap/unreachable exits
//!    `0 bps`, return exits `2800 bps`, equal branches `5000/5000 bps`) and
//!    propagates fixed-point block execution frequencies in bounded iterations.
//! 2. **Scalar Evolution (SCEV) & Loop Strength Reduction (LSR)**
//!    ([`analyze_scev_and_lsr`]): infers affine recurrences
//!    [`ScevExpr::AddRec`] (`{start, +, step}_L`) for natural-loop induction
//!    variables, propagates derived affine expressions, and emits [`LsrCandidate`]
//!    entries replacing loop-body multiplications `c * {start, +, step}_L` with
//!    incremental additions (`step * c`).
//! 3. **Bounded Loop Unroll Planner** ([`plan_bounded_unroll`]): computes exact
//!    constant trip counts from SCEV loop-exit comparisons and emits deterministic
//!    [`UnrollPlan`] decisions (full unroll for `trip_count <= max_full_unroll` or
//!    bounded partial unroll by factor `4` or `2`) under a strict node-budget cap.
//! 4. **Tail-Call Optimization (TCO) Detector** ([`detect_tco_candidates`]):
//!    identifies self-recursive [`OpCode::TailCall`] terminators and self-recursive
//!    [`OpCode::Call`] nodes immediately followed by `Return(call_node)` eligible
//!    for zero-stack-frame loop conversion.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only, zero randomized hash tables, zero floats).

use std::collections::{BTreeMap, BTreeSet};

use crate::dom::{CfgView, DomTree, LoopForest, NaturalLoop, compute_loops};
use crate::module::CmpPred;
use crate::upq::{
    BlockId, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode,
};

// ============================================================================
// Constants (Integer Basis Points & Deterministic Bounds)
// ============================================================================

/// Fixed-point probability denominator (`100.00%` in basis points).
pub const BPS_SCALE: u32 = 10_000;

/// Wu-Larus Loop Branch Heuristic: loop back-edge / stay-in-loop probability (`88.00%`).
pub const WU_LARUS_LOOP_BACKEDGE_BPS: u32 = 8_800;

/// Wu-Larus Trap / Unreachable Heuristic: probability of branching to a trap/unreachable block (`0.00%`).
pub const WU_LARUS_TRAP_EXIT_BPS: u32 = 0;

/// Wu-Larus Return Heuristic: probability of taking a return-exit branch (`28.00%`).
pub const WU_LARUS_RETURN_EXIT_BPS: u32 = 2_800;

/// Wu-Larus Equal-Branch fallback probability (`50.00%`).
pub const WU_LARUS_EQUAL_BRANCH_BPS: u32 = 5_000;

/// Fixed-point execution frequency assigned to the function entry block (`1.0000x`).
pub const ENTRY_BLOCK_FREQ: u64 = 10_000;

/// Maximum fixed-point iterations for block frequency propagation.
pub const MAX_FREQ_PROPAGATION_ITERS: usize = 128;

/// Saturation ceiling for fixed-point block frequencies (prevents overflow on infinite loops).
pub const MAX_BLOCK_FREQ: u64 = 1_000_000_000;

/// Maximum propagation rounds for derived SCEV expressions inside a function.
const MAX_SCEV_PROPAGATION_ROUNDS: usize = 32;

// ============================================================================
// 1. Wu-Larus Static Branch Probability & Block Frequency Estimation
// ============================================================================

/// Deterministic static branch probability and fixed-point block frequency profile.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct WuLarusProfile {
    /// Per-edge branch probabilities in integer basis points (`0..=10_000`),
    /// keyed by `(from_block, to_block)`.
    pub edge_probs_bps: BTreeMap<(BlockId, BlockId), u32>,
    /// Fixed-point block execution frequencies indexed by `BlockId::index()`.
    /// `ENTRY_BLOCK_FREQ` (`10_000`) corresponds to `1.0x` entry execution.
    pub block_freqs: Vec<u64>,
    /// Number of propagation iterations executed.
    pub iterations: usize,
    /// `true` if block frequency propagation converged to an exact fixed point.
    pub converged: bool,
}

impl WuLarusProfile {
    /// Returns the static branch probability in basis points (`0..=10_000`) for
    /// edge `from -> to`, or `0` if the edge is absent.
    #[must_use]
    pub fn edge_prob_bps(&self, from: BlockId, to: BlockId) -> u32 {
        self.edge_probs_bps.get(&(from, to)).copied().unwrap_or(0)
    }

    /// Returns the fixed-point execution frequency of `block`, or `0` if out of bounds.
    #[must_use]
    pub fn block_freq(&self, block: BlockId) -> u64 {
        if block.is_none() {
            return 0;
        }
        self.block_freqs.get(block.index()).copied().unwrap_or(0)
    }
}

/// Estimates static branch probabilities and block execution frequencies for
/// `arena` using integer basis-point Wu-Larus heuristics and bounded fixed-point
/// propagation.
#[must_use]
pub fn estimate_wu_larus_frequencies(arena: &UpqFunctionArena) -> WuLarusProfile {
    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    estimate_wu_larus_frequencies_with_cfg(arena, &cfg, &dom)
}

/// Estimates static branch probabilities and block execution frequencies using
/// precomputed [`CfgView`] and [`DomTree`].
#[must_use]
pub fn estimate_wu_larus_frequencies_with_cfg(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
) -> WuLarusProfile {
    let num_blocks = cfg.num_blocks();
    if num_blocks == 0 || cfg.entry().is_none() || !dom.is_reachable(cfg.entry()) {
        return WuLarusProfile {
            edge_probs_bps: BTreeMap::new(),
            block_freqs: vec![0; num_blocks],
            iterations: 0,
            converged: true,
        };
    }

    let loop_forest = compute_loops(cfg, dom);
    let mut edge_probs_bps: BTreeMap<(BlockId, BlockId), u32> = BTreeMap::new();

    for &u in dom.rpo() {
        let succs = cfg.succs(u);
        match succs.len() {
            0 => {}
            1 => {
                edge_probs_bps.insert((u, succs[0]), BPS_SCALE);
            }
            2 => {
                let (p0, p1) =
                    classify_two_way_branch(arena, dom, &loop_forest, u, succs[0], succs[1]);
                edge_probs_bps.insert((u, succs[0]), p0);
                edge_probs_bps.insert((u, succs[1]), p1);
            }
            _ => {
                assign_multiway_branch_probs(arena, u, succs, &mut edge_probs_bps);
            }
        }
    }

    let entry = cfg.entry();
    let mut block_freqs = vec![0u64; num_blocks];
    block_freqs[entry.index()] = ENTRY_BLOCK_FREQ;

    let mut iterations = 0usize;
    let mut converged = false;

    for iter in 1..=MAX_FREQ_PROPAGATION_ITERS {
        iterations = iter;
        let mut changed = false;

        for &b in dom.rpo() {
            let mut acc: u128 = if b == entry {
                u128::from(ENTRY_BLOCK_FREQ)
            } else {
                0
            };

            for &pred in cfg.preds(b) {
                if !dom.is_reachable(pred) {
                    continue;
                }
                let pred_freq = u128::from(block_freqs[pred.index()]);
                let prob = u128::from(edge_probs_bps.get(&(pred, b)).copied().unwrap_or(0));
                acc = acc.saturating_add((pred_freq.saturating_mul(prob)) / u128::from(BPS_SCALE));
            }

            let capped =
                u64::try_from(acc.min(u128::from(MAX_BLOCK_FREQ))).unwrap_or(MAX_BLOCK_FREQ);
            let slot = &mut block_freqs[b.index()];
            if *slot != capped {
                *slot = capped;
                changed = true;
            }
        }

        if !changed {
            converged = true;
            break;
        }
    }

    WuLarusProfile {
        edge_probs_bps,
        block_freqs,
        iterations,
        converged,
    }
}

fn classify_two_way_branch(
    arena: &UpqFunctionArena,
    dom: &DomTree,
    loop_forest: &LoopForest,
    from: BlockId,
    s0: BlockId,
    s1: BlockId,
) -> (u32, u32) {
    // Heuristic 1: Trap / Unreachable exit (0 bps vs 10_000 bps).
    let t0 = block_terminates_in_trap(arena, s0);
    let t1 = block_terminates_in_trap(arena, s1);
    if t0 != t1 {
        return if t0 {
            (WU_LARUS_TRAP_EXIT_BPS, BPS_SCALE - WU_LARUS_TRAP_EXIT_BPS)
        } else {
            (BPS_SCALE - WU_LARUS_TRAP_EXIT_BPS, WU_LARUS_TRAP_EXIT_BPS)
        };
    }

    // Heuristic 2: Loop back-edge or loop-stay vs loop-exit (8800 bps vs 1200 bps).
    let back0 = dom.dominates(s0, from);
    let back1 = dom.dominates(s1, from);
    if back0 != back1 {
        return if back0 {
            (
                WU_LARUS_LOOP_BACKEDGE_BPS,
                BPS_SCALE - WU_LARUS_LOOP_BACKEDGE_BPS,
            )
        } else {
            (
                BPS_SCALE - WU_LARUS_LOOP_BACKEDGE_BPS,
                WU_LARUS_LOOP_BACKEDGE_BPS,
            )
        };
    }

    let from_depth = loop_forest.loop_depth(from);
    if from_depth > 0 {
        let stay0 = loop_forest.loop_depth(s0) >= from_depth;
        let stay1 = loop_forest.loop_depth(s1) >= from_depth;
        if stay0 != stay1 {
            return if stay0 {
                (
                    WU_LARUS_LOOP_BACKEDGE_BPS,
                    BPS_SCALE - WU_LARUS_LOOP_BACKEDGE_BPS,
                )
            } else {
                (
                    BPS_SCALE - WU_LARUS_LOOP_BACKEDGE_BPS,
                    WU_LARUS_LOOP_BACKEDGE_BPS,
                )
            };
        }
    }

    // Heuristic 3: Return exit (2800 bps vs 7200 bps).
    let r0 = block_terminates_in_return(arena, s0);
    let r1 = block_terminates_in_return(arena, s1);
    if r0 != r1 {
        return if r0 {
            (
                WU_LARUS_RETURN_EXIT_BPS,
                BPS_SCALE - WU_LARUS_RETURN_EXIT_BPS,
            )
        } else {
            (
                BPS_SCALE - WU_LARUS_RETURN_EXIT_BPS,
                WU_LARUS_RETURN_EXIT_BPS,
            )
        };
    }

    // Heuristic 4: Equal branches (5000 / 5000 bps).
    (WU_LARUS_EQUAL_BRANCH_BPS, WU_LARUS_EQUAL_BRANCH_BPS)
}

fn assign_multiway_branch_probs(
    arena: &UpqFunctionArena,
    from: BlockId,
    succs: &[BlockId],
    edge_probs_bps: &mut BTreeMap<(BlockId, BlockId), u32>,
) {
    let non_trap_count = succs
        .iter()
        .filter(|&&s| !block_terminates_in_trap(arena, s))
        .count();

    if non_trap_count == 0 {
        let count_u32 = u32::try_from(succs.len()).unwrap_or(1);
        let base = BPS_SCALE / count_u32;
        let rem = (BPS_SCALE % count_u32) as usize;
        for (idx, &s) in succs.iter().enumerate() {
            let bonus = u32::from(idx < rem);
            edge_probs_bps.insert((from, s), base + bonus);
        }
        return;
    }

    let count_u32 = u32::try_from(non_trap_count).unwrap_or(1);
    let base = BPS_SCALE / count_u32;
    let rem = (BPS_SCALE % count_u32) as usize;
    let mut non_trap_seen = 0usize;

    for &s in succs {
        if block_terminates_in_trap(arena, s) {
            edge_probs_bps.insert((from, s), WU_LARUS_TRAP_EXIT_BPS);
        } else {
            let bonus = u32::from(non_trap_seen < rem);
            non_trap_seen += 1;
            edge_probs_bps.insert((from, s), base + bonus);
        }
    }
}

fn block_terminates_in_trap(arena: &UpqFunctionArena, block: BlockId) -> bool {
    last_non_nop_node(arena, block)
        .and_then(|(_, n)| n.opcode())
        .is_some_and(|op| matches!(op, OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort))
}

fn block_terminates_in_return(arena: &UpqFunctionArena, block: BlockId) -> bool {
    last_non_nop_node(arena, block)
        .and_then(|(_, n)| n.opcode())
        .is_some_and(|op| matches!(op, OpCode::Return | OpCode::TailCall))
}

// ============================================================================
// 2. Scalar Evolution (SCEV) & Loop Strength Reduction (LSR)
// ============================================================================

/// Scalar Evolution (SCEV) representation for an SSA integer value.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ScevExpr {
    /// Compile-time signed 64-bit integer constant.
    Constant(i64),
    /// Affine induction recurrence `{start, +, step}_L` anchored at `loop_header`.
    AddRec {
        /// Initial value on iteration `0`.
        start: i64,
        /// Constant per-iteration additive step.
        step: i64,
        /// Raw [`BlockId`] index of the governing natural loop header.
        loop_header: u32,
    },
    /// Unanalyzable or non-affine expression.
    Unknown,
}

impl ScevExpr {
    /// Evaluates this SCEV expression at iteration `iter` using checked arithmetic.
    #[must_use]
    pub const fn evaluate_at(self, iter: i64) -> Option<i64> {
        match self {
            Self::Constant(c) => Some(c),
            Self::AddRec { start, step, .. } => match step.checked_mul(iter) {
                Some(delta) => start.checked_add(delta),
                None => None,
            },
            Self::Unknown => None,
        }
    }

    /// Scales this SCEV expression by a constant `factor` using checked arithmetic.
    #[must_use]
    pub const fn scale(self, factor: i64) -> Self {
        match self {
            Self::Constant(c) => match c.checked_mul(factor) {
                Some(v) => Self::Constant(v),
                None => Self::Unknown,
            },
            Self::AddRec {
                start,
                step,
                loop_header,
            } => match (start.checked_mul(factor), step.checked_mul(factor)) {
                (Some(s), Some(st)) => Self::AddRec {
                    start: s,
                    step: st,
                    loop_header,
                },
                _ => Self::Unknown,
            },
            Self::Unknown => Self::Unknown,
        }
    }

    /// Adds two SCEV expressions using checked arithmetic.
    #[must_use]
    pub const fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Constant(a), Self::Constant(b)) => match a.checked_add(b) {
                Some(v) => Self::Constant(v),
                None => Self::Unknown,
            },
            (
                Self::AddRec {
                    start,
                    step,
                    loop_header,
                },
                Self::Constant(c),
            )
            | (
                Self::Constant(c),
                Self::AddRec {
                    start,
                    step,
                    loop_header,
                },
            ) => match start.checked_add(c) {
                Some(s) => Self::AddRec {
                    start: s,
                    step,
                    loop_header,
                },
                None => Self::Unknown,
            },
            (
                Self::AddRec {
                    start: s1,
                    step: st1,
                    loop_header: h1,
                },
                Self::AddRec {
                    start: s2,
                    step: st2,
                    loop_header: h2,
                },
            ) if h1 == h2 => match (s1.checked_add(s2), st1.checked_add(st2)) {
                (Some(start), Some(step)) => Self::AddRec {
                    start,
                    step,
                    loop_header: h1,
                },
                _ => Self::Unknown,
            },
            _ => Self::Unknown,
        }
    }

    /// Subtracts `other` from `self` using checked arithmetic.
    #[must_use]
    pub const fn sub(self, other: Self) -> Self {
        match (self, other) {
            (Self::Constant(a), Self::Constant(b)) => match a.checked_sub(b) {
                Some(v) => Self::Constant(v),
                None => Self::Unknown,
            },
            (
                Self::AddRec {
                    start,
                    step,
                    loop_header,
                },
                Self::Constant(c),
            ) => match start.checked_sub(c) {
                Some(s) => Self::AddRec {
                    start: s,
                    step,
                    loop_header,
                },
                None => Self::Unknown,
            },
            (
                Self::AddRec {
                    start: s1,
                    step: st1,
                    loop_header: h1,
                },
                Self::AddRec {
                    start: s2,
                    step: st2,
                    loop_header: h2,
                },
            ) if h1 == h2 => match (s1.checked_sub(s2), st1.checked_sub(st2)) {
                (Some(start), Some(step)) => Self::AddRec {
                    start,
                    step,
                    loop_header: h1,
                },
                _ => Self::Unknown,
            },
            _ => Self::Unknown,
        }
    }
}

/// Loop Strength Reduction (LSR) candidate replacing an in-loop multiplication
/// `c * {start, +, step}_L` with a derived induction variable incremented by
/// `step * c` per iteration.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LsrCandidate {
    /// Loop-body `OpCode::IMul` node to be strength-reduced.
    pub mul_node: NodeId,
    /// Governing natural loop header block.
    pub loop_header: BlockId,
    /// Base induction variable node (`{base_start, +, base_step}_L`).
    pub base_iv_node: NodeId,
    /// Constant scale factor `c`.
    pub scale_factor: i64,
    /// Derived recurrence initial value (`base_start * c`).
    pub reduced_start: i64,
    /// Derived recurrence additive stride (`base_step * c`).
    pub reduced_step: i64,
}

/// Deterministic analysis output returned by [`analyze_scev_and_lsr`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct ScevLsrReport {
    /// Analyzed non-`Unknown` SCEV expressions keyed by [`NodeId`].
    pub exprs: BTreeMap<NodeId, ScevExpr>,
    /// Basic induction variable `Phi` nodes discovered per natural loop header.
    pub basic_ivs: BTreeMap<BlockId, Vec<NodeId>>,
    /// Strength-reduction candidates sorted by `(loop_header, mul_node)`.
    pub lsr_candidates: Vec<LsrCandidate>,
}

struct ScevCtx<'a> {
    arena: &'a UpqFunctionArena,
    cfg: &'a CfgView,
    node_to_block: Vec<BlockId>,
}

impl<'a> ScevCtx<'a> {
    fn new(arena: &'a UpqFunctionArena, cfg: &'a CfgView) -> Self {
        Self {
            arena,
            cfg,
            node_to_block: build_node_to_block(arena),
        }
    }

    fn match_basic_iv_phi(
        &self,
        loop_blocks: &BTreeSet<BlockId>,
        header: BlockId,
        phi_id: NodeId,
        exprs: &BTreeMap<NodeId, ScevExpr>,
    ) -> Option<(i64, i64, NodeId)> {
        let phi_node = self.arena.node(phi_id)?;
        let incoming = self.phi_incoming_values(header, phi_node);
        if incoming.len() < 2 {
            return None;
        }

        let mut outside_vals: Vec<NodeId> = Vec::new();
        let mut inside_vals: Vec<NodeId> = Vec::new();

        for (pred_opt, val_id) in incoming {
            let is_inside = match pred_opt {
                Some(pred_blk) => loop_blocks.contains(&pred_blk),
                None => self
                    .node_to_block
                    .get(val_id.index())
                    .is_some_and(|blk| loop_blocks.contains(blk)),
            };
            if is_inside {
                inside_vals.push(val_id);
            } else {
                outside_vals.push(val_id);
            }
        }

        if outside_vals.len() != 1 || inside_vals.len() != 1 {
            return None;
        }

        let init_id = outside_vals[0];
        let latch_id = inside_vals[0];
        let ScevExpr::Constant(start) = exprs.get(&init_id).copied()? else {
            return None;
        };

        let latch_node = self.arena.node(latch_id)?;
        let step = match latch_node.opcode()? {
            OpCode::IAdd => {
                if latch_node.a == phi_id.raw() {
                    match exprs.get(&NodeId(latch_node.b)) {
                        Some(ScevExpr::Constant(s)) => *s,
                        _ => return None,
                    }
                } else if latch_node.b == phi_id.raw() {
                    match exprs.get(&NodeId(latch_node.a)) {
                        Some(ScevExpr::Constant(s)) => *s,
                        _ => return None,
                    }
                } else {
                    return None;
                }
            }
            OpCode::ISub if latch_node.a == phi_id.raw() => {
                match exprs.get(&NodeId(latch_node.b)) {
                    Some(ScevExpr::Constant(k)) => k.checked_neg()?,
                    _ => return None,
                }
            }
            _ => return None,
        };

        Some((start, step, latch_id))
    }

    fn phi_incoming_values(
        &self,
        header: BlockId,
        phi_node: &UpqNode,
    ) -> Vec<(Option<BlockId>, NodeId)> {
        let mut out = Vec::new();
        if phi_node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
            if let Some(slice) = self.arena.ext_slice(phi_node.a, phi_node.b) {
                let mut idx = 0usize;
                while idx + 1 < slice.len() {
                    let pred = BlockId(slice[idx]);
                    let val = NodeId(slice[idx + 1]);
                    if val.is_some() {
                        out.push((Some(pred), val));
                    }
                    idx += 2;
                }
            }
            return out;
        }

        let inline_vals: Vec<NodeId> = [phi_node.a, phi_node.b, phi_node.c]
            .into_iter()
            .filter(|&raw| raw != NodeId::NONE.raw())
            .map(NodeId)
            .collect();
        let preds = self.cfg.preds(header);
        if preds.len() == inline_vals.len() {
            for (&pred, val) in preds.iter().zip(inline_vals) {
                out.push((Some(pred), val));
            }
        } else {
            for val in inline_vals {
                out.push((None, val));
            }
        }
        out
    }
}

/// Performs Scalar Evolution (SCEV) affine induction analysis and Loop Strength
/// Reduction (LSR) candidate detection over `arena`.
#[must_use]
pub fn analyze_scev_and_lsr(arena: &UpqFunctionArena) -> ScevLsrReport {
    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    let loop_forest = compute_loops(&cfg, &dom);
    analyze_scev_and_lsr_with_loops(arena, &cfg, &dom, &loop_forest)
}

fn analyze_scev_and_lsr_with_loops(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
    loop_forest: &LoopForest,
) -> ScevLsrReport {
    let mut report = ScevLsrReport::default();
    if arena.nodes.is_empty() || arena.block_spans.is_empty() {
        return report;
    }

    let ctx = ScevCtx::new(arena, cfg);

    // Phase 1: Seed all ConstInt nodes.
    for (idx, node) in arena.nodes.iter().enumerate() {
        if let Some(val) = const_int_value(node) {
            report
                .exprs
                .insert(NodeId(idx as u32), ScevExpr::Constant(val));
        }
    }

    // Build per-loop block membership sets for deterministic O(log N) queries.
    let mut loop_block_sets: BTreeMap<BlockId, BTreeSet<BlockId>> = BTreeMap::new();
    for lp in &loop_forest.loops {
        let set: BTreeSet<BlockId> = lp.blocks.iter().copied().collect();
        loop_block_sets.insert(lp.header, set);
    }

    // Track originating basic IV Phi for derived AddRec nodes.
    let mut iv_origin: BTreeMap<NodeId, NodeId> = BTreeMap::new();

    // Phase 2: Identify basic induction variable Phis in every natural loop header.
    for lp in &loop_forest.loops {
        let Some(loop_blocks) = loop_block_sets.get(&lp.header) else {
            continue;
        };
        let Some(span) = arena.block_spans.get(lp.header.index()) else {
            continue;
        };
        let start_idx = span.node_start as usize;
        let end_idx = start_idx
            .saturating_add(span.node_len as usize)
            .min(arena.nodes.len());

        for (idx, _node_ref) in arena.nodes.iter().enumerate().take(end_idx).skip(start_idx) {
            let phi_id = NodeId(idx as u32);
            if arena.nodes[idx].opcode() != Some(OpCode::Phi) {
                continue;
            }
            if let Some((start, step, latch_id)) =
                ctx.match_basic_iv_phi(loop_blocks, lp.header, phi_id, &report.exprs)
            {
                let header_raw = lp.header.raw();
                report.exprs.insert(
                    phi_id,
                    ScevExpr::AddRec {
                        start,
                        step,
                        loop_header: header_raw,
                    },
                );
                iv_origin.insert(phi_id, phi_id);
                report.basic_ivs.entry(lp.header).or_default().push(phi_id);

                if let Some(next_start) = start.checked_add(step) {
                    report.exprs.insert(
                        latch_id,
                        ScevExpr::AddRec {
                            start: next_start,
                            step,
                            loop_header: header_raw,
                        },
                    );
                    iv_origin.insert(latch_id, phi_id);
                }
            }
        }
    }

    // Phase 3: Propagate derived affine SCEV expressions (IAdd, ISub, IMul) in RPO.
    let mut lsr_map: BTreeMap<(BlockId, NodeId), LsrCandidate> = BTreeMap::new();

    for _ in 0..MAX_SCEV_PROPAGATION_ROUNDS {
        let mut changed = false;

        for &blk in dom.rpo() {
            let Some(span) = arena.block_spans.get(blk.index()) else {
                continue;
            };
            let start_idx = span.node_start as usize;
            let end_idx = start_idx
                .saturating_add(span.node_len as usize)
                .min(arena.nodes.len());

            for (idx, _node_ref) in arena.nodes.iter().enumerate().take(end_idx).skip(start_idx) {
                let node_id = NodeId(idx as u32);
                let node = &arena.nodes[idx];
                let Some(op) = node.opcode() else {
                    continue;
                };

                match op {
                    OpCode::IAdd => {
                        let a_id = NodeId(node.a);
                        let b_id = NodeId(node.b);
                        if let (Some(&ea), Some(&eb)) =
                            (report.exprs.get(&a_id), report.exprs.get(&b_id))
                        {
                            let derived = ea.add(eb);
                            if derived != ScevExpr::Unknown
                                && report.exprs.get(&node_id) != Some(&derived)
                            {
                                report.exprs.insert(node_id, derived);
                                if let Some(&orig) =
                                    iv_origin.get(&a_id).or_else(|| iv_origin.get(&b_id))
                                {
                                    iv_origin.insert(node_id, orig);
                                }
                                changed = true;
                            }
                        }
                    }
                    OpCode::ISub => {
                        let a_id = NodeId(node.a);
                        let b_id = NodeId(node.b);
                        if let (Some(&ea), Some(&eb)) =
                            (report.exprs.get(&a_id), report.exprs.get(&b_id))
                        {
                            let derived = ea.sub(eb);
                            if derived != ScevExpr::Unknown
                                && report.exprs.get(&node_id) != Some(&derived)
                            {
                                report.exprs.insert(node_id, derived);
                                if let Some(&orig) =
                                    iv_origin.get(&a_id).or_else(|| iv_origin.get(&b_id))
                                {
                                    iv_origin.insert(node_id, orig);
                                }
                                changed = true;
                            }
                        }
                    }
                    OpCode::IMul => {
                        let a_id = NodeId(node.a);
                        let b_id = NodeId(node.b);
                        let (Some(&ea), Some(&eb)) =
                            (report.exprs.get(&a_id), report.exprs.get(&b_id))
                        else {
                            continue;
                        };

                        let scaled_match = match (ea, eb) {
                            (
                                ScevExpr::Constant(c),
                                ScevExpr::AddRec {
                                    start,
                                    step,
                                    loop_header,
                                },
                            ) => Some((c, start, step, loop_header, b_id)),
                            (
                                ScevExpr::AddRec {
                                    start,
                                    step,
                                    loop_header,
                                },
                                ScevExpr::Constant(c),
                            ) => Some((c, start, step, loop_header, a_id)),
                            (ScevExpr::Constant(x), ScevExpr::Constant(y)) => {
                                if let Some(prod) = x.checked_mul(y) {
                                    let derived = ScevExpr::Constant(prod);
                                    if report.exprs.get(&node_id) != Some(&derived) {
                                        report.exprs.insert(node_id, derived);
                                        changed = true;
                                    }
                                }
                                None
                            }
                            _ => None,
                        };

                        if let Some((c, start, step, loop_header_raw, iv_operand_id)) = scaled_match
                        {
                            let header = BlockId(loop_header_raw);
                            let in_loop = loop_block_sets
                                .get(&header)
                                .is_some_and(|set| set.contains(&blk));
                            if let (Some(reduced_start), Some(reduced_step)) =
                                (start.checked_mul(c), step.checked_mul(c))
                            {
                                let derived = ScevExpr::AddRec {
                                    start: reduced_start,
                                    step: reduced_step,
                                    loop_header: loop_header_raw,
                                };
                                let base_iv = iv_origin
                                    .get(&iv_operand_id)
                                    .copied()
                                    .unwrap_or(iv_operand_id);

                                if report.exprs.get(&node_id) != Some(&derived) {
                                    report.exprs.insert(node_id, derived);
                                    iv_origin.insert(node_id, base_iv);
                                    changed = true;
                                }

                                if in_loop && step != 0 && c != 0 && c != 1 {
                                    lsr_map.insert(
                                        (header, node_id),
                                        LsrCandidate {
                                            mul_node: node_id,
                                            loop_header: header,
                                            base_iv_node: base_iv,
                                            scale_factor: c,
                                            reduced_start,
                                            reduced_step,
                                        },
                                    );
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        if !changed {
            break;
        }
    }

    report.lsr_candidates = lsr_map.into_values().collect();
    report
}

// ============================================================================
// 3. Bounded Loop Unroll Planner
// ============================================================================

/// Configuration bounds for [`plan_bounded_unroll`].
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct UnrollConfig {
    /// Maximum constant trip count eligible for full unrolling.
    pub max_full_unroll: u64,
    /// Strict maximum post-unroll node budget per loop (`original_nodes * factor <= max_node_budget`).
    pub max_node_budget: usize,
}

impl Default for UnrollConfig {
    fn default() -> Self {
        Self {
            max_full_unroll: 8,
            max_node_budget: 128,
        }
    }
}

/// Strategy selected by [`plan_bounded_unroll`] for a natural loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum UnrollKind {
    /// Full unrolling of a loop with known constant trip count `<= max_full_unroll`.
    Full,
    /// Partial unrolling by bounded factor `2` or `4` within the node budget.
    Partial,
}

/// Deterministic unroll plan for a single natural loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct UnrollPlan {
    /// Header block of the target natural loop.
    pub loop_header: BlockId,
    /// Selected unrolling strategy (`Full` or `Partial`).
    pub kind: UnrollKind,
    /// Unroll factor (`trip_count` for `Full`, or `2` / `4` for `Partial`).
    pub factor: u32,
    /// Proven constant trip count, if statically determinable via SCEV.
    pub trip_count: Option<u64>,
    /// Original IR node count across all blocks of the natural loop.
    pub original_nodes: usize,
    /// Estimated total IR nodes after unrolling (`original_nodes * factor`).
    pub estimated_nodes: usize,
    /// `true` if a remainder/epilogue loop is needed after partial unrolling.
    pub needs_epilogue: bool,
}

/// Plans deterministic full or bounded-factor (`2` / `4`) loop unrolling for all
/// natural loops in `arena` under the strict `config` node-budget cap.
#[must_use]
pub fn plan_bounded_unroll(arena: &UpqFunctionArena, config: UnrollConfig) -> Vec<UnrollPlan> {
    if arena.nodes.is_empty() || arena.block_spans.is_empty() || config.max_node_budget == 0 {
        return Vec::new();
    }

    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    let loop_forest = compute_loops(&cfg, &dom);
    if loop_forest.loops.is_empty() {
        return Vec::new();
    }

    let scev = analyze_scev_and_lsr_with_loops(arena, &cfg, &dom, &loop_forest);
    let mut plans = Vec::new();

    for lp in &loop_forest.loops {
        let original_nodes: usize = lp
            .blocks
            .iter()
            .filter_map(|b| arena.block_spans.get(b.index()))
            .map(|span| span.node_len as usize)
            .sum();

        if original_nodes == 0 || original_nodes > config.max_node_budget {
            continue;
        }

        let loop_blocks: BTreeSet<BlockId> = lp.blocks.iter().copied().collect();
        let trip_count = compute_constant_trip_count(arena, lp, &loop_blocks, &scev.exprs);

        // Full unroll if constant trip count is known and fits both caps.
        if let Some(tc) = trip_count
            && tc >= 1
            && tc <= config.max_full_unroll
            && let Ok(factor) = u32::try_from(tc)
        {
            let estimated = original_nodes.saturating_mul(factor as usize);
            if estimated <= config.max_node_budget {
                plans.push(UnrollPlan {
                    loop_header: lp.header,
                    kind: UnrollKind::Full,
                    factor,
                    trip_count: Some(tc),
                    original_nodes,
                    estimated_nodes: estimated,
                    needs_epilogue: false,
                });
                continue;
            }
        }

        // Bounded partial unroll: prefer factor 4, then factor 2, respecting budget & trip count.
        for factor in [4u32, 2u32] {
            let estimated = original_nodes.saturating_mul(factor as usize);
            if estimated > config.max_node_budget {
                continue;
            }
            if trip_count.is_some_and(|tc| tc < u64::from(factor)) {
                continue;
            }
            let needs_epilogue = trip_count.is_none_or(|tc| tc % u64::from(factor) != 0);
            plans.push(UnrollPlan {
                loop_header: lp.header,
                kind: UnrollKind::Partial,
                factor,
                trip_count,
                original_nodes,
                estimated_nodes: estimated,
                needs_epilogue,
            });
            break;
        }
    }

    plans
}

fn compute_constant_trip_count(
    arena: &UpqFunctionArena,
    lp: &NaturalLoop,
    loop_blocks: &BTreeSet<BlockId>,
    exprs: &BTreeMap<NodeId, ScevExpr>,
) -> Option<u64> {
    let header_raw = lp.header.raw();

    for &blk in &lp.blocks {
        let Some((_, term)) = last_non_nop_node(arena, blk) else {
            continue;
        };
        if term.opcode() != Some(OpCode::Branch) {
            continue;
        }

        let true_blk = BlockId(term.b);
        let false_blk = BlockId(term.c);
        let true_in = loop_blocks.contains(&true_blk);
        let false_in = loop_blocks.contains(&false_blk);
        if true_in == false_in {
            continue;
        }

        let Some(cond_node) = arena.node(NodeId(term.a)) else {
            continue;
        };
        if cond_node.opcode() != Some(OpCode::ICmp) {
            continue;
        }
        let Some(raw_pred) = CmpPred::from_u32(cond_node.c) else {
            continue;
        };
        let continue_pred = if true_in {
            raw_pred
        } else {
            invert_cmp_pred(raw_pred)
        };

        let lhs = exprs.get(&NodeId(cond_node.a)).copied();
        let rhs = exprs.get(&NodeId(cond_node.b)).copied();

        let base_tc = match (lhs, rhs) {
            (
                Some(ScevExpr::AddRec {
                    start,
                    step,
                    loop_header,
                }),
                Some(ScevExpr::Constant(bound)),
            ) if loop_header == header_raw => {
                eval_trip_count_for_addrec(start, step, bound, continue_pred)
            }
            (
                Some(ScevExpr::Constant(bound)),
                Some(ScevExpr::AddRec {
                    start,
                    step,
                    loop_header,
                }),
            ) if loop_header == header_raw => {
                eval_trip_count_for_addrec(start, step, bound, swap_cmp_pred(continue_pred))
            }
            _ => None,
        };

        if let Some(tc) = base_tc {
            return if blk == lp.header {
                Some(tc)
            } else {
                tc.checked_add(1)
            };
        }
    }

    None
}

fn eval_trip_count_for_addrec(
    start: i64,
    step: i64,
    bound: i64,
    continue_pred: CmpPred,
) -> Option<u64> {
    if step == 0 {
        return None;
    }

    let s = i128::from(start);
    let d = i128::from(step);
    let b = i128::from(bound);

    let normalized = match continue_pred {
        CmpPred::LtU if start >= 0 && bound >= 0 => CmpPred::LtS,
        CmpPred::LeU if start >= 0 && bound >= 0 => CmpPred::LeS,
        CmpPred::GtU if start >= 0 && bound >= 0 => CmpPred::GtS,
        CmpPred::GeU if start >= 0 && bound >= 0 => CmpPred::GeS,
        other => other,
    };

    let trips_i128 = if d > 0 {
        match normalized {
            CmpPred::LtS => {
                if s >= b {
                    0
                } else {
                    ((b - s - 1) / d) + 1
                }
            }
            CmpPred::LeS => {
                if s > b {
                    0
                } else {
                    ((b - s) / d) + 1
                }
            }
            CmpPred::Ne => {
                if s == b {
                    0
                } else if b > s && (b - s) % d == 0 {
                    (b - s) / d
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    } else {
        let abs_d = -d;
        match normalized {
            CmpPred::GtS => {
                if s <= b {
                    0
                } else {
                    ((s - b - 1) / abs_d) + 1
                }
            }
            CmpPred::GeS => {
                if s < b {
                    0
                } else {
                    ((s - b) / abs_d) + 1
                }
            }
            CmpPred::Ne => {
                if s == b {
                    0
                } else if s > b && (s - b) % abs_d == 0 {
                    (s - b) / abs_d
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    };

    u64::try_from(trips_i128).ok()
}

const fn invert_cmp_pred(pred: CmpPred) -> CmpPred {
    match pred {
        CmpPred::Eq => CmpPred::Ne,
        CmpPred::Ne => CmpPred::Eq,
        CmpPred::LtS => CmpPred::GeS,
        CmpPred::LeS => CmpPred::GtS,
        CmpPred::GtS => CmpPred::LeS,
        CmpPred::GeS => CmpPred::LtS,
        CmpPred::LtU => CmpPred::GeU,
        CmpPred::LeU => CmpPred::GtU,
        CmpPred::GtU => CmpPred::LeU,
        CmpPred::GeU => CmpPred::LtU,
    }
}

const fn swap_cmp_pred(pred: CmpPred) -> CmpPred {
    match pred {
        CmpPred::Eq => CmpPred::Eq,
        CmpPred::Ne => CmpPred::Ne,
        CmpPred::LtS => CmpPred::GtS,
        CmpPred::LeS => CmpPred::GeS,
        CmpPred::GtS => CmpPred::LtS,
        CmpPred::GeS => CmpPred::LeS,
        CmpPred::LtU => CmpPred::GtU,
        CmpPred::LeU => CmpPred::GeU,
        CmpPred::GtU => CmpPred::LtU,
        CmpPred::GeU => CmpPred::LeU,
    }
}

// ============================================================================
// 4. Tail-Call Optimization (TCO) Detector
// ============================================================================

/// Classification of a self-recursive tail-call site eligible for zero-stack-frame
/// loop conversion.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum TcoKind {
    /// Explicit self-recursive `OpCode::TailCall` terminator.
    ExplicitTailCall,
    /// Self-recursive `OpCode::Call` immediately followed by `OpCode::Return(call_node)`
    /// with no intervening non-`Nop` instructions.
    CallFollowedByReturn,
}

/// Self-recursive tail-call candidate detected by [`detect_tco_candidates`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TcoCandidate {
    /// Basic block containing the tail-recursive call.
    pub block: BlockId,
    /// The `OpCode::TailCall` or `OpCode::Call` node.
    pub call_node: NodeId,
    /// Associated `OpCode::Return` node for [`TcoKind::CallFollowedByReturn`],
    /// or `None` for [`TcoKind::ExplicitTailCall`].
    pub return_node: Option<NodeId>,
    /// Target `fn_def_id` (equals `arena.fn_def_id`).
    pub callee_fn_def_id: u64,
    /// Tail-call classification.
    pub kind: TcoKind,
}

/// Detects self-recursive `OpCode::TailCall` terminators and self-recursive
/// `OpCode::Call` nodes immediately followed by `OpCode::Return(call_node)` in
/// `arena` that are eligible for zero-stack-frame loop conversion.
#[must_use]
pub fn detect_tco_candidates(arena: &UpqFunctionArena) -> Vec<TcoCandidate> {
    let mut candidates = Vec::new();
    let self_id = arena.fn_def_id;

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let block = BlockId(b_idx as u32);
        let start = span.node_start as usize;
        let end = start
            .saturating_add(span.node_len as usize)
            .min(arena.nodes.len());
        if start >= end {
            continue;
        }

        // Locate the last two non-Nop nodes in the block.
        let mut last_two: [Option<(NodeId, &UpqNode)>; 2] = [None, None];
        let mut found = 0usize;
        for idx in (start..end).rev() {
            let node = &arena.nodes[idx];
            if node.opcode() == Some(OpCode::Nop) {
                continue;
            }
            last_two[found] = Some((NodeId(idx as u32), node));
            found += 1;
            if found == 2 {
                break;
            }
        }

        let Some((last_id, last_node)) = last_two[0] else {
            continue;
        };

        match last_node.opcode() {
            Some(OpCode::TailCall) => {
                if u64::from(last_node.a) == self_id
                    && (last_node.flags & NodeFlags::HAS_UNWIND_EDGE) == 0
                {
                    candidates.push(TcoCandidate {
                        block,
                        call_node: last_id,
                        return_node: None,
                        callee_fn_def_id: self_id,
                        kind: TcoKind::ExplicitTailCall,
                    });
                }
            }
            Some(OpCode::Return) => {
                let Some((prev_id, prev_node)) = last_two[1] else {
                    continue;
                };
                if prev_node.opcode() != Some(OpCode::Call)
                    || u64::from(prev_node.a) != self_id
                    || (prev_node.flags & NodeFlags::HAS_UNWIND_EDGE) != 0
                {
                    continue;
                }
                let returns_call_result = last_node.a == prev_id.raw()
                    || (last_node.a == NodeId::NONE.raw()
                        && arena.node_type(prev_id) == Some(TypeId::UNIT));
                if returns_call_result {
                    candidates.push(TcoCandidate {
                        block,
                        call_node: prev_id,
                        return_node: Some(last_id),
                        callee_fn_def_id: self_id,
                        kind: TcoKind::CallFollowedByReturn,
                    });
                }
            }
            _ => {}
        }
    }

    candidates
}

// ============================================================================
// Shared Internal Helpers
// ============================================================================

fn build_cfg_view(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_spans.len();
    if num_blocks == 0 {
        return CfgView::new(0, BlockId::NONE);
    }

    let mut cfg = CfgView::new(num_blocks, BlockId(0));
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let from = BlockId(b_idx as u32);
        if span.succ_len > 0
            && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
        {
            for &succ_raw in succs {
                cfg.add_edge(from, BlockId(succ_raw));
            }
        } else if let Some((_, term)) = last_non_nop_node(arena, from) {
            match term.opcode() {
                Some(OpCode::Jump) => cfg.add_edge(from, BlockId(term.a)),
                Some(OpCode::Branch) => {
                    cfg.add_edge(from, BlockId(term.b));
                    cfg.add_edge(from, BlockId(term.c));
                }
                _ => {}
            }
        }
    }
    cfg
}

fn build_node_to_block(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let mut map = vec![BlockId::NONE; arena.nodes.len()];
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let bid = BlockId(b_idx as u32);
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(map.len());
        for slot in &mut map[start..end] {
            *slot = bid;
        }
    }
    map
}

fn last_non_nop_node(arena: &UpqFunctionArena, block: BlockId) -> Option<(NodeId, &UpqNode)> {
    let span = arena.block_spans.get(block.index())?;
    let start = span.node_start as usize;
    let end = start
        .saturating_add(span.node_len as usize)
        .min(arena.nodes.len());
    for idx in (start..end).rev() {
        let node = &arena.nodes[idx];
        if node.opcode() != Some(OpCode::Nop) {
            return Some((NodeId(idx as u32), node));
        }
    }
    None
}

fn const_int_value(node: &UpqNode) -> Option<i64> {
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
        OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
        _ => None,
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

    fn meta_inline() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn meta_ext() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        )
    }

    fn pure_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    }

    fn term_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    }

    fn mk_const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            pure_flags(),
            val as u64,
            0,
        )
    }

    fn mk_param(idx: u32) -> UpqNode {
        UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), idx, 0, 0)
    }

    fn mk_bin(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(op, meta_inline(), pure_flags(), lhs.raw(), rhs.raw(), 0)
    }

    fn mk_icmp(pred: CmpPred, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::ICmp,
            meta_inline(),
            pure_flags(),
            lhs.raw(),
            rhs.raw(),
            pred.as_u32(),
        )
    }

    fn mk_jump(target: BlockId) -> UpqNode {
        UpqNode::new(OpCode::Jump, meta_inline(), term_flags(), target.raw(), 0, 0)
    }

    fn mk_branch(cond: NodeId, t_blk: BlockId, f_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            meta_inline(),
            term_flags(),
            cond.raw(),
            t_blk.raw(),
            f_blk.raw(),
        )
    }

    fn mk_return(val: NodeId) -> UpqNode {
        UpqNode::new(OpCode::Return, meta_inline(), term_flags(), val.raw(), 0, 0)
    }

    fn mk_trap() -> UpqNode {
        UpqNode::new(OpCode::Trap, meta_inline(), term_flags(), 0, 0, 0)
    }

    fn mk_unreachable() -> UpqNode {
        UpqNode::new(OpCode::Unreachable, meta_inline(), term_flags(), 0, 0, 0)
    }

    fn mk_nop() -> UpqNode {
        UpqNode::new(OpCode::Nop, meta_inline(), pure_flags(), 0, 0, 0)
    }

    /// Builds a standard header-tested counted loop:
    /// - `b0` (entry): `c_start`, `c_step`, `c_bound`, `c_scale`, `Jump(b1)`
    /// - `b1` (header): `iv = Phi(b0: c_start, b2: iv_next)`, `cond = ICmp(pred, iv, c_bound)`, `Branch(cond, b2, b3)`
    /// - `b2` (body/latch): `mul = IMul(iv, c_scale)`, `iv_next = IAdd(iv, c_step)`, `Jump(b1)`
    /// - `b3` (exit): `Return(iv)`
    fn build_counted_loop(
        start: i64,
        step: i64,
        bound: i64,
        pred: CmpPred,
        scale: i64,
    ) -> (UpqFunctionArena, BlockId, NodeId, NodeId) {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let b2 = b.new_block();
        let b3 = b.new_block();

        b.switch_to_block(b0);
        let c_start = b.emit(mk_const_i64(start), TY_I64, DebugSpan::DUMMY);
        let c_step = b.emit(mk_const_i64(step), TY_I64, DebugSpan::DUMMY);
        let c_bound = b.emit(mk_const_i64(bound), TY_I64, DebugSpan::DUMMY);
        let c_scale = b.emit(mk_const_i64(scale), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_jump(b1), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b0, b1);

        // Reserve ext_operands for Phi(b0 -> c_start, b2 -> iv_next_placeholder).
        let (phi_off, phi_len) = b.push_ext_operands(&[b0.raw(), c_start.raw(), b2.raw(), 0]);

        b.switch_to_block(b1);
        let iv = b.emit(
            UpqNode::new(OpCode::Phi, meta_ext(), pure_flags(), phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = b.emit(mk_icmp(pred, iv, c_bound), TY_BOOL, DebugSpan::DUMMY);
        b.emit(mk_branch(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b1, b2);
        b.add_edge(b1, b3);

        b.switch_to_block(b2);
        let mul = b.emit(mk_bin(OpCode::IMul, iv, c_scale), TY_I64, DebugSpan::DUMMY);
        let iv_next = b.emit(mk_bin(OpCode::IAdd, iv, c_step), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_jump(b1), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b2, b1);

        b.switch_to_block(b3);
        b.emit(mk_return(iv), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(100, 1);
        // Patch the Phi back-edge value slot with final iv_next NodeId.
        arena.ext_operands[(phi_off + 3) as usize] = iv_next.raw();
        (arena, b1, iv, mul)
    }

    // ------------------------------------------------------------------------
    // Tests for 1: Wu-Larus Static Branch Probability & Block Frequency
    // ------------------------------------------------------------------------

    #[test]
    fn wu_larus_heuristics_trap_return_and_equal_branches() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let trap_blk = b.new_block();
        let mid = b.new_block();
        let early_ret = b.new_block();
        let diamond = b.new_block();
        let left = b.new_block();
        let right = b.new_block();
        let join = b.new_block();

        b.switch_to_block(entry);
        let p0 = b.emit(mk_param(0), TY_BOOL, DebugSpan::DUMMY);
        let p1 = b.emit(mk_param(1), TY_BOOL, DebugSpan::DUMMY);
        let p2 = b.emit(mk_param(2), TY_BOOL, DebugSpan::DUMMY);
        let c0 = b.emit(mk_const_i64(0), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_branch(p0, trap_blk, mid), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(entry, trap_blk);
        b.add_edge(entry, mid);

        b.switch_to_block(trap_blk);
        b.emit(mk_trap(), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(mid);
        b.emit(mk_branch(p1, early_ret, diamond), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(mid, early_ret);
        b.add_edge(mid, diamond);

        b.switch_to_block(early_ret);
        b.emit(mk_return(c0), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(diamond);
        b.emit(mk_branch(p2, left, right), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(diamond, left);
        b.add_edge(diamond, right);

        b.switch_to_block(left);
        b.emit(mk_jump(join), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(left, join);

        b.switch_to_block(right);
        b.emit(mk_jump(join), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(right, join);

        b.switch_to_block(join);
        b.emit(mk_return(c0), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(1, 1);
        let profile = estimate_wu_larus_frequencies(&arena);

        assert!(profile.converged);
        // Trap exit = 0 bps, non-trap = 10_000 bps.
        assert_eq!(profile.edge_prob_bps(entry, trap_blk), 0);
        assert_eq!(profile.edge_prob_bps(entry, mid), 10_000);
        // Return exit = 2_800 bps, non-return = 7_200 bps.
        assert_eq!(profile.edge_prob_bps(mid, early_ret), 2_800);
        assert_eq!(profile.edge_prob_bps(mid, diamond), 7_200);
        // Equal branches = 5_000 / 5_000 bps.
        assert_eq!(profile.edge_prob_bps(diamond, left), 5_000);
        assert_eq!(profile.edge_prob_bps(diamond, right), 5_000);

        // Exact integer fixed-point frequencies:
        assert_eq!(profile.block_freq(entry), 10_000);
        assert_eq!(profile.block_freq(trap_blk), 0);
        assert_eq!(profile.block_freq(mid), 10_000);
        assert_eq!(profile.block_freq(early_ret), 2_800);
        assert_eq!(profile.block_freq(diamond), 7_200);
        assert_eq!(profile.block_freq(left), 3_600);
        assert_eq!(profile.block_freq(right), 3_600);
        assert_eq!(profile.block_freq(join), 7_200);
    }

    #[test]
    fn wu_larus_loop_backedge_8800_bps_and_converged_frequency() {
        let (arena, header, _, _) = build_counted_loop(0, 1, 10, CmpPred::LtS, 4);
        let entry = BlockId(0);
        let body = BlockId(2);
        let exit = BlockId(3);

        let profile = estimate_wu_larus_frequencies(&arena);
        assert!(profile.converged);
        // Header stays in loop with 8800 bps, exits with 1200 bps.
        assert_eq!(profile.edge_prob_bps(header, body), 8_800);
        assert_eq!(profile.edge_prob_bps(header, exit), 1_200);
        // Latch jumps unconditionally back to header (10_000 bps).
        assert_eq!(profile.edge_prob_bps(body, header), 10_000);

        // Header frequency converges near 10_000 / 0.12 ≈ 83_333 (>> entry frequency).
        let entry_f = profile.block_freq(entry);
        let header_f = profile.block_freq(header);
        let body_f = profile.block_freq(body);
        let exit_f = profile.block_freq(exit);

        assert_eq!(entry_f, ENTRY_BLOCK_FREQ);
        assert!(header_f > 80_000 && header_f <= 83_334);
        assert!(body_f > 70_000 && body_f < header_f);
        assert!((9_900..=10_000).contains(&exit_f));

        // Deterministic across repeated runs.
        assert_eq!(profile, estimate_wu_larus_frequencies(&arena));
    }

    #[test]
    fn wu_larus_unreachable_block_gets_zero_probability() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b_unreach = b.new_block();
        let b_ok = b.new_block();

        b.switch_to_block(b0);
        let cond = b.emit(mk_param(0), TY_BOOL, DebugSpan::DUMMY);
        let val = b.emit(mk_const_i64(7), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_branch(cond, b_ok, b_unreach), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b0, b_ok);
        b.add_edge(b0, b_unreach);

        b.switch_to_block(b_unreach);
        b.emit(mk_unreachable(), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b_ok);
        b.emit(mk_return(val), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(2, 1);
        let profile = estimate_wu_larus_frequencies(&arena);
        assert_eq!(profile.edge_prob_bps(b0, b_unreach), 0);
        assert_eq!(profile.edge_prob_bps(b0, b_ok), 10_000);
        assert_eq!(profile.block_freq(b_unreach), 0);
        assert_eq!(profile.block_freq(b_ok), 10_000);
    }

    // ------------------------------------------------------------------------
    // Tests for 2: Scalar Evolution (SCEV) & Loop Strength Reduction (LSR)
    // ------------------------------------------------------------------------

    #[test]
    fn scev_infers_addrec_and_lsr_reduces_loop_mul_to_incremental_add() {
        // Loop: i = {2, +, 3}_L1; body computes mul = i * 8 -> {16, +, 24}_L1.
        let (arena, header, iv_node, mul_node) = build_counted_loop(2, 3, 32, CmpPred::LtS, 8);
        let report = analyze_scev_and_lsr(&arena);

        assert_eq!(
            report.exprs.get(&iv_node),
            Some(&ScevExpr::AddRec {
                start: 2,
                step: 3,
                loop_header: header.raw(),
            })
        );
        assert_eq!(
            report.exprs.get(&mul_node),
            Some(&ScevExpr::AddRec {
                start: 16,
                step: 24,
                loop_header: header.raw(),
            })
        );
        assert_eq!(report.basic_ivs.get(&header), Some(&vec![iv_node]));

        assert_eq!(report.lsr_candidates.len(), 1);
        let cand = report.lsr_candidates[0];
        assert_eq!(cand.mul_node, mul_node);
        assert_eq!(cand.loop_header, header);
        assert_eq!(cand.base_iv_node, iv_node);
        assert_eq!(cand.scale_factor, 8);
        assert_eq!(cand.reduced_start, 16);
        assert_eq!(cand.reduced_step, 24);

        // Verify SCEV evaluation matches direct computation at iteration k.
        let mul_expr = report.exprs[&mul_node];
        assert_eq!(mul_expr.evaluate_at(0), Some(16));
        assert_eq!(mul_expr.evaluate_at(1), Some(40));
        assert_eq!(mul_expr.evaluate_at(5), Some(136));
    }

    #[test]
    fn scev_handles_countdown_isub_iv_and_overflow_fails_closed() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let b2 = b.new_block();
        let b3 = b.new_block();

        b.switch_to_block(b0);
        let c_start = b.emit(mk_const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c_step = b.emit(mk_const_i64(2), TY_I64, DebugSpan::DUMMY);
        let c_zero = b.emit(mk_const_i64(0), TY_I64, DebugSpan::DUMMY);
        let c_scale = b.emit(mk_const_i64(4), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_jump(b1), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b0, b1);

        let (phi_off, phi_len) = b.push_ext_operands(&[b0.raw(), c_start.raw(), b2.raw(), 0]);
        b.switch_to_block(b1);
        let iv = b.emit(
            UpqNode::new(OpCode::Phi, meta_ext(), pure_flags(), phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = b.emit(mk_icmp(CmpPred::GtS, iv, c_zero), TY_BOOL, DebugSpan::DUMMY);
        b.emit(mk_branch(cond, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b1, b2);
        b.add_edge(b1, b3);

        b.switch_to_block(b2);
        let mul = b.emit(mk_bin(OpCode::IMul, c_scale, iv), TY_I64, DebugSpan::DUMMY);
        let iv_next = b.emit(mk_bin(OpCode::ISub, iv, c_step), TY_I64, DebugSpan::DUMMY);
        b.emit(mk_jump(b1), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b2, b1);

        b.switch_to_block(b3);
        b.emit(mk_return(iv), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(101, 1);
        arena.ext_operands[(phi_off + 3) as usize] = iv_next.raw();

        let report = analyze_scev_and_lsr(&arena);
        assert_eq!(
            report.exprs.get(&iv),
            Some(&ScevExpr::AddRec {
                start: 10,
                step: -2,
                loop_header: b1.raw(),
            })
        );
        assert_eq!(report.lsr_candidates.len(), 1);
        assert_eq!(report.lsr_candidates[0].mul_node, mul);
        assert_eq!(report.lsr_candidates[0].reduced_start, 40);
        assert_eq!(report.lsr_candidates[0].reduced_step, -8);

        // Overflow safety check on ScevExpr arithmetic.
        let huge = ScevExpr::AddRec {
            start: i64::MAX,
            step: 1,
            loop_header: 1,
        };
        assert_eq!(huge.scale(2), ScevExpr::Unknown);
        assert_eq!(huge.add(ScevExpr::Constant(1)), ScevExpr::Unknown);
    }

    // ------------------------------------------------------------------------
    // Tests for 3: Bounded Loop Unroll Planner
    // ------------------------------------------------------------------------

    #[test]
    fn bounded_unroll_plans_full_unroll_for_small_constant_trip_count() {
        // 6 iterations, loop has 6 nodes (3 in header + 3 in body), budget = 64 -> Full unroll x6.
        let (arena, header, _, _) = build_counted_loop(0, 1, 6, CmpPred::LtS, 4);
        let plans = plan_bounded_unroll(
            &arena,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 64,
            },
        );

        assert_eq!(plans.len(), 1);
        let plan = plans[0];
        assert_eq!(plan.loop_header, header);
        assert_eq!(plan.kind, UnrollKind::Full);
        assert_eq!(plan.factor, 6);
        assert_eq!(plan.trip_count, Some(6));
        assert_eq!(plan.original_nodes, 6);
        assert_eq!(plan.estimated_nodes, 36);
        assert!(!plan.needs_epilogue);
    }

    #[test]
    fn bounded_unroll_plans_partial_factor_4_or_2_and_enforces_node_budget() {
        // 100 iterations (> max_full_unroll=8), 6 nodes in loop.
        let (arena, header, _, _) = build_counted_loop(0, 1, 100, CmpPred::LtS, 4);

        // Budget 30 allows factor 4 (6 * 4 = 24 <= 30), exact divisibility -> no epilogue.
        let plans_x4 = plan_bounded_unroll(
            &arena,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 30,
            },
        );
        assert_eq!(plans_x4.len(), 1);
        assert_eq!(plans_x4[0].loop_header, header);
        assert_eq!(plans_x4[0].kind, UnrollKind::Partial);
        assert_eq!(plans_x4[0].factor, 4);
        assert_eq!(plans_x4[0].estimated_nodes, 24);
        assert!(!plans_x4[0].needs_epilogue);

        // Tighter budget 15 rules out factor 4 (24 > 15), selects factor 2 (12 <= 15).
        let plans_x2 = plan_bounded_unroll(
            &arena,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 15,
            },
        );
        assert_eq!(plans_x2.len(), 1);
        assert_eq!(plans_x2[0].kind, UnrollKind::Partial);
        assert_eq!(plans_x2[0].factor, 2);
        assert_eq!(plans_x2[0].estimated_nodes, 12);
        assert!(!plans_x2[0].needs_epilogue);

        // Budget 10 rules out even factor 2 (12 > 10) -> no unroll plan emitted.
        let plans_none = plan_bounded_unroll(
            &arena,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 10,
            },
        );
        assert!(plans_none.is_empty());

        // Non-divisible trip count (101) with factor 4 requires epilogue.
        let (arena_odd, _, _, _) = build_counted_loop(0, 1, 101, CmpPred::LtS, 4);
        let plans_odd = plan_bounded_unroll(
            &arena_odd,
            UnrollConfig {
                max_full_unroll: 8,
                max_node_budget: 64,
            },
        );
        assert_eq!(plans_odd.len(), 1);
        assert_eq!(plans_odd[0].factor, 4);
        assert!(plans_odd[0].needs_epilogue);
    }

    // ------------------------------------------------------------------------
    // Tests for 4: Tail-Call Optimization (TCO) Detector
    // ------------------------------------------------------------------------

    #[test]
    fn tco_detects_explicit_tailcall_and_call_return_and_rejects_non_tco() {
        let self_fn_id: u64 = 42;
        let other_fn_id: u64 = 99;

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let b_explicit = b.new_block();
        let b_call_ret = b.new_block();
        let b_non_tail = b.new_block();
        let b_other_callee = b.new_block();
        let b_unwind = b.new_block();

        b.switch_to_block(entry);
        let arg = b.emit(mk_param(0), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(mk_const_i64(1), TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(mk_param(1), TY_BOOL, DebugSpan::DUMMY);
        b.emit(
            mk_branch(cond, b_explicit, b_call_ret),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.add_edge(entry, b_explicit);
        b.add_edge(entry, b_call_ret);

        // Eligible #1: Explicit self-recursive TailCall.
        b.switch_to_block(b_explicit);
        let explicit_tc = b.emit(
            UpqNode::new(
                OpCode::TailCall,
                meta_inline(),
                term_flags(),
                self_fn_id as u32,
                arg.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // Eligible #2: Self-recursive Call immediately followed by Nop + Return(call).
        b.switch_to_block(b_call_ret);
        let call_ret_node = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY,
                self_fn_id as u32,
                arg.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(mk_nop(), TY_UNIT, DebugSpan::DUMMY);
        let ret_node = b.emit(mk_return(call_ret_node), TY_UNIT, DebugSpan::DUMMY);

        // Ineligible #1: Post-call arithmetic `Call + 1` before Return.
        b.switch_to_block(b_non_tail);
        let non_tail_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY,
                self_fn_id as u32,
                arg.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let plus_one = b.emit(
            mk_bin(OpCode::IAdd, non_tail_call, one),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(mk_return(plus_one), TY_UNIT, DebugSpan::DUMMY);

        // Ineligible #2: Call to a different function (not self-recursive).
        b.switch_to_block(b_other_callee);
        let other_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY,
                other_fn_id as u32,
                arg.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(mk_return(other_call), TY_UNIT, DebugSpan::DUMMY);

        // Ineligible #3: Self-recursive Call carrying HAS_UNWIND_EDGE.
        b.switch_to_block(b_unwind);
        let unwind_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::HAS_UNWIND_EDGE),
                self_fn_id as u32,
                arg.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(mk_return(unwind_call), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(self_fn_id, 1);
        let candidates = detect_tco_candidates(&arena);

        assert_eq!(candidates.len(), 2);
        assert_eq!(
            candidates[0],
            TcoCandidate {
                block: b_explicit,
                call_node: explicit_tc,
                return_node: None,
                callee_fn_def_id: self_fn_id,
                kind: TcoKind::ExplicitTailCall,
            }
        );
        assert_eq!(
            candidates[1],
            TcoCandidate {
                block: b_call_ret,
                call_node: call_ret_node,
                return_node: Some(ret_node),
                callee_fn_def_id: self_fn_id,
                kind: TcoKind::CallFollowedByReturn,
            }
        );
    }
}
