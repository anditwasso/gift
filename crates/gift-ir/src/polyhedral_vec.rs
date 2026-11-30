//! Affine loop dependence analysis (exact `i128` GCD + Banerjee inequality
//! tests) and deterministic Superword-Level Parallelism (SLP) auto-vectorization
//! planner over [`UpqFunctionArena`].
//!
//! 1. **Affine Access Representation**: [`AffineExpr`] over a bounded integer
//!    loop nest [`LoopBound`] (`lo <= i <= hi`).
//! 2. **Exact GCD Dependence Test** ([`gcd_dependence_test`]): computes the
//!    exact `i128` Euclidean greatest common divisor of all loop coefficients
//!    and proves [`DependenceVerdict::Independent`] whenever
//!    `g != 0 && (c2 - c1) % g != 0` (or `g == 0 && c1 != c2`).
//! 3. **Exact Banerjee Inequality Test** ([`banerjee_dependence_test`]):
//!    computes exact `i128` lower and upper bounds `(LB, UB)` over the loop
//!    nest box via positive/negative part decomposition (`a+ = max(a, 0)`,
//!    `a- = max(-a, 0)`) and proves [`DependenceVerdict::Independent`] whenever
//!    `rhs < LB || rhs > UB`.
//! 4. **Deterministic SLP Auto-Vectorization Planner**
//!    ([`plan_slp_vectorization`]): scans each basic block in an
//!    [`UpqFunctionArena`] for isomorphic, pairwise-independent pure arithmetic
//!    trees (`IAdd`, `ISub`, `IMul`, `BitAnd`, `BitOr`, `BitXor`) of SIMD width
//!    2 or 4 (128-bit / 256-bit lanes), evaluates an exact integer cost model
//!    ([`SlpCostDelta`]), and emits [`SlpPack`]s only when strictly profitable.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet};

use crate::module::UpqModule;
use crate::upq::{
    BlockId, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UnwindTier, UpqFunctionArena, UpqNode,
    ZoneTag,
};

// ============================================================================
// 1. Affine Access & Loop Nest Representation
// ============================================================================

/// Affine memory subscript expression `base_sym[offset + sum_k coeffs[k] * i_k]`.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AffineExpr {
    /// Canonical base symbol / memory object identifier.
    pub base_sym: u32,
    /// Loop induction variable coefficients ordered from outermost to innermost.
    pub coeffs: Vec<i64>,
    /// Constant offset term.
    pub offset: i64,
}

impl AffineExpr {
    /// Constructs a new affine access expression.
    #[must_use]
    pub fn new(base_sym: u32, coeffs: Vec<i64>, offset: i64) -> Self {
        Self {
            base_sym,
            coeffs,
            offset,
        }
    }

    /// Constructs a loop-invariant constant-offset access expression.
    #[must_use]
    pub fn constant(base_sym: u32, offset: i64) -> Self {
        Self {
            base_sym,
            coeffs: Vec::new(),
            offset,
        }
    }

    /// Returns the number of loop induction variables in this expression.
    #[must_use]
    pub fn rank(&self) -> usize {
        self.coeffs.len()
    }

    /// Evaluates the affine expression at concrete induction variable values
    /// using exact checked `i128` arithmetic.
    ///
    /// Returns `None` if `ivs.len() != self.coeffs.len()` or if `i128` overflows.
    #[must_use]
    pub fn evaluate(&self, ivs: &[i64]) -> Option<i128> {
        if ivs.len() != self.coeffs.len() {
            return None;
        }
        let mut acc = i128::from(self.offset);
        for (&coeff, &iv) in self.coeffs.iter().zip(ivs.iter()) {
            let term = i128::from(coeff).checked_mul(i128::from(iv))?;
            acc = acc.checked_add(term)?;
        }
        Some(acc)
    }
}

/// Closed integer iteration bound `[lo, hi]` (`lo <= i <= hi`) for a single loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LoopBound {
    /// Inclusive lower bound.
    pub lo: i64,
    /// Inclusive upper bound.
    pub hi: i64,
}

impl LoopBound {
    /// Constructs a closed loop bound `[lo, hi]`.
    #[must_use]
    pub const fn new(lo: i64, hi: i64) -> Self {
        Self { lo, hi }
    }

    /// Returns `true` if the iteration space is empty (`lo > hi`).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.lo > self.hi
    }

    /// Returns the exact trip count in `i128` (`0` if empty).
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
    /// Dependence cannot be ruled out; carries a sound lower bound on the
    /// L1 iteration distance (`0` if same-iteration dependence is possible).
    PossibleDependence {
        /// Sound non-negative lower bound on iteration distance.
        min_distance: i128,
    },
}

// ============================================================================
// 2. Exact GCD Dependence Test (i128 Euclidean GCD)
// ============================================================================

/// Computes the exact non-negative Euclidean GCD of two `i128` values.
#[must_use]
pub fn gcd_i128(a: i128, b: i128) -> i128 {
    let mut x = a.unsigned_abs();
    let mut y = b.unsigned_abs();
    while y != 0 {
        let rem = x % y;
        x = y;
        y = rem;
    }
    i128::try_from(x).unwrap_or(i128::MAX)
}

/// Positive part `x+ = max(x, 0)`.
#[must_use]
const fn pos_part(x: i128) -> i128 {
    if x > 0 { x } else { 0 }
}

/// Negative part `x- = max(-x, 0)`.
#[must_use]
const fn neg_part(x: i128) -> i128 {
    if x < 0 { -x } else { 0 }
}

/// Estimates a sound non-negative lower bound on the iteration distance
/// between two potentially dependent affine accesses `a` and `b`.
#[must_use]
fn estimate_min_distance(a: &AffineExpr, b: &AffineExpr, rhs: i128) -> i128 {
    let max_dim = a.coeffs.len().max(b.coeffs.len());
    let mut all_equal = true;
    let mut non_zero_count = 0usize;
    let mut single_coeff = 0i128;

    for k in 0..max_dim {
        let ak = i128::from(a.coeffs.get(k).copied().unwrap_or(0));
        let bk = i128::from(b.coeffs.get(k).copied().unwrap_or(0));
        if ak != bk {
            all_equal = false;
        }
        if ak != 0 {
            non_zero_count += 1;
            single_coeff = ak;
        }
    }

    if all_equal {
        if rhs == 0 {
            return 0;
        }
        if non_zero_count == 1 && single_coeff != 0 && rhs % single_coeff == 0 {
            return (rhs / single_coeff).abs();
        }
        return 1;
    }

    // Check if the diagonal `i == j` can satisfy `sum (a_k - b_k) * i_k = rhs`.
    let mut diag_gcd = 0i128;
    for k in 0..max_dim {
        let ak = i128::from(a.coeffs.get(k).copied().unwrap_or(0));
        let bk = i128::from(b.coeffs.get(k).copied().unwrap_or(0));
        diag_gcd = gcd_i128(diag_gcd, ak - bk);
    }
    if diag_gcd == 0 {
        if rhs == 0 { 0 } else { 1 }
    } else if rhs % diag_gcd != 0 {
        1
    } else {
        0
    }
}

/// Runs the exact `i128` GCD dependence test between affine accesses `a` and `b`.
///
/// Tests whether the linear Diophantine equation
/// `sum_k a_k * i_k - sum_k b_k * j_k = c2 - c1`
/// has any integer solution.
#[must_use]
pub fn gcd_dependence_test(a: &AffineExpr, b: &AffineExpr) -> DependenceVerdict {
    if a.base_sym != b.base_sym {
        return DependenceVerdict::Independent;
    }

    let rhs = i128::from(b.offset) - i128::from(a.offset);
    let mut g = 0i128;
    for &ak in &a.coeffs {
        g = gcd_i128(g, i128::from(ak));
    }
    for &bk in &b.coeffs {
        g = gcd_i128(g, i128::from(bk));
    }

    if g == 0 {
        if rhs != 0 {
            return DependenceVerdict::Independent;
        }
        return DependenceVerdict::PossibleDependence { min_distance: 0 };
    }

    if rhs % g != 0 {
        return DependenceVerdict::Independent;
    }

    let min_distance = estimate_min_distance(a, b, rhs);
    DependenceVerdict::PossibleDependence { min_distance }
}

// ============================================================================
// 3. Exact Banerjee Inequality Dependence Test (i128 Bounds)
// ============================================================================

/// Computes exact `(LB, UB)` bounds for `sum_k (a_k * i_k - b_k * j_k)` over
/// `i_k, j_k in [lo_k, hi_k]` using positive/negative part decomposition.
///
/// Returns `None` if dimensions exceed `bounds.len()` or if `i128` overflows.
#[must_use]
pub fn banerjee_bounds(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> Option<(i128, i128)> {
    if a.coeffs.len() > bounds.len() || b.coeffs.len() > bounds.len() {
        return None;
    }

    let mut lb = 0i128;
    let mut ub = 0i128;

    for (k, bound) in bounds.iter().enumerate() {
        let ak = i128::from(a.coeffs.get(k).copied().unwrap_or(0));
        let bk = i128::from(b.coeffs.get(k).copied().unwrap_or(0));
        let lo = i128::from(bound.lo);
        let hi = i128::from(bound.hi);

        let a_pos = pos_part(ak);
        let a_neg = neg_part(ak);
        let b_pos = pos_part(bk);
        let b_neg = neg_part(bk);

        let pos_sum = a_pos.checked_add(b_neg)?;
        let neg_sum = a_neg.checked_add(b_pos)?;

        let dim_lb = pos_sum
            .checked_mul(lo)?
            .checked_sub(neg_sum.checked_mul(hi)?)?;
        let dim_ub = pos_sum
            .checked_mul(hi)?
            .checked_sub(neg_sum.checked_mul(lo)?)?;

        lb = lb.checked_add(dim_lb)?;
        ub = ub.checked_add(dim_ub)?;
    }

    Some((lb, ub))
}

/// Runs the exact `i128` Banerjee inequality test between affine accesses
/// `a` and `b` over the bounded loop nest `bounds`.
///
/// Proves [`DependenceVerdict::Independent`] whenever the loop nest is empty,
/// base symbols differ, or `rhs = c2 - c1` lies strictly outside `[LB, UB]`.
#[must_use]
pub fn banerjee_dependence_test(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> DependenceVerdict {
    if a.base_sym != b.base_sym {
        return DependenceVerdict::Independent;
    }
    if bounds.iter().any(|bound| bound.is_empty()) {
        return DependenceVerdict::Independent;
    }

    let rhs = i128::from(b.offset) - i128::from(a.offset);
    let Some((lb, ub)) = banerjee_bounds(a, b, bounds) else {
        return DependenceVerdict::PossibleDependence { min_distance: 0 };
    };

    if rhs < lb || rhs > ub {
        return DependenceVerdict::Independent;
    }

    let min_distance = estimate_min_distance(a, b, rhs);
    DependenceVerdict::PossibleDependence { min_distance }
}

/// Combined exact affine dependence test running both [`gcd_dependence_test`]
/// and [`banerjee_dependence_test`].
///
/// Returns [`DependenceVerdict::Independent`] if either test proves
/// independence; otherwise returns [`DependenceVerdict::PossibleDependence`]
/// with the tightest proven `min_distance`.
#[must_use]
pub fn affine_dependence_test(
    a: &AffineExpr,
    b: &AffineExpr,
    bounds: &[LoopBound],
) -> DependenceVerdict {
    let gcd_verdict = gcd_dependence_test(a, b);
    let DependenceVerdict::PossibleDependence {
        min_distance: d_gcd,
    } = gcd_verdict
    else {
        return DependenceVerdict::Independent;
    };

    let banerjee_verdict = banerjee_dependence_test(a, b, bounds);
    let DependenceVerdict::PossibleDependence {
        min_distance: d_ban,
    } = banerjee_verdict
    else {
        return DependenceVerdict::Independent;
    };

    DependenceVerdict::PossibleDependence {
        min_distance: d_gcd.max(d_ban),
    }
}

// ============================================================================
// 4. Deterministic SLP Auto-Vectorization Planner
// ============================================================================

/// Supported SIMD lane widths for SLP auto-vectorization.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SlpWidth {
    /// 2-lane SIMD (128-bit vector for 64-bit lanes).
    W2 = 2,
    /// 4-lane SIMD (256-bit vector for 64-bit lanes).
    W4 = 4,
}

impl SlpWidth {
    /// Returns the lane count (`2` or `4`).
    #[must_use]
    pub const fn lanes(self) -> usize {
        self as usize
    }

    /// Returns the `VecDesc` 2-bit width selector (`0` for 128-bit, `1` for 256-bit).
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
    /// Total abstract cost of executing all lanes as scalar instructions.
    pub scalar_cost: u32,
    /// Abstract cost of executing the packed SIMD instruction.
    pub vector_op_cost: u32,
    /// Abstract overhead of packing scalar operands into vector registers.
    pub pack_overhead: u32,
    /// Abstract overhead of extracting scalar results from vector registers.
    pub extract_overhead: u32,
}

impl SlpCostDelta {
    /// Total abstract cost of the vectorized sequence.
    #[must_use]
    pub const fn total_vector_cost(self) -> u32 {
        self.vector_op_cost
            .saturating_add(self.pack_overhead)
            .saturating_add(self.extract_overhead)
    }

    /// Signed cost savings (`scalar_cost - total_vector_cost`).
    /// Strictly positive values indicate a profitable vectorization.
    #[must_use]
    pub const fn net_savings(self) -> i64 {
        (self.scalar_cost as i64) - (self.total_vector_cost() as i64)
    }

    /// Returns `true` iff vectorization is strictly profitable (`net_savings() > 0`).
    #[must_use]
    pub const fn is_profitable(self) -> bool {
        self.net_savings() > 0
    }
}

/// A planned, provably independent and strictly profitable SLP vector pack.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SlpPack {
    /// Basic block containing all scalar nodes in this pack.
    pub block: BlockId,
    /// Shared scalar opcode lowered to [`OpCode::VecBinOp`].
    pub scalar_op: OpCode,
    /// Target SIMD lane width (`W2` or `W4`).
    pub width: SlpWidth,
    /// Shared element [`TypeId`] across all lanes.
    pub elem_type: TypeId,
    /// Ordered scalar [`NodeId`]s forming the SIMD lanes (`lanes.len() == width.lanes()`).
    pub lanes: Vec<NodeId>,
    /// Left operand [`NodeId`] for each lane (aligned with `lanes`).
    pub lhs_operands: Vec<NodeId>,
    /// Right operand [`NodeId`] for each lane (aligned with `lanes`).
    pub rhs_operands: Vec<NodeId>,
    /// Exact scalar-vs-vector cost breakdown justifying this pack.
    pub cost: SlpCostDelta,
}

/// Returns `true` if `op` is a pure binary integer/bitwise arithmetic opcode
/// eligible for SLP auto-vectorization.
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

/// Abstract single-lane scalar execution cost for a vectorizable opcode.
#[must_use]
const fn scalar_op_cost(op: OpCode) -> u32 {
    match op {
        OpCode::IMul => 6,
        OpCode::IAdd | OpCode::ISub | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => 4,
        _ => 0,
    }
}

/// Abstract single-instruction SIMD execution cost for a vectorizable opcode.
#[must_use]
const fn vector_op_cost(op: OpCode) -> u32 {
    match op {
        OpCode::IMul => 6,
        OpCode::IAdd | OpCode::ISub | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => 4,
        _ => 0,
    }
}

/// Extracts all concrete [`NodeId`] operands referenced by `node`.
fn extract_node_operands(arena: &UpqFunctionArena, node: &UpqNode) -> Vec<NodeId> {
    let Some(op) = node.opcode() else {
        return Vec::new();
    };
    let enc = node.meta_decoded().operand_enc();
    if matches!(enc, OperandEnc::ExtSlice) {
        return arena
            .ext_slice(node.a, node.b)
            .map(|slice| {
                slice
                    .iter()
                    .copied()
                    .map(NodeId)
                    .filter(|id| id.is_some())
                    .collect()
            })
            .unwrap_or_default();
    }
    if matches!(enc, OperandEnc::Imm64) {
        return Vec::new();
    }

    let mut out = Vec::new();
    let push_if_some = |raw: u32, dst: &mut Vec<NodeId>| {
        let id = NodeId(raw);
        if id.is_some() {
            dst.push(id);
        }
    };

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
        | OpCode::EpochBarrier => {}

        OpCode::Return
        | OpCode::Branch
        | OpCode::Switch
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
        | OpCode::EvidenceGet
        | OpCode::EvidencePush
        | OpCode::EvidencePop
        | OpCode::ClosureEnv
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CostTick
        | OpCode::PotentialShift
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecReduce => {
            push_if_some(node.a, &mut out);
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
        | OpCode::FieldAddr
        | OpCode::IndexAddr
        | OpCode::ReuseConstruct
        | OpCode::SliceGet
        | OpCode::VecLoad
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            push_if_some(node.a, &mut out);
            push_if_some(node.b, &mut out);
        }

        OpCode::Phi
        | OpCode::Call
        | OpCode::TailCall
        | OpCode::CallIndirect
        | OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::TupleNew
        | OpCode::StructNew
        | OpCode::EnumNew
        | OpCode::ArrayNew
        | OpCode::SliceNew
        | OpCode::SliceSet
        | OpCode::EffPerform
        | OpCode::EffHandle
        | OpCode::EffResume
        | OpCode::EffAbort
        | OpCode::ClosureNew => {
            push_if_some(node.a, &mut out);
            push_if_some(node.b, &mut out);
            push_if_some(node.c, &mut out);
        }
    }

    out
}

/// Extracts binary `(lhs, rhs)` operands for a vectorizable scalar arithmetic node.
fn extract_binary_operands(arena: &UpqFunctionArena, node: &UpqNode) -> Option<(NodeId, NodeId)> {
    let enc = node.meta_decoded().operand_enc();
    match enc {
        OperandEnc::Inline3 => {
            let lhs = NodeId(node.a);
            let rhs = NodeId(node.b);
            if lhs.is_some() && rhs.is_some() {
                Some((lhs, rhs))
            } else {
                None
            }
        }
        OperandEnc::ExtSlice => {
            let slice = arena.ext_slice(node.a, node.b)?;
            if slice.len() >= 2 {
                let lhs = NodeId(slice[0]);
                let rhs = NodeId(slice[1]);
                if lhs.is_some() && rhs.is_some() {
                    return Some((lhs, rhs));
                }
            }
            None
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => None,
    }
}

/// Candidate scalar arithmetic node eligible for SLP packing.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct SlpCandidate {
    node_id: NodeId,
    op: OpCode,
    elem_type: TypeId,
    lhs: NodeId,
    rhs: NodeId,
}

/// Grouping key ensuring all lanes in a pack are strictly isomorphic.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
struct IsomorphicKey {
    op: OpCode,
    elem_type: TypeId,
    zone: ZoneTag,
    unwind: UnwindTier,
}

/// Computes the transitive intra-block ancestor set for every node in
/// `[node_start, node_end)`.
fn compute_block_ancestors(
    arena: &UpqFunctionArena,
    node_start: usize,
    node_end: usize,
) -> BTreeMap<NodeId, BTreeSet<NodeId>> {
    let mut ancestors: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    for idx in node_start..node_end {
        let Ok(raw_id) = u32::try_from(idx) else {
            break;
        };
        let node_id = NodeId(raw_id);
        let node = &arena.nodes[idx];
        let mut set = BTreeSet::new();
        for op_id in extract_node_operands(arena, node) {
            let op_idx = op_id.index();
            if op_idx >= node_start && op_idx < idx {
                set.insert(op_id);
                if let Some(prev) = ancestors.get(&op_id) {
                    for &anc in prev {
                        set.insert(anc);
                    }
                }
            }
        }
        ancestors.insert(node_id, set);
    }
    ancestors
}

/// Returns `true` if `a` and `b` have no transitive intra-block data dependence.
fn are_independent(
    a: NodeId,
    b: NodeId,
    ancestors: &BTreeMap<NodeId, BTreeSet<NodeId>>,
) -> bool {
    if a == b {
        return false;
    }
    let a_depends_on_b = ancestors.get(&a).is_some_and(|set| set.contains(&b));
    let b_depends_on_a = ancestors.get(&b).is_some_and(|set| set.contains(&a));
    !a_depends_on_b && !b_depends_on_a
}

/// Computes the pack overhead for one operand vector (left or right) of a pack.
fn operand_pack_overhead(operands: &[NodeId], packed_lane_sets: &BTreeSet<Vec<NodeId>>) -> u32 {
    let width = u32::try_from(operands.len()).unwrap_or(0);
    if width <= 1 {
        return 0;
    }
    if operands.iter().all(|&op| op == operands[0]) {
        // Uniform scalar splat (`VecSplat`): 1 cycle.
        return 1;
    }
    if packed_lane_sets.contains(operands) {
        // Operands flow directly from an already-packed vector register.
        return 0;
    }
    // General scalar gather: lane 0 is already in place; insert remaining `width - 1` lanes.
    width - 1
}

/// Plans deterministic, provably independent, strictly profitable SLP vector
/// packs across every basic block in `arena`.
///
/// Prefers 4-wide (256-bit) packs over 2-wide (128-bit) packs and emits only
/// packs whose [`SlpCostDelta::is_profitable`] is `true`.
#[must_use]
pub fn plan_slp_vectorization(arena: &UpqFunctionArena) -> Vec<SlpPack> {
    let mut all_packs = Vec::new();

    for (block_idx, block_span) in arena.block_spans.iter().enumerate() {
        let Ok(raw_block_id) = u32::try_from(block_idx) else {
            break;
        };
        let block_id = BlockId(raw_block_id);
        let node_start = block_span.node_start as usize;
        let Some(raw_end) = node_start.checked_add(block_span.node_len as usize) else {
            continue;
        };
        let node_end = raw_end.min(arena.nodes.len());
        if node_start >= node_end {
            continue;
        }

        let ancestors = compute_block_ancestors(arena, node_start, node_end);

        // Collect all eligible pure binary scalar arithmetic nodes in this block.
        let mut groups: BTreeMap<IsomorphicKey, Vec<SlpCandidate>> = BTreeMap::new();
        for idx in node_start..node_end {
            let Ok(raw_id) = u32::try_from(idx) else {
                break;
            };
            let node = &arena.nodes[idx];
            if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let Some(op) = node.opcode() else {
                continue;
            };
            if !is_slp_vectorizable_op(op) {
                continue;
            }
            let Some((lhs, rhs)) = extract_binary_operands(arena, node) else {
                continue;
            };
            let elem_type = arena.types.get(idx).copied().unwrap_or(TypeId::NONE);
            let meta = node.meta_decoded();
            let key = IsomorphicKey {
                op,
                elem_type,
                zone: meta.zone(),
                unwind: meta.unwind_tier(),
            };
            groups.entry(key).or_default().push(SlpCandidate {
                node_id: NodeId(raw_id),
                op,
                elem_type,
                lhs,
                rhs,
            });
        }

        // Order groups topologically by their earliest NodeId (ties broken by IsomorphicKey)
        // so producer packs are discovered before consumer packs in arithmetic trees.
        let mut ordered_groups: Vec<(NodeId, IsomorphicKey, Vec<SlpCandidate>)> = groups
            .into_iter()
            .filter_map(|(key, cands)| {
                let first = cands.first()?.node_id;
                Some((first, key, cands))
            })
            .collect();
        ordered_groups.sort_by_key(|(first, key, _)| (*first, *key));

        let mut already_packed: BTreeSet<NodeId> = BTreeSet::new();
        let mut packed_lane_sets: BTreeSet<Vec<NodeId>> = BTreeSet::new();

        for (_, _, candidates) in ordered_groups {
            for target_width in [SlpWidth::W4, SlpWidth::W2] {
                let w = target_width.lanes();
                let mut seed_pos = 0usize;

                while seed_pos < candidates.len() {
                    let seed = candidates[seed_pos];
                    seed_pos += 1;

                    if already_packed.contains(&seed.node_id) {
                        continue;
                    }

                    let mut selected = Vec::with_capacity(w);
                    selected.push(seed);

                    for &cand in &candidates[seed_pos..] {
                        if selected.len() == w {
                            break;
                        }
                        if already_packed.contains(&cand.node_id) {
                            continue;
                        }
                        let indep = selected
                            .iter()
                            .all(|prev| are_independent(prev.node_id, cand.node_id, &ancestors));
                        if indep {
                            selected.push(cand);
                        }
                    }

                    if selected.len() != w {
                        continue;
                    }

                    let lanes: Vec<NodeId> = selected.iter().map(|c| c.node_id).collect();
                    let lhs_operands: Vec<NodeId> = selected.iter().map(|c| c.lhs).collect();
                    let rhs_operands: Vec<NodeId> = selected.iter().map(|c| c.rhs).collect();

                    let w_u32 = u32::try_from(w).unwrap_or(0);
                    let sc = w_u32.saturating_mul(scalar_op_cost(seed.op));
                    let vc = vector_op_cost(seed.op);
                    let pack_oh = operand_pack_overhead(&lhs_operands, &packed_lane_sets)
                        .saturating_add(operand_pack_overhead(&rhs_operands, &packed_lane_sets));
                    let extract_oh = w_u32;

                    let cost = SlpCostDelta {
                        scalar_cost: sc,
                        vector_op_cost: vc,
                        pack_overhead: pack_oh,
                        extract_overhead: extract_oh,
                    };

                    if cost.is_profitable() {
                        for &lane_id in &lanes {
                            already_packed.insert(lane_id);
                        }
                        packed_lane_sets.insert(lanes.clone());
                        all_packs.push(SlpPack {
                            block: block_id,
                            scalar_op: seed.op,
                            width: target_width,
                            elem_type: seed.elem_type,
                            lanes,
                            lhs_operands,
                            rhs_operands,
                            cost,
                        });
                    }
                }
            }
        }
    }

    all_packs
}

/// Aggregated deterministic SLP auto-vectorization summary across all functions
/// in an [`UpqModule`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ModuleSlpSummary {
    /// Total number of profitable SLP vector packs discovered across the module.
    pub total_packs: usize,
    /// Total number of scalar lanes vectorized across all profitable packs.
    pub total_vectorized_lanes: usize,
    /// Estimated aggregate throughput speedup over scalar execution in basis
    /// points (`0` when no profitable packs exist; `10_000` represents a
    /// `+100%` / `2.0x` speedup across vectorized packs).
    pub estimated_speedup_bps: u32,
}

/// Analyzes every function arena in `module` with [`plan_slp_vectorization`]
/// and aggregates pack counts, vectorized lanes, and estimated speedup in
/// basis points into a deterministic [`ModuleSlpSummary`].
#[must_use]
pub fn analyze_module_slp(module: &UpqModule) -> ModuleSlpSummary {
    let mut total_packs = 0usize;
    let mut total_vectorized_lanes = 0usize;
    let mut total_scalar_cost = 0u64;
    let mut total_vector_cost = 0u64;

    for func in &module.functions {
        let packs = plan_slp_vectorization(func);
        total_packs += packs.len();
        for pack in &packs {
            total_vectorized_lanes += pack.width.lanes();
            total_scalar_cost =
                total_scalar_cost.saturating_add(u64::from(pack.cost.scalar_cost));
            total_vector_cost =
                total_vector_cost.saturating_add(u64::from(pack.cost.total_vector_cost()));
        }
    }

    let estimated_speedup_bps = if total_scalar_cost > total_vector_cost && total_vector_cost > 0 {
        let savings = total_scalar_cost - total_vector_cost;
        let bps = savings.saturating_mul(10_000) / total_vector_cost;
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

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::DebugSpan;
    use crate::upq::{BlockSpan, MultGrade, NodeMeta};

    fn make_pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        UpqNode::new(
            op,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            NodeId::NONE.raw(),
        )
    }

    fn make_param(idx: u32) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        UpqNode::new(
            OpCode::Param,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            NodeId::NONE.raw(),
            NodeId::NONE.raw(),
        )
    }

    #[test]
    fn test_gcd_independence_even_vs_odd() {
        // 2i vs 2i + 1
        let a = AffineExpr::new(0, vec![2], 0);
        let b = AffineExpr::new(0, vec![2], 1);
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_gcd_independence_multidimensional() {
        // 4i + 6j vs 4i + 6j + 1 (gcd = 2, rhs = 1)
        let a = AffineExpr::new(7, vec![4, 6], 0);
        let b = AffineExpr::new(7, vec![4, 6], 1);
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_gcd_disjoint_base_symbols() {
        let a = AffineExpr::new(1, vec![1], 0);
        let b = AffineExpr::new(2, vec![1], 0);
        assert_eq!(gcd_dependence_test(&a, &b), DependenceVerdict::Independent);
    }

    #[test]
    fn test_banerjee_disjoint_interval_independence() {
        // i vs i + 100 on 0..50 (i in [0, 49])
        let a = AffineExpr::new(0, vec![1], 0);
        let b = AffineExpr::new(0, vec![1], 100);
        let bounds = [LoopBound::new(0, 49)];

        let (lb, ub) = banerjee_bounds(&a, &b, &bounds).expect("valid bounds");
        assert_eq!(lb, -49);
        assert_eq!(ub, 49);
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
        let a = AffineExpr::new(0, vec![1], 0);
        let b = AffineExpr::new(0, vec![1], 0);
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
        // i vs i + 1 on 0..50 -> true loop-carried RAW dependence at distance 1
        let a = AffineExpr::new(0, vec![1], 0);
        let b = AffineExpr::new(0, vec![1], 1);
        let bounds = [LoopBound::new(0, 49)];

        assert_eq!(
            gcd_dependence_test(&a, &b),
            DependenceVerdict::PossibleDependence { min_distance: 1 }
        );
        assert_eq!(
            banerjee_dependence_test(&a, &b, &bounds),
            DependenceVerdict::PossibleDependence { min_distance: 1 }
        );
        assert_eq!(
            affine_dependence_test(&a, &b, &bounds),
            DependenceVerdict::PossibleDependence { min_distance: 1 }
        );
    }

    #[test]
    fn test_combined_affine_test_gcd_refines_banerjee() {
        // 2i vs 2i + 1 on [0, 49]: Banerjee alone cannot rule out rhs=1 in [-98, 98],
        // but combined test proves independence via GCD.
        let a = AffineExpr::new(0, vec![2], 0);
        let b = AffineExpr::new(0, vec![2], 1);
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
        let mut arena = UpqFunctionArena::new(1, 1);
        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        // 8 scalar parameters: a0..a3, b0..b3
        let mut a = Vec::new();
        let mut b = Vec::new();
        for idx in 0..4u32 {
            a.push(arena.push_node(make_param(idx), ty_i64, span));
        }
        for idx in 4..8u32 {
            b.push(arena.push_node(make_param(idx), ty_i64, span));
        }

        // Level 1: 4 independent IAdd nodes: s_k = a_k + b_k
        let mut sums = Vec::new();
        for k in 0..4 {
            sums.push(arena.push_node(make_pure_binop(OpCode::IAdd, a[k], b[k]), ty_i64, span));
        }

        // Level 2: 4 independent IMul nodes consuming Level 1: p_k = s_k * a_k
        let mut prods = Vec::new();
        for k in 0..4 {
            prods.push(arena.push_node(
                make_pure_binop(OpCode::IMul, sums[k], a[k]),
                ty_i64,
                span,
            ));
        }

        let node_len = u32::try_from(arena.node_count()).expect("fits in u32");
        let block_id = arena.push_block(BlockSpan::new(0, node_len));

        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 2);

        // First pack: 4-wide IAdd
        assert_eq!(packs[0].block, block_id);
        assert_eq!(packs[0].scalar_op, OpCode::IAdd);
        assert_eq!(packs[0].width, SlpWidth::W4);
        assert_eq!(packs[0].lanes, sums);
        assert!(packs[0].cost.is_profitable());
        assert_eq!(packs[0].cost.net_savings(), 2);

        // Second pack: 4-wide IMul with zero lhs pack overhead (fed by first pack)
        assert_eq!(packs[1].block, block_id);
        assert_eq!(packs[1].scalar_op, OpCode::IMul);
        assert_eq!(packs[1].width, SlpWidth::W4);
        assert_eq!(packs[1].lanes, prods);
        assert_eq!(packs[1].cost.pack_overhead, 3);
        assert!(packs[1].cost.is_profitable());
        assert_eq!(packs[1].cost.net_savings(), 11);

        // Determinism check
        assert_eq!(packs, plan_slp_vectorization(&arena));
    }

    #[test]
    fn test_slp_rejects_intra_pack_data_dependence() {
        let mut arena = UpqFunctionArena::new(2, 1);
        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        let p0 = arena.push_node(make_param(0), ty_i64, span);
        let p1 = arena.push_node(make_param(1), ty_i64, span);

        // Strictly dependent chain: n0 -> n1 -> n2 -> n3
        let n0 = arena.push_node(make_pure_binop(OpCode::IAdd, p0, p1), ty_i64, span);
        let n1 = arena.push_node(make_pure_binop(OpCode::IAdd, n0, p1), ty_i64, span);
        let n2 = arena.push_node(make_pure_binop(OpCode::IAdd, n1, p1), ty_i64, span);
        let _n3 = arena.push_node(make_pure_binop(OpCode::IAdd, n2, p1), ty_i64, span);

        let node_len = u32::try_from(arena.node_count()).expect("fits in u32");
        arena.push_block(BlockSpan::new(0, node_len));

        let packs = plan_slp_vectorization(&arena);
        assert!(packs.is_empty());
    }

    #[test]
    fn test_slp_profitability_gate_for_width_two() {
        let mut arena = UpqFunctionArena::new(3, 1);
        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        let a0 = arena.push_node(make_param(0), ty_i64, span);
        let a1 = arena.push_node(make_param(1), ty_i64, span);
        let b0 = arena.push_node(make_param(2), ty_i64, span);
        let b1 = arena.push_node(make_param(3), ty_i64, span);

        // 2-wide standalone IAdd with 4 distinct inputs: break-even (8 vs 8) -> rejected
        let _add0 = arena.push_node(make_pure_binop(OpCode::IAdd, a0, b0), ty_i64, span);
        let _add1 = arena.push_node(make_pure_binop(OpCode::IAdd, a1, b1), ty_i64, span);

        // 2-wide IMul with 4 distinct inputs: scalar 12 vs vector 10 -> strictly profitable
        let mul0 = arena.push_node(make_pure_binop(OpCode::IMul, a0, b0), ty_i64, span);
        let mul1 = arena.push_node(make_pure_binop(OpCode::IMul, a1, b1), ty_i64, span);

        let node_len = u32::try_from(arena.node_count()).expect("fits in u32");
        arena.push_block(BlockSpan::new(0, node_len));

        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].scalar_op, OpCode::IMul);
        assert_eq!(packs[0].width, SlpWidth::W2);
        assert_eq!(packs[0].lanes, vec![mul0, mul1]);
        assert!(packs[0].cost.is_profitable());
        assert_eq!(packs[0].cost.net_savings(), 2);
    }

    #[test]
    fn test_analyze_module_slp_aggregates_across_functions() {
        let empty = UpqModule::new("empty_slp");
        assert_eq!(analyze_module_slp(&empty), ModuleSlpSummary::default());

        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        // Function 1: 4-wide IAdd (scalar 16, vec 14) + 4-wide IMul (scalar 24, vec 13)
        let mut f1 = UpqFunctionArena::new(10, 1);
        let mut a = Vec::new();
        let mut b = Vec::new();
        for idx in 0..4u32 {
            a.push(f1.push_node(make_param(idx), ty_i64, span));
        }
        for idx in 4..8u32 {
            b.push(f1.push_node(make_param(idx), ty_i64, span));
        }
        let mut sums = Vec::new();
        for k in 0..4 {
            sums.push(f1.push_node(make_pure_binop(OpCode::IAdd, a[k], b[k]), ty_i64, span));
        }
        for k in 0..4 {
            f1.push_node(make_pure_binop(OpCode::IMul, sums[k], a[k]), ty_i64, span);
        }
        let f1_len = u32::try_from(f1.node_count()).expect("fits in u32");
        f1.push_block(BlockSpan::new(0, f1_len));

        // Function 2: 2-wide IMul (scalar 12, vec 10)
        let mut f2 = UpqFunctionArena::new(11, 1);
        let a0 = f2.push_node(make_param(0), ty_i64, span);
        let a1 = f2.push_node(make_param(1), ty_i64, span);
        let b0 = f2.push_node(make_param(2), ty_i64, span);
        let b1 = f2.push_node(make_param(3), ty_i64, span);
        f2.push_node(make_pure_binop(OpCode::IMul, a0, b0), ty_i64, span);
        f2.push_node(make_pure_binop(OpCode::IMul, a1, b1), ty_i64, span);
        let f2_len = u32::try_from(f2.node_count()).expect("fits in u32");
        f2.push_block(BlockSpan::new(0, f2_len));

        // Function 3: dependent scalar chain (0 packs)
        let mut f3 = UpqFunctionArena::new(12, 1);
        let p0 = f3.push_node(make_param(0), ty_i64, span);
        let p1 = f3.push_node(make_param(1), ty_i64, span);
        let n0 = f3.push_node(make_pure_binop(OpCode::IAdd, p0, p1), ty_i64, span);
        let _n1 = f3.push_node(make_pure_binop(OpCode::IAdd, n0, p1), ty_i64, span);
        let f3_len = u32::try_from(f3.node_count()).expect("fits in u32");
        f3.push_block(BlockSpan::new(0, f3_len));

        let mut module = UpqModule::new("slp_module_test");
        module.functions.push(f1);
        module.functions.push(f2);
        module.functions.push(f3);

        let summary = analyze_module_slp(&module);
        assert_eq!(summary.total_packs, 3);
        assert_eq!(summary.total_vectorized_lanes, 10);
        // Total scalar cost = 16 + 24 + 12 = 52; total vector cost = 14 + 13 + 10 = 37;
        // savings = 15 => 15 * 10_000 / 37 = 4_054 bps.
        assert_eq!(summary.estimated_speedup_bps, 4_054);
        assert_eq!(summary, analyze_module_slp(&module));
    }
}
