//! Deterministic SSA/CFG optimization passes over [`UpqFunctionArena`] and [`UpqModule`]:
//! 1. **SCCP** ([`run_sccp`]): Wegman-Zadeck sparse conditional constant propagation over
//!    [`SccpVal`], folding `Phi`s across executable edges and simplifying known `Branch`es.
//! 2. **GVN** ([`run_gvn`]): dominator-tree scoped global value numbering via [`DomTree`]
//!    with commutative [`GvnKey`] canonicalization and in-place operand rewriting.
//! 3. **Interval & LICM** ([`analyze_intervals_and_licm`]): `i128` closed-interval abstract
//!    interpretation delegating arithmetic to [`ClosedInterval`], bounded widening, and
//!    natural-loop invariant candidate discovery ([`LicmReport`]).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;

use crate::dom::{CfgView, DomTree, compute_loops};
use crate::module::{CmpPred, TY_BOOL, UpqModule};
use crate::unified_kernel::{ClosedInterval, Lattice, node_operand_ids};
use crate::upq::{
    BlockId, BlockSpan, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId,
    UnwindTier, UpqFunctionArena, UpqNode,
};

const MAX_INTERVAL_ITERS: usize = 64;
const PINNED_MASK: u16 = NodeFlags::IS_TERMINATOR
    | NodeFlags::IS_CFG_PINNED
    | NodeFlags::HAS_UNWIND_EDGE
    | NodeFlags::HAS_COV_HOOK;
const GVN_FORBIDDEN_MASK: u16 =
    PINNED_MASK | NodeFlags::HAS_PROOF_OBL | NodeFlags::HAS_RES_CONS;

// ============================================================================
// Public Lattice, Key, and Report Types
// ============================================================================

/// Wegman-Zadeck SCCP flat constant-propagation lattice.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SccpVal {
    Top,
    ConstInt(i64),
    ConstBool(bool),
    Overdefined,
}

impl SccpVal {
    /// Lattice meet (`⊓`): `Top` is identity, `Overdefined` is absorbing.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Top, x) | (x, Self::Top) => x,
            (Self::ConstInt(a), Self::ConstInt(b)) if a == b => Self::ConstInt(a),
            (Self::ConstBool(a), Self::ConstBool(b)) if a == b => Self::ConstBool(a),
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
    pub folded_constants: usize,
    pub folded_phis: usize,
    pub branches_simplified: usize,
    pub unreachable_blocks: usize,
}

impl SccpStats {
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.folded_constants + self.folded_phis + self.branches_simplified
    }

    pub fn merge(&mut self, other: Self) {
        self.folded_constants += other.folded_constants;
        self.folded_phis += other.folded_phis;
        self.branches_simplified += other.branches_simplified;
        self.unreachable_blocks += other.unreachable_blocks;
    }
}

/// Canonical value-numbering key for dominator-tree scoped GVN.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct GvnKey {
    pub op: OpCode,
    pub ty: TypeId,
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub ct_secret: bool,
}

impl GvnKey {
    /// Builds a canonical [`GvnKey`] for an eligible pure computation,
    /// resolving operands through `aliases` and canonicalizing commutative
    /// operands by smaller `NodeId`.
    pub fn from_node(node: &UpqNode, ty: TypeId, aliases: &[u32]) -> Option<Self> {
        use OpCode as O;
        if (node.flags & NodeFlags::IS_PURE) == 0 || (node.flags & GVN_FORBIDDEN_MASK) != 0 {
            return None;
        }
        let op = node.opcode()?;
        if !op.is_pure() || op.is_terminator() {
            return None;
        }
        let ct_secret = (node.flags & NodeFlags::IS_CT_SECRET) != 0;
        if op == O::ConstInt {
            let v = const_int_value(node)? as u64;
            return Some(Self { op, ty, a: v as u32, b: (v >> 32) as u32, c: 0, ct_secret });
        }
        if op == O::ConstBool {
            let b = const_bool_value(node)?;
            return Some(Self { op, ty, a: u32::from(b), b: 0, c: 0, ct_secret });
        }
        if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
            return None;
        }
        let (ra, rb) = (resolve_alias(aliases, node.a), resolve_alias(aliases, node.b));
        let (a, b, c) = match op {
            O::INeg | O::FNeg | O::BitNot | O::SExt | O::ZExt | O::Trunc | O::BitCast
            | O::IntToFloat | O::FloatToInt | O::FieldAddr | O::TupleProj | O::StructProj
            | O::EnumTag | O::EnumPayload | O::SliceLen => (ra, node.b, node.c),
            O::IAdd | O::IMul | O::BitAnd | O::BitOr | O::BitXor => {
                if ra <= rb { (ra, rb, node.c) } else { (rb, ra, node.c) }
            }
            O::ICmp => {
                if ra > rb && let Some(pred) = CmpPred::from_u32(node.c) {
                    (rb, ra, flip_cmp_pred(pred).as_u32())
                } else {
                    (ra, rb, node.c)
                }
            }
            O::ISub | O::FAdd | O::FSub | O::FMul | O::FDiv | O::FRem | O::Shl | O::ShrU
            | O::ShrS | O::FCmp | O::IndexAddr => (ra, rb, node.c),
            O::Select | O::CtSelect => (ra, rb, resolve_alias(aliases, node.c)),
            _ => return None,
        };
        Some(Self { op, ty, a, b, c, ct_secret })
    }
}

/// Deterministic summary counters returned by [`run_gvn`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct GvnStats {
    pub eliminated_expressions: usize,
    pub rewritten_uses: usize,
    pub blocks_visited: usize,
}

impl GvnStats {
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.eliminated_expressions
    }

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
    pub sccp: SccpStats,
    pub gvn: GvnStats,
}

impl SccpGvnStats {
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.sccp.total_changes() + self.gvn.total_changes()
    }

    pub fn merge(&mut self, other: Self) {
        self.sccp.merge(other.sccp);
        self.gvn.merge(other.gvn);
    }
}

/// Sound closed-interval abstract domain over `i128` for integer range analysis.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Interval {
    Bottom,
    Range { lo: i128, hi: i128 },
    Top,
}

impl Interval {
    const fn to_closed(self) -> ClosedInterval {
        match self {
            Self::Bottom => ClosedInterval::Bottom,
            Self::Range { lo, hi } => ClosedInterval::Range(lo, hi),
            Self::Top => ClosedInterval::Top,
        }
    }

    const fn from_closed(c: ClosedInterval) -> Self {
        match c {
            ClosedInterval::Bottom => Self::Bottom,
            ClosedInterval::Range(lo, hi) => Self::Range { lo, hi },
            ClosedInterval::Top => Self::Top,
        }
    }

    #[must_use]
    pub const fn singleton(val: i128) -> Self { Self::from_closed(ClosedInterval::singleton(val)) }
    #[must_use]
    pub const fn range(lo: i128, hi: i128) -> Self { Self::from_closed(ClosedInterval::range(lo, hi)) }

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

    /// Two-step sound widening (`∇`): expanding bounds jump to `i64::MIN`/`i64::MAX`, then `Top`.
    #[must_use]
    pub const fn widen(self, next: Self) -> Self {
        match (self, next) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Top, _) | (_, Self::Top) => Self::Top,
            (Self::Range { lo: l1, hi: h1 }, Self::Range { lo: l2, hi: h2 }) => {
                let (i64_min, i64_max) = (i64::MIN as i128, i64::MAX as i128);
                let lo = if l2 < l1 {
                    if l1 > i64_min && l2 >= i64_min { i64_min } else { return Self::Top; }
                } else { l1 };
                let hi = if h2 > h1 {
                    if h1 < i64_max && h2 <= i64_max { i64_max } else { return Self::Top; }
                } else { h1 };
                Self::Range { lo, hi }
            }
        }
    }

    #[must_use]
    pub const fn add(self, other: Self) -> Self { Self::from_closed(self.to_closed().add(other.to_closed())) }
    #[must_use]
    pub const fn sub(self, other: Self) -> Self { Self::from_closed(self.to_closed().sub(other.to_closed())) }
    #[must_use]
    pub const fn mul(self, other: Self) -> Self { Self::from_closed(self.to_closed().mul(other.to_closed())) }
    #[must_use]
    pub const fn neg(self) -> Self { Self::from_closed(ClosedInterval::singleton(0).sub(self.to_closed())) }
    #[must_use]
    pub const fn fits_i64(self) -> bool {
        matches!(self, Self::Range { lo, hi } if lo >= i64::MIN as i128 && hi <= i64::MAX as i128)
    }
}

impl Lattice for Interval {
    fn bottom() -> Self { Self::Bottom }
    fn join(&self, other: &Self) -> Self { (*self).join(*other) }
    fn widen(&self, next: &Self, iter: usize) -> Self {
        if iter < ClosedInterval::WIDEN_THRESHOLD { (*self).join(*next) } else { (*self).widen(*next) }
    }
}

/// Deterministic map from raw `NodeId` (`u32`) to provable closed `(lo, hi)` bounds.
pub type IntervalBounds = BTreeMap<u32, (i128, i128)>;

/// A pure loop-invariant node proven safe to hoist out of its natural loop.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LicmCandidate {
    pub node: NodeId,
    pub block: BlockId,
    pub loop_header: BlockId,
}

/// Deterministic report produced by [`analyze_intervals_and_licm`].
#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub struct LicmReport {
    pub intervals: IntervalBounds,
    pub hoist_candidates: Vec<LicmCandidate>,
    pub loop_count: usize,
    pub iterations: usize,
    pub widening_steps: usize,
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
        Self {
            arena,
            cfg,
            values: vec![SccpVal::Top; arena.nodes.len()],
            exec_blocks: vec![false; arena.block_spans.len()],
            exec_edges: BTreeSet::new(),
            cfg_worklist: VecDeque::new(),
            ssa_worklist: VecDeque::new(),
        }
    }

    fn update(&mut self, nid: NodeId, next: SccpVal) {
        let merged = self.values[nid.index()].meet(next);
        if merged != self.values[nid.index()] {
            self.values[nid.index()] = merged;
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

    fn eval_node(&mut self, blk: BlockId, nid: NodeId, node: &UpqNode, is_phi: bool) {
        if is_phi {
            let mut acc = SccpVal::Top;
            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                if let Some(slice) = self.arena.ext_slice(node.a, node.b) {
                    for pair in slice.as_chunks::<2>().0 {
                        if self.exec_edges.contains(&(BlockId(pair[0]), blk)) {
                            acc = acc.meet(sccp_lookup(&self.values, pair[1]));
                        }
                    }
                } else {
                    acc = SccpVal::Overdefined;
                }
            } else {
                for (&pred, &raw) in self.cfg.preds(blk).iter().zip([node.a, node.b, node.c].iter()) {
                    if raw != NodeId::NONE.raw() && self.exec_edges.contains(&(pred, blk)) {
                        acc = acc.meet(sccp_lookup(&self.values, raw));
                    }
                }
            }
            self.update(nid, acc);
            return;
        }
        let Some(op) = node.opcode() else {
            self.update(nid, SccpVal::Overdefined);
            return;
        };
        match op {
            OpCode::Jump => self.mark_edge(blk, BlockId(node.a)),
            OpCode::Branch => match sccp_lookup(&self.values, node.a) {
                SccpVal::ConstBool(true) => self.mark_edge(blk, BlockId(node.b)),
                SccpVal::ConstBool(false) => self.mark_edge(blk, BlockId(node.c)),
                SccpVal::Top => {}
                SccpVal::Overdefined | SccpVal::ConstInt(_) => {
                    self.mark_edge(blk, BlockId(node.b));
                    self.mark_edge(blk, BlockId(node.c));
                }
            },
            OpCode::Switch => {
                for succ in self.cfg.succs(blk).to_vec() { self.mark_edge(blk, succ); }
            }
            OpCode::Return | OpCode::TailCall | OpCode::Trap | OpCode::Unreachable
            | OpCode::EffAbort | OpCode::Nop => {}
            OpCode::ConstInt => self.update(nid, const_int_value(node).map_or(SccpVal::Overdefined, SccpVal::ConstInt)),
            OpCode::ConstBool => self.update(nid, const_bool_value(node).map_or(SccpVal::Overdefined, SccpVal::ConstBool)),
            OpCode::Param => self.update(nid, SccpVal::Overdefined),
            _ => {
                let ty = self.arena.types.get(nid.index()).copied().unwrap_or(TypeId::UNIT);
                self.update(nid, eval_sccp_expr(op, node, ty, &self.values));
            }
        }
    }
}

/// Runs Wegman-Zadeck Sparse Conditional Constant Propagation on `arena` in place.
pub fn run_sccp(arena: &mut UpqFunctionArena) -> SccpStats {
    let mut stats = SccpStats::default();
    let (n, num_blocks) = (arena.nodes.len(), arena.block_spans.len());
    if n == 0 || num_blocks == 0 {
        return stats;
    }

    let (mut values, exec_blocks, exec_edges, cfg) = {
        let (cfg, node_to_block, uses) =
            (build_cfg_view(arena), build_node_to_block(arena), build_def_use(arena));
        let mut st = SccpState::new(arena, cfg);
        st.cfg_worklist.push_back((BlockId::NONE, BlockId(0)));

        while !st.cfg_worklist.is_empty() || !st.ssa_worklist.is_empty() {
            while let Some((pred, blk)) = st.cfg_worklist.pop_front() {
                if blk.is_none()
                    || blk.index() >= num_blocks
                    || (pred.is_some() && !st.exec_edges.insert((pred, blk)))
                {
                    continue;
                }
                let first_visit = !st.exec_blocks[blk.index()];
                st.exec_blocks[blk.index()] = true;
                for idx in block_range(arena.block_spans[blk.index()], n) {
                    let node = arena.nodes[idx];
                    let is_phi = node.opcode() == Some(OpCode::Phi);
                    if is_phi || first_visit {
                        st.eval_node(blk, NodeId(idx as u32), &node, is_phi);
                    }
                }
            }
            while let Some(def_id) = st.ssa_worklist.pop_front() {
                for &user in &uses[def_id.index()] {
                    let u_blk = node_to_block[user.index()];
                    if u_blk.is_some() && st.exec_blocks[u_blk.index()] {
                        let node = arena.nodes[user.index()];
                        st.eval_node(u_blk, user, &node, node.opcode() == Some(OpCode::Phi));
                    }
                }
            }
        }
        (st.values, st.exec_blocks, st.exec_edges, st.cfg)
    };

    stats.unreachable_blocks = exec_blocks.iter().filter(|&&e| !e).count();
    let mut branch_rewrites: Vec<(usize, BlockId, BlockId)> = Vec::new();
    let mut aliases: Vec<u32> = (0..n).map(|i| i as u32).collect();
    let mut any_alias = false;

    for (b_idx, &is_exec) in exec_blocks.iter().enumerate() {
        if !is_exec { continue; }
        let blk = BlockId(b_idx as u32);
        for idx in block_range(arena.block_spans[b_idx], n) {
            let node = arena.nodes[idx];
            let Some(op) = node.opcode() else { continue };
            if op == OpCode::Branch {
                let cond_raw = resolve_alias(&aliases, node.a);
                let target = match values.get(cond_raw as usize).copied() {
                    Some(SccpVal::ConstBool(true)) => Some((BlockId(node.b), BlockId(node.c))),
                    Some(SccpVal::ConstBool(false)) => Some((BlockId(node.c), BlockId(node.b))),
                    _ if node.b == node.c && BlockId(node.b).is_some() => {
                        Some((BlockId(node.b), BlockId(node.b)))
                    }
                    _ => None,
                };
                if let Some((taken, untaken)) = target {
                    arena.nodes[idx] = make_jump(&node, taken);
                    branch_rewrites.push((b_idx, taken, untaken));
                    stats.branches_simplified += 1;
                }
                continue;
            }
            if !can_sccp_rewrite(op, &node) { continue; }
            let replacement = match values[idx] {
                SccpVal::ConstInt(v) => Some(make_const_int(&node, v)),
                SccpVal::ConstBool(b) => Some(make_const_bool(&node, b)),
                SccpVal::Top | SccpVal::Overdefined => None,
            };
            if let Some(new_node) = replacement {
                arena.nodes[idx] = new_node;
                if op == OpCode::Phi { stats.folded_phis += 1; } else { stats.folded_constants += 1; }
                continue;
            }
            if op == OpCode::Phi {
                if (node.flags & GVN_FORBIDDEN_MASK) == 0
                    && let Some(target) =
                        single_executable_phi_operand(arena, &cfg, &exec_edges, blk, idx as u32, &aliases)
                    && (target as usize) < n
                {
                    aliases[idx] = target;
                    any_alias = true;
                    arena.nodes[idx] = make_nop(&node);
                    stats.folded_phis += 1;
                }
                continue;
            }
            if node.meta_decoded().operand_enc() == OperandEnc::Inline3
                && (node.flags & NodeFlags::IS_PURE) != 0
                && (node.flags & GVN_FORBIDDEN_MASK) == 0
            {
                let ra = resolve_alias(&aliases, node.a);
                let rb = resolve_alias(&aliases, node.b);
                let rc = resolve_alias(&aliases, node.c);
                let ops = ResolvedOps {
                    ra,
                    rb,
                    rc,
                    va: sccp_lookup(&values, ra),
                    vb: sccp_lookup(&values, rb),
                    vc: sccp_lookup(&values, rc),
                };
                let ty = arena.types.get(idx).copied().unwrap_or(TypeId::UNIT);
                match simplify_algebraic(op, &node, ty, ops) {
                    Some(AlgSimplify::Alias(target))
                        if target != NodeId::NONE.raw() && (target as usize) < n && target != idx as u32 =>
                    {
                        aliases[idx] = target;
                        any_alias = true;
                        arena.nodes[idx] = make_nop(&node);
                        stats.folded_constants += 1;
                    }
                    Some(AlgSimplify::ConstInt(v)) => {
                        values[idx] = SccpVal::ConstInt(v);
                        arena.nodes[idx] = make_const_int(&node, v);
                        stats.folded_constants += 1;
                    }
                    Some(AlgSimplify::ConstBool(b)) => {
                        values[idx] = SccpVal::ConstBool(b);
                        arena.nodes[idx] = make_const_bool(&node, b);
                        stats.folded_constants += 1;
                    }
                    _ => {}
                }
            }
        }
    }

    if any_alias {
        compress_aliases(&mut aliases);
        let _ = rewrite_all_operands(arena, &aliases);
    }

    for (b_idx, taken, untaken) in branch_rewrites {
        if taken.is_some() && taken.index() < num_blocks {
            let (s, l) = arena.push_ext_operands(&[taken.raw()]);
            (arena.block_spans[b_idx].succ_start, arena.block_spans[b_idx].succ_len) = (s, l);
        }
        if untaken != taken && untaken.is_some() && untaken.index() < num_blocks {
            let dead_pred = b_idx as u32;
            let u = arena.block_spans[untaken.index()];
            let old_preds: Vec<u32> = arena
                .ext_slice(u.pred_start, u.pred_len)
                .map(<[u32]>::to_vec)
                .unwrap_or_default();
            if !old_preds.is_empty() {
                let kept: Vec<u32> = old_preds.iter().copied().filter(|&p| p != dead_pred).collect();
                let (s, l) = if kept.is_empty() { (0, 0) } else { arena.push_ext_operands(&kept) };
                (arena.block_spans[untaken.index()].pred_start, arena.block_spans[untaken.index()].pred_len) = (s, l);
            }
            for phi_idx in block_range(arena.block_spans[untaken.index()], n) {
                let phi = arena.nodes[phi_idx];
                if phi.opcode() != Some(OpCode::Phi) {
                    continue;
                }
                if phi.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                    if let Some(slice) = arena.ext_slice(phi.a, phi.b) {
                        let mut kept_pairs = Vec::with_capacity(slice.len());
                        for &[pred_raw, val_raw] in slice.as_chunks::<2>().0 {
                            if pred_raw != dead_pred {
                                kept_pairs.push(pred_raw);
                                kept_pairs.push(val_raw);
                            }
                        }
                        let (new_a, new_b) = if kept_pairs.is_empty() {
                            (0, 0)
                        } else {
                            arena.push_ext_operands(&kept_pairs)
                        };
                        arena.nodes[phi_idx].a = new_a;
                        arena.nodes[phi_idx].b = new_b;
                    }
                } else if !old_preds.is_empty() {
                    let inline_vals = [phi.a, phi.b, phi.c];
                    let mut compacted = [NodeId::NONE.raw(); 3];
                    let mut out_i = 0usize;
                    for (&pred_raw, &val_raw) in old_preds.iter().zip(inline_vals.iter()) {
                        if pred_raw != dead_pred && out_i < 3 {
                            compacted[out_i] = val_raw;
                            out_i += 1;
                        }
                    }
                    arena.nodes[phi_idx].a = compacted[0];
                    arena.nodes[phi_idx].b = compacted[1];
                    arena.nodes[phi_idx].c = compacted[2];
                }
            }
        }
    }

    if stats.total_changes() > 0 {
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }
    stats
}

fn sccp_lookup(values: &[SccpVal], raw: u32) -> SccpVal {
    if raw == NodeId::NONE.raw() { SccpVal::Overdefined } else { values.get(raw as usize).copied().unwrap_or(SccpVal::Overdefined) }
}

enum AlgSimplify {
    Alias(u32),
    ConstInt(i64),
    ConstBool(bool),
}

struct ResolvedOps {
    ra: u32,
    rb: u32,
    rc: u32,
    va: SccpVal,
    vb: SccpVal,
    vc: SccpVal,
}

fn simplify_algebraic(
    op: OpCode,
    node: &UpqNode,
    ty: TypeId,
    ops: ResolvedOps,
) -> Option<AlgSimplify> {
    use OpCode as O;
    let same_ab = ops.ra == ops.rb && ops.ra != NodeId::NONE.raw();
    match op {
        O::INeg => match ops.va {
            SccpVal::ConstInt(v) => v.checked_neg().map(AlgSimplify::ConstInt),
            _ => None,
        },
        O::BitNot => match ops.va {
            SccpVal::ConstInt(v) => Some(AlgSimplify::ConstInt(!v)),
            SccpVal::ConstBool(b) => Some(AlgSimplify::ConstBool(!b)),
            _ => None,
        },
        O::IAdd => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => l.checked_add(r).map(AlgSimplify::ConstInt),
            (_, SccpVal::ConstInt(0)) => Some(AlgSimplify::Alias(ops.ra)),
            (SccpVal::ConstInt(0), _) => Some(AlgSimplify::Alias(ops.rb)),
            _ => None,
        },
        O::ISub => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => l.checked_sub(r).map(AlgSimplify::ConstInt),
            _ if same_ab => Some(AlgSimplify::ConstInt(0)),
            (_, SccpVal::ConstInt(0)) => Some(AlgSimplify::Alias(ops.ra)),
            _ => None,
        },
        O::IMul => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => l.checked_mul(r).map(AlgSimplify::ConstInt),
            (SccpVal::ConstInt(0), _) | (_, SccpVal::ConstInt(0)) => Some(AlgSimplify::ConstInt(0)),
            (_, SccpVal::ConstInt(1)) => Some(AlgSimplify::Alias(ops.ra)),
            (SccpVal::ConstInt(1), _) => Some(AlgSimplify::Alias(ops.rb)),
            _ => None,
        },
        O::BitAnd => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => Some(AlgSimplify::ConstInt(l & r)),
            (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => Some(AlgSimplify::ConstBool(l & r)),
            (SccpVal::ConstInt(0), _) | (_, SccpVal::ConstInt(0)) => Some(AlgSimplify::ConstInt(0)),
            (SccpVal::ConstBool(false), _) | (_, SccpVal::ConstBool(false)) => {
                Some(AlgSimplify::ConstBool(false))
            }
            (_, SccpVal::ConstInt(-1)) | (_, SccpVal::ConstBool(true)) => {
                Some(AlgSimplify::Alias(ops.ra))
            }
            (SccpVal::ConstInt(-1), _) | (SccpVal::ConstBool(true), _) => {
                Some(AlgSimplify::Alias(ops.rb))
            }
            _ if same_ab => Some(AlgSimplify::Alias(ops.ra)),
            _ => None,
        },
        O::BitOr => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => Some(AlgSimplify::ConstInt(l | r)),
            (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => Some(AlgSimplify::ConstBool(l | r)),
            (SccpVal::ConstInt(-1), _) | (_, SccpVal::ConstInt(-1)) => Some(AlgSimplify::ConstInt(-1)),
            (SccpVal::ConstBool(true), _) | (_, SccpVal::ConstBool(true)) => {
                Some(AlgSimplify::ConstBool(true))
            }
            (_, SccpVal::ConstInt(0)) | (_, SccpVal::ConstBool(false)) => {
                Some(AlgSimplify::Alias(ops.ra))
            }
            (SccpVal::ConstInt(0), _) | (SccpVal::ConstBool(false), _) => {
                Some(AlgSimplify::Alias(ops.rb))
            }
            _ if same_ab => Some(AlgSimplify::Alias(ops.ra)),
            _ => None,
        },
        O::BitXor => match (ops.va, ops.vb) {
            (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => Some(AlgSimplify::ConstInt(l ^ r)),
            (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => Some(AlgSimplify::ConstBool(l ^ r)),
            _ if same_ab => Some(if ty == TY_BOOL {
                AlgSimplify::ConstBool(false)
            } else {
                AlgSimplify::ConstInt(0)
            }),
            (_, SccpVal::ConstInt(0)) | (_, SccpVal::ConstBool(false)) => {
                Some(AlgSimplify::Alias(ops.ra))
            }
            (SccpVal::ConstInt(0), _) | (SccpVal::ConstBool(false), _) => {
                Some(AlgSimplify::Alias(ops.rb))
            }
            _ => None,
        },
        O::Shl | O::ShrU | O::ShrS => match ops.vb {
            SccpVal::ConstInt(0) => Some(AlgSimplify::Alias(ops.ra)),
            _ => None,
        },
        O::ICmp => {
            let pred = CmpPred::from_u32(node.c)?;
            match (ops.va, ops.vb) {
                (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => {
                    Some(AlgSimplify::ConstBool(eval_icmp(pred, l, r)))
                }
                (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => {
                    Some(AlgSimplify::ConstBool(eval_icmp(pred, i64::from(l), i64::from(r))))
                }
                _ if same_ab => Some(AlgSimplify::ConstBool(eval_icmp(pred, 0, 0))),
                _ => None,
            }
        }
        O::Select | O::CtSelect => {
            if op == O::CtSelect && (node.flags & NodeFlags::IS_CT_SECRET) != 0 {
                return None;
            }
            match ops.va {
                SccpVal::ConstBool(true) => match ops.vb {
                    SccpVal::ConstInt(v) => Some(AlgSimplify::ConstInt(v)),
                    SccpVal::ConstBool(b) => Some(AlgSimplify::ConstBool(b)),
                    _ => Some(AlgSimplify::Alias(ops.rb)),
                },
                SccpVal::ConstBool(false) => match ops.vc {
                    SccpVal::ConstInt(v) => Some(AlgSimplify::ConstInt(v)),
                    SccpVal::ConstBool(b) => Some(AlgSimplify::ConstBool(b)),
                    _ => Some(AlgSimplify::Alias(ops.rc)),
                },
                _ if ops.rb == ops.rc && ops.rb != NodeId::NONE.raw() => {
                    Some(AlgSimplify::Alias(ops.rb))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn single_executable_phi_operand(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    exec_edges: &BTreeSet<(BlockId, BlockId)>,
    blk: BlockId,
    self_idx: u32,
    aliases: &[u32],
) -> Option<u32> {
    let node = arena.nodes.get(self_idx as usize)?;
    let mut unique: Option<u32> = None;
    let mut consider = |raw: u32| -> bool {
        if raw == NodeId::NONE.raw() {
            return true;
        }
        let resolved = resolve_alias(aliases, raw);
        if resolved == self_idx {
            return true;
        }
        match unique {
            None => {
                unique = Some(resolved);
                true
            }
            Some(prev) => prev == resolved,
        }
    };
    if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
        let slice = arena.ext_slice(node.a, node.b)?;
        for pair in slice.as_chunks::<2>().0 {
            if exec_edges.contains(&(BlockId(pair[0]), blk)) && !consider(pair[1]) {
                return None;
            }
        }
    } else {
        for (&pred, &raw) in cfg.preds(blk).iter().zip([node.a, node.b, node.c].iter()) {
            if exec_edges.contains(&(pred, blk)) && !consider(raw) {
                return None;
            }
        }
    }
    unique
}

fn eval_sccp_expr(op: OpCode, node: &UpqNode, ty: TypeId, values: &[SccpVal]) -> SccpVal {
    use OpCode as O;
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return SccpVal::Overdefined;
    }
    let val = |raw: u32| sccp_lookup(values, raw);
    match op {
        O::INeg => match val(node.a) {
            SccpVal::Top => SccpVal::Top,
            SccpVal::ConstInt(v) => v.checked_neg().map_or(SccpVal::Overdefined, SccpVal::ConstInt),
            SccpVal::ConstBool(_) | SccpVal::Overdefined => SccpVal::Overdefined,
        },
        O::BitNot => match val(node.a) {
            SccpVal::Top => SccpVal::Top,
            SccpVal::ConstInt(v) => SccpVal::ConstInt(!v),
            SccpVal::ConstBool(b) => SccpVal::ConstBool(!b),
            SccpVal::Overdefined => SccpVal::Overdefined,
        },
        O::Select | O::CtSelect => match val(node.a) {
            SccpVal::Top => SccpVal::Top,
            SccpVal::ConstBool(true) => val(node.b),
            SccpVal::ConstBool(false) => val(node.c),
            SccpVal::Overdefined | SccpVal::ConstInt(_) => val(node.b).meet(val(node.c)),
        },
        O::IAdd | O::ISub | O::IMul | O::IDivS | O::IDivU | O::IRemS | O::IRemU | O::BitAnd
        | O::BitOr | O::BitXor | O::Shl | O::ShrU | O::ShrS | O::ICmp => {
            let (va, vb) = (val(node.a), val(node.b));
            let same_ab = node.a == node.b && node.a != NodeId::NONE.raw();
            match op {
                O::IMul if matches!(va, SccpVal::ConstInt(0)) || matches!(vb, SccpVal::ConstInt(0)) => {
                    return SccpVal::ConstInt(0);
                }
                O::BitAnd if matches!(va, SccpVal::ConstInt(0)) || matches!(vb, SccpVal::ConstInt(0)) => {
                    return SccpVal::ConstInt(0);
                }
                O::BitAnd
                    if matches!(va, SccpVal::ConstBool(false))
                        || matches!(vb, SccpVal::ConstBool(false)) =>
                {
                    return SccpVal::ConstBool(false);
                }
                O::BitOr if matches!(va, SccpVal::ConstInt(-1)) || matches!(vb, SccpVal::ConstInt(-1)) => {
                    return SccpVal::ConstInt(-1);
                }
                O::BitOr
                    if matches!(va, SccpVal::ConstBool(true))
                        || matches!(vb, SccpVal::ConstBool(true)) =>
                {
                    return SccpVal::ConstBool(true);
                }
                O::ISub if same_ab => return SccpVal::ConstInt(0),
                O::BitXor if same_ab => {
                    return if ty == TY_BOOL {
                        SccpVal::ConstBool(false)
                    } else {
                        SccpVal::ConstInt(0)
                    };
                }
                O::ICmp if same_ab => {
                    return CmpPred::from_u32(node.c)
                        .map_or(SccpVal::Overdefined, |p| SccpVal::ConstBool(eval_icmp(p, 0, 0)));
                }
                _ => {}
            }
            match (va, vb) {
                (SccpVal::Top, _) | (_, SccpVal::Top) => SccpVal::Top,
                (SccpVal::Overdefined, _) | (_, SccpVal::Overdefined) => SccpVal::Overdefined,
                (SccpVal::ConstInt(l), SccpVal::ConstInt(r)) => {
                    if op == O::ICmp {
                        return CmpPred::from_u32(node.c)
                            .map_or(SccpVal::Overdefined, |p| SccpVal::ConstBool(eval_icmp(p, l, r)));
                    }
                    let sh = (0..64).contains(&r).then_some(r as u32);
                    let res = match op {
                        O::IAdd => l.checked_add(r),
                        O::ISub => l.checked_sub(r),
                        O::IMul => l.checked_mul(r),
                        O::IDivS => l.checked_div(r),
                        O::IDivU => (l as u64).checked_div(r as u64).map(|v| v as i64),
                        O::IRemS => l.checked_rem(r),
                        O::IRemU => (l as u64).checked_rem(r as u64).map(|v| v as i64),
                        O::BitAnd => Some(l & r),
                        O::BitOr => Some(l | r),
                        O::BitXor => Some(l ^ r),
                        O::Shl => sh.map(|s| l.wrapping_shl(s)),
                        O::ShrU => sh.map(|s| ((l as u64).wrapping_shr(s)) as i64),
                        O::ShrS => sh.map(|s| l.wrapping_shr(s)),
                        _ => None,
                    };
                    res.map_or(SccpVal::Overdefined, SccpVal::ConstInt)
                }
                (SccpVal::ConstBool(l), SccpVal::ConstBool(r)) => match op {
                    O::BitAnd => SccpVal::ConstBool(l & r),
                    O::BitOr => SccpVal::ConstBool(l | r),
                    O::BitXor => SccpVal::ConstBool(l ^ r),
                    O::ICmp => CmpPred::from_u32(node.c).map_or(SccpVal::Overdefined, |p| {
                        SccpVal::ConstBool(eval_icmp(p, i64::from(l), i64::from(r)))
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
        || matches!(op, OpCode::Nop | OpCode::Param | OpCode::ConstInt | OpCode::ConstBool)
    {
        return false;
    }
    op == OpCode::Phi
        || ((node.flags & PINNED_MASK) == 0
            && (matches!(op, OpCode::IDivS | OpCode::IDivU | OpCode::IRemS | OpCode::IRemU)
                || (op.is_pure() && (node.flags & NodeFlags::IS_PURE) != 0)))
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
    let mut table: BTreeMap<GvnKey, NodeId> = BTreeMap::new();
    let mut stack = vec![enter_gvn_block(entry, arena, &mut aliases, &mut table, &mut stats)];

    while let Some(frame) = stack.last_mut() {
        let children = dom.dom_children(frame.block);
        if frame.next_child < children.len() {
            let child = children[frame.next_child];
            frame.next_child += 1;
            stack.push(enter_gvn_block(child, arena, &mut aliases, &mut table, &mut stats));
        } else if let Some(done) = stack.pop() {
            for key in done.inserted_keys { table.remove(&key); }
        }
    }

    if stats.eliminated_expressions > 0 {
        compress_aliases(&mut aliases);
        stats.rewritten_uses = rewrite_all_operands(arena, &aliases);
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }
    stats
}

fn arena_const_val(arena: &UpqFunctionArena, raw: u32) -> SccpVal {
    if raw == NodeId::NONE.raw() {
        return SccpVal::Overdefined;
    }
    let Some(node) = arena.nodes.get(raw as usize) else {
        return SccpVal::Overdefined;
    };
    if let Some(v) = const_int_value(node) {
        SccpVal::ConstInt(v)
    } else if let Some(b) = const_bool_value(node) {
        SccpVal::ConstBool(b)
    } else {
        SccpVal::Overdefined
    }
}

fn enter_gvn_block(
    blk: BlockId,
    arena: &mut UpqFunctionArena,
    aliases: &mut [u32],
    table: &mut BTreeMap<GvnKey, NodeId>,
    stats: &mut GvnStats,
) -> GvnFrame {
    stats.blocks_visited += 1;
    let mut inserted_keys = Vec::new();
    let n = arena.nodes.len();
    if let Some(&span) = arena.block_spans.get(blk.index()) {
        for idx in block_range(span, n) {
            let node = arena.nodes[idx];
            let ty = arena.types.get(idx).copied().unwrap_or(TypeId::UNIT);
            if node.meta_decoded().operand_enc() == OperandEnc::Inline3
                && (node.flags & NodeFlags::IS_PURE) != 0
                && (node.flags & GVN_FORBIDDEN_MASK) == 0
                && let Some(op) = node.opcode()
                && op.is_pure()
                && !op.is_terminator()
            {
                let ra = resolve_alias(aliases, node.a);
                let rb = resolve_alias(aliases, node.b);
                let rc = resolve_alias(aliases, node.c);
                let ops = ResolvedOps {
                    ra,
                    rb,
                    rc,
                    va: arena_const_val(arena, ra),
                    vb: arena_const_val(arena, rb),
                    vc: arena_const_val(arena, rc),
                };
                match simplify_algebraic(op, &node, ty, ops) {
                    Some(AlgSimplify::Alias(target))
                        if target != NodeId::NONE.raw() && (target as usize) < n && target != idx as u32 =>
                    {
                        aliases[idx] = target;
                        arena.nodes[idx] = make_nop(&node);
                        stats.eliminated_expressions += 1;
                        continue;
                    }
                    Some(AlgSimplify::ConstInt(v)) => {
                        let cnode = make_const_int(&node, v);
                        arena.nodes[idx] = cnode;
                        stats.eliminated_expressions += 1;
                        if let Some(key) = GvnKey::from_node(&cnode, ty, aliases)
                            && let std::collections::btree_map::Entry::Vacant(slot) = table.entry(key)
                        {
                            slot.insert(NodeId(idx as u32));
                            inserted_keys.push(key);
                        }
                        continue;
                    }
                    Some(AlgSimplify::ConstBool(b)) => {
                        let cnode = make_const_bool(&node, b);
                        arena.nodes[idx] = cnode;
                        stats.eliminated_expressions += 1;
                        if let Some(key) = GvnKey::from_node(&cnode, ty, aliases)
                            && let std::collections::btree_map::Entry::Vacant(slot) = table.entry(key)
                        {
                            slot.insert(NodeId(idx as u32));
                            inserted_keys.push(key);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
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
    GvnFrame { block: blk, next_child: 0, inserted_keys }
}

// ============================================================================
// Pass 3: Closed-Interval Abstract Interpretation & LICM Analysis
// ============================================================================

/// Performs closed-interval abstract interpretation with bounded widening and
/// natural-loop invariant code motion (LICM) analysis on `arena`.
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
    let mut intervals = vec![Interval::bottom(); n];

    for iter in 0..MAX_INTERVAL_ITERS {
        let mut changed = false;
        for &blk in dom.rpo() {
            let Some(&span) = arena.block(blk) else { continue };
            let is_header = loop_headers.contains(&blk);
            for idx in block_range(span, n) {
                let node = arena.nodes[idx];
                let eval_iv = eval_interval_node(arena, &node, &intervals);
                let old_iv = intervals[idx];
                let next_iv = if iter >= ClosedInterval::WIDEN_THRESHOLD
                    && (is_header || node.opcode() == Some(OpCode::Phi))
                {
                    let w = old_iv.widen(eval_iv);
                    if w != old_iv { report.widening_steps += 1; }
                    w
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

    if !report.converged {
        for &blk in dom.rpo() {
            if let Some(&span) = arena.block(blk) {
                for idx in block_range(span, n) {
                    let ev = eval_interval_node(arena, &arena.nodes[idx], &intervals);
                    if intervals[idx].join(ev) != intervals[idx] { intervals[idx] = Interval::Top; }
                }
            }
        }
    }

    for (idx, &iv) in intervals.iter().enumerate() {
        if let Interval::Range { lo, hi } = iv {
            report.intervals.insert(idx as u32, (lo, hi));
        }
    }

    let (mut candidates, mut ops) = (Vec::new(), Vec::new());
    for nat_loop in &loop_forest.loops {
        if !nat_loop.back_edges.iter().any(|&l| dom.dominates(nat_loop.header, l)) {
            continue;
        }
        let loop_blocks: BTreeSet<BlockId> = nat_loop.blocks.iter().copied().collect();
        let mut inv_nodes: BTreeSet<NodeId> = BTreeSet::new();
        loop {
            let mut added = false;
            for &blk in &nat_loop.blocks {
                let Some(&span) = arena.block(blk) else { continue };
                for idx in block_range(span, n) {
                    let nid = NodeId(idx as u32);
                    if inv_nodes.contains(&nid) || !is_licm_eligible(&arena.nodes[idx]) { continue; }
                    node_operand_ids(arena, &arena.nodes[idx], &mut ops);
                    let all_inv = ops.iter().all(|&raw| {
                        let oi = raw as usize;
                        oi < n
                            && ((node_to_block[oi].is_some() && !loop_blocks.contains(&node_to_block[oi]))
                                || is_constant_op(arena.nodes[oi].opcode())
                                || inv_nodes.contains(&NodeId(raw)))
                    });
                    if all_inv {
                        inv_nodes.insert(nid);
                        added = true;
                    }
                }
            }
            if !added { break; }
        }
        for nid in inv_nodes {
            candidates.push(LicmCandidate { node: nid, block: node_to_block[nid.index()], loop_header: nat_loop.header });
        }
    }

    candidates.sort_unstable();
    report.hoist_candidates = candidates;
    report
}

fn eval_interval_node(arena: &UpqFunctionArena, node: &UpqNode, intervals: &[Interval]) -> Interval {
    let Some(op) = node.opcode() else { return Interval::Top };
    let iv = |raw: u32| {
        if raw == NodeId::NONE.raw() { Interval::Top } else { intervals.get(raw as usize).copied().unwrap_or(Interval::Top) }
    };
    let is_inline = node.meta_decoded().operand_enc() == OperandEnc::Inline3;

    match op {
        OpCode::Nop | OpCode::Jump | OpCode::Branch | OpCode::Switch | OpCode::Return
        | OpCode::TailCall | OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => Interval::Bottom,
        OpCode::ConstInt => const_int_value(node).map_or(Interval::Top, |v| Interval::singleton(i128::from(v))),
        OpCode::ConstBool => const_bool_value(node).map_or(Interval::Top, |b| Interval::singleton(i128::from(b))),
        OpCode::Phi => {
            let mut acc = Interval::Bottom;
            if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                let Some(slice) = arena.ext_slice(node.a, node.b) else { return Interval::Top };
                for pair in slice.as_chunks::<2>().0 { acc = acc.join(iv(pair[1])); }
            } else {
                for raw in [node.a, node.b, node.c] {
                    if raw != NodeId::NONE.raw() { acc = acc.join(iv(raw)); }
                }
            }
            acc
        }
        OpCode::IAdd if is_inline => iv(node.a).add(iv(node.b)),
        OpCode::ISub if is_inline => iv(node.a).sub(iv(node.b)),
        OpCode::IMul if is_inline => iv(node.a).mul(iv(node.b)),
        OpCode::INeg if is_inline => iv(node.a).neg(),
        OpCode::Select | OpCode::CtSelect if is_inline => iv(node.b).join(iv(node.c)),
        OpCode::ICmp => Interval::range(0, 1),
        _ => Interval::Top,
    }
}

fn is_constant_op(op: Option<OpCode>) -> bool {
    matches!(
        op,
        Some(OpCode::ConstInt | OpCode::ConstBool | OpCode::ConstFloat | OpCode::ConstSym | OpCode::ConstUnit | OpCode::ZeroInit)
    )
}

fn is_licm_eligible(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else { return false };
    op.is_pure()
        && !op.is_terminator()
        && !matches!(op, OpCode::Nop | OpCode::Param | OpCode::Phi)
        && !is_constant_op(Some(op))
        && (node.flags & NodeFlags::IS_PURE) != 0
        && (node.flags & PINNED_MASK) == 0
}

// ============================================================================
// Combined Public Entrypoints
// ============================================================================

/// Runs [`run_sccp`] followed by [`run_gvn`] on a single [`UpqFunctionArena`] in place.
pub fn optimize_function_sccp_gvn(arena: &mut UpqFunctionArena) -> SccpGvnStats {
    SccpGvnStats { sccp: run_sccp(arena), gvn: run_gvn(arena) }
}

/// Runs [`optimize_function_sccp_gvn`] on every function in `module`.
pub fn optimize_module_sccp_gvn(module: &mut UpqModule) -> SccpGvnStats {
    let mut total = SccpGvnStats::default();
    for func in &mut module.functions { total.merge(optimize_function_sccp_gvn(func)); }
    total
}

// ============================================================================
// Shared Internal Helpers
// ============================================================================

fn block_range(span: BlockSpan, n: usize) -> Range<usize> {
    let s = span.node_start as usize;
    s..s.saturating_add(span.node_len as usize).min(n)
}

fn build_cfg_view(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_spans.len();
    if num_blocks == 0 { return CfgView::new(0, BlockId::NONE); }
    let mut cfg = CfgView::new(num_blocks, BlockId(0));
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let from = BlockId(b_idx as u32);
        if span.succ_len > 0 && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len) {
            for &succ_raw in succs { cfg.add_edge(from, BlockId(succ_raw)); }
        } else if let Some(nodes) = arena.block_nodes(from) && let Some(term) = nodes.last() {
            match term.opcode() {
                Some(OpCode::Jump) => cfg.add_edge(from, BlockId(term.a)),
                Some(OpCode::Branch) => { cfg.add_edge(from, BlockId(term.b)); cfg.add_edge(from, BlockId(term.c)); }
                _ => {}
            }
        }
    }
    cfg
}

fn build_node_to_block(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let n = arena.nodes.len();
    let mut map = vec![BlockId::NONE; n];
    for (b_idx, &span) in arena.block_spans.iter().enumerate() {
        map[block_range(span, n)].fill(BlockId(b_idx as u32));
    }
    map
}

fn build_def_use(arena: &UpqFunctionArena) -> Vec<Vec<NodeId>> {
    let mut uses: Vec<Vec<NodeId>> = vec![Vec::new(); arena.nodes.len()];
    let mut ops = Vec::new();
    for (idx, node) in arena.nodes.iter().enumerate() {
        node_operand_ids(arena, node, &mut ops);
        for &raw in &ops {
            if let Some(list) = uses.get_mut(raw as usize) { list.push(NodeId(idx as u32)); }
        }
    }
    for list in &mut uses { list.sort_unstable(); list.dedup(); }
    uses
}

fn resolve_alias(aliases: &[u32], raw: u32) -> u32 {
    if raw == NodeId::NONE.raw() { return raw; }
    let mut cur = raw;
    for _ in 0..aliases.len() {
        match aliases.get(cur as usize) {
            Some(&next) if next != cur => cur = next,
            _ => return cur,
        }
    }
    cur
}

fn compress_aliases(aliases: &mut [u32]) {
    for i in 0..aliases.len() { aliases[i] = resolve_alias(aliases, i as u32); }
}

fn remap_raw(raw: u32, aliases: &[u32], rewritten: &mut usize) -> u32 {
    if raw == NodeId::NONE.raw() { return raw; }
    let next = aliases.get(raw as usize).copied().unwrap_or(raw);
    if next != raw { *rewritten += 1; }
    next
}

fn const_int_value(node: &UpqNode) -> Option<i64> {
    if node.opcode() != Some(OpCode::ConstInt) { return None; }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
        OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
        _ => None,
    }
}

fn const_bool_value(node: &UpqNode) -> Option<bool> {
    if node.opcode() != Some(OpCode::ConstBool) { return None; }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => Some(node.a != 0),
        OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
        _ => None,
    }
}

fn pure_const_flags(orig: &UpqNode) -> NodeFlags {
    let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    if (orig.flags & NodeFlags::IS_CT_SECRET) != 0 { f.with(NodeFlags::IS_CT_SECRET) } else { f }
}

fn inline_meta(orig: &UpqNode, grade: MultGrade) -> NodeMeta {
    NodeMeta::pack(orig.meta_decoded().zone(), UnwindTier::NoUnwind, grade, OperandEnc::Inline3)
}

fn make_const_int(orig: &UpqNode, val: i64) -> UpqNode {
    UpqNode::with_imm64(OpCode::ConstInt, orig.meta_decoded().zone(), UnwindTier::NoUnwind, MultGrade::Unrestricted, pure_const_flags(orig), val as u64, 0)
}

fn make_const_bool(orig: &UpqNode, val: bool) -> UpqNode {
    UpqNode::new(OpCode::ConstBool, inline_meta(orig, MultGrade::Unrestricted), pure_const_flags(orig), u32::from(val), 0, 0)
}

fn make_jump(orig: &UpqNode, target: BlockId) -> UpqNode {
    UpqNode::new(OpCode::Jump, inline_meta(orig, MultGrade::Zero), NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED), target.raw(), 0, 0)
}

fn make_nop(orig: &UpqNode) -> UpqNode {
    UpqNode::new(OpCode::Nop, inline_meta(orig, MultGrade::Zero), NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_DEAD_OR_ERASED), 0, 0, 0)
}

const fn flip_cmp_pred(pred: CmpPred) -> CmpPred {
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

fn rewrite_all_operands(arena: &mut UpqFunctionArena, aliases: &[u32]) -> usize {
    use OpCode as O;
    let mut rewritten = 0usize;
    let mut ext_slots: Vec<(u32, u32, bool)> = Vec::new();

    for node in &mut arena.nodes {
        let Some(op) = node.opcode() else { continue };
        let is_ext = node.meta_decoded().operand_enc() == OperandEnc::ExtSlice;
        let mask: u8 = match op {
            O::Nop | O::Param | O::Jump | O::Trap | O::Unreachable | O::ConstInt | O::ConstFloat
            | O::ConstBool | O::ConstSym | O::ConstUnit | O::ZeroInit | O::StackSlot | O::Fence
            | O::EvidenceGet | O::EvidencePop | O::EpochBarrier | O::CostTick
            | O::PotentialShift => 0,
            O::Branch | O::Switch | O::Return | O::SExt | O::ZExt | O::Trunc | O::BitCast
            | O::IntToFloat | O::FloatToInt | O::INeg | O::FNeg | O::BitNot | O::Load
            | O::FieldAddr | O::BorrowShared | O::BorrowMut | O::EndLoan | O::Alloc | O::Dup
            | O::Drop | O::DropReuse | O::CowCheck | O::TupleProj | O::StructProj | O::EnumTag
            | O::EnumPayload | O::SliceLen | O::EffResume | O::EffAbort | O::ClosureEnv
            | O::Assert | O::Assume | O::ProofWitness | O::GhostEval | O::CtDeclassify
            | O::ZoneBridge | O::VecSplat | O::VecLoad | O::VecReduce => 0b001,
            O::IAdd | O::ISub | O::IMul | O::IDivS | O::IDivU | O::IRemS | O::IRemU | O::FAdd
            | O::FSub | O::FMul | O::FDiv | O::FRem | O::BitAnd | O::BitOr | O::BitXor | O::Shl
            | O::ShrU | O::ShrS | O::ICmp | O::FCmp | O::Store | O::IndexAddr | O::SliceNew
            | O::SliceGet | O::EvidencePush | O::VecStore | O::VecBinOp | O::VecShuffle => 0b011,
            O::Select | O::CtSelect | O::MemCopy | O::ReuseConstruct | O::SliceSet => 0b111,
            O::Call | O::TailCall | O::EffPerform | O::EffHandle => {
                if is_ext { if node.c > 0 { ext_slots.push((node.b, node.c, false)); } 0 } else { 0b110 }
            }
            O::CallIndirect => {
                if is_ext { if node.c > 0 { ext_slots.push((node.b, node.c, false)); } 0b001 } else { 0b111 }
            }
            O::Phi => {
                if is_ext { if node.b > 0 { ext_slots.push((node.a, node.b, true)); } 0 } else { 0b111 }
            }
            O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew => {
                if is_ext { if node.b > 0 { ext_slots.push((node.a, node.b, false)); } 0 } else { 0b111 }
            }
            O::EnumNew => {
                if is_ext { if node.b > 0 { ext_slots.push((node.a, node.b, false)); } 0 } else { 0b010 }
            }
        };
        if (mask & 0b001) != 0 { node.a = remap_raw(node.a, aliases, &mut rewritten); }
        if (mask & 0b010) != 0 { node.b = remap_raw(node.b, aliases, &mut rewritten); }
        if (mask & 0b100) != 0 { node.c = remap_raw(node.c, aliases, &mut rewritten); }
    }

    for (off, len, is_phi) in ext_slots {
        let start = off as usize;
        if let Some(end) = start.checked_add(len as usize)
            && let Some(slice) = arena.ext_operands.get_mut(start..end)
        {
            if is_phi {
                for pair in slice.as_chunks_mut::<2>().0 { pair[1] = remap_raw(pair[1], aliases, &mut rewritten); }
            } else {
                for slot in slice { *slot = remap_raw(*slot, aliases, &mut rewritten); }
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
    use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::ZoneTag;

    struct IrB(CfgBuilder);

    impl IrB {
        fn new() -> Self { Self(CfgBuilder::new()) }
        fn blk(&mut self) -> BlockId { self.0.new_block() }
        fn switch(&mut self, b: BlockId) { self.0.switch_to_block(b); }
        fn edges(&mut self, es: &[(BlockId, BlockId)]) { for &(u, v) in es { self.0.add_edge(u, v); } }
        fn finish(self, id: u32, arity: u16) -> UpqFunctionArena { self.0.finish(u64::from(id), u64::from(arity)) }
        fn emit_pure(&mut self, op: OpCode, enc: OperandEnc, a: u32, b: u32, c: u32, ty: TypeId) -> NodeId {
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc);
            self.0.emit(UpqNode::new(op, meta, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, c), ty, DebugSpan::DUMMY)
        }
        fn emit_term(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3);
            let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
            self.0.emit(UpqNode::new(op, meta, flags, a, b, c), TY_UNIT, DebugSpan::DUMMY)
        }
        fn ci(&mut self, v: i64) -> NodeId {
            let n = UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE), v as u64, 0,
            );
            self.0.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn cb(&mut self, v: bool) -> NodeId {
            self.emit_pure(OpCode::ConstBool, OperandEnc::Inline3, u32::from(v), 0, 0, TY_BOOL)
        }
        fn sel(&mut self, c: NodeId, t: NodeId, f: NodeId, ty: TypeId) -> NodeId {
            self.emit_pure(OpCode::Select, OperandEnc::Inline3, c.raw(), t.raw(), f.raw(), ty)
        }
        fn param(&mut self, idx: u32) -> NodeId { self.emit_pure(OpCode::Param, OperandEnc::Inline3, idx, 0, 0, TY_I64) }
        fn bin(&mut self, op: OpCode, l: NodeId, r: NodeId) -> NodeId { self.emit_pure(op, OperandEnc::Inline3, l.raw(), r.raw(), 0, TY_I64) }
        fn un(&mut self, op: OpCode, s: NodeId) -> NodeId { self.emit_pure(op, OperandEnc::Inline3, s.raw(), 0, 0, TY_I64) }
        fn icmp(&mut self, p: CmpPred, l: NodeId, r: NodeId) -> NodeId { self.emit_pure(OpCode::ICmp, OperandEnc::Inline3, l.raw(), r.raw(), p.as_u32(), TY_BOOL) }
        fn br(&mut self, c: NodeId, t: BlockId, f: BlockId) -> NodeId { self.emit_term(OpCode::Branch, c.raw(), t.raw(), f.raw()) }
        fn jmp(&mut self, t: BlockId) -> NodeId { self.emit_term(OpCode::Jump, t.raw(), 0, 0) }
        fn ret(&mut self, v: NodeId) -> NodeId { self.emit_term(OpCode::Return, v.raw(), 0, 0) }
        fn phi(&mut self, pairs: &[(BlockId, NodeId)]) -> NodeId {
            let raw: Vec<u32> = pairs.iter().flat_map(|&(b, n)| [b.raw(), n.raw()]).collect();
            let (off, len) = self.0.push_ext_operands(&raw);
            self.emit_pure(OpCode::Phi, OperandEnc::ExtSlice, off, len, 0, TY_I64)
        }
    }

    #[test]
    fn sccp_eliminates_dead_branch_and_folds_phi_across_executable_edge() {
        let mut b = IrB::new();
        let (b0, b1, b2, b3) = (b.blk(), b.blk(), b.blk(), b.blk());
        b.switch(b0);
        let (c5_a, c5_b) = (b.ci(5), b.ci(5));
        let cond = b.icmp(CmpPred::Eq, c5_a, c5_b);
        let br = b.br(cond, b1, b2);
        b.switch(b1);
        let c10 = b.ci(10);
        let v1 = b.bin(OpCode::IAdd, c5_a, c10);
        b.jmp(b3);
        b.switch(b2);
        let v2 = b.ci(999);
        b.jmp(b3);
        b.switch(b3);
        let phi = b.phi(&[(b1, v1), (b2, v2)]);
        let c2 = b.ci(2);
        let mul = b.bin(OpCode::IMul, phi, c2);
        b.ret(mul);
        b.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

        let mut arena = b.finish(1, 1);
        assert!(arena.validate());
        let stats = run_sccp(&mut arena);
        assert!(arena.validate());
        assert_eq!((stats.branches_simplified, stats.unreachable_blocks, stats.folded_phis), (1, 1, 1));
        assert!(stats.folded_constants >= 3);
        let br_node = arena.node(br).expect("branch node");
        assert_eq!((br_node.opcode(), br_node.a), (Some(OpCode::Jump), b1.raw()));
        assert_eq!(const_int_value(arena.node(phi).expect("phi node")), Some(15));
        assert_eq!(const_int_value(arena.node(mul).expect("mul node")), Some(30));
    }

    #[test]
    fn sccp_fail_closed_on_overflow_div_zero_and_bad_shift() {
        let mut b = IrB::new();
        let b0 = b.blk();
        b.switch(b0);
        let (max, min, one, zero, s64) = (b.ci(i64::MAX), b.ci(i64::MIN), b.ci(1), b.ci(0), b.ci(64));
        let ovf_add = b.bin(OpCode::IAdd, max, one);
        let ovf_neg = b.un(OpCode::INeg, min);
        let div_zero = b.bin(OpCode::IDivS, max, zero);
        let bad_shl = b.bin(OpCode::Shl, one, s64);
        let safe_add = b.bin(OpCode::IAdd, one, one);
        b.ret(safe_add);

        let mut arena = b.finish(2, 1);
        let stats = run_sccp(&mut arena);
        assert!(arena.validate());
        assert_eq!(stats.folded_constants, 1);
        assert_eq!(arena.node(ovf_add).and_then(|n| n.opcode()), Some(OpCode::IAdd));
        assert_eq!(arena.node(ovf_neg).and_then(|n| n.opcode()), Some(OpCode::INeg));
        assert_eq!(arena.node(div_zero).and_then(|n| n.opcode()), Some(OpCode::IDivS));
        assert_eq!(arena.node(bad_shl).and_then(|n| n.opcode()), Some(OpCode::Shl));
        assert_eq!(arena.node(safe_add).and_then(const_int_value), Some(2));
    }

    #[test]
    fn gvn_deduplicates_commutative_dominated_exprs_and_respects_dom_scope() {
        let mut b = IrB::new();
        let (b0, b1, b2) = (b.blk(), b.blk(), b.blk());
        b.switch(b0);
        let (x, y) = (b.param(0), b.param(1));
        let cond = b.icmp(CmpPred::LtS, x, y);
        let e1 = b.bin(OpCode::IAdd, x, y);
        b.br(cond, b1, b2);
        b.switch(b1);
        let e2 = b.bin(OpCode::IAdd, y, x);
        let e3 = b.bin(OpCode::IMul, x, y);
        let sum1 = b.bin(OpCode::IAdd, e2, e3);
        b.ret(sum1);
        b.switch(b2);
        let e4 = b.bin(OpCode::IMul, y, x);
        b.ret(e4);
        b.edges(&[(b0, b1), (b0, b2)]);

        let mut arena = b.finish(3, 1);
        let stats = run_gvn(&mut arena);
        assert!(arena.validate());
        assert_eq!((stats.blocks_visited, stats.eliminated_expressions, stats.rewritten_uses), (3, 1, 1));
        assert_eq!(arena.node(e2).and_then(|n| n.opcode()), Some(OpCode::Nop));
        assert_eq!(arena.node(sum1).map(|n| n.a), Some(e1.raw()));
        assert_eq!(arena.node(e4).and_then(|n| n.opcode()), Some(OpCode::IMul));
    }

    #[test]
    fn interval_widening_converges_and_licm_identifies_loop_invariant_nodes() {
        let mut b = IrB::new();
        let (entry, header, exit) = (b.blk(), b.blk(), b.blk());
        b.switch(entry);
        let (k, init, c7, c1, limit) = (b.param(0), b.ci(0), b.ci(7), b.ci(1), b.ci(10));
        b.jmp(header);
        b.switch(header);
        let expected_next = NodeId(8);
        let phi = b.phi(&[(entry, init), (header, expected_next)]);
        let inv = b.bin(OpCode::IAdd, k, c7);
        let next = b.bin(OpCode::IAdd, phi, c1);
        assert_eq!(next, expected_next);
        let cmp = b.icmp(CmpPred::LtS, next, limit);
        b.br(cmp, header, exit);
        b.switch(exit);
        let res = b.bin(OpCode::IAdd, phi, inv);
        b.ret(res);
        b.edges(&[(entry, header), (header, header), (header, exit)]);

        let arena = b.finish(4, 1);
        assert!(arena.validate());
        let report = analyze_intervals_and_licm(&arena);
        assert!(report.converged && report.widening_steps > 0);
        assert_eq!(report.loop_count, 1);
        assert_eq!(report.intervals.get(&init.raw()), Some(&(0, 0)));
        assert_eq!(report.intervals.get(&c7.raw()), Some(&(7, 7)));
        assert!(report.hoist_candidates.contains(&LicmCandidate { node: inv, block: header, loop_header: header }));
        assert!(!report.hoist_candidates.iter().any(|c| c.node == next));
    }

    #[test]
    fn interval_arithmetic_handles_bounds_and_fail_closed_i128_overflow() {
        let (a, b) = (Interval::range(-3, 5), Interval::range(2, 4));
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
        assert_eq!(w1.widen(Interval::range(0, i128::from(i64::MAX) + 1)), Interval::Top);
    }

    #[test]
    fn optimize_module_sccp_gvn_combines_both_passes() {
        let mut b = IrB::new();
        let b0 = b.blk();
        b.switch(b0);
        let (x, c3, c4) = (b.param(0), b.ci(3), b.ci(4));
        let k = b.bin(OpCode::IAdd, c3, c4);
        let a1 = b.bin(OpCode::IAdd, x, k);
        let a2 = b.bin(OpCode::IAdd, k, x);
        let sum = b.bin(OpCode::IAdd, a1, a2);
        b.ret(sum);

        let mut module = UpqModule::new("sccp_gvn_demo");
        module.intern_default_types();
        module.functions.push(b.finish(10, 1));
        let stats = optimize_module_sccp_gvn(&mut module);
        assert_eq!((stats.sccp.folded_constants, stats.gvn.eliminated_expressions), (1, 1));
        assert!(module.functions[0].validate());
    }

    #[test]
    fn gvn_canonicalizes_all_commutative_ops_and_icmp_predicates() {
        let mut b = IrB::new();
        let b0 = b.blk();
        b.switch(b0);
        let (x, y) = (b.param(0), b.param(1));
        let a1 = b.bin(OpCode::IAdd, x, y);
        let a2 = b.bin(OpCode::IAdd, y, x);
        let m1 = b.bin(OpCode::IMul, x, y);
        let m2 = b.bin(OpCode::IMul, y, x);
        let and1 = b.bin(OpCode::BitAnd, x, y);
        let and2 = b.bin(OpCode::BitAnd, y, x);
        let or1 = b.bin(OpCode::BitOr, x, y);
        let or2 = b.bin(OpCode::BitOr, y, x);
        let xor1 = b.bin(OpCode::BitXor, x, y);
        let xor2 = b.bin(OpCode::BitXor, y, x);
        let eq1 = b.icmp(CmpPred::Eq, x, y);
        let eq2 = b.icmp(CmpPred::Eq, y, x);
        let ne1 = b.icmp(CmpPred::Ne, x, y);
        let ne2 = b.icmp(CmpPred::Ne, y, x);
        let lt1 = b.icmp(CmpPred::LtS, x, y);
        let gt2 = b.icmp(CmpPred::GtS, y, x);
        let u1 = b.bin(OpCode::IAdd, a2, m2);
        let u2 = b.bin(OpCode::BitOr, and2, or2);
        let u3 = b.bin(OpCode::IAdd, u1, xor2);
        let s1 = b.sel(eq2, u2, u3, TY_I64);
        let s2 = b.sel(ne2, s1, u3, TY_I64);
        let s3 = b.sel(gt2, s2, u1, TY_I64);
        b.ret(s3);

        let mut arena = b.finish(11, 2);
        let id_aliases: Vec<u32> = (0..arena.nodes.len() as u32).collect();
        let ka1 = GvnKey::from_node(arena.node(a1).expect("a1"), TY_I64, &id_aliases).expect("ka1");
        let ka2 = GvnKey::from_node(arena.node(a2).expect("a2"), TY_I64, &id_aliases).expect("ka2");
        assert_eq!(ka1, ka2);
        assert!(ka1.a <= ka1.b);
        assert_eq!(
            GvnKey::from_node(arena.node(eq1).expect("eq1"), TY_BOOL, &id_aliases),
            GvnKey::from_node(arena.node(eq2).expect("eq2"), TY_BOOL, &id_aliases),
        );

        let stats = run_gvn(&mut arena);
        assert!(arena.validate());
        assert_eq!((stats.eliminated_expressions, stats.rewritten_uses), (8, 8));
        for dup in [a2, m2, and2, or2, xor2, eq2, ne2, gt2] {
            assert_eq!(arena.node(dup).and_then(|n| n.opcode()), Some(OpCode::Nop));
        }
        assert_eq!(arena.node(u1).map(|n| (n.a, n.b)), Some((a1.raw(), m1.raw())));
        assert_eq!(arena.node(u2).map(|n| (n.a, n.b)), Some((and1.raw(), or1.raw())));
        assert_eq!(arena.node(u3).map(|n| n.b), Some(xor1.raw()));
        assert_eq!(arena.node(s1).map(|n| n.a), Some(eq1.raw()));
        assert_eq!(arena.node(s2).map(|n| n.a), Some(ne1.raw()));
        assert_eq!(arena.node(s3).map(|n| n.a), Some(lt1.raw()));
    }

    #[test]
    fn sccp_and_gvn_fold_algebraic_identities_and_select() {
        let build = || {
            let mut b = IrB::new();
            let b0 = b.blk();
            b.switch(b0);
            let (x, y) = (b.param(0), b.param(1));
            let (c0, c1, ct, cf) = (b.ci(0), b.ci(1), b.cb(true), b.cb(false));
            let add0 = b.bin(OpCode::IAdd, x, c0);
            let sub0 = b.bin(OpCode::ISub, x, c0);
            let mul1 = b.bin(OpCode::IMul, x, c1);
            let mul0 = b.bin(OpCode::IMul, x, c0);
            let sub_self = b.bin(OpCode::ISub, x, x);
            let and0 = b.bin(OpCode::BitAnd, x, c0);
            let or0 = b.bin(OpCode::BitOr, x, c0);
            let xor_self = b.bin(OpCode::BitXor, x, x);
            let sel_t = b.sel(ct, x, y, TY_I64);
            let sel_f = b.sel(cf, x, y, TY_I64);
            let use_id = b.bin(OpCode::IAdd, add0, or0);
            let use_sel = b.bin(OpCode::ISub, sel_t, sel_f);
            b.ret(use_sel);
            (
                b.finish(12, 2),
                [x, y, add0, sub0, mul1, mul0, sub_self, and0, or0, xor_self, sel_t, sel_f, use_id, use_sel],
            )
        };

        let (mut sccp_arena, ids) = build();
        let sccp_stats = run_sccp(&mut sccp_arena);
        assert!(sccp_arena.validate());
        assert_eq!(sccp_stats.folded_constants, 10);

        let (mut gvn_arena, _) = build();
        let gvn_stats = run_gvn(&mut gvn_arena);
        assert!(gvn_arena.validate());
        assert_eq!(gvn_stats.eliminated_expressions, 10);

        let [x, y, add0, sub0, mul1, mul0, sub_self, and0, or0, xor_self, sel_t, sel_f, use_id, use_sel] = ids;
        for arena in [&sccp_arena, &gvn_arena] {
            for zeroed in [mul0, sub_self, and0, xor_self] {
                assert_eq!(arena.node(zeroed).and_then(const_int_value), Some(0));
            }
            for erased in [add0, sub0, mul1, or0, sel_t, sel_f] {
                assert_eq!(arena.node(erased).and_then(|n| n.opcode()), Some(OpCode::Nop));
            }
            assert_eq!(arena.node(use_id).map(|n| (n.a, n.b)), Some((x.raw(), x.raw())));
            assert_eq!(arena.node(use_sel).map(|n| (n.a, n.b)), Some((x.raw(), y.raw())));
        }
    }

    #[test]
    fn sccp_prunes_constant_branches_from_icmp_and_select_and_folds_non_const_phi() {
        let mut b = IrB::new();
        let (b0, b1, b2, b3) = (b.blk(), b.blk(), b.blk(), b.blk());
        b.switch(b0);
        let (x, c0, c3, c10, cf) = (b.param(0), b.ci(0), b.ci(3), b.ci(10), b.cb(false));
        let cmp_const = b.icmp(CmpPred::LtS, c3, c10);
        let cmp_refl = b.icmp(CmpPred::Eq, x, x);
        let sel_cond = b.sel(cmp_const, cmp_refl, cf, TY_BOOL);
        let br = b.br(sel_cond, b1, b2);
        b.switch(b1);
        let v1 = b.bin(OpCode::IAdd, x, c0);
        b.jmp(b3);
        b.switch(b2);
        let v2 = b.bin(OpCode::IAdd, x, c10);
        b.jmp(b3);
        b.switch(b3);
        let phi = b.phi(&[(b1, v1), (b2, v2)]);
        let ret = b.ret(phi);
        b.edges(&[(b0, b1), (b0, b2), (b1, b3), (b2, b3)]);

        let mut arena = b.finish(13, 1);
        assert!(arena.validate());
        let stats = run_sccp(&mut arena);
        assert!(arena.validate());
        assert_eq!((stats.branches_simplified, stats.unreachable_blocks, stats.folded_phis), (1, 1, 1));
        assert_eq!(arena.node(cmp_const).and_then(const_bool_value), Some(true));
        assert_eq!(arena.node(cmp_refl).and_then(const_bool_value), Some(true));
        assert_eq!(arena.node(sel_cond).and_then(const_bool_value), Some(true));
        let br_node = arena.node(br).expect("branch node");
        assert_eq!((br_node.opcode(), br_node.a), (Some(OpCode::Jump), b1.raw()));
        assert_eq!(arena.node(v1).and_then(|n| n.opcode()), Some(OpCode::Nop));
        assert_eq!(arena.node(phi).and_then(|n| n.opcode()), Some(OpCode::Nop));
        assert_eq!(arena.node(ret).map(|n| n.a), Some(x.raw()));
    }

    #[test]
    fn sccp_removes_dead_phi_incoming_edge_on_branch_simplification() {
        let mut b = IrB::new();
        let (b0, b1, b2, b3, b4) = (b.blk(), b.blk(), b.blk(), b.blk(), b.blk());
        b.switch(b0);
        let cond = b.param(0);
        let x = b.param(1);
        let y = b.param(2);
        let z = b.param(3);
        let _ = b.br(cond, b1, b2);

        // b1 has a constant-true branch: jumps to b4, never to b3 (untaken).
        b.switch(b1);
        let ct = b.cb(true);
        let _ = b.br(ct, b4, b3);

        // b2 jumps to b3 (live) and b4 also jumps to b3 (live), so b3's Phi keeps 2 live edges.
        b.switch(b2);
        b.jmp(b3);

        b.switch(b4);
        b.jmp(b3);

        b.switch(b3);
        let phi = b.phi(&[(b1, x), (b2, y), (b4, z)]);
        let _ = b.ret(phi);
        b.edges(&[(b0, b1), (b0, b2), (b1, b4), (b1, b3), (b2, b3), (b4, b3)]);

        let mut arena = b.finish(14, 1);
        assert!(arena.validate());
        let stats = run_sccp(&mut arena);
        assert!(arena.validate());
        assert_eq!(stats.branches_simplified, 1);

        // b3's predecessor list must no longer contain b1.
        let b3_span = arena.block_spans[b3.index()];
        let preds = arena.ext_slice(b3_span.pred_start, b3_span.pred_len).expect("b3 preds");
        assert!(!preds.contains(&b1.raw()));
        assert_eq!(preds.len(), 2);

        let _ = phi;
        // b3's Phi must no longer contain the dead (b1, x) incoming pair.
        let phi_node = block_range(b3_span, arena.nodes.len())
            .map(|i| arena.nodes[i])
            .find(|node| node.opcode() == Some(OpCode::Phi))
            .expect("phi node in b3");
        let pairs = arena.ext_slice(phi_node.a, phi_node.b).expect("phi ext slice");
        assert_eq!(pairs, &[b2.raw(), y.raw(), b4.raw(), z.raw()]);
    }
}
