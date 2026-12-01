//! Affine loop dependence analysis (exact `i128` GCD + Banerjee inequality
//! tests) and deterministic Superword-Level Parallelism (SLP) auto-vectorization
//! planner over [`UpqFunctionArena`].
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only).

use std::collections::{BTreeMap, BTreeSet};

use crate::module::UpqModule;
use crate::unified_kernel::node_operand_ids;
use crate::upq::{
    BlockId, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UnwindTier, UpqFunctionArena, UpqNode,
    ZoneTag,
};

/// Affine memory subscript expression `base_sym[offset + sum_k coeffs[k] * i_k]`.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AffineExpr {
    pub base_sym: u32,
    pub coeffs: Vec<i64>,
    pub offset: i64,
}

impl AffineExpr {
    #[must_use]
    pub fn new(base_sym: u32, coeffs: Vec<i64>, offset: i64) -> Self {
        Self {
            base_sym,
            coeffs,
            offset,
        }
    }

    #[must_use]
    pub fn constant(base_sym: u32, offset: i64) -> Self {
        Self::new(base_sym, Vec::new(), offset)
    }

    #[must_use]
    pub fn rank(&self) -> usize {
        self.coeffs.len()
    }

    /// Evaluates the affine expression at concrete induction variable values in checked `i128`.
    #[must_use]
    pub fn evaluate(&self, ivs: &[i64]) -> Option<i128> {
        if ivs.len() != self.coeffs.len() {
            return None;
        }
        let mut acc = i128::from(self.offset);
        for (&coeff, &iv) in self.coeffs.iter().zip(ivs.iter()) {
            acc = acc.checked_add(i128::from(coeff).checked_mul(i128::from(iv))?)?;
        }
        Some(acc)
    }
}

/// Closed integer iteration bound `[lo, hi]` (`lo <= i <= hi`) for a single loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LoopBound {
    pub lo: i64,
    pub hi: i64,
}

impl LoopBound {
    #[must_use]
    pub const fn new(lo: i64, hi: i64) -> Self {
        Self { lo, hi }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.lo > self.hi
    }

    #[must_use]
    pub const fn trip_count(self) -> i128 {
        if self.lo > self.hi {
            0
        } else {
            (self.hi as i128) - (self.lo as i128) + 1
        }
    }
}

/// Verdict returned by affine loop dependence tests.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DependenceVerdict {
    /// Proven independent: no pair of iterations can access the same element.
    Independent,
    /// Dependence cannot be ruled out; carries a sound lower bound on L1 distance.
    PossibleDependence { min_distance: i128 },
}

/// Computes the exact non-negative Euclidean GCD of two `i128` values.
#[must_use]
pub fn gcd_i128(a: i128, b: i128) -> i128 {
    let (mut x, mut y) = (a.unsigned_abs(), b.unsigned_abs());
    while y != 0 {
        (x, y) = (y, x % y);
    }
    i128::try_from(x).unwrap_or(i128::MAX)
}

#[must_use]
fn coeff_at(expr: &AffineExpr, dim: usize) -> i128 {
    i128::from(expr.coeffs.get(dim).copied().unwrap_or(0))
}

#[must_use]
fn estimate_min_distance(a: &AffineExpr, b: &AffineExpr, rhs: i128) -> i128 {
    let max_dim = a.coeffs.len().max(b.coeffs.len());
    let (mut diag_gcd, mut non_zero_count, mut single_coeff) = (0i128, 0usize, 0i128);
    for k in 0..max_dim {
        let (ak, bk) = (coeff_at(a, k), coeff_at(b, k));
        diag_gcd = gcd_i128(diag_gcd, ak - bk);
        if ak != 0 {
            non_zero_count += 1;
            single_coeff = ak;
        }
    }
    if diag_gcd == 0 {
        if rhs == 0 {
            0
        } else if non_zero_count == 1 && single_coeff != 0 && rhs % single_coeff == 0 {
            (rhs / single_coeff).abs()
        } else {
            1
        }
    } else if rhs % diag_gcd != 0 {
        1
    } else {
        0
    }
}

/// Shared skeleton for GCD and Banerjee affine dependence tests.
#[must_use]
fn run_affine_check(
    a: &AffineExpr,
    b: &AffineExpr,
    prove_independent: impl FnOnce(i128) -> Option<bool>,
) -> DependenceVerdict {
    if a.base_sym != b.base_sym {
        return DependenceVerdict::Independent;
    }
    let rhs = i128::from(b.offset) - i128::from(a.offset);
    match prove_independent(rhs) {
        Some(true) => DependenceVerdict::Independent,
        Some(false) => DependenceVerdict::PossibleDependence {
            min_distance: estimate_min_distance(a, b, rhs),
        },
        None => DependenceVerdict::PossibleDependence { min_distance: 0 },
    }
}

/// Runs the exact `i128` GCD dependence test between affine accesses `a` and `b`.
#[must_use]
pub fn gcd_dependence_test(a: &AffineExpr, b: &AffineExpr) -> DependenceVerdict {
    run_affine_check(a, b, |rhs| {
        let g = a
            .coeffs
            .iter()
            .chain(&b.coeffs)
            .fold(0i128, |acc, &c| gcd_i128(acc, i128::from(c)));
        Some(if g == 0 { rhs != 0 } else { rhs % g != 0 })
    })
}

/// Computes exact `(LB, UB)` bounds for `sum_k (a_k * i_k - b_k * j_k)` over `[lo_k, hi_k]`.
#[must_use]
pub fn banerjee_bounds(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> Option<(i128, i128)> {
    if a.coeffs.len() > bounds.len() || b.coeffs.len() > bounds.len() {
        return None;
    }
    let (mut lb, mut ub) = (0i128, 0i128);
    for (k, bound) in bounds.iter().enumerate() {
        let (ak, bk) = (coeff_at(a, k), coeff_at(b, k));
        let (lo, hi) = (i128::from(bound.lo), i128::from(bound.hi));
        let pos_sum = ak.max(0).checked_add((-bk).max(0))?;
        let neg_sum = (-ak).max(0).checked_add(bk.max(0))?;
        lb = lb.checked_add(
            pos_sum
                .checked_mul(lo)?
                .checked_sub(neg_sum.checked_mul(hi)?)?,
        )?;
        ub = ub.checked_add(
            pos_sum
                .checked_mul(hi)?
                .checked_sub(neg_sum.checked_mul(lo)?)?,
        )?;
    }
    Some((lb, ub))
}

/// Runs the exact `i128` Banerjee inequality test over the bounded loop nest `bounds`.
#[must_use]
pub fn banerjee_dependence_test(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> DependenceVerdict {
    if bounds.iter().copied().any(LoopBound::is_empty) {
        return DependenceVerdict::Independent;
    }
    run_affine_check(a, b, |rhs| {
        banerjee_bounds(a, b, bounds).map(|(lb, ub)| !(lb..=ub).contains(&rhs))
    })
}

/// Combined exact affine dependence test running both [`gcd_dependence_test`]
/// and [`banerjee_dependence_test`].
#[must_use]
pub fn affine_dependence_test(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> DependenceVerdict {
    let DependenceVerdict::PossibleDependence {
        min_distance: d_gcd,
    } = gcd_dependence_test(a, b)
    else {
        return DependenceVerdict::Independent;
    };
    let DependenceVerdict::PossibleDependence {
        min_distance: d_ban,
    } = banerjee_dependence_test(a, b, bounds)
    else {
        return DependenceVerdict::Independent;
    };
    DependenceVerdict::PossibleDependence {
        min_distance: d_gcd.max(d_ban),
    }
}

/// Supported SIMD lane widths for SLP auto-vectorization.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SlpWidth {
    /// 2-lane SIMD (128-bit vector for 64-bit lanes).
    W2 = 2,
    /// 4-lane SIMD (256-bit vector for 64-bit lanes).
    W4 = 4,
}

impl SlpWidth {
    #[must_use]
    pub const fn lanes(self) -> usize {
        self as usize
    }

    #[must_use]
    pub const fn vec_desc_width(self) -> u8 {
        match self {
            Self::W2 => 0,
            Self::W4 => 1,
        }
    }
}

/// Exact integer scalar-vs-vector cost model breakdown for a candidate SLP pack.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SlpCostDelta {
    pub scalar_cost: u32,
    pub vector_op_cost: u32,
    pub pack_overhead: u32,
    pub extract_overhead: u32,
}

impl SlpCostDelta {
    #[must_use]
    pub const fn total_vector_cost(self) -> u32 {
        self.vector_op_cost
            .saturating_add(self.pack_overhead)
            .saturating_add(self.extract_overhead)
    }

    #[must_use]
    pub const fn net_savings(self) -> i64 {
        (self.scalar_cost as i64) - (self.total_vector_cost() as i64)
    }

    #[must_use]
    pub const fn is_profitable(self) -> bool {
        self.net_savings() > 0
    }
}

/// A planned, provably independent and strictly profitable SLP vector pack.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SlpPack {
    pub block: BlockId,
    pub scalar_op: OpCode,
    pub width: SlpWidth,
    pub elem_type: TypeId,
    pub lanes: Vec<NodeId>,
    pub lhs_operands: Vec<NodeId>,
    pub rhs_operands: Vec<NodeId>,
    pub cost: SlpCostDelta,
}

/// Returns `true` if `op` is a pure binary integer/bitwise arithmetic opcode eligible for SLP.
#[must_use]
pub const fn is_slp_vectorizable_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
    )
}

#[must_use]
const fn slp_op_cost(op: OpCode) -> u32 {
    match op {
        OpCode::IMul => 6,
        OpCode::IAdd | OpCode::ISub | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => 4,
        _ => 0,
    }
}

fn extract_binary_operands(arena: &UpqFunctionArena, node: &UpqNode) -> Option<(NodeId, NodeId)> {
    let (raw_a, raw_b) = match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => (node.a, node.b),
        OperandEnc::ExtSlice => {
            let s = arena.ext_slice(node.a, node.b)?;
            (*s.first()?, *s.get(1)?)
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => return None,
    };
    let (lhs, rhs) = (NodeId(raw_a), NodeId(raw_b));
    (lhs.is_some() && rhs.is_some()).then_some((lhs, rhs))
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct SlpCandidate {
    node_id: NodeId,
    lhs: NodeId,
    rhs: NodeId,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
struct IsomorphicKey {
    op: OpCode,
    elem_type: TypeId,
    zone: ZoneTag,
    unwind: UnwindTier,
}

/// Transitive intra-block ancestor sets over `[node_start, node_end)` via [`node_operand_ids`].
fn compute_block_ancestors(
    arena: &UpqFunctionArena,
    node_start: usize,
    node_end: usize,
) -> BTreeMap<NodeId, BTreeSet<NodeId>> {
    let mut ancestors: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    let mut operand_buf = Vec::new();
    for idx in node_start..node_end {
        let Ok(raw_id) = u32::try_from(idx) else {
            break;
        };
        node_operand_ids(arena, &arena.nodes[idx], &mut operand_buf);
        let mut set = BTreeSet::new();
        for &raw_op in &operand_buf {
            let op_id = NodeId(raw_op);
            if (node_start..idx).contains(&op_id.index()) {
                set.insert(op_id);
                if let Some(prev) = ancestors.get(&op_id) {
                    set.extend(prev.iter().copied());
                }
            }
        }
        ancestors.insert(NodeId(raw_id), set);
    }
    ancestors
}

fn are_independent(a: NodeId, b: NodeId, ancestors: &BTreeMap<NodeId, BTreeSet<NodeId>>) -> bool {
    a != b
        && !ancestors.get(&a).is_some_and(|s| s.contains(&b))
        && !ancestors.get(&b).is_some_and(|s| s.contains(&a))
}

fn operand_pack_overhead(operands: &[NodeId], packed_lane_sets: &BTreeSet<Vec<NodeId>>) -> u32 {
    let width = u32::try_from(operands.len()).unwrap_or(0);
    if width <= 1 {
        0
    } else if operands.iter().all(|&op| op == operands[0]) {
        1
    } else if packed_lane_sets.contains(operands) {
        0
    } else {
        width - 1
    }
}

/// Collects isomorphic SLP candidate groups ordered by `(earliest_node_id, key)`.
fn collect_isomorphic_groups(
    arena: &UpqFunctionArena,
    node_start: usize,
    node_end: usize,
) -> Vec<(IsomorphicKey, Vec<SlpCandidate>)> {
    let mut groups: BTreeMap<IsomorphicKey, Vec<SlpCandidate>> = BTreeMap::new();
    for idx in node_start..node_end {
        let Ok(raw_id) = u32::try_from(idx) else {
            break;
        };
        let node = &arena.nodes[idx];
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode().filter(|&op| is_slp_vectorizable_op(op)) else {
            continue;
        };
        let Some((lhs, rhs)) = extract_binary_operands(arena, node) else {
            continue;
        };
        let meta = node.meta_decoded();
        let key = IsomorphicKey {
            op,
            elem_type: arena.types.get(idx).copied().unwrap_or(TypeId::NONE),
            zone: meta.zone(),
            unwind: meta.unwind_tier(),
        };
        groups.entry(key).or_default().push(SlpCandidate {
            node_id: NodeId(raw_id),
            lhs,
            rhs,
        });
    }
    let mut ordered: Vec<_> = groups
        .into_iter()
        .filter_map(|(key, cands)| Some((cands.first()?.node_id, key, cands)))
        .collect();
    ordered.sort_by_key(|(first, key, _)| (*first, *key));
    ordered
        .into_iter()
        .map(|(_, key, cands)| (key, cands))
        .collect()
}

struct BlockSlpPlanner<'a> {
    block: BlockId,
    ancestors: BTreeMap<NodeId, BTreeSet<NodeId>>,
    already_packed: BTreeSet<NodeId>,
    packed_lane_sets: BTreeSet<Vec<NodeId>>,
    out_packs: &'a mut Vec<SlpPack>,
}

impl BlockSlpPlanner<'_> {
    fn pack_group(&mut self, key: IsomorphicKey, candidates: &[SlpCandidate], width: SlpWidth) {
        let w = width.lanes();
        let w_u32 = u32::try_from(w).unwrap_or(0);
        let op_cost = slp_op_cost(key.op);

        for (seed_idx, &seed) in candidates.iter().enumerate() {
            if self.already_packed.contains(&seed.node_id) {
                continue;
            }
            let mut selected = Vec::with_capacity(w);
            selected.push(seed);
            for &cand in &candidates[seed_idx + 1..] {
                if selected.len() == w {
                    break;
                }
                if !self.already_packed.contains(&cand.node_id)
                    && selected
                        .iter()
                        .all(|prev| are_independent(prev.node_id, cand.node_id, &self.ancestors))
                {
                    selected.push(cand);
                }
            }
            if selected.len() != w {
                continue;
            }

            let lanes: Vec<NodeId> = selected.iter().map(|c| c.node_id).collect();
            let lhs_operands: Vec<NodeId> = selected.iter().map(|c| c.lhs).collect();
            let rhs_operands: Vec<NodeId> = selected.iter().map(|c| c.rhs).collect();
            let cost = SlpCostDelta {
                scalar_cost: w_u32.saturating_mul(op_cost),
                vector_op_cost: op_cost,
                pack_overhead: operand_pack_overhead(&lhs_operands, &self.packed_lane_sets)
                    .saturating_add(operand_pack_overhead(&rhs_operands, &self.packed_lane_sets)),
                extract_overhead: w_u32,
            };
            if cost.is_profitable() {
                self.already_packed.extend(lanes.iter().copied());
                self.packed_lane_sets.insert(lanes.clone());
                self.out_packs.push(SlpPack {
                    block: self.block,
                    scalar_op: key.op,
                    width,
                    elem_type: key.elem_type,
                    lanes,
                    lhs_operands,
                    rhs_operands,
                    cost,
                });
            }
        }
    }
}

/// Plans deterministic, provably independent, strictly profitable SLP vector
/// packs across every basic block in `arena` (preferring 4-wide over 2-wide).
#[must_use]
pub fn plan_slp_vectorization(arena: &UpqFunctionArena) -> Vec<SlpPack> {
    let mut all_packs = Vec::new();
    for (block_idx, block_span) in arena.block_spans.iter().enumerate() {
        let Ok(raw_block_id) = u32::try_from(block_idx) else {
            break;
        };
        let node_start = block_span.node_start as usize;
        let Some(raw_end) = node_start.checked_add(block_span.node_len as usize) else {
            continue;
        };
        let node_end = raw_end.min(arena.nodes.len());
        if node_start >= node_end {
            continue;
        }
        let ordered_groups = collect_isomorphic_groups(arena, node_start, node_end);
        let mut planner = BlockSlpPlanner {
            block: BlockId(raw_block_id),
            ancestors: compute_block_ancestors(arena, node_start, node_end),
            already_packed: BTreeSet::new(),
            packed_lane_sets: BTreeSet::new(),
            out_packs: &mut all_packs,
        };
        for (key, candidates) in &ordered_groups {
            for width in [SlpWidth::W4, SlpWidth::W2] {
                planner.pack_group(*key, candidates, width);
            }
        }
    }
    all_packs
}

/// Aggregated deterministic SLP auto-vectorization summary across an [`UpqModule`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ModuleSlpSummary {
    pub total_packs: usize,
    pub total_vectorized_lanes: usize,
    pub estimated_speedup_bps: u32,
}

/// Analyzes every function arena in `module` with [`plan_slp_vectorization`]
/// and aggregates pack counts, vectorized lanes, and estimated speedup (bps).
#[must_use]
pub fn analyze_module_slp(module: &UpqModule) -> ModuleSlpSummary {
    let (mut total_packs, mut total_vectorized_lanes) = (0usize, 0usize);
    let (mut total_scalar_cost, mut total_vector_cost) = (0u64, 0u64);
    for func in &module.functions {
        let packs = plan_slp_vectorization(func);
        total_packs += packs.len();
        for pack in &packs {
            total_vectorized_lanes += pack.width.lanes();
            total_scalar_cost = total_scalar_cost.saturating_add(u64::from(pack.cost.scalar_cost));
            total_vector_cost =
                total_vector_cost.saturating_add(u64::from(pack.cost.total_vector_cost()));
        }
    }
    let estimated_speedup_bps = if total_scalar_cost > total_vector_cost && total_vector_cost > 0 {
        let bps =
            (total_scalar_cost - total_vector_cost).saturating_mul(10_000) / total_vector_cost;
        u32::try_from(bps).unwrap_or(u32::MAX)
    } else {
        0
    };
    ModuleSlpSummary {
        total_packs,
        total_vectorized_lanes,
        estimated_speedup_bps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::DebugSpan;
    use crate::upq::{BlockSpan, MultGrade, NodeMeta};

    fn push_pure(arena: &mut UpqFunctionArena, op: OpCode, a: u32, b: u32) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let node = UpqNode::new(
            op,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a,
            b,
            NodeId::NONE.raw(),
        );
        arena.push_node(node, TypeId(1), DebugSpan::default())
    }

    fn push_params(arena: &mut UpqFunctionArena, range: std::ops::Range<u32>) -> Vec<NodeId> {
        range
            .map(|idx| push_pure(arena, OpCode::Param, idx, NodeId::NONE.raw()))
            .collect()
    }

    fn seal_block(arena: &mut UpqFunctionArena) -> BlockId {
        arena.push_block(BlockSpan::new(
            0,
            u32::try_from(arena.node_count()).expect("fits in u32"),
        ))
    }

    fn build_four_wide_arith_arena(
        func_id: u32,
    ) -> (UpqFunctionArena, BlockId, Vec<NodeId>, Vec<NodeId>) {
        let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
        let (a, b) = (push_params(&mut arena, 0..4), push_params(&mut arena, 4..8));
        let sums: Vec<_> = (0..4)
            .map(|k| push_pure(&mut arena, OpCode::IAdd, a[k].raw(), b[k].raw()))
            .collect();
        let prods: Vec<_> = (0..4)
            .map(|k| push_pure(&mut arena, OpCode::IMul, sums[k].raw(), a[k].raw()))
            .collect();
        let block_id = seal_block(&mut arena);
        (arena, block_id, sums, prods)
    }

    fn build_dep_chain_arena(func_id: u32, depth: usize) -> UpqFunctionArena {
        let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
        let p = push_params(&mut arena, 0..2);
        let mut prev = p[0];
        for _ in 0..depth {
            prev = push_pure(&mut arena, OpCode::IAdd, prev.raw(), p[1].raw());
        }
        seal_block(&mut arena);
        arena
    }

    fn build_two_wide_imul_arena(
        func_id: u32,
        include_add: bool,
    ) -> (UpqFunctionArena, Vec<NodeId>) {
        let mut arena = UpqFunctionArena::new(u64::from(func_id), 1);
        let p = push_params(&mut arena, 0..4);
        if include_add {
            push_pure(&mut arena, OpCode::IAdd, p[0].raw(), p[2].raw());
            push_pure(&mut arena, OpCode::IAdd, p[1].raw(), p[3].raw());
        }
        let muls = vec![
            push_pure(&mut arena, OpCode::IMul, p[0].raw(), p[2].raw()),
            push_pure(&mut arena, OpCode::IMul, p[1].raw(), p[3].raw()),
        ];
        seal_block(&mut arena);
        (arena, muls)
    }

    #[test]
    fn test_gcd_independence_even_vs_odd() {
        let (a, b) = (
            AffineExpr::new(0, vec![2], 0),
            AffineExpr::new(0, vec![2], 1),
        );
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_gcd_independence_multidimensional() {
        let (a, b) = (
            AffineExpr::new(7, vec![4, 6], 0),
            AffineExpr::new(7, vec![4, 6], 1),
        );
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_gcd_disjoint_base_symbols() {
        let (a, b) = (
            AffineExpr::new(1, vec![1], 0),
            AffineExpr::new(2, vec![1], 0),
        );
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_banerjee_disjoint_interval_independence() {
        let (a, b) = (
            AffineExpr::new(0, vec![1], 0),
            AffineExpr::new(0, vec![1], 100),
        );
        let bounds = [LoopBound::new(0, 49)];
        assert_eq!(banerjee_bounds(&a, &b, &bounds), Some((-49, 49)));
        assert_eq!(
            banerjee_dependence_test(&a, &b, &bounds),
            DependenceVerdict::Independent
        );
        assert_eq!(
            affine_dependence_test(&a, &b, &bounds),
            DependenceVerdict::Independent
        );
    }

    #[test]
    fn test_banerjee_empty_loop_nest_is_independent() {
        let (a, b) = (
            AffineExpr::new(0, vec![1], 0),
            AffineExpr::new(0, vec![1], 0),
        );
        let bounds = [LoopBound::new(10, 5)];
        assert!(bounds[0].is_empty());
        assert_eq!(bounds[0].trip_count(), 0);
        assert_eq!(
            banerjee_dependence_test(&a, &b, &bounds),
            DependenceVerdict::Independent
        );
    }

    #[test]
    fn test_true_raw_dependence_detection() {
        let (a, b) = (
            AffineExpr::new(0, vec![1], 0),
            AffineExpr::new(0, vec![1], 1),
        );
        let bounds = [LoopBound::new(0, 49)];
        let dep = DependenceVerdict::PossibleDependence { min_distance: 1 };
        assert_eq!(gcd_dependence_test(&a, &b), dep);
        assert_eq!(banerjee_dependence_test(&a, &b, &bounds), dep);
        assert_eq!(affine_dependence_test(&a, &b, &bounds), dep);
    }

    #[test]
    fn test_combined_affine_test_gcd_refines_banerjee() {
        let (a, b) = (
            AffineExpr::new(0, vec![2], 0),
            AffineExpr::new(0, vec![2], 1),
        );
        let bounds = [LoopBound::new(0, 49)];
        assert!(matches!(
            banerjee_dependence_test(&a, &b, &bounds),
            DependenceVerdict::PossibleDependence { .. }
        ));
        assert_eq!(
            affine_dependence_test(&a, &b, &bounds),
            DependenceVerdict::Independent
        );
    }

    #[test]
    fn test_slp_four_wide_isomorphic_arith_pack_discovery() {
        let (arena, block_id, sums, prods) = build_four_wide_arith_arena(1);
        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 2);

        assert_eq!(packs[0].block, block_id);
        assert_eq!(packs[0].scalar_op, OpCode::IAdd);
        assert_eq!(packs[0].width, SlpWidth::W4);
        assert_eq!(packs[0].lanes, sums);
        assert!(packs[0].cost.is_profitable());
        assert_eq!(packs[0].cost.net_savings(), 2);

        assert_eq!(packs[1].block, block_id);
        assert_eq!(packs[1].scalar_op, OpCode::IMul);
        assert_eq!(packs[1].width, SlpWidth::W4);
        assert_eq!(packs[1].lanes, prods);
        assert_eq!(packs[1].cost.pack_overhead, 3);
        assert!(packs[1].cost.is_profitable());
        assert_eq!(packs[1].cost.net_savings(), 11);

        assert_eq!(packs, plan_slp_vectorization(&arena));
    }

    #[test]
    fn test_slp_rejects_intra_pack_data_dependence() {
        assert!(plan_slp_vectorization(&build_dep_chain_arena(2, 4)).is_empty());
    }

    #[test]
    fn test_slp_profitability_gate_for_width_two() {
        let (arena, muls) = build_two_wide_imul_arena(3, true);
        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].scalar_op, OpCode::IMul);
        assert_eq!(packs[0].width, SlpWidth::W2);
        assert_eq!(packs[0].lanes, muls);
        assert!(packs[0].cost.is_profitable());
        assert_eq!(packs[0].cost.net_savings(), 2);
    }

    #[test]
    fn test_analyze_module_slp_aggregates_across_functions() {
        let empty = UpqModule::new("empty_slp");
        assert_eq!(analyze_module_slp(&empty), ModuleSlpSummary::default());

        let (f1, _, _, _) = build_four_wide_arith_arena(10);
        let (f2, _) = build_two_wide_imul_arena(11, false);
        let f3 = build_dep_chain_arena(12, 2);

        let mut module = UpqModule::new("slp_module_test");
        module.functions.extend([f1, f2, f3]);

        let summary = analyze_module_slp(&module);
        assert_eq!(summary.total_packs, 3);
        assert_eq!(summary.total_vectorized_lanes, 10);
        assert_eq!(summary.estimated_speedup_bps, 4_054);
        assert_eq!(summary, analyze_module_slp(&module));
    }
}
