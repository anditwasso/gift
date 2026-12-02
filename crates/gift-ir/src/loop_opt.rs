// SPDX-License-Identifier: MPL-2.0
//! Deterministic loop optimization: Wu-Larus static branch probability & block
//! frequency estimation, Scalar Evolution (SCEV), Loop Strength Reduction (LSR),
//! bounded loop unroll planning, and Tail-Call Optimization (TCO) detection over
//! [`UpqFunctionArena`].
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only, zero randomized hash tables, zero floats).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::dom::{CfgView, DomTree, LoopForest, NaturalLoop, compute_loops};
use crate::module::CmpPred;
use crate::unified_kernel::node_operand_ids;
use crate::upq::{
    BlockId, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode,
};

/// Fixed-point probability denominator (`100.00%` in basis points).
pub const BPS_SCALE: u32 = 10_000;
/// Wu-Larus Loop Branch Heuristic: back-edge / stay-in-loop probability (`88.00%`).
pub const WU_LARUS_LOOP_BACKEDGE_BPS: u32 = 8_800;
/// Wu-Larus Trap / Unreachable Heuristic: probability of trap/unreachable branch (`0.00%`).
pub const WU_LARUS_TRAP_EXIT_BPS: u32 = 0;
/// Wu-Larus Return Heuristic: probability of return-exit branch (`28.00%`).
pub const WU_LARUS_RETURN_EXIT_BPS: u32 = 2_800;
/// Wu-Larus Equal-Branch fallback probability (`50.00%`).
pub const WU_LARUS_EQUAL_BRANCH_BPS: u32 = 5_000;
/// Fixed-point execution frequency assigned to the function entry block (`1.0000x`).
pub const ENTRY_BLOCK_FREQ: u64 = 10_000;
/// Maximum fixed-point iterations for block frequency propagation.
pub const MAX_FREQ_PROPAGATION_ITERS: usize = 128;
/// Saturation ceiling for fixed-point block frequencies (prevents overflow on infinite loops).
pub const MAX_BLOCK_FREQ: u64 = 1_000_000_000;

const MAX_SCEV_PROPAGATION_ROUNDS: usize = 32;

// 1. Wu-Larus Static Branch Probability & Block Frequency Estimation

/// Deterministic static branch probability and fixed-point block frequency profile.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct WuLarusProfile {
    pub edge_probs_bps: BTreeMap<(BlockId, BlockId), u32>,
    pub block_freqs: Vec<u64>,
    pub iterations: usize,
    pub converged: bool,
}

impl WuLarusProfile {
    /// Static branch probability in basis points (`0..=10_000`) for `from -> to`, or `0`.
    #[must_use]
    pub fn edge_prob_bps(&self, from: BlockId, to: BlockId) -> u32 {
        self.edge_probs_bps.get(&(from, to)).copied().unwrap_or(0)
    }

    /// Fixed-point execution frequency of `block`, or `0` if out of bounds.
    #[must_use]
    pub fn block_freq(&self, block: BlockId) -> u64 {
        if block.is_none() {
            0
        } else {
            self.block_freqs.get(block.index()).copied().unwrap_or(0)
        }
    }
}

/// Estimates static branch probabilities and block execution frequencies for `arena`.
#[must_use]
pub fn estimate_wu_larus_frequencies(arena: &UpqFunctionArena) -> WuLarusProfile {
    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    estimate_wu_larus_frequencies_with_cfg(arena, &cfg, &dom)
}

/// Estimates static branch probabilities and block execution frequencies using precomputed CFG/dom.
#[must_use]
pub fn estimate_wu_larus_frequencies_with_cfg(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
) -> WuLarusProfile {
    let num_blocks = cfg.num_blocks();
    let entry = cfg.entry();
    if num_blocks == 0 || entry.is_none() || !dom.is_reachable(entry) {
        return WuLarusProfile {
            block_freqs: vec![0; num_blocks],
            converged: true,
            ..Default::default()
        };
    }

    let loop_forest = compute_loops(cfg, dom);
    let mut edge_probs_bps = BTreeMap::new();
    for &u in dom.rpo() {
        match cfg.succs(u) {
            [] => {}
            &[s0] => {
                edge_probs_bps.insert((u, s0), BPS_SCALE);
            }
            &[s0, s1] => {
                let (p0, p1) = classify_two_way_branch(arena, dom, &loop_forest, u, s0, s1);
                edge_probs_bps.insert((u, s0), p0);
                edge_probs_bps.insert((u, s1), p1);
            }
            succs => assign_multiway_branch_probs(arena, u, succs, &mut edge_probs_bps),
        }
    }

    let mut block_freqs = vec![0u64; num_blocks];
    block_freqs[entry.index()] = ENTRY_BLOCK_FREQ;
    let (mut iterations, mut converged) = (0usize, false);

    for iter in 1..=MAX_FREQ_PROPAGATION_ITERS {
        iterations = iter;
        let mut changed = false;
        for &b in dom.rpo() {
            let mut acc = if b == entry {
                u128::from(ENTRY_BLOCK_FREQ)
            } else {
                0
            };
            for &pred in cfg.preds(b) {
                if !dom.is_reachable(pred) {
                    continue;
                }
                let pf = u128::from(block_freqs[pred.index()]);
                let p = u128::from(edge_probs_bps.get(&(pred, b)).copied().unwrap_or(0));
                acc = acc.saturating_add(pf.saturating_mul(p) / u128::from(BPS_SCALE));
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

const fn split_bps(first_matches: bool, match_bps: u32) -> (u32, u32) {
    if first_matches {
        (match_bps, BPS_SCALE - match_bps)
    } else {
        (BPS_SCALE - match_bps, match_bps)
    }
}

fn is_trap_block(arena: &UpqFunctionArena, block: BlockId) -> bool {
    matches!(
        last_opcode(arena, block),
        Some(OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort)
    )
}

fn classify_two_way_branch(
    arena: &UpqFunctionArena,
    dom: &DomTree,
    loop_forest: &LoopForest,
    from: BlockId,
    s0: BlockId,
    s1: BlockId,
) -> (u32, u32) {
    let d = loop_forest.loop_depth(from);
    let is_ret = |b| {
        matches!(
            last_opcode(arena, b),
            Some(OpCode::Return | OpCode::TailCall)
        )
    };
    for (m0, m1, bps) in [
        (
            is_trap_block(arena, s0),
            is_trap_block(arena, s1),
            WU_LARUS_TRAP_EXIT_BPS,
        ),
        (
            dom.dominates(s0, from),
            dom.dominates(s1, from),
            WU_LARUS_LOOP_BACKEDGE_BPS,
        ),
        (
            d > 0 && loop_forest.loop_depth(s0) >= d,
            d > 0 && loop_forest.loop_depth(s1) >= d,
            WU_LARUS_LOOP_BACKEDGE_BPS,
        ),
        (is_ret(s0), is_ret(s1), WU_LARUS_RETURN_EXIT_BPS),
    ] {
        if m0 != m1 {
            return split_bps(m0, bps);
        }
    }
    (WU_LARUS_EQUAL_BRANCH_BPS, WU_LARUS_EQUAL_BRANCH_BPS)
}

fn assign_multiway_branch_probs(
    arena: &UpqFunctionArena,
    from: BlockId,
    succs: &[BlockId],
    edge_probs_bps: &mut BTreeMap<(BlockId, BlockId), u32>,
) {
    let traps: Vec<bool> = succs.iter().map(|&s| is_trap_block(arena, s)).collect();
    let active = traps.iter().filter(|&&t| !t).count();
    let denom = u32::try_from(if active == 0 { succs.len() } else { active }).unwrap_or(1);
    let (base, rem, mut seen) = (BPS_SCALE / denom, (BPS_SCALE % denom) as usize, 0usize);
    for (&s, &is_trap) in succs.iter().zip(&traps) {
        let prob = if active > 0 && is_trap {
            WU_LARUS_TRAP_EXIT_BPS
        } else {
            seen += 1;
            base + u32::from(seen <= rem)
        };
        edge_probs_bps.insert((from, s), prob);
    }
}

// 2. Scalar Evolution (SCEV) & Loop Strength Reduction (LSR)

/// Scalar Evolution (SCEV) representation for an SSA integer value.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ScevExpr {
    /// Compile-time signed 64-bit integer constant.
    Constant(i64),
    /// Affine induction recurrence `{start, +, step}_L` anchored at `loop_header`.
    AddRec {
        start: i64,
        step: i64,
        loop_header: u32,
    },
    /// Unanalyzable or non-affine expression.
    Unknown,
}

const fn checked_add_sub(a: i64, b: i64, sub: bool) -> Option<i64> {
    if sub {
        a.checked_sub(b)
    } else {
        a.checked_add(b)
    }
}

const fn opt_const(v: Option<i64>) -> ScevExpr {
    match v {
        Some(c) => ScevExpr::Constant(c),
        None => ScevExpr::Unknown,
    }
}

const fn opt_addrec(start: Option<i64>, step: Option<i64>, loop_header: u32) -> ScevExpr {
    match (start, step) {
        (Some(start), Some(step)) => ScevExpr::AddRec {
            start,
            step,
            loop_header,
        },
        _ => ScevExpr::Unknown,
    }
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
            Self::Constant(c) => opt_const(c.checked_mul(factor)),
            Self::AddRec {
                start,
                step,
                loop_header,
            } => opt_addrec(
                start.checked_mul(factor),
                step.checked_mul(factor),
                loop_header,
            ),
            Self::Unknown => Self::Unknown,
        }
    }

    const fn combine(self, other: Self, sub: bool) -> Self {
        match (self, other) {
            (Self::Constant(a), Self::Constant(b)) => opt_const(checked_add_sub(a, b, sub)),
            (
                Self::AddRec {
                    start,
                    step,
                    loop_header,
                },
                Self::Constant(c),
            ) => opt_addrec(checked_add_sub(start, c, sub), Some(step), loop_header),
            (
                Self::Constant(c),
                Self::AddRec {
                    start,
                    step,
                    loop_header,
                },
            ) if !sub => opt_addrec(start.checked_add(c), Some(step), loop_header),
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
            ) if h1 == h2 => opt_addrec(
                checked_add_sub(s1, s2, sub),
                checked_add_sub(st1, st2, sub),
                h1,
            ),
            _ => Self::Unknown,
        }
    }

    /// Adds two SCEV expressions using checked arithmetic.
    #[must_use]
    pub const fn add(self, other: Self) -> Self {
        self.combine(other, false)
    }

    /// Subtracts `other` from `self` using checked arithmetic.
    #[must_use]
    pub const fn sub(self, other: Self) -> Self {
        self.combine(other, true)
    }
}

/// Loop Strength Reduction (LSR) candidate replacing `c * {start, +, step}_L`.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LsrCandidate {
    pub mul_node: NodeId,
    pub loop_header: BlockId,
    pub base_iv_node: NodeId,
    pub scale_factor: i64,
    pub reduced_start: i64,
    pub reduced_step: i64,
}

/// Deterministic analysis output returned by [`analyze_scev_and_lsr`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct ScevLsrReport {
    pub exprs: BTreeMap<NodeId, ScevExpr>,
    pub basic_ivs: BTreeMap<BlockId, Vec<NodeId>>,
    pub lsr_candidates: Vec<LsrCandidate>,
}

/// Performs Scalar Evolution (SCEV) affine induction analysis and LSR candidate detection.
#[must_use]
pub fn analyze_scev_and_lsr(arena: &UpqFunctionArena) -> ScevLsrReport {
    let (cfg, dom, loop_forest) = compute_cfg_dom_loops(arena);
    analyze_scev_and_lsr_with_loops(arena, &cfg, &dom, &loop_forest)
}

fn phi_incoming_values(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    header: BlockId,
    phi_node: &UpqNode,
) -> Vec<(Option<BlockId>, NodeId)> {
    if phi_node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
        return arena
            .ext_slice(phi_node.a, phi_node.b)
            .map_or_else(Vec::new, |slice| {
                slice
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter_map(|&[p, v]| {
                        NodeId(v).is_some().then_some((Some(BlockId(p)), NodeId(v)))
                    })
                    .collect()
            });
    }
    let mut raw_ops = Vec::with_capacity(3);
    node_operand_ids(arena, phi_node, &mut raw_ops);
    let preds = cfg.preds(header);
    if preds.len() == raw_ops.len() {
        preds
            .iter()
            .zip(raw_ops)
            .map(|(&p, v)| (Some(p), NodeId(v)))
            .collect()
    } else {
        raw_ops.into_iter().map(|v| (None, NodeId(v))).collect()
    }
}

fn match_basic_iv_phi(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    node_to_block: &[BlockId],
    loop_blocks: &BTreeSet<BlockId>,
    header: BlockId,
    phi_id: NodeId,
    exprs: &BTreeMap<NodeId, ScevExpr>,
) -> Option<(i64, i64, NodeId)> {
    let incoming = phi_incoming_values(arena, cfg, header, arena.node(phi_id)?);
    if incoming.len() < 2 {
        return None;
    }
    let (mut outside, mut inside) = (Vec::new(), Vec::new());
    for (pred_opt, val_id) in incoming {
        let is_in = pred_opt.map_or_else(
            || {
                node_to_block
                    .get(val_id.index())
                    .is_some_and(|b| loop_blocks.contains(b))
            },
            |p| loop_blocks.contains(&p),
        );
        if is_in {
            inside.push(val_id);
        } else {
            outside.push(val_id);
        }
    }
    if outside.len() != 1 || inside.len() != 1 {
        return None;
    }
    let ScevExpr::Constant(start) = exprs.get(&outside[0]).copied()? else {
        return None;
    };
    let latch_id = inside[0];
    let latch = arena.node(latch_id)?;
    let const_of = |raw: u32| match exprs.get(&NodeId(raw)) {
        Some(ScevExpr::Constant(v)) => Some(*v),
        _ => None,
    };
    let step = match latch.opcode()? {
        OpCode::IAdd if latch.a == phi_id.raw() => const_of(latch.b)?,
        OpCode::IAdd if latch.b == phi_id.raw() => const_of(latch.a)?,
        OpCode::ISub if latch.a == phi_id.raw() => const_of(latch.b)?.checked_neg()?,
        _ => return None,
    };
    Some((start, step, latch_id))
}

fn record_scev(
    exprs: &mut BTreeMap<NodeId, ScevExpr>,
    iv_origin: &mut BTreeMap<NodeId, NodeId>,
    node_id: NodeId,
    derived: ScevExpr,
    origin: Option<NodeId>,
) -> bool {
    if derived == ScevExpr::Unknown || exprs.get(&node_id) == Some(&derived) {
        return false;
    }
    exprs.insert(node_id, derived);
    if let Some(orig) = origin {
        iv_origin.insert(node_id, orig);
    }
    true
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

    let node_to_block = build_node_to_block(arena);
    for (idx, node) in arena.nodes.iter().enumerate() {
        if let Some(val) = const_int_value(node) {
            report
                .exprs
                .insert(NodeId(idx as u32), ScevExpr::Constant(val));
        }
    }

    let loop_block_sets: BTreeMap<BlockId, BTreeSet<BlockId>> = loop_forest
        .loops
        .iter()
        .map(|lp| (lp.header, lp.blocks.iter().copied().collect()))
        .collect();
    let mut iv_origin = BTreeMap::new();

    for lp in &loop_forest.loops {
        let Some(loop_blocks) = loop_block_sets.get(&lp.header) else {
            continue;
        };
        for idx in block_node_range(arena, lp.header) {
            if arena.nodes[idx].opcode() != Some(OpCode::Phi) {
                continue;
            }
            let phi_id = NodeId(idx as u32);
            let Some((start, step, latch_id)) = match_basic_iv_phi(
                arena,
                cfg,
                &node_to_block,
                loop_blocks,
                lp.header,
                phi_id,
                &report.exprs,
            ) else {
                continue;
            };
            let loop_header = lp.header.raw();
            report.exprs.insert(
                phi_id,
                ScevExpr::AddRec {
                    start,
                    step,
                    loop_header,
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
                        loop_header,
                    },
                );
                iv_origin.insert(latch_id, phi_id);
            }
        }
    }

    let mut lsr_map = BTreeMap::new();
    for _ in 0..MAX_SCEV_PROPAGATION_ROUNDS {
        let mut changed = false;
        for &blk in dom.rpo() {
            for idx in block_node_range(arena, blk) {
                let node = &arena.nodes[idx];
                let Some(op) = node
                    .opcode()
                    .filter(|o| matches!(o, OpCode::IAdd | OpCode::ISub | OpCode::IMul))
                else {
                    continue;
                };
                let (node_id, a_id, b_id) = (NodeId(idx as u32), NodeId(node.a), NodeId(node.b));
                let (Some(&ea), Some(&eb)) = (report.exprs.get(&a_id), report.exprs.get(&b_id))
                else {
                    continue;
                };
                match op {
                    OpCode::IAdd | OpCode::ISub => {
                        let derived = if op == OpCode::IAdd {
                            ea.add(eb)
                        } else {
                            ea.sub(eb)
                        };
                        let orig = iv_origin
                            .get(&a_id)
                            .or_else(|| iv_origin.get(&b_id))
                            .copied();
                        changed |=
                            record_scev(&mut report.exprs, &mut iv_origin, node_id, derived, orig);
                    }
                    OpCode::IMul => match (ea, eb) {
                        (ScevExpr::Constant(x), ScevExpr::Constant(y)) => {
                            if let Some(prod) = x.checked_mul(y) {
                                changed |= record_scev(
                                    &mut report.exprs,
                                    &mut iv_origin,
                                    node_id,
                                    ScevExpr::Constant(prod),
                                    None,
                                );
                            }
                        }
                        (ScevExpr::Constant(c), iv @ ScevExpr::AddRec { .. })
                        | (iv @ ScevExpr::AddRec { .. }, ScevExpr::Constant(c)) => {
                            let iv_op = if matches!(ea, ScevExpr::AddRec { .. }) {
                                a_id
                            } else {
                                b_id
                            };
                            let derived = iv.scale(c);
                            let ScevExpr::AddRec {
                                start: reduced_start,
                                step: reduced_step,
                                loop_header,
                            } = derived
                            else {
                                continue;
                            };
                            let base_iv = iv_origin.get(&iv_op).copied().unwrap_or(iv_op);
                            changed |= record_scev(
                                &mut report.exprs,
                                &mut iv_origin,
                                node_id,
                                derived,
                                Some(base_iv),
                            );
                            let header = BlockId(loop_header);
                            if loop_block_sets
                                .get(&header)
                                .is_some_and(|s| s.contains(&blk))
                                && reduced_step != 0
                                && c != 0
                                && c != 1
                            {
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
                        _ => {}
                    },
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

// 3. Bounded Loop Unroll Planner

/// Configuration bounds for [`plan_bounded_unroll`].
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct UnrollConfig {
    pub max_full_unroll: u64,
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
    Full,
    Partial,
}

/// Deterministic unroll plan for a single natural loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct UnrollPlan {
    pub loop_header: BlockId,
    pub kind: UnrollKind,
    pub factor: u32,
    pub trip_count: Option<u64>,
    pub original_nodes: usize,
    pub estimated_nodes: usize,
    pub needs_epilogue: bool,
}

/// Plans deterministic full or bounded-factor (`2` / `4`) loop unrolling under `config`.
#[must_use]
pub fn plan_bounded_unroll(arena: &UpqFunctionArena, config: UnrollConfig) -> Vec<UnrollPlan> {
    if arena.nodes.is_empty() || arena.block_spans.is_empty() || config.max_node_budget == 0 {
        return Vec::new();
    }
    let (cfg, dom, loop_forest) = compute_cfg_dom_loops(arena);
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
        let mk = |kind, factor, estimated_nodes, needs_epilogue| UnrollPlan {
            loop_header: lp.header,
            kind,
            factor,
            trip_count,
            original_nodes,
            estimated_nodes,
            needs_epilogue,
        };

        if let Some(tc) = trip_count
            && (1..=config.max_full_unroll).contains(&tc)
            && let Ok(factor) = u32::try_from(tc)
        {
            let est = original_nodes.saturating_mul(factor as usize);
            if est <= config.max_node_budget {
                plans.push(mk(UnrollKind::Full, factor, est, false));
                continue;
            }
        }
        for factor in [4u32, 2u32] {
            let est = original_nodes.saturating_mul(factor as usize);
            if est <= config.max_node_budget && !trip_count.is_some_and(|tc| tc < u64::from(factor))
            {
                plans.push(mk(
                    UnrollKind::Partial,
                    factor,
                    est,
                    trip_count.is_none_or(|tc| tc % u64::from(factor) != 0),
                ));
                break;
            }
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
        let (t_in, f_in) = (
            loop_blocks.contains(&BlockId(term.b)),
            loop_blocks.contains(&BlockId(term.c)),
        );
        let Some(cond) = (t_in != f_in).then(|| arena.node(NodeId(term.a))).flatten() else {
            continue;
        };
        let Some(raw_pred) = (cond.opcode() == Some(OpCode::ICmp))
            .then(|| CmpPred::from_u32(cond.c))
            .flatten()
        else {
            continue;
        };
        let pred = if t_in {
            raw_pred
        } else {
            invert_cmp_pred(raw_pred)
        };
        let base_tc = match (
            exprs.get(&NodeId(cond.a)).copied(),
            exprs.get(&NodeId(cond.b)).copied(),
        ) {
            (
                Some(ScevExpr::AddRec {
                    start,
                    step,
                    loop_header,
                }),
                Some(ScevExpr::Constant(bound)),
            ) if loop_header == header_raw => eval_trip_count_for_addrec(start, step, bound, pred),
            (
                Some(ScevExpr::Constant(bound)),
                Some(ScevExpr::AddRec {
                    start,
                    step,
                    loop_header,
                }),
            ) if loop_header == header_raw => {
                eval_trip_count_for_addrec(start, step, bound, swap_cmp_pred(pred))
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
    let normalized = if start >= 0 && bound >= 0 {
        match continue_pred {
            CmpPred::LtU => CmpPred::LtS,
            CmpPred::LeU => CmpPred::LeS,
            CmpPred::GtU => CmpPred::GtS,
            CmpPred::GeU => CmpPred::GeS,
            other => other,
        }
    } else {
        continue_pred
    };
    let (s, d, b, pred) = if step > 0 {
        (
            i128::from(start),
            i128::from(step),
            i128::from(bound),
            normalized,
        )
    } else {
        (
            -i128::from(start),
            -i128::from(step),
            -i128::from(bound),
            swap_cmp_pred(normalized),
        )
    };
    let trips = match pred {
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
        CmpPred::Ne if s == b => 0,
        CmpPred::Ne if b > s && (b - s) % d == 0 => (b - s) / d,
        _ => return None,
    };
    u64::try_from(trips).ok()
}

pub(crate) const fn invert_cmp_pred(pred: CmpPred) -> CmpPred {
    use CmpPred as C;
    match pred {
        C::Eq => C::Ne,
        C::Ne => C::Eq,
        C::LtS => C::GeS,
        C::LeS => C::GtS,
        C::GtS => C::LeS,
        C::GeS => C::LtS,
        C::LtU => C::GeU,
        C::LeU => C::GtU,
        C::GtU => C::LeU,
        C::GeU => C::LtU,
    }
}

const fn swap_cmp_pred(pred: CmpPred) -> CmpPred {
    use CmpPred as C;
    match pred {
        C::Eq => C::Eq,
        C::Ne => C::Ne,
        C::LtS => C::GtS,
        C::LeS => C::GeS,
        C::GtS => C::LtS,
        C::GeS => C::LeS,
        C::LtU => C::GtU,
        C::LeU => C::GeU,
        C::GtU => C::LtU,
        C::GeU => C::LeU,
    }
}

// 4. Tail-Call Optimization (TCO) Detector

/// Classification of a self-recursive tail-call site eligible for TCO.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum TcoKind {
    ExplicitTailCall,
    CallFollowedByReturn,
}

/// Self-recursive tail-call candidate detected by [`detect_tco_candidates`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TcoCandidate {
    pub block: BlockId,
    pub call_node: NodeId,
    pub return_node: Option<NodeId>,
    pub callee_fn_def_id: u64,
    pub kind: TcoKind,
}

/// Detects self-recursive `TailCall` and `Call` + `Return(call)` TCO candidates.
#[must_use]
pub fn detect_tco_candidates(arena: &UpqFunctionArena) -> Vec<TcoCandidate> {
    let mut candidates = Vec::new();
    let self_id = arena.fn_def_id;
    let is_self_no_unwind =
        |n: &UpqNode| u64::from(n.a) == self_id && (n.flags & NodeFlags::HAS_UNWIND_EDGE) == 0;

    for b_idx in 0..arena.block_spans.len() {
        let block = BlockId(b_idx as u32);
        let mut rev = block_non_nop_rev(arena, block);
        let Some((last_id, last_node)) = rev.next() else {
            continue;
        };
        let matched = match last_node.opcode() {
            Some(OpCode::TailCall) if is_self_no_unwind(last_node) => {
                Some((last_id, None, TcoKind::ExplicitTailCall))
            }
            Some(OpCode::Return) => rev.next().and_then(|(prev_id, prev_node)| {
                let returns_call = last_node.a == prev_id.raw()
                    || (last_node.a == NodeId::NONE.raw()
                        && arena.node_type(prev_id) == Some(TypeId::UNIT));
                (prev_node.opcode() == Some(OpCode::Call)
                    && is_self_no_unwind(prev_node)
                    && returns_call)
                    .then_some((prev_id, Some(last_id), TcoKind::CallFollowedByReturn))
            }),
            _ => None,
        };
        if let Some((call_node, return_node, kind)) = matched {
            candidates.push(TcoCandidate {
                block,
                call_node,
                return_node,
                callee_fn_def_id: self_id,
                kind,
            });
        }
    }
    candidates
}

// Shared Internal Helpers (also reused by `structurizer`)

fn compute_cfg_dom_loops(arena: &UpqFunctionArena) -> (CfgView, DomTree, LoopForest) {
    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    let loops = compute_loops(&cfg, &dom);
    (cfg, dom, loops)
}

pub(crate) fn build_cfg_view(arena: &UpqFunctionArena) -> CfgView {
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

pub(crate) fn block_range(arena: &UpqFunctionArena, block: BlockId) -> Option<Range<usize>> {
    let span = arena.block(block)?;
    let start = (span.node_start as usize).min(arena.nodes.len());
    Some(
        start
            ..start
                .saturating_add(span.node_len as usize)
                .min(arena.nodes.len()),
    )
}

fn block_node_range(arena: &UpqFunctionArena, block: BlockId) -> Range<usize> {
    block_range(arena, block).unwrap_or(0..0)
}

fn block_non_nop_rev(
    arena: &UpqFunctionArena,
    block: BlockId,
) -> impl Iterator<Item = (NodeId, &UpqNode)> {
    block_node_range(arena, block).rev().filter_map(move |idx| {
        let node = &arena.nodes[idx];
        (node.opcode() != Some(OpCode::Nop)).then_some((NodeId(idx as u32), node))
    })
}

fn last_non_nop_node(arena: &UpqFunctionArena, block: BlockId) -> Option<(NodeId, &UpqNode)> {
    block_non_nop_rev(arena, block).next()
}

fn last_opcode(arena: &UpqFunctionArena, block: BlockId) -> Option<OpCode> {
    last_non_nop_node(arena, block).and_then(|(_, n)| n.opcode())
}

pub(crate) fn build_node_to_block(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let mut map = vec![BlockId::NONE; arena.nodes.len()];
    for b_idx in 0..arena.block_spans.len() {
        let bid = BlockId(b_idx as u32);
        map[block_node_range(arena, bid)].fill(bid);
    }
    map
}

pub(crate) fn const_int_value(node: &UpqNode) -> Option<i64> {
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
        OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "loop_opt_p1_tests.rs"]
mod tests_p1;

#[cfg(test)]
#[path = "loop_opt_p2_tests.rs"]
mod tests_p2;
