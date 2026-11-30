//! Deterministic SSA/CFG compiler optimization passes over [`UpqFunctionArena`]
//! and [`UpqModule`]:
//!
//! 1. **Wegman-Zadeck Sparse Conditional Constant Propagation (SCCP)**
//!    ([`run_sccp`]): evaluates SSA values over the flat constant lattice
//!    [`SccpVal`] coupled with executable CFG edge discovery, folds `Phi` nodes
//!    across executable predecessors only, folds non-trapping pure operations
//!    (fail-closed on overflow/division-by-zero), and simplifies known `Branch`
//!    terminators into unconditional `Jump`s.
//! 2. **Dominator-Tree Scoped Global Value Numbering (GVN)** ([`run_gvn`]):
//!    walks basic blocks in dominator-tree preorder via [`crate::dom::DomTree`],
//!    deduplicates redundant pure computations under commutative canonical
//!    [`GvnKey`]s, and rewrites downstream uses in place.
//! 3. **Closed-Interval Abstract Interpretation & Loop-Invariant Code Motion
//!    (LICM)** ([`analyze_intervals_and_licm`]): computes sound `i128` closed
//!    intervals ([`Interval`]) with bounded widening for guaranteed convergence,
//!    identifies natural loops via dominator back-edges, and reports provable
//!    [`IntervalBounds`] plus safe loop-invariant hoist candidates
//!    ([`LicmReport`]).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec`/`VecDeque` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::dom::{CfgView, DomTree, compute_loops};
use crate::module::{CmpPred, UpqModule};
use crate::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode,
};

/// Maximum fixed-point iterations for closed-interval abstract interpretation
/// before failing closed to [`Interval::Top`] for any non-converged node.
const MAX_INTERVAL_ITERS: usize = 64;

/// Iteration threshold after which widening is applied at loop headers and
/// `Phi` nodes to guarantee rapid convergence.
const WIDEN_AFTER_ITER: usize = 4;

// ============================================================================
// Public Lattice, Key, and Report Types
// ============================================================================

/// Wegman-Zadeck SCCP flat constant-propagation lattice.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SccpVal {
    /// Unvisited / optimistically unknown value (lattice top).
    Top,
    /// Proven constant signed 64-bit integer.
    ConstInt(i64),
    /// Proven constant boolean.
    ConstBool(bool),
    /// Multiple distinct runtime values or non-constant / trapping result (lattice bottom).
    Overdefined,
}

impl SccpVal {
    /// Lattice meet (`⊓`): `Top` is identity, `Overdefined` is absorbing, and
    /// conflicting constants collapse to `Overdefined`.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Top, x) | (x, Self::Top) => x,
            (Self::Overdefined, _) | (_, Self::Overdefined) => Self::Overdefined,
            (Self::ConstInt(a), Self::ConstInt(b)) => {
                if a == b {
                    Self::ConstInt(a)
                } else {
                    Self::Overdefined
                }
            }
            (Self::ConstBool(a), Self::ConstBool(b)) => {
                if a == b {
                    Self::ConstBool(a)
                } else {
                    Self::Overdefined
                }
            }
            _ => Self::Overdefined,
        }
    }

    /// Returns `true` if this lattice element represents a concrete constant.
    #[must_use]
    pub const fn is_const(self) -> bool {
        matches!(self, Self::ConstInt(_) | Self::ConstBool(_))
    }
}

/// Deterministic summary counters returned by [`run_sccp`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct SccpStats {
    /// Number of non-`Phi` operations folded into `ConstInt` or `ConstBool`.
    pub folded_constants: usize,
    /// Number of `Phi` nodes folded into `ConstInt` or `ConstBool`.
    pub folded_phis: usize,
    /// Number of `Branch` terminators simplified to unconditional `Jump`s.
    pub branches_simplified: usize,
    /// Number of CFG basic blocks proven unreachable from entry.
    pub unreachable_blocks: usize,
}

impl SccpStats {
    /// Returns the total number of IR mutations performed by SCCP.
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.folded_constants + self.folded_phis + self.branches_simplified
    }

    /// Accumulates counters from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.folded_constants += other.folded_constants;
        self.folded_phis += other.folded_phis;
        self.branches_simplified += other.branches_simplified;
        self.unreachable_blocks += other.unreachable_blocks;
    }
}

/// Canonical value-numbering key for dominator-tree scoped GVN.
///
/// Commutative operations (`IAdd`, `IMul`, `BitAnd`, `BitOr`, `BitXor`, and
/// `ICmp` with `Eq`/`Ne`) canonicalize their `(a, b)` operands into ascending
/// order so `x + y` and `y + x` map to the same key.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct GvnKey {
    /// Operation code.
    pub op: OpCode,
    /// Result type handle.
    pub ty: TypeId,
    /// Canonicalized operand slot `a`.
    pub a: u32,
    /// Canonicalized operand slot `b`.
    pub b: u32,
    /// Operand/auxiliary slot `c` (e.g., `CmpPred` or third operand).
    pub c: u32,
    /// Constant-time secret taint flag (prevents merging secret and public values).
    pub ct_secret: bool,
}

impl GvnKey {
    /// Builds a canonical [`GvnKey`] for an eligible pure inline computation,
    /// resolving operands through `aliases`. Returns `None` for non-eligible
    /// nodes (constants, parameters, phis, terminators, side-effectful or pinned nodes).
    #[must_use]
    pub fn from_node(node: &UpqNode, ty: TypeId, aliases: &[u32]) -> Option<Self> {
        if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
            return None;
        }
        if (node.flags & NodeFlags::IS_PURE) == 0 {
            return None;
        }
        let forbidden_flags = NodeFlags::IS_TERMINATOR
            | NodeFlags::IS_CFG_PINNED
            | NodeFlags::HAS_UNWIND_EDGE
            | NodeFlags::HAS_COV_HOOK
            | NodeFlags::HAS_PROOF_OBL
            | NodeFlags::HAS_RES_CONS;
        if (node.flags & forbidden_flags) != 0 {
            return None;
        }

        let op = node.opcode()?;
        if !op.is_pure() || op.is_terminator() {
            return None;
        }

        let ct_secret = (node.flags & NodeFlags::IS_CT_SECRET) != 0;

        match op {
            // Unary value operations (node.a is an SSA operand; b/c are immediate indices/zero).
            OpCode::INeg
            | OpCode::FNeg
            | OpCode::BitNot
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::IntToFloat
            | OpCode::FloatToInt
            | OpCode::FieldAddr
            | OpCode::TupleProj
            | OpCode::StructProj
            | OpCode::EnumTag
            | OpCode::EnumPayload
            | OpCode::SliceLen => {
                let a = resolve_alias(aliases, node.a);
                Some(Self {
                    op,
                    ty,
                    a,
                    b: node.b,
                    c: node.c,
                    ct_secret,
                })
            }

            // Commutative binary operations: canonicalize (a, b) with a <= b.
            OpCode::IAdd | OpCode::IMul | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => {
                let a = resolve_alias(aliases, node.a);
                let b = resolve_alias(aliases, node.b);
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                Some(Self {
                    op,
                    ty,
                    a: lo,
                    b: hi,
                    c: node.c,
                    ct_secret,
                })
            }

            // Integer comparison: Eq and Ne are commutative; ordered predicates are not.
            OpCode::ICmp => {
                let a = resolve_alias(aliases, node.a);
                let b = resolve_alias(aliases, node.b);
                let commutative = matches!(
                    CmpPred::from_u32(node.c),
                    Some(CmpPred::Eq | CmpPred::Ne)
                );
                let (lhs, rhs) = if commutative && a > b { (b, a) } else { (a, b) };
                Some(Self {
                    op,
                    ty,
                    a: lhs,
                    b: rhs,
                    c: node.c,
                    ct_secret,
                })
            }

            // Non-commutative binary pure operations.
            OpCode::ISub
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FRem
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS
            | OpCode::FCmp
            | OpCode::IndexAddr => {
                let a = resolve_alias(aliases, node.a);
                let b = resolve_alias(aliases, node.b);
                Some(Self {
                    op,
                    ty,
                    a,
                    b,
                    c: node.c,
                    ct_secret,
                })
            }

            // Ternary pure operations.
            OpCode::Select | OpCode::CtSelect => {
                let a = resolve_alias(aliases, node.a);
                let b = resolve_alias(aliases, node.b);
                let c = resolve_alias(aliases, node.c);
                Some(Self {
                    op,
                    ty,
                    a,
                    b,
                    c,
                    ct_secret,
                })
            }

            _ => None,
        }
    }
}

/// Deterministic summary counters returned by [`run_gvn`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct GvnStats {
    /// Number of redundant pure expressions eliminated and replaced with `Nop`.
    pub eliminated_expressions: usize,
    /// Number of operand use sites rewritten to dominating equivalent nodes.
    pub rewritten_uses: usize,
    /// Number of reachable blocks visited in dominator-tree preorder.
    pub blocks_visited: usize,
}

impl GvnStats {
    /// Returns the total number of IR mutations performed by GVN.
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.eliminated_expressions
    }

    /// Accumulates counters from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.eliminated_expressions += other.eliminated_expressions;
        self.rewritten_uses += other.rewritten_uses;
        self.blocks_visited += other.blocks_visited;
    }
}

/// Combined summary counters returned by [`optimize_function_sccp_gvn`] and
/// [`optimize_module_sccp_gvn`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct SccpGvnStats {
    /// SCCP pass statistics.
    pub sccp: SccpStats,
    /// GVN pass statistics.
    pub gvn: GvnStats,
}

impl SccpGvnStats {
    /// Returns the total number of IR mutations across SCCP and GVN.
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.sccp.total_changes() + self.gvn.total_changes()
    }

    /// Accumulates counters from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.sccp.merge(other.sccp);
        self.gvn.merge(other.gvn);
    }
}

/// Sound closed-interval abstract domain over `i128` for integer range analysis.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Interval {
    /// Unreachable / empty set (`⊥`).
    Bottom,
    /// Closed integer interval `[lo, hi]` with invariant `lo <= hi`.
    Range { lo: i128, hi: i128 },
    /// Unbounded / unknown integer (`⊤`).
    Top,
}

impl Interval {
    /// Constructs a singleton closed interval `[val, val]`.
    #[must_use]
    pub const fn singleton(val: i128) -> Self {
        Self::Range { lo: val, hi: val }
    }

    /// Constructs a closed interval `[lo, hi]`, returning [`Interval::Bottom`] if `lo > hi`.
    #[must_use]
    pub const fn range(lo: i128, hi: i128) -> Self {
        if lo > hi {
            Self::Bottom
        } else {
            Self::Range { lo, hi }
        }
    }

    /// Sound least upper bound (`⊔`) of two intervals.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => Self::Range {
                lo: if l1 < l2 { l1 } else { l2 },
                hi: if h1 > h2 { h1 } else { h2 },
            },
        }
    }

    /// Sound widening operator (`∇`) guaranteeing finite ascending chains:
    /// an expanding lower bound jumps to `i64::MIN` and then `Top`; an expanding
    /// upper bound jumps to `i64::MAX` and then `Top`.
    #[must_use]
    pub const fn widen(self, next: Self) -> Self {
        match (self, next) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => {
                let i64_min = i64::MIN as i128;
                let i64_max = i64::MAX as i128;

                let new_lo = if l2 < l1 {
                    if l1 > i64_min && l2 >= i64_min {
                        i64_min
                    } else {
                        return Self::Top;
                    }
                } else {
                    l1
                };

                let new_hi = if h2 > h1 {
                    if h1 < i64_max && h2 <= i64_max {
                        i64_max
                    } else {
                        return Self::Top;
                    }
                } else {
                    h1
                };

                Self::Range {
                    lo: new_lo,
                    hi: new_hi,
                }
            }
        }
    }

    /// Sound interval addition (`[l1, h1] + [l2, h2]`), failing closed to [`Interval::Top`]
    /// on `i128` overflow.
    #[must_use]
    pub const fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => {
                match (l1.checked_add(l2), h1.checked_add(h2)) {
                    (Some(lo), Some(hi)) => Self::Range { lo, hi },
                    _ => Self::Top,
                }
            }
        }
    }

    /// Sound interval subtraction (`[l1, h1] - [l2, h2]`), failing closed to [`Interval::Top`]
    /// on `i128` overflow.
    #[must_use]
    pub const fn sub(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => {
                match (l1.checked_sub(h2), h1.checked_sub(l2)) {
                    (Some(lo), Some(hi)) => Self::Range { lo, hi },
                    _ => Self::Top,
                }
            }
        }
    }

    /// Sound interval multiplication (`[l1, h1] * [l2, h2]`), failing closed to
    /// [`Interval::Top`] if any corner product overflows `i128`.
    #[must_use]
    pub const fn mul(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bottom, _) | (_, Self::Bottom) => Self::Bottom,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => {
                let (Some(p1), Some(p2), Some(p3), Some(p4)) = (
                    l1.checked_mul(l2),
                    l1.checked_mul(h2),
                    h1.checked_mul(l2),
                    h1.checked_mul(h2),
                ) else {
                    return Self::Top;
                };
                let mut lo = p1;
                if p2 < lo {
                    lo = p2;
                }
                if p3 < lo {
                    lo = p3;
                }
                if p4 < lo {
                    lo = p4;
                }
                let mut hi = p1;
                if p2 > hi {
                    hi = p2;
                }
                if p3 > hi {
                    hi = p3;
                }
                if p4 > hi {
                    hi = p4;
                }
                Self::Range { lo, hi }
            }
        }
    }

    /// Sound unary negation (`-[lo, hi] = [-hi, -lo]`), failing closed to [`Interval::Top`]
    /// on `i128::MIN` overflow.
    #[must_use]
    pub const fn neg(self) -> Self {
        match self {
            Self::Bottom => Self::Bottom,
            Self::Top => Self::Top,
            Self::Range { lo, hi } => match (hi.checked_neg(), lo.checked_neg()) {
                (Some(new_lo), Some(new_hi)) => Self::Range {
                    lo: new_lo,
                    hi: new_hi,
                },
                _ => Self::Top,
            },
        }
    }

    /// Returns `true` if this interval is bounded and fits entirely within `i64::MIN..=i64::MAX`.
    #[must_use]
    pub const fn fits_i64(self) -> bool {
        match self {
            Self::Range { lo, hi } => lo >= i64::MIN as i128 && hi <= i64::MAX as i128,
            Self::Bottom | Self::Top => false,
        }
    }
}

/// Deterministic map from raw `NodeId` (`u32`) to provable closed `(lo, hi)` bounds.
pub type IntervalBounds = BTreeMap<u32, (i128, i128)>;

/// A pure loop-invariant node proven safe to hoist out of its natural loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LicmCandidate {
    /// Loop-invariant SSA node.
    pub node: NodeId,
    /// Basic block currently containing `node`.
    pub block: BlockId,
    /// Header block of the natural loop from which `node` is invariant.
    pub loop_header: BlockId,
}

/// Deterministic report produced by [`analyze_intervals_and_licm`].
#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub struct LicmReport {
    /// Provable closed integer interval bounds per `NodeId::raw()`.
    pub intervals: IntervalBounds,
    /// Safe loop-invariant hoist candidates sorted by `(loop_header, block, node)`.
    pub hoist_candidates: Vec<LicmCandidate>,
    /// Number of natural loops discovered via dominator back-edges.
    pub loop_count: usize,
    /// Number of abstract-interpretation fixed-point iterations executed.
    pub iterations: usize,
    /// Number of widening steps applied during interval convergence.
    pub widening_steps: usize,
    /// `true` if interval abstract interpretation reached a fixed point within
    /// the bounded iteration cap.
    pub converged: bool,
}

// ============================================================================
// Pass 1: Wegman-Zadeck Sparse Conditional Constant Propagation (SCCP)
// ============================================================================

struct SccpState<'a> {
    arena: &'a UpqFunctionArena,
    cfg: CfgView,
    values: Vec<SccpVal>,
    exec_blocks: Vec<bool>,
    exec_edges: BTreeSet<(BlockId, BlockId)>,
    cfg_worklist: VecDeque<(BlockId, BlockId)>,
    ssa_worklist: VecDeque<NodeId>,
}

impl<'a> SccpState<'a> {
    fn new(arena: &'a UpqFunctionArena, cfg: CfgView) -> Self {
        let n = arena.nodes.len();
        let num_blocks = arena.block_spans.len();
        Self {
            arena,
            cfg,
            values: vec![SccpVal::Top; n],
            exec_blocks: vec![false; num_blocks],
            exec_edges: BTreeSet::new(),
            cfg_worklist: VecDeque::new(),
            ssa_worklist: VecDeque::new(),
        }
    }

    fn lookup(&self, raw: u32) -> SccpVal {
        if raw == NodeId::NONE.raw() {
            return SccpVal::Overdefined;
        }
        self.values
            .get(raw as usize)
            .copied()
            .unwrap_or(SccpVal::Overdefined)
    }

    fn update_value(&mut self, nid: NodeId, next: SccpVal) {
        let idx = nid.index();
        let merged = self.values[idx].meet(next);
        if merged != self.values[idx] {
            self.values[idx] = merged;
            self.ssa_worklist.push_back(nid);
        }
    }

    fn mark_edge(&mut self, from: BlockId, to: BlockId) {
        if to.is_some()
            && to.index() < self.exec_blocks.len()
            && !self.exec_edges.contains(&(from, to))
        {
            self.cfg_worklist.push_back((from, to));
        }
    }

    fn eval_phi(&mut self, blk: BlockId, nid: NodeId, node: &UpqNode) {
        let mut acc = SccpVal::Top;
        if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
            if let Some(slice) = self.arena.ext_slice(node.a, node.b) {
                for pair in slice.as_chunks::<2>().0 {
                    let pred = BlockId(pair[0]);
                    let val_raw = pair[1];
                    if self.exec_edges.contains(&(pred, blk)) {
                        acc = acc.meet(self.lookup(val_raw));
                    }
                }
            } else {
                acc = SccpVal::Overdefined;
            }
        } else {
            let preds = self.cfg.preds(blk);
            let operands = [node.a, node.b, node.c];
            for (&pred, &val_raw) in preds.iter().zip(operands.iter()) {
                if val_raw != NodeId::NONE.raw() && self.exec_edges.contains(&(pred, blk)) {
                    acc = acc.meet(self.lookup(val_raw));
                }
            }
        }
        self.update_value(nid, acc);
    }

    fn eval_non_phi(&mut self, blk: BlockId, nid: NodeId, node: &UpqNode) {
        let Some(op) = node.opcode() else {
            self.update_value(nid, SccpVal::Overdefined);
            return;
        };

        match op {
            OpCode::Jump => {
                self.mark_edge(blk, BlockId(node.a));
            }
            OpCode::Branch => {
                let cond = self.lookup(node.a);
                match cond {
                    SccpVal::ConstBool(true) => self.mark_edge(blk, BlockId(node.b)),
                    SccpVal::ConstBool(false) => self.mark_edge(blk, BlockId(node.c)),
                    SccpVal::Top => {}
                    SccpVal::Overdefined | SccpVal::ConstInt(_) => {
                        self.mark_edge(blk, BlockId(node.b));
                        self.mark_edge(blk, BlockId(node.c));
                    }
                }
            }
            OpCode::Switch => {
                let succs: Vec<BlockId> = self.cfg.succs(blk).to_vec();
                for succ in succs {
                    self.mark_edge(blk, succ);
                }
            }
            OpCode::Return
            | OpCode::TailCall
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::EffAbort
            | OpCode::Nop => {}
            OpCode::ConstInt => {
                let val = const_int_value(node).map_or(SccpVal::Overdefined, SccpVal::ConstInt);
                self.update_value(nid, val);
            }
            OpCode::ConstBool => {
                let val = const_bool_value(node).map_or(SccpVal::Overdefined, SccpVal::ConstBool);
                self.update_value(nid, val);
            }
            OpCode::Param => {
                self.update_value(nid, SccpVal::Overdefined);
            }
            _ => {
                let val = eval_sccp_expr(op, node, &self.values);
                self.update_value(nid, val);
            }
        }
    }
}

/// Runs Wegman-Zadeck Sparse Conditional Constant Propagation on `arena` in place.
///
/// Rewrites proven constant nodes into `ConstInt`/`ConstBool`, simplifies
/// `Branch` terminators with known boolean conditions into unconditional
/// `Jump`s (updating `BlockSpan` successor/predecessor edge slices), and
/// preserves dense [`NodeId`] indices.
pub fn run_sccp(arena: &mut UpqFunctionArena) -> SccpStats {
    let mut stats = SccpStats::default();
    let n = arena.nodes.len();
    let num_blocks = arena.block_spans.len();
    if n == 0 || num_blocks == 0 {
        return stats;
    }

    let (values, exec_blocks) = {
        let cfg = build_cfg_view(arena);
        let node_to_block = build_node_to_block(arena);
        let uses = build_def_use(arena);

        let mut state = SccpState::new(arena, cfg);
        state.cfg_worklist.push_back((BlockId::NONE, BlockId(0)));

        while !state.cfg_worklist.is_empty() || !state.ssa_worklist.is_empty() {
            while let Some((pred, blk)) = state.cfg_worklist.pop_front() {
                if blk.is_none() || blk.index() >= num_blocks {
                    continue;
                }
                if pred.is_some() && !state.exec_edges.insert((pred, blk)) {
                    continue;
                }

                let first_visit = !state.exec_blocks[blk.index()];
                state.exec_blocks[blk.index()] = true;

                let span = arena.block_spans[blk.index()];
                let start = span.node_start as usize;
                let end = start.saturating_add(span.node_len as usize).min(n);

                for (offset, &node) in arena.nodes[start..end].iter().enumerate() {
                    let idx = start + offset;
                    if node.opcode() == Some(OpCode::Phi) {
                        state.eval_phi(blk, NodeId(idx as u32), &node);
                    } else if first_visit {
                        state.eval_non_phi(blk, NodeId(idx as u32), &node);
                    }
                }
            }

            while let Some(def_id) = state.ssa_worklist.pop_front() {
                for &user in &uses[def_id.index()] {
                    let u_idx = user.index();
                    let u_blk = node_to_block[u_idx];
                    if u_blk.is_none() || !state.exec_blocks[u_blk.index()] {
                        continue;
                    }
                    let node = arena.nodes[u_idx];
                    if node.opcode() == Some(OpCode::Phi) {
                        state.eval_phi(u_blk, user, &node);
                    } else {
                        state.eval_non_phi(u_blk, user, &node);
                    }
                }
            }
        }

        (state.values, state.exec_blocks)
    };

    stats.unreachable_blocks = exec_blocks.iter().filter(|&&e| !e).count();

    let mut branch_rewrites: Vec<(usize, BlockId, BlockId)> = Vec::new();

    for (b_idx, &is_exec) in exec_blocks.iter().enumerate() {
        if !is_exec {
            continue;
        }
        let span = arena.block_spans[b_idx];
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(n);

        for idx in start..end {
            let node = arena.nodes[idx];
            let Some(op) = node.opcode() else {
                continue;
            };

            if op == OpCode::Branch {
                if let Some(SccpVal::ConstBool(cond)) = values.get(node.a as usize).copied() {
                    let taken = if cond {
                        BlockId(node.b)
                    } else {
                        BlockId(node.c)
                    };
                    let untaken = if cond {
                        BlockId(node.c)
                    } else {
                        BlockId(node.b)
                    };
                    arena.nodes[idx] = make_jump(&node, taken);
                    branch_rewrites.push((b_idx, taken, untaken));
                    stats.branches_simplified += 1;
                }
                continue;
            }

            if !can_sccp_rewrite(op, &node) {
                continue;
            }

            match values[idx] {
                SccpVal::ConstInt(v) => {
                    arena.nodes[idx] = make_const_int(&node, v);
                    if op == OpCode::Phi {
                        stats.folded_phis += 1;
                    } else {
                        stats.folded_constants += 1;
                    }
                }
                SccpVal::ConstBool(b) => {
                    arena.nodes[idx] = make_const_bool(&node, b);
                    if op == OpCode::Phi {
                        stats.folded_phis += 1;
                    } else {
                        stats.folded_constants += 1;
                    }
                }
                SccpVal::Top | SccpVal::Overdefined => {}
            }
        }
    }

    // Keep BlockSpan successor/predecessor edge slices consistent with rewritten Jumps.
    for (b_idx, taken, untaken) in branch_rewrites {
        let from_raw = b_idx as u32;
        if taken.is_some() && taken.index() < num_blocks {
            let (succ_start, succ_len) = arena.push_ext_operands(&[taken.raw()]);
            arena.block_spans[b_idx].succ_start = succ_start;
            arena.block_spans[b_idx].succ_len = succ_len;
        }
        if untaken != taken && untaken.is_some() && untaken.index() < num_blocks {
            let u_span = arena.block_spans[untaken.index()];
            if let Some(old_preds) = arena.ext_slice(u_span.pred_start, u_span.pred_len) {
                let filtered: Vec<u32> = old_preds
                    .iter()
                    .copied()
                    .filter(|&p| p != from_raw)
                    .collect();
                if filtered.is_empty() {
                    arena.block_spans[untaken.index()].pred_start = 0;
                    arena.block_spans[untaken.index()].pred_len = 0;
                } else {
                    let (pred_start, pred_len) = arena.push_ext_operands(&filtered);
                    arena.block_spans[untaken.index()].pred_start = pred_start;
                    arena.block_spans[untaken.index()].pred_len = pred_len;
                }
            }
        }
    }

    if stats.total_changes() > 0 {
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }

    stats
}

fn eval_sccp_expr(op: OpCode, node: &UpqNode, values: &[SccpVal]) -> SccpVal {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return SccpVal::Overdefined;
    }

    let lookup = |raw: u32| -> SccpVal {
        if raw == NodeId::NONE.raw() {
            SccpVal::Overdefined
        } else {
            values
                .get(raw as usize)
                .copied()
                .unwrap_or(SccpVal::Overdefined)
        }
    };

    match op {
        OpCode::INeg => match lookup(node.a) {
            SccpVal::Top => SccpVal::Top,
            SccpVal::ConstInt(v) => v
                .checked_neg()
                .map_or(SccpVal::Overdefined, SccpVal::ConstInt),
            SccpVal::ConstBool(_) | SccpVal::Overdefined => SccpVal::Overdefined,
        },
        OpCode::BitNot => match lookup(node.a) {
            SccpVal::Top => SccpVal::Top,
            SccpVal::ConstInt(v) => SccpVal::ConstInt(!v),
            SccpVal::ConstBool(b) => SccpVal::ConstBool(!b),
            SccpVal::Overdefined => SccpVal::Overdefined,
        },
        OpCode::Select | OpCode::CtSelect => {
            let cond = lookup(node.a);
            let t_val = lookup(node.b);
            let f_val = lookup(node.c);
            match cond {
                SccpVal::Top => SccpVal::Top,
                SccpVal::ConstBool(true) => t_val,
                SccpVal::ConstBool(false) => f_val,
                SccpVal::Overdefined | SccpVal::ConstInt(_) => t_val.meet(f_val),
            }
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp => {
            let lhs = lookup(node.a);
            let rhs = lookup(node.b);
            match (lhs, rhs) {
                (SccpVal::Overdefined, _) | (_, SccpVal::Overdefined) => SccpVal::Overdefined,
                (SccpVal::Top, _) | (_, SccpVal::Top) => SccpVal::Top,
                (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => match op {
                    OpCode::IAdd => l
                        .checked_add(r)
                        .map_or(SccpVal::Overdefined, SccpVal::ConstInt),
                    OpCode::ISub => l
                        .checked_sub(r)
                        .map_or(SccpVal::Overdefined, SccpVal::ConstInt),
                    OpCode::IMul => l
                        .checked_mul(r)
                        .map_or(SccpVal::Overdefined, SccpVal::ConstInt),
                    OpCode::IDivS => {
                        if r == 0 {
                            SccpVal::Overdefined
                        } else {
                            l.checked_div(r)
                                .map_or(SccpVal::Overdefined, SccpVal::ConstInt)
                        }
                    }
                    OpCode::IDivU => {
                        if r == 0 {
                            SccpVal::Overdefined
                        } else {
                            (l as u64)
                                .checked_div(r as u64)
                                .map_or(SccpVal::Overdefined, |v| SccpVal::ConstInt(v as i64))
                        }
                    }
                    OpCode::IRemS => {
                        if r == 0 {
                            SccpVal::Overdefined
                        } else {
                            l.checked_rem(r)
                                .map_or(SccpVal::Overdefined, SccpVal::ConstInt)
                        }
                    }
                    OpCode::IRemU => {
                        if r == 0 {
                            SccpVal::Overdefined
                        } else {
                            (l as u64)
                                .checked_rem(r as u64)
                                .map_or(SccpVal::Overdefined, |v| SccpVal::ConstInt(v as i64))
                        }
                    }
                    OpCode::BitAnd => SccpVal::ConstInt(l & r),
                    OpCode::BitOr => SccpVal::ConstInt(l | r),
                    OpCode::BitXor => SccpVal::ConstInt(l ^ r),
                    OpCode::Shl => {
                        if (0..64).contains(&r) {
                            SccpVal::ConstInt(l.wrapping_shl(r as u32))
                        } else {
                            SccpVal::Overdefined
                        }
                    }
                    OpCode::ShrU => {
                        if (0..64).contains(&r) {
                            SccpVal::ConstInt(((l as u64).wrapping_shr(r as u32)) as i64)
                        } else {
                            SccpVal::Overdefined
                        }
                    }
                    OpCode::ShrS => {
                        if (0..64).contains(&r) {
                            SccpVal::ConstInt(l.wrapping_shr(r as u32))
                        } else {
                            SccpVal::Overdefined
                        }
                    }
                    OpCode::ICmp => CmpPred::from_u32(node.c)
                        .map_or(SccpVal::Overdefined, |pred| {
                            SccpVal::ConstBool(eval_icmp(pred, l, r))
                        }),
                    _ => SccpVal::Overdefined,
                },
                (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => match op {
                    OpCode::BitAnd => SccpVal::ConstBool(l & r),
                    OpCode::BitOr => SccpVal::ConstBool(l | r),
                    OpCode::BitXor => SccpVal::ConstBool(l ^ r),
                    OpCode::ICmp => CmpPred::from_u32(node.c)
                        .map_or(SccpVal::Overdefined, |pred| {
                            SccpVal::ConstBool(eval_icmp(pred, i64::from(l), i64::from(r)))
                        }),
                    _ => SccpVal::Overdefined,
                },
                _ => SccpVal::Overdefined,
            }
        }
        _ => SccpVal::Overdefined,
    }
}

fn can_sccp_rewrite(op: OpCode, node: &UpqNode) -> bool {
    if op.is_terminator()
        || matches!(
            op,
            OpCode::Nop | OpCode::Param | OpCode::ConstInt | OpCode::ConstBool
        )
    {
        return false;
    }
    if op == OpCode::Phi {
        return true;
    }
    let pinned_mask = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    if (node.flags & pinned_mask) != 0 {
        return false;
    }
    if matches!(
        op,
        OpCode::IDivS | OpCode::IDivU | OpCode::IRemS | OpCode::IRemU
    ) {
        return true;
    }
    op.is_pure() && (node.flags & NodeFlags::IS_PURE) != 0
}

// ============================================================================
// Pass 2: Dominator-Tree Scoped Global Value Numbering (GVN)
// ============================================================================

struct GvnFrame {
    block: BlockId,
    next_child: usize,
    inserted_keys: Vec<GvnKey>,
}

/// Runs dominator-tree scoped Global Value Numbering on `arena` in place.
///
/// Walks reachable blocks in dominator-tree preorder using [`DomTree`],
/// deduplicates pure computations that are dominated by an identical earlier
/// value (with commutative canonicalization), replaces redundant nodes with
/// `Nop` (`IS_PURE | IS_DEAD_OR_ERASED`), and rewrites all downstream uses.
pub fn run_gvn(arena: &mut UpqFunctionArena) -> GvnStats {
    let mut stats = GvnStats::default();
    let n = arena.nodes.len();
    if n == 0 || arena.block_spans.is_empty() {
        return stats;
    }

    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    let entry = cfg.entry();
    if !dom.is_reachable(entry) {
        return stats;
    }

    let mut aliases: Vec<u32> = (0..n).map(|i| i as u32).collect();
    let mut scoped_table: BTreeMap<GvnKey, NodeId> = BTreeMap::new();
    let mut stack: Vec<GvnFrame> = Vec::new();

    let enter_block = |blk: BlockId,
                       arena: &mut UpqFunctionArena,
                       aliases: &mut [u32],
                       table: &mut BTreeMap<GvnKey, NodeId>,
                       stats: &mut GvnStats|
     -> GvnFrame {
        stats.blocks_visited += 1;
        let mut inserted_keys = Vec::new();
        if let Some(&span) = arena.block_spans.get(blk.index()) {
            let start = span.node_start as usize;
            let end = start.saturating_add(span.node_len as usize).min(n);
            for idx in start..end {
                let node = arena.nodes[idx];
                let ty = arena.types.get(idx).copied().unwrap_or(TypeId::UNIT);
                if let Some(key) = GvnKey::from_node(&node, ty, aliases) {
                    if let Some(&existing) = table.get(&key) {
                        aliases[idx] = existing.raw();
                        arena.nodes[idx] = make_nop(&node);
                        stats.eliminated_expressions += 1;
                    } else {
                        table.insert(key, NodeId(idx as u32));
                        inserted_keys.push(key);
                    }
                }
            }
        }
        GvnFrame {
            block: blk,
            next_child: 0,
            inserted_keys,
        }
    };

    stack.push(enter_block(
        entry,
        arena,
        &mut aliases,
        &mut scoped_table,
        &mut stats,
    ));

    while let Some(frame) = stack.last_mut() {
        let children = dom.dom_children(frame.block);
        if frame.next_child < children.len() {
            let child = children[frame.next_child];
            frame.next_child += 1;
            let child_frame = enter_block(
                child,
                arena,
                &mut aliases,
                &mut scoped_table,
                &mut stats,
            );
            stack.push(child_frame);
        } else if let Some(done) = stack.pop() {
            for key in done.inserted_keys {
                scoped_table.remove(&key);
            }
        }
    }

    if stats.eliminated_expressions > 0 {
        compress_aliases(&mut aliases);
        stats.rewritten_uses = rewrite_all_operands(arena, &aliases);
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }

    stats
}

// ============================================================================
// Pass 3: Closed-Interval Abstract Interpretation & LICM Analysis
// ============================================================================

/// Performs closed-interval abstract interpretation with bounded widening and
/// natural-loop invariant code motion (LICM) analysis on `arena`.
///
/// Natural loops are identified via dominator back-edges
/// (`dom.dominates(header, latch)`), and pure loop-invariant nodes whose
/// operands are defined outside the loop or are constants/invariant are
/// collected deterministically into [`LicmReport::hoist_candidates`].
#[must_use]
pub fn analyze_intervals_and_licm(arena: &UpqFunctionArena) -> LicmReport {
    let mut report = LicmReport::default();
    let n = arena.nodes.len();
    if n == 0 || arena.block_spans.is_empty() {
        report.converged = true;
        return report;
    }

    let cfg = build_cfg_view(arena);
    let dom = DomTree::compute(&cfg);
    let loop_forest = compute_loops(&cfg, &dom);
    let node_to_block = build_node_to_block(arena);

    report.loop_count = loop_forest.loops.len();

    let loop_headers: BTreeSet<BlockId> = loop_forest.loops.iter().map(|l| l.header).collect();
    let mut intervals = vec![Interval::Bottom; n];

    for iter in 0..MAX_INTERVAL_ITERS {
        let mut changed = false;
        for &blk in dom.rpo() {
            let Some(span) = arena.block(blk) else {
                continue;
            };
            let is_header = loop_headers.contains(&blk);
            let start = span.node_start as usize;
            let end = start.saturating_add(span.node_len as usize).min(n);

            for idx in start..end {
                let node = arena.nodes[idx];
                let eval_iv = eval_interval_node(arena, &node, &intervals);
                let old_iv = intervals[idx];

                let next_iv = if iter >= WIDEN_AFTER_ITER
                    && (is_header || node.opcode() == Some(OpCode::Phi))
                {
                    let widened = old_iv.widen(eval_iv);
                    if widened != old_iv {
                        report.widening_steps += 1;
                    }
                    widened
                } else {
                    old_iv.join(eval_iv)
                };

                if next_iv != old_iv {
                    intervals[idx] = next_iv;
                    changed = true;
                }
            }
        }

        report.iterations += 1;
        if !changed {
            report.converged = true;
            break;
        }
    }

    // Fail-closed: if the bounded iteration cap was hit before a fixed point,
    // promote any still-changing node to Interval::Top so recorded bounds remain sound.
    if !report.converged {
        for &blk in dom.rpo() {
            let Some(span) = arena.block(blk) else {
                continue;
            };
            let start = span.node_start as usize;
            let end = start.saturating_add(span.node_len as usize).min(n);
            for idx in start..end {
                let eval_iv = eval_interval_node(arena, &arena.nodes[idx], &intervals);
                if intervals[idx].join(eval_iv) != intervals[idx] {
                    intervals[idx] = Interval::Top;
                }
            }
        }
    }

    for (idx, &iv) in intervals.iter().enumerate() {
        if let Interval::Range { lo, hi } = iv {
            report.intervals.insert(idx as u32, (lo, hi));
        }
    }

    // Natural-loop LICM fixed-point identification.
    let mut candidates: Vec<LicmCandidate> = Vec::new();

    for nat_loop in &loop_forest.loops {
        // Confirm dominator back-edge invariant: header dominates every latch.
        let has_valid_back_edge = nat_loop
            .back_edges
            .iter()
            .any(|&latch| dom.dominates(nat_loop.header, latch));
        if !has_valid_back_edge {
            continue;
        }

        let loop_blocks: BTreeSet<BlockId> = nat_loop.blocks.iter().copied().collect();
        let mut invariant_nodes: BTreeSet<NodeId> = BTreeSet::new();

        loop {
            let mut added = false;
            for &blk in &nat_loop.blocks {
                let Some(span) = arena.block(blk) else {
                    continue;
                };
                let start = span.node_start as usize;
                let end = start.saturating_add(span.node_len as usize).min(n);

                for idx in start..end {
                    let nid = NodeId(idx as u32);
                    if invariant_nodes.contains(&nid) {
                        continue;
                    }
                    let node = arena.nodes[idx];
                    if !is_licm_eligible(&node) {
                        continue;
                    }

                    let mut all_operands_invariant = true;
                    visit_node_operands(arena, &node, |raw| {
                        if !all_operands_invariant || raw == NodeId::NONE.raw() {
                            return;
                        }
                        let op_idx = raw as usize;
                        if op_idx >= n {
                            all_operands_invariant = false;
                            return;
                        }
                        let op_id = NodeId(raw);
                        let def_blk = node_to_block[op_idx];
                        let defined_outside =
                            def_blk.is_some() && !loop_blocks.contains(&def_blk);
                        let is_const = is_constant_op(arena.nodes[op_idx].opcode());
                        let already_inv = invariant_nodes.contains(&op_id);
                        if !defined_outside && !is_const && !already_inv {
                            all_operands_invariant = false;
                        }
                    });

                    if all_operands_invariant {
                        invariant_nodes.insert(nid);
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }

        for nid in invariant_nodes {
            candidates.push(LicmCandidate {
                node: nid,
                block: node_to_block[nid.index()],
                loop_header: nat_loop.header,
            });
        }
    }

    candidates.sort_unstable();
    report.hoist_candidates = candidates;
    report
}

fn eval_interval_node(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    intervals: &[Interval],
) -> Interval {
    let Some(op) = node.opcode() else {
        return Interval::Top;
    };

    let lookup = |raw: u32| -> Interval {
        if raw == NodeId::NONE.raw() {
            Interval::Top
        } else {
            intervals.get(raw as usize).copied().unwrap_or(Interval::Top)
        }
    };

    match op {
        OpCode::Nop
        | OpCode::Jump
        | OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::TailCall
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::EffAbort => Interval::Bottom,

        OpCode::ConstInt => const_int_value(node)
            .map_or(Interval::Top, |v| Interval::singleton(i128::from(v))),
        OpCode::ConstBool => const_bool_value(node)
            .map_or(Interval::Top, |b| Interval::singleton(i128::from(b))),
        OpCode::Param => Interval::Top,

        OpCode::Phi => {
            let mut acc = Interval::Bottom;
            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for pair in slice.as_chunks::<2>().0 {
                        acc = acc.join(lookup(pair[1]));
                    }
                } else {
                    return Interval::Top;
                }
            } else {
                for raw in [node.a, node.b, node.c] {
                    if raw != NodeId::NONE.raw() {
                        acc = acc.join(lookup(raw));
                    }
                }
            }
            acc
        }

        OpCode::IAdd if node.meta_decoded().operand_enc() == OperandEnc::Inline3 => {
            lookup(node.a).add(lookup(node.b))
        }
        OpCode::ISub if node.meta_decoded().operand_enc() == OperandEnc::Inline3 => {
            lookup(node.a).sub(lookup(node.b))
        }
        OpCode::IMul if node.meta_decoded().operand_enc() == OperandEnc::Inline3 => {
            lookup(node.a).mul(lookup(node.b))
        }
        OpCode::INeg if node.meta_decoded().operand_enc() == OperandEnc::Inline3 => {
            lookup(node.a).neg()
        }
        OpCode::Select | OpCode::CtSelect
            if node.meta_decoded().operand_enc() == OperandEnc::Inline3 =>
        {
            lookup(node.b).join(lookup(node.c))
        }
        OpCode::ICmp => Interval::range(0, 1),

        _ => Interval::Top,
    }
}

fn is_constant_op(op: Option<OpCode>) -> bool {
    matches!(
        op,
        Some(
            OpCode::ConstInt
                | OpCode::ConstBool
                | OpCode::ConstFloat
                | OpCode::ConstSym
                | OpCode::ConstUnit
                | OpCode::ZeroInit
        )
    )
}

fn is_licm_eligible(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return false;
    };
    if !op.is_pure()
        || op.is_terminator()
        || matches!(op, OpCode::Nop | OpCode::Param | OpCode::Phi)
        || is_constant_op(Some(op))
    {
        return false;
    }
    if (node.flags & NodeFlags::IS_PURE) == 0 {
        return false;
    }
    let pinned_mask = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    (node.flags & pinned_mask) == 0
}

// ============================================================================
// Combined Public Entrypoints
// ============================================================================

/// Runs [`run_sccp`] followed by [`run_gvn`] on a single [`UpqFunctionArena`]
/// in place, returning combined deterministic statistics.
pub fn optimize_function_sccp_gvn(arena: &mut UpqFunctionArena) -> SccpGvnStats {
    let sccp = run_sccp(arena);
    let gvn = run_gvn(arena);
    SccpGvnStats { sccp, gvn }
}

/// Runs [`optimize_function_sccp_gvn`] on every function in `module` and returns
/// the aggregated [`SccpGvnStats`].
pub fn optimize_module_sccp_gvn(module: &mut UpqModule) -> SccpGvnStats {
    let mut total = SccpGvnStats::default();
    for func in &mut module.functions {
        total.merge(optimize_function_sccp_gvn(func));
    }
    total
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
        } else if let Some(nodes) = arena.block_nodes(from)
            && let Some(term) = nodes.last()
        {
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

fn build_def_use(arena: &UpqFunctionArena) -> Vec<Vec<NodeId>> {
    let n = arena.nodes.len();
    let mut uses: Vec<Vec<NodeId>> = vec![Vec::new(); n];
    for (idx, node) in arena.nodes.iter().enumerate() {
        let user = NodeId(idx as u32);
        visit_node_operands(arena, node, |raw| {
            if raw != NodeId::NONE.raw() {
                let def_idx = raw as usize;
                if def_idx < n {
                    uses[def_idx].push(user);
                }
            }
        });
    }
    for list in &mut uses {
        list.sort_unstable();
        list.dedup();
    }
    uses
}

fn resolve_alias(aliases: &[u32], raw: u32) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    let mut cur = raw;
    let limit = aliases.len();
    for _ in 0..limit {
        let Some(&next) = aliases.get(cur as usize) else {
            return cur;
        };
        if next == cur {
            return cur;
        }
        cur = next;
    }
    cur
}

fn compress_aliases(aliases: &mut [u32]) {
    for i in 0..aliases.len() {
        let root = resolve_alias(aliases, i as u32);
        aliases[i] = root;
    }
}

fn remap_raw(raw: u32, aliases: &[u32], rewritten: &mut usize) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    let next = aliases.get(raw as usize).copied().unwrap_or(raw);
    if next != raw {
        *rewritten += 1;
    }
    next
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

fn const_bool_value(node: &UpqNode) -> Option<bool> {
    if node.opcode() != Some(OpCode::ConstBool) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => Some(node.a != 0),
        OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
        _ => None,
    }
}

fn make_const_int(orig: &UpqNode, val: i64) -> UpqNode {
    let zone = orig.meta_decoded().zone();
    let mut flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    if (orig.flags & NodeFlags::IS_CT_SECRET) != 0 {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    UpqNode::with_imm64(
        OpCode::ConstInt,
        zone,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        flags,
        val as u64,
        0,
    )
}

fn make_const_bool(orig: &UpqNode, val: bool) -> UpqNode {
    let zone = orig.meta_decoded().zone();
    let mut flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    if (orig.flags & NodeFlags::IS_CT_SECRET) != 0 {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    UpqNode::new(
        OpCode::ConstBool,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        ),
        flags,
        u32::from(val),
        0,
        0,
    )
}

fn make_jump(orig: &UpqNode, target: BlockId) -> UpqNode {
    let zone = orig.meta_decoded().zone();
    UpqNode::new(
        OpCode::Jump,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        ),
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
        target.raw(),
        0,
        0,
    )
}

fn make_nop(orig: &UpqNode) -> UpqNode {
    let zone = orig.meta_decoded().zone();
    UpqNode::new(
        OpCode::Nop,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        ),
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_DEAD_OR_ERASED),
        0,
        0,
        0,
    )
}

fn eval_icmp(pred: CmpPred, lhs: i64, rhs: i64) -> bool {
    match pred {
        CmpPred::Eq => lhs == rhs,
        CmpPred::Ne => lhs != rhs,
        CmpPred::LtS => lhs < rhs,
        CmpPred::LeS => lhs <= rhs,
        CmpPred::GtS => lhs > rhs,
        CmpPred::GeS => lhs >= rhs,
        CmpPred::LtU => (lhs as u64) < (rhs as u64),
        CmpPred::LeU => (lhs as u64) <= (rhs as u64),
        CmpPred::GtU => (lhs as u64) > (rhs as u64),
        CmpPred::GeU => (lhs as u64) >= (rhs as u64),
    }
}

fn visit_node_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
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
            visit(node.a);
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
            visit(node.a);
            visit(node.b);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            visit(node.a);
            visit(node.b);
            visit(node.c);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::CallIndirect => {
            visit(node.a);
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::Phi => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    let mut idx = 1usize;
                    while idx < slice.len() {
                        visit(slice[idx]);
                        idx = idx.saturating_add(2);
                    }
                }
            } else {
                visit(node.a);
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.a);
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
            }
        }
    }
}

fn rewrite_all_operands(arena: &mut UpqFunctionArena, aliases: &[u32]) -> usize {
    let mut rewritten = 0usize;
    let mut ext_all_slots: Vec<(u32, u32)> = Vec::new();
    let mut ext_phi_slots: Vec<(u32, u32)> = Vec::new();

    for node in &mut arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        let enc = node.meta_decoded().operand_enc();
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
                node.a = remap_raw(node.a, aliases, &mut rewritten);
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
                node.a = remap_raw(node.a, aliases, &mut rewritten);
                node.b = remap_raw(node.b, aliases, &mut rewritten);
            }

            OpCode::Select
            | OpCode::CtSelect
            | OpCode::MemCopy
            | OpCode::ReuseConstruct
            | OpCode::SliceSet => {
                node.a = remap_raw(node.a, aliases, &mut rewritten);
                node.b = remap_raw(node.b, aliases, &mut rewritten);
                node.c = remap_raw(node.c, aliases, &mut rewritten);
            }

            OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases, &mut rewritten);
                    node.c = remap_raw(node.c, aliases, &mut rewritten);
                }
            }

            OpCode::CallIndirect => {
                node.a = remap_raw(node.a, aliases, &mut rewritten);
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases, &mut rewritten);
                    node.c = remap_raw(node.c, aliases, &mut rewritten);
                }
            }

            OpCode::Phi => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_phi_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, aliases, &mut rewritten);
                    node.b = remap_raw(node.b, aliases, &mut rewritten);
                    node.c = remap_raw(node.c, aliases, &mut rewritten);
                }
            }

            OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, aliases, &mut rewritten);
                    node.b = remap_raw(node.b, aliases, &mut rewritten);
                    node.c = remap_raw(node.c, aliases, &mut rewritten);
                }
            }

            OpCode::EnumNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases, &mut rewritten);
                }
            }
        }
    }

    for (off, len) in ext_all_slots {
        let start = off as usize;
        if let Some(end) = start.checked_add(len as usize)
            && let Some(slice) = arena.ext_operands.get_mut(start..end)
        {
            for slot in slice {
                *slot = remap_raw(*slot, aliases, &mut rewritten);
            }
        }
    }

    for (off, len) in ext_phi_slots {
        let start = off as usize;
        if let Some(end) = start.checked_add(len as usize)
            && let Some(slice) = arena.ext_operands.get_mut(start..end)
        {
            let mut idx = 1usize;
            while idx < slice.len() {
                slice[idx] = remap_raw(slice[idx], aliases, &mut rewritten);
                idx = idx.saturating_add(2);
            }
        }
    }

    rewritten
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_BOOL, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::ZoneTag;

    fn node_const_int(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn node_param(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
        )
    }

    fn node_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            0,
        )
    }

    fn node_unop(op: OpCode, src: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            src.raw(),
            0,
            0,
        )
    }

    fn node_icmp(pred: CmpPred, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::ICmp,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            pred.as_u32(),
        )
    }

    fn node_branch(cond: NodeId, t_blk: BlockId, f_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            t_blk.raw(),
            f_blk.raw(),
        )
    }

    fn node_jump(target: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Jump,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
        )
    }

    fn node_return(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn node_phi_ext(off: u32, len: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Phi,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            off,
            len,
            0,
        )
    }

    #[test]
    fn sccp_eliminates_dead_branch_and_folds_phi_across_executable_edge() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let b2 = b.new_block();
        let b3 = b.new_block();

        b.switch_to_block(b0);
        let c5_a = b.emit(node_const_int(5), TY_I64, DebugSpan::DUMMY);
        let c5_b = b.emit(node_const_int(5), TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(node_icmp(CmpPred::Eq, c5_a, c5_b), TY_BOOL, DebugSpan::DUMMY);
        let br = b.emit(node_branch(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b1);
        let c10 = b.emit(node_const_int(10), TY_I64, DebugSpan::DUMMY);
        let v1 = b.emit(node_binop(OpCode::IAdd, c5_a, c10), TY_I64, DebugSpan::DUMMY);
        b.emit(node_jump(b3), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b2);
        let v2 = b.emit(node_const_int(999), TY_I64, DebugSpan::DUMMY);
        b.emit(node_jump(b3), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b3);
        let (phi_off, phi_len) = b.push_ext_operands(&[b1.raw(), v1.raw(), b2.raw(), v2.raw()]);
        let phi = b.emit(node_phi_ext(phi_off, phi_len), TY_I64, DebugSpan::DUMMY);
        let c2 = b.emit(node_const_int(2), TY_I64, DebugSpan::DUMMY);
        let mul = b.emit(node_binop(OpCode::IMul, phi, c2), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(mul), TY_UNIT, DebugSpan::DUMMY);

        b.add_edge(b0, b1);
        b.add_edge(b0, b2);
        b.add_edge(b1, b3);
        b.add_edge(b2, b3);

        let mut arena = b.finish(1, 1);
        assert!(arena.validate());

        let stats = run_sccp(&mut arena);
        assert!(arena.validate());
        assert_eq!(stats.branches_simplified, 1);
        assert_eq!(stats.unreachable_blocks, 1);
        assert_eq!(stats.folded_phis, 1);
        assert!(stats.folded_constants >= 3);

        let br_node = arena.node(br).expect("branch node");
        assert_eq!(br_node.opcode(), Some(OpCode::Jump));
        assert_eq!(br_node.a, b1.raw());

        let phi_node = arena.node(phi).expect("phi node");
        assert_eq!(const_int_value(phi_node), Some(15));

        let mul_node = arena.node(mul).expect("mul node");
        assert_eq!(const_int_value(mul_node), Some(30));
    }

    #[test]
    fn sccp_fail_closed_on_overflow_div_zero_and_bad_shift() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        b.switch_to_block(b0);

        let max = b.emit(node_const_int(i64::MAX), TY_I64, DebugSpan::DUMMY);
        let min = b.emit(node_const_int(i64::MIN), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(node_const_int(1), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(node_const_int(0), TY_I64, DebugSpan::DUMMY);
        let s64 = b.emit(node_const_int(64), TY_I64, DebugSpan::DUMMY);

        let ovf_add = b.emit(node_binop(OpCode::IAdd, max, one), TY_I64, DebugSpan::DUMMY);
        let ovf_neg = b.emit(node_unop(OpCode::INeg, min), TY_I64, DebugSpan::DUMMY);
        let div_zero = b.emit(node_binop(OpCode::IDivS, max, zero), TY_I64, DebugSpan::DUMMY);
        let bad_shl = b.emit(node_binop(OpCode::Shl, one, s64), TY_I64, DebugSpan::DUMMY);
        let safe_add = b.emit(node_binop(OpCode::IAdd, one, one), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(safe_add), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(2, 1);
        let stats = run_sccp(&mut arena);
        assert!(arena.validate());

        // Only safe_add should fold; all trapping/overflowing ops remain intact.
        assert_eq!(stats.folded_constants, 1);
        assert_eq!(arena.node(ovf_add).and_then(|n| n.opcode()), Some(OpCode::IAdd));
        assert_eq!(arena.node(ovf_neg).and_then(|n| n.opcode()), Some(OpCode::INeg));
        assert_eq!(arena.node(div_zero).and_then(|n| n.opcode()), Some(OpCode::IDivS));
        assert_eq!(arena.node(bad_shl).and_then(|n| n.opcode()), Some(OpCode::Shl));
        assert_eq!(
            arena.node(safe_add).and_then(const_int_value),
            Some(2)
        );
    }

    #[test]
    fn gvn_deduplicates_commutative_dominated_exprs_and_respects_dom_scope() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let b2 = b.new_block();

        b.switch_to_block(b0);
        let x = b.emit(node_param(0), TY_I64, DebugSpan::DUMMY);
        let y = b.emit(node_param(1), TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(node_icmp(CmpPred::LtS, x, y), TY_BOOL, DebugSpan::DUMMY);
        let e1 = b.emit(node_binop(OpCode::IAdd, x, y), TY_I64, DebugSpan::DUMMY);
        b.emit(node_branch(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b1);
        // Commutative duplicate of e1 (dominated by b0) -> must be eliminated.
        let e2 = b.emit(node_binop(OpCode::IAdd, y, x), TY_I64, DebugSpan::DUMMY);
        // Computed only in b1 -> does NOT dominate b2.
        let e3 = b.emit(node_binop(OpCode::IMul, x, y), TY_I64, DebugSpan::DUMMY);
        let sum1 = b.emit(node_binop(OpCode::IAdd, e2, e3), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(sum1), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(b2);
        // Sibling block: NOT dominated by b1's e3 -> must remain IMul.
        let e4 = b.emit(node_binop(OpCode::IMul, y, x), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(e4), TY_UNIT, DebugSpan::DUMMY);

        b.add_edge(b0, b1);
        b.add_edge(b0, b2);

        let mut arena = b.finish(3, 1);
        let stats = run_gvn(&mut arena);
        assert!(arena.validate());
        assert_eq!(stats.blocks_visited, 3);
        assert_eq!(stats.eliminated_expressions, 1);
        assert_eq!(stats.rewritten_uses, 1);

        assert_eq!(arena.node(e2).and_then(|n| n.opcode()), Some(OpCode::Nop));
        assert_eq!(arena.node(sum1).map(|n| n.a), Some(e1.raw()));
        assert_eq!(arena.node(e4).and_then(|n| n.opcode()), Some(OpCode::IMul));
    }

    #[test]
    fn interval_widening_converges_and_licm_identifies_loop_invariant_nodes() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let header = b.new_block();
        let exit = b.new_block();

        b.switch_to_block(entry);
        let k = b.emit(node_param(0), TY_I64, DebugSpan::DUMMY);
        let init = b.emit(node_const_int(0), TY_I64, DebugSpan::DUMMY);
        let c7 = b.emit(node_const_int(7), TY_I64, DebugSpan::DUMMY);
        let c1 = b.emit(node_const_int(1), TY_I64, DebugSpan::DUMMY);
        let limit = b.emit(node_const_int(10), TY_I64, DebugSpan::DUMMY);
        b.emit(node_jump(header), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(header);
        // Provisional NodeIds for header nodes: phi=6, inv=7, next=8, cmp=9, br=10.
        // Build phi with known next id (init=1, header=1, next=8).
        let expected_next = NodeId(8);
        let (phi_off, phi_len) =
            b.push_ext_operands(&[entry.raw(), init.raw(), header.raw(), expected_next.raw()]);
        let phi = b.emit(node_phi_ext(phi_off, phi_len), TY_I64, DebugSpan::DUMMY);
        // Loop-invariant pure computation: k + 7 (both defined in entry).
        let inv = b.emit(node_binop(OpCode::IAdd, k, c7), TY_I64, DebugSpan::DUMMY);
        // Loop-variant induction step: phi + 1.
        let next = b.emit(node_binop(OpCode::IAdd, phi, c1), TY_I64, DebugSpan::DUMMY);
        assert_eq!(next, expected_next);
        let cmp = b.emit(
            node_icmp(CmpPred::LtS, next, limit),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(node_branch(cmp, header, exit), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(exit);
        let res = b.emit(node_binop(OpCode::IAdd, phi, inv), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(res), TY_UNIT, DebugSpan::DUMMY);

        b.add_edge(entry, header);
        b.add_edge(header, header);
        b.add_edge(header, exit);

        let arena = b.finish(4, 1);
        assert!(arena.validate());

        let report = analyze_intervals_and_licm(&arena);
        assert!(report.converged);
        assert_eq!(report.loop_count, 1);
        assert!(report.widening_steps > 0);
        assert_eq!(report.intervals.get(&init.raw()), Some(&(0, 0)));
        assert_eq!(report.intervals.get(&c7.raw()), Some(&(7, 7)));

        assert!(report.hoist_candidates.contains(&LicmCandidate {
            node: inv,
            block: header,
            loop_header: header,
        }));
        assert!(!report.hoist_candidates.iter().any(|c| c.node == next));
    }

    #[test]
    fn interval_arithmetic_handles_bounds_and_fail_closed_i128_overflow() {
        let a = Interval::range(-3, 5);
        let b = Interval::range(2, 4);
        assert_eq!(a.add(b), Interval::range(-1, 9));
        assert_eq!(a.sub(b), Interval::range(-7, 3));
        assert_eq!(a.mul(b), Interval::range(-12, 20));
        assert_eq!(a.neg(), Interval::range(-5, 3));
        assert!(a.fits_i64());

        let max_iv = Interval::singleton(i128::MAX);
        assert_eq!(max_iv.add(Interval::singleton(1)), Interval::Top);
        assert_eq!(max_iv.mul(Interval::singleton(2)), Interval::Top);
        assert_eq!(Interval::singleton(i128::MIN).neg(), Interval::Top);

        let w1 = Interval::singleton(0).widen(Interval::range(0, 1));
        assert_eq!(w1, Interval::range(0, i128::from(i64::MAX)));
        let w2 = w1.widen(Interval::range(0, i128::from(i64::MAX) + 1));
        assert_eq!(w2, Interval::Top);
    }

    #[test]
    fn optimize_module_sccp_gvn_combines_both_passes() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        b.switch_to_block(b0);

        let x = b.emit(node_param(0), TY_I64, DebugSpan::DUMMY);
        let c3 = b.emit(node_const_int(3), TY_I64, DebugSpan::DUMMY);
        let c4 = b.emit(node_const_int(4), TY_I64, DebugSpan::DUMMY);
        let k = b.emit(node_binop(OpCode::IAdd, c3, c4), TY_I64, DebugSpan::DUMMY);
        let a1 = b.emit(node_binop(OpCode::IAdd, x, k), TY_I64, DebugSpan::DUMMY);
        let a2 = b.emit(node_binop(OpCode::IAdd, k, x), TY_I64, DebugSpan::DUMMY);
        let sum = b.emit(node_binop(OpCode::IAdd, a1, a2), TY_I64, DebugSpan::DUMMY);
        b.emit(node_return(sum), TY_UNIT, DebugSpan::DUMMY);

        let mut module = UpqModule::new("sccp_gvn_demo");
        module.intern_default_types();
        module.functions.push(b.finish(10, 1));

        let stats = optimize_module_sccp_gvn(&mut module);
        assert_eq!(stats.sccp.folded_constants, 1);
        assert_eq!(stats.gvn.eliminated_expressions, 1);
        assert!(module.functions[0].validate());
    }
}
