// SPDX-License-Identifier: MPL-2.0
//! Irreducible Compiler Algebra Primitives shared across `gift-ir` passes.
//!
//! 1. [`UnionFind`]: path-compressed disjoint-set forest with smallest-root tie-breaking.
//! 2. [`Lattice`] & [`solve_monotone_fixed_point`]: monotone dataflow fixed-point solver with fuel cap.
//! 3. [`ClosedInterval`]: checked `i128` interval lattice with `add`/`sub`/`mul`/`narrow_to_int_repr`.
//! 4. [`node_operand_ids`]: canonical `UpqNode` operand extractor over the 101-opcode `GPQ-SSA` spine.

use crate::repr_synth::{IntRepr, synthesize_int_repr};
use crate::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Path-compressed disjoint-set forest with deterministic smallest-root tie-breaking.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnionFind {
    parent: Vec<u32>,
}

impl UnionFind {
    /// Creates `len` singleton equivalence classes `0..len`.
    #[must_use]
    pub fn new(len: usize) -> Self {
        let count = u32::try_from(len).expect("UnionFind length exceeds u32::MAX");
        Self {
            parent: (0..count).collect(),
        }
    }

    /// Returns the number of elements in this disjoint-set forest.
    #[must_use]
    pub fn len(&self) -> usize {
        self.parent.len()
    }

    /// Returns `true` if the forest contains no elements.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parent.is_empty()
    }

    /// Appends a fresh singleton element and returns its identifier.
    pub fn push(&mut self) -> u32 {
        let id = u32::try_from(self.parent.len()).expect("UnionFind length exceeds u32::MAX");
        self.parent.push(id);
        id
    }

    /// Finds the canonical representative of `x` with full path compression.
    #[must_use]
    pub fn find(&mut self, mut x: u32) -> u32 {
        if (x as usize) >= self.parent.len() {
            return x;
        }
        let mut root = x;
        while self.parent[root as usize] != root {
            root = self.parent[root as usize];
        }
        while self.parent[x as usize] != root {
            let next = self.parent[x as usize];
            self.parent[x as usize] = root;
            x = next;
        }
        root
    }

    /// Non-mutating canonical representative lookup.
    #[must_use]
    pub fn find_const(&self, mut x: u32) -> u32 {
        if (x as usize) >= self.parent.len() {
            return x;
        }
        while self.parent[x as usize] != x {
            x = self.parent[x as usize];
        }
        x
    }

    /// Merges classes of `a` and `b`, always selecting the numerically smallest root.
    pub fn union(&mut self, a: u32, b: u32) -> u32 {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return ra;
        }
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        if let Some(slot) = self.parent.get_mut(hi as usize) {
            *slot = lo;
        }
        lo
    }

    /// Returns `true` if `a` and `b` share the same canonical representative.
    #[must_use]
    pub fn same_set(&mut self, a: u32, b: u32) -> bool {
        self.find(a) == self.find(b)
    }
}

/// Monotone join-semilattice with widening for abstract interpretation passes.
pub trait Lattice: Clone + Eq {
    fn bottom() -> Self;
    fn join(&self, other: &Self) -> Self;
    fn widen(&self, next: &Self, iter: usize) -> Self;
}

/// Outcome of [`solve_monotone_fixed_point`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedPointOutcome<L> {
    pub values: Vec<L>,
    pub iterations: usize,
    pub converged: bool,
}

/// Deterministic Jacobi-style monotone fixed-point solver with explicit fuel cap `max_iters`.
#[must_use]
pub fn solve_monotone_fixed_point<L, F>(
    count: usize,
    max_iters: usize,
    mut transfer: F,
) -> FixedPointOutcome<L>
where
    L: Lattice,
    F: FnMut(usize, &[L]) -> L,
{
    let mut values = vec![L::bottom(); count];
    if count == 0 {
        return FixedPointOutcome {
            values,
            iterations: 0,
            converged: true,
        };
    }

    for iter in 0..max_iters {
        let mut changed = false;
        let mut next_values = Vec::with_capacity(count);
        for (idx, cur) in values.iter().enumerate() {
            let proposed = transfer(idx, &values);
            let joined = cur.join(&proposed);
            let updated = cur.widen(&joined, iter);
            if updated != *cur {
                changed = true;
            }
            next_values.push(updated);
        }
        values = next_values;
        if !changed {
            return FixedPointOutcome {
                values,
                iterations: iter + 1,
                converged: true,
            };
        }
    }

    FixedPointOutcome {
        values,
        iterations: max_iters,
        converged: false,
    }
}

/// Closed integer interval lattice (`Bottom | Range(lo, hi) | Top`) unifying
/// SCCP, LICM, verified ranges, and machine representation synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClosedInterval {
    Bottom,
    Range(i128, i128),
    Top,
}

impl ClosedInterval {
    /// Precise join iterations before Cousot-Cousot widening activates.
    pub const WIDEN_THRESHOLD: usize = 4;

    /// Returns the singleton interval `[v, v]`.
    #[must_use]
    pub const fn singleton(v: i128) -> Self {
        Self::Range(v, v)
    }

    /// Returns the closed interval `[lo, hi]`, or `Bottom` if `lo > hi`.
    #[must_use]
    pub const fn range(lo: i128, hi: i128) -> Self {
        if lo <= hi {
            Self::Range(lo, hi)
        } else {
            Self::Bottom
        }
    }

    /// Checked interval addition; overflows conservatively to `Top`.
    #[must_use]
    pub const fn add(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range(a0, a1), Self::Range(b0, b1)) => {
                match (a0.checked_add(b0), a1.checked_add(b1)) {
                    (Some(lo), Some(hi)) => Self::Range(lo, hi),
                    _ => Self::Top,
                }
            }
        }
    }

    /// Checked interval subtraction; overflows conservatively to `Top`.
    #[must_use]
    pub const fn sub(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range(a0, a1), Self::Range(b0, b1)) => {
                match (a0.checked_sub(b1), a1.checked_sub(b0)) {
                    (Some(lo), Some(hi)) => Self::Range(lo, hi),
                    _ => Self::Top,
                }
            }
        }
    }

    /// Checked interval multiplication across all four endpoint products; overflows to `Top`.
    #[must_use]
    pub const fn mul(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range(a0, a1), Self::Range(b0, b1)) => {
                match (
                    a0.checked_mul(b0),
                    a0.checked_mul(b1),
                    a1.checked_mul(b0),
                    a1.checked_mul(b1),
                ) {
                    (Some(p0), Some(p1), Some(p2), Some(p3)) => {
                        let lo = const_min(const_min(p0, p1), const_min(p2, p3));
                        let hi = const_max(const_max(p0, p1), const_max(p2, p3));
                        Self::Range(lo, hi)
                    }
                    _ => Self::Top,
                }
            }
        }
    }

    /// Narrows this interval to the tightest sound machine [`IntRepr`].
    #[must_use]
    pub const fn narrow_to_int_repr(self) -> IntRepr {
        match self {
            Self::Bottom => IntRepr::U8,
            Self::Range(lo, hi) => synthesize_int_repr(lo, hi),
            Self::Top => IntRepr::I128,
        }
    }
}

impl Lattice for ClosedInterval {
    fn bottom() -> Self {
        Self::Bottom
    }

    fn join(&self, other: &Self) -> Self {
        match (*self, *other) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range(a0, a1), Self::Range(b0, b1)) => Self::Range(a0.min(b0), a1.max(b1)),
        }
    }

    fn widen(&self, next: &Self, iter: usize) -> Self {
        if iter < Self::WIDEN_THRESHOLD {
            return self.join(next);
        }
        match (*self, *next) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range(lo0, hi0), Self::Range(lo1, hi1)) => {
                let lo = if lo1 < lo0 { i128::MIN } else { lo0 };
                let hi = if hi1 > hi0 { i128::MAX } else { hi0 };
                if lo == i128::MIN && hi == i128::MAX {
                    Self::Top
                } else {
                    Self::Range(lo, hi)
                }
            }
        }
    }
}

const fn const_min(a: i128, b: i128) -> i128 {
    if a < b { a } else { b }
}

const fn const_max(a: i128, b: i128) -> i128 {
    if a > b { a } else { b }
}

fn push_valid_operand(out: &mut Vec<u32>, slot: u32) {
    if slot != NodeId::NONE.raw() {
        out.push(slot);
    }
}

/// Canonical operand extractor for all `GPQ-SSA` passes.
/// Clears `out` and appends all non-[`NodeId::NONE`] operand IDs for `node`.
pub fn node_operand_ids(arena: &UpqFunctionArena, node: &UpqNode, out: &mut Vec<u32>) {
    use OpCode as O;
    out.clear();
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    match op {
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
        | O::PotentialShift => {}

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
        | O::VecReduce => push_valid_operand(out, node.a),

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
        | O::VecShuffle => {
            push_valid_operand(out, node.a);
            push_valid_operand(out, node.b);
        }

        O::Select | O::CtSelect | O::MemCopy | O::ReuseConstruct | O::SliceSet => {
            push_valid_operand(out, node.a);
            push_valid_operand(out, node.b);
            push_valid_operand(out, node.c);
        }

        O::Call | O::TailCall | O::EffPerform | O::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        push_valid_operand(out, slot);
                    }
                }
            } else {
                push_valid_operand(out, node.b);
                push_valid_operand(out, node.c);
            }
        }

        O::CallIndirect => {
            push_valid_operand(out, node.a);
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        push_valid_operand(out, slot);
                    }
                }
            } else {
                push_valid_operand(out, node.b);
                push_valid_operand(out, node.c);
            }
        }

        O::Phi => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for pair in slice.as_chunks::<2>().0 {
                        push_valid_operand(out, pair[1]);
                    }
                }
            } else {
                push_valid_operand(out, node.a);
                push_valid_operand(out, node.b);
                push_valid_operand(out, node.c);
            }
        }

        O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        push_valid_operand(out, slot);
                    }
                }
            } else {
                push_valid_operand(out, node.a);
                push_valid_operand(out, node.b);
                push_valid_operand(out, node.c);
            }
        }

        O::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        push_valid_operand(out, slot);
                    }
                }
            } else {
                push_valid_operand(out, node.b);
                push_valid_operand(out, node.c);
            }
        }
    }
}

#[cfg(test)]
#[path = "unified_kernel_tests.rs"]
mod tests;
