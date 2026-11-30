//! GPQ-SSA intra-procedural optimizer for [`UpqFunctionArena`] and [`UpqModule`].
//!
//! Implements three semantics-preserving passes that keep dense [`NodeId`]
//! indices and [`crate::upq::BlockSpan`] slices intact:
//! 1. **Constant Folding**: folds pure/checked integer, bitwise, negation, and
//!    comparison operations over `ConstInt`/`ConstBool` operands into constant
//!    nodes using checked arithmetic so overflow and division-by-zero traps are
//!    never mis-folded.
//! 2. **Algebraic Identity Simplification**: simplifies neutral-element and
//!    annihilator identities (`x + 0`, `0 + x`, `x - 0`, `x * 1`, `1 * x`,
//!    `x * 0`, `x - x`, `x ^ x`, `x | 0`, `x & 0`) and rewrites all uses.
//! 3. **Dead Code Elimination (DCE)**: marks all nodes reachable from
//!    terminators, calls, stores, assertions/assumptions, effect operations,
//!    parameters, and non-`IS_PURE` nodes; replaces unreachable pure nodes
//!    in-place with [`OpCode::Nop`] (`IS_PURE | IS_DEAD_OR_ERASED`).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`.

use crate::module::{CmpPred, TY_BOOL, UpqModule};
use crate::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqFunctionArena,
    UpqNode,
};

/// Summary counters returned by [`optimize_function`] and [`optimize_module`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OptStats {
    /// Number of constant expressions folded into `ConstInt` or `ConstBool`.
    pub folded_constants: usize,
    /// Number of algebraic identity simplifications performed.
    pub simplified_identities: usize,
    /// Number of unreachable pure nodes replaced with `OpCode::Nop`.
    pub eliminated_dead_nodes: usize,
}

impl OptStats {
    /// Returns the total number of transformations recorded across all passes.
    #[must_use]
    pub const fn total_changes(self) -> usize {
        self.folded_constants + self.simplified_identities + self.eliminated_dead_nodes
    }

    /// Accumulates counters from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.folded_constants += other.folded_constants;
        self.simplified_identities += other.simplified_identities;
        self.eliminated_dead_nodes += other.eliminated_dead_nodes;
    }
}

/// Runs constant folding, algebraic identity simplification, and dead code
/// elimination on a single [`UpqFunctionArena`] in place.
///
/// Dense [`NodeId`] indices and [`crate::upq::BlockSpan`] ranges are preserved:
/// eliminated or aliased nodes are rewritten in-place to [`OpCode::Nop`] with
/// [`NodeFlags::IS_DEAD_OR_ERASED`].
pub fn optimize_function(arena: &mut UpqFunctionArena) -> OptStats {
    let mut stats = OptStats::default();
    let n = arena.nodes.len();
    if n == 0 {
        return stats;
    }

    let mut aliases: Vec<u32> = (0..n).map(|i| i as u32).collect();
    let max_iters = n.saturating_add(1);

    // Fixed-point loop for Constant Folding + Algebraic Identity Simplification.
    for _ in 0..max_iters {
        let mut changed = false;
        let mut need_rewrite = false;

        for i in 0..n {
            let node = arena.nodes[i];
            let Some(op) = node.opcode() else {
                continue;
            };
            if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
                continue;
            }

            // Pass 1: Constant Folding
            if let Some(folded) = try_fold_constant(arena, &aliases, op, node) {
                arena.nodes[i] = folded;
                stats.folded_constants += 1;
                changed = true;
                continue;
            }

            // Pass 2: Algebraic Identity Simplification
            if let Some(action) = try_simplify_identity(arena, &aliases, i, op, node) {
                match action {
                    SimplifyAction::ReplaceWithConst(const_node) => {
                        arena.nodes[i] = const_node;
                        stats.simplified_identities += 1;
                        changed = true;
                    }
                    SimplifyAction::AliasTo(target_raw) => {
                        aliases[i] = target_raw;
                        arena.nodes[i] = make_nop(&node);
                        stats.simplified_identities += 1;
                        changed = true;
                        need_rewrite = true;
                    }
                }
            }
        }

        if need_rewrite {
            compress_aliases(&mut aliases);
            rewrite_all_operands(arena, &aliases);
        }

        if !changed {
            break;
        }
    }

    // Pass 3: Dead Code Elimination (DCE)
    stats.eliminated_dead_nodes += run_dce(arena);

    if stats.total_changes() > 0 {
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }

    stats
}

/// Runs [`optimize_function`] on every function arena in `module` and returns
/// the aggregated [`OptStats`].
pub fn optimize_module(module: &mut UpqModule) -> OptStats {
    let mut total = OptStats::default();
    for func in &mut module.functions {
        total.merge(optimize_function(func));
    }
    total
}

enum SimplifyAction {
    ReplaceWithConst(UpqNode),
    AliasTo(u32),
}

fn resolve_alias(aliases: &[u32], raw: u32) -> u32 {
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

fn try_fold_constant(
    arena: &UpqFunctionArena,
    aliases: &[u32],
    op: OpCode,
    node: UpqNode,
) -> Option<UpqNode> {
    match op {
        OpCode::INeg => {
            let src = resolve_alias(aliases, node.a);
            let val = arena.nodes.get(src as usize).and_then(const_int_value)?;
            let neg = val.checked_neg()?;
            Some(make_const_int(&node, neg))
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::ICmp => {
            let lhs_id = resolve_alias(aliases, node.a);
            let rhs_id = resolve_alias(aliases, node.b);
            let lhs_node = arena.nodes.get(lhs_id as usize)?;
            let rhs_node = arena.nodes.get(rhs_id as usize)?;

            if let (Some(l), Some(r)) = (const_int_value(lhs_node), const_int_value(rhs_node)) {
                return match op {
                    OpCode::IAdd => l.checked_add(r).map(|v| make_const_int(&node, v)),
                    OpCode::ISub => l.checked_sub(r).map(|v| make_const_int(&node, v)),
                    OpCode::IMul => l.checked_mul(r).map(|v| make_const_int(&node, v)),
                    OpCode::IDivS => {
                        if r == 0 {
                            None
                        } else {
                            l.checked_div(r).map(|v| make_const_int(&node, v))
                        }
                    }
                    OpCode::IRemS => {
                        if r == 0 {
                            None
                        } else {
                            l.checked_rem(r).map(|v| make_const_int(&node, v))
                        }
                    }
                    OpCode::BitAnd => Some(make_const_int(&node, l & r)),
                    OpCode::BitOr => Some(make_const_int(&node, l | r)),
                    OpCode::BitXor => Some(make_const_int(&node, l ^ r)),
                    OpCode::ICmp => {
                        let pred = CmpPred::from_u32(node.c)?;
                        Some(make_const_bool(&node, eval_icmp(pred, l, r)))
                    }
                    _ => None,
                };
            }

            if let (Some(l), Some(r)) = (const_bool_value(lhs_node), const_bool_value(rhs_node)) {
                return match op {
                    OpCode::BitAnd => Some(make_const_bool(&node, l & r)),
                    OpCode::BitOr => Some(make_const_bool(&node, l | r)),
                    OpCode::BitXor => Some(make_const_bool(&node, l ^ r)),
                    OpCode::ICmp => {
                        let pred = CmpPred::from_u32(node.c)?;
                        Some(make_const_bool(
                            &node,
                            eval_icmp(pred, i64::from(l), i64::from(r)),
                        ))
                    }
                    _ => None,
                };
            }

            None
        }
        _ => None,
    }
}

fn try_simplify_identity(
    arena: &UpqFunctionArena,
    aliases: &[u32],
    idx: usize,
    op: OpCode,
    node: UpqNode,
) -> Option<SimplifyAction> {
    let n = arena.nodes.len();
    let lhs_raw = resolve_alias(aliases, node.a);
    let rhs_raw = resolve_alias(aliases, node.b);
    let lhs_valid = (lhs_raw as usize) < n && lhs_raw as usize != idx;
    let rhs_valid = (rhs_raw as usize) < n && rhs_raw as usize != idx;

    let lhs_int = arena.nodes.get(lhs_raw as usize).and_then(const_int_value);
    let rhs_int = arena.nodes.get(rhs_raw as usize).and_then(const_int_value);

    match op {
        OpCode::IAdd => {
            if rhs_int == Some(0) && lhs_valid {
                return Some(SimplifyAction::AliasTo(lhs_raw));
            }
            if lhs_int == Some(0) && rhs_valid {
                return Some(SimplifyAction::AliasTo(rhs_raw));
            }
            None
        }
        OpCode::ISub => {
            if rhs_int == Some(0) && lhs_valid {
                return Some(SimplifyAction::AliasTo(lhs_raw));
            }
            if lhs_raw == rhs_raw && lhs_valid {
                return Some(SimplifyAction::ReplaceWithConst(make_const_int(&node, 0)));
            }
            None
        }
        OpCode::IMul => {
            if rhs_int == Some(1) && lhs_valid {
                return Some(SimplifyAction::AliasTo(lhs_raw));
            }
            if lhs_int == Some(1) && rhs_valid {
                return Some(SimplifyAction::AliasTo(rhs_raw));
            }
            if rhs_int == Some(0) || lhs_int == Some(0) {
                return Some(SimplifyAction::ReplaceWithConst(make_const_int(&node, 0)));
            }
            None
        }
        OpCode::BitXor => {
            if lhs_raw == rhs_raw && lhs_valid {
                let zero = if arena.types.get(idx) == Some(&TY_BOOL) {
                    make_const_bool(&node, false)
                } else {
                    make_const_int(&node, 0)
                };
                return Some(SimplifyAction::ReplaceWithConst(zero));
            }
            None
        }
        OpCode::BitOr => {
            if rhs_int == Some(0) && lhs_valid {
                return Some(SimplifyAction::AliasTo(lhs_raw));
            }
            if lhs_int == Some(0) && rhs_valid {
                return Some(SimplifyAction::AliasTo(rhs_raw));
            }
            None
        }
        OpCode::BitAnd => {
            if rhs_int == Some(0) || lhs_int == Some(0) {
                return Some(SimplifyAction::ReplaceWithConst(make_const_int(&node, 0)));
            }
            None
        }
        _ => None,
    }
}

fn remap_raw(raw: u32, aliases: &[u32]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    aliases.get(raw as usize).copied().unwrap_or(raw)
}

fn rewrite_all_operands(arena: &mut UpqFunctionArena, aliases: &[u32]) {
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
                node.a = remap_raw(node.a, aliases);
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
                node.a = remap_raw(node.a, aliases);
                node.b = remap_raw(node.b, aliases);
            }

            OpCode::Select
            | OpCode::CtSelect
            | OpCode::MemCopy
            | OpCode::ReuseConstruct
            | OpCode::SliceSet => {
                node.a = remap_raw(node.a, aliases);
                node.b = remap_raw(node.b, aliases);
                node.c = remap_raw(node.c, aliases);
            }

            OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases);
                    node.c = remap_raw(node.c, aliases);
                }
            }

            OpCode::CallIndirect => {
                node.a = remap_raw(node.a, aliases);
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases);
                    node.c = remap_raw(node.c, aliases);
                }
            }

            OpCode::Phi => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_phi_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, aliases);
                    node.b = remap_raw(node.b, aliases);
                    node.c = remap_raw(node.c, aliases);
                }
            }

            OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, aliases);
                    node.b = remap_raw(node.b, aliases);
                    node.c = remap_raw(node.c, aliases);
                }
            }

            OpCode::EnumNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.b = remap_raw(node.b, aliases);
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
                *slot = remap_raw(*slot, aliases);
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
                slice[idx] = remap_raw(slice[idx], aliases);
                idx = idx.saturating_add(2);
            }
        }
    }
}

fn is_dce_root(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return true;
    };
    if op == OpCode::Nop {
        return false;
    }
    if op.is_terminator() {
        return true;
    }
    if matches!(
        op,
        OpCode::Param
            | OpCode::Call
            | OpCode::TailCall
            | OpCode::CallIndirect
            | OpCode::Store
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::EffPerform
            | OpCode::EffHandle
    ) {
        return true;
    }
    if !op.is_pure() {
        return true;
    }
    if (node.flags & NodeFlags::IS_PURE) == 0 {
        return true;
    }
    let pinned_mask = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    (node.flags & pinned_mask) != 0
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

fn run_dce(arena: &mut UpqFunctionArena) -> usize {
    let n = arena.nodes.len();
    let mut live = vec![false; n];
    let mut worklist: Vec<usize> = Vec::new();

    for (i, node) in arena.nodes.iter().enumerate() {
        if is_dce_root(node) {
            live[i] = true;
            worklist.push(i);
        }
    }

    while let Some(idx) = worklist.pop() {
        let node = arena.nodes[idx];
        visit_node_operands(arena, &node, |raw| {
            if raw != NodeId::NONE.raw() {
                let target = raw as usize;
                if target < n && !live[target] {
                    live[target] = true;
                    worklist.push(target);
                }
            }
        });
    }

    let mut eliminated = 0usize;
    for (i, is_live) in live.into_iter().enumerate() {
        if !is_live && arena.nodes[i].opcode() != Some(OpCode::Nop) {
            arena.nodes[i] = make_nop(&arena.nodes[i]);
            eliminated += 1;
        }
    }
    eliminated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::ZoneTag;

    fn pure_const_int(val: i64) -> UpqNode {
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

    fn pure_const_bool(val: bool) -> UpqNode {
        UpqNode::new(
            OpCode::ConstBool,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u32::from(val),
            0,
            0,
        )
    }

    fn pure_inline(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a,
            b,
            c,
        )
    }

    fn impure_inline(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::BoundedAbort,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY,
            a,
            b,
            c,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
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

    fn param_node(index: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            index,
            0,
            0,
        )
    }

    #[test]
    fn constant_folding_arithmetic_bitwise_neg_and_icmp() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let c10 = b.emit(pure_const_int(10), TY_I64, DebugSpan::DUMMY);
        let c3 = b.emit(pure_const_int(3), TY_I64, DebugSpan::DUMMY);
        let add = b.emit(
            pure_inline(OpCode::IAdd, c10.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 13
        let sub = b.emit(
            pure_inline(OpCode::ISub, add.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 10
        let mul = b.emit(
            pure_inline(OpCode::IMul, sub.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 30
        let div = b.emit(
            impure_inline(OpCode::IDivS, mul.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 10
        let rem = b.emit(
            impure_inline(OpCode::IRemS, div.raw(), c3.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 1
        let neg = b.emit(
            pure_inline(OpCode::INeg, rem.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // -1
        let c_mask = b.emit(pure_const_int(0x0F), TY_I64, DebugSpan::DUMMY);
        let band = b.emit(
            pure_inline(OpCode::BitAnd, neg.raw(), c_mask.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 15
        let c_or = b.emit(pure_const_int(0x10), TY_I64, DebugSpan::DUMMY);
        let bor = b.emit(
            pure_inline(OpCode::BitOr, band.raw(), c_or.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 31
        let c_xor = b.emit(pure_const_int(0x01), TY_I64, DebugSpan::DUMMY);
        let bxor = b.emit(
            pure_inline(OpCode::BitXor, bor.raw(), c_xor.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 30
        let cmp = b.emit(
            pure_inline(OpCode::ICmp, bxor.raw(), mul.raw(), CmpPred::Eq.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        ); // true
        let _ret = b.emit(ret_node(cmp), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(1, 0);
        let stats = optimize_function(&mut arena);

        assert!(arena.validate());
        assert_eq!(stats.folded_constants, 10);
        assert_eq!(stats.simplified_identities, 0);
        // All intermediate nodes except `cmp` and `_ret` become dead pure nodes.
        assert_eq!(stats.eliminated_dead_nodes, 14);
        assert_eq!(arena.nodes[cmp.index()].opcode(), Some(OpCode::ConstBool));
        assert_eq!(arena.nodes[cmp.index()].a, 1);
        assert_eq!(arena.spine_epoch, 1);
    }

    #[test]
    fn constant_folding_bool_bitwise_and_icmp() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let t = b.emit(pure_const_bool(true), TY_BOOL, DebugSpan::DUMMY);
        let f = b.emit(pure_const_bool(false), TY_BOOL, DebugSpan::DUMMY);
        let and_n = b.emit(
            pure_inline(OpCode::BitAnd, t.raw(), f.raw(), 0),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let or_n = b.emit(
            pure_inline(OpCode::BitOr, and_n.raw(), t.raw(), 0),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let xor_n = b.emit(
            pure_inline(OpCode::BitXor, or_n.raw(), t.raw(), 0),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let eq_n = b.emit(
            pure_inline(OpCode::ICmp, xor_n.raw(), f.raw(), CmpPred::Eq.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(eq_n), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(2, 0);
        let stats = optimize_function(&mut arena);

        assert!(arena.validate());
        assert_eq!(stats.folded_constants, 4);
        assert_eq!(arena.nodes[eq_n.index()].opcode(), Some(OpCode::ConstBool));
        assert_eq!(arena.nodes[eq_n.index()].a, 1);
    }

    #[test]
    fn overflow_and_div_by_zero_are_never_misfolded() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let max = b.emit(pure_const_int(i64::MAX), TY_I64, DebugSpan::DUMMY);
        let min = b.emit(pure_const_int(i64::MIN), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let neg_one = b.emit(pure_const_int(-1), TY_I64, DebugSpan::DUMMY);
        let two = b.emit(pure_const_int(2), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);

        let ov_add = b.emit(
            pure_inline(OpCode::IAdd, max.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let ov_sub = b.emit(
            pure_inline(OpCode::ISub, min.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let ov_mul = b.emit(
            pure_inline(OpCode::IMul, max.raw(), two.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let ov_neg = b.emit(
            pure_inline(OpCode::INeg, min.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let div_zero = b.emit(
            impure_inline(OpCode::IDivS, max.raw(), zero.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let div_ov = b.emit(
            impure_inline(OpCode::IDivS, min.raw(), neg_one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rem_zero = b.emit(
            impure_inline(OpCode::IRemS, max.raw(), zero.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rem_ov = b.emit(
            impure_inline(OpCode::IRemS, min.raw(), neg_one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // Anchor all pure overflow ops via a Call so DCE keeps them live.
        let (off, len) = b.push_ext_operands(&[
            ov_add.raw(),
            ov_sub.raw(),
            ov_mul.raw(),
            ov_neg.raw(),
            div_zero.raw(),
            div_ov.raw(),
            rem_zero.raw(),
            rem_ov.raw(),
        ]);
        let call = b.emit(
            UpqNode::new(
                OpCode::Call,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::ExtSlice,
                ),
                NodeFlags::EMPTY,
                99,
                off,
                len,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(call), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(3, 0);
        let stats = optimize_function(&mut arena);

        assert!(arena.validate());
        assert_eq!(stats.folded_constants, 0);
        assert_eq!(stats.simplified_identities, 0);
        assert_eq!(stats.eliminated_dead_nodes, 0);
        assert_eq!(arena.nodes[ov_add.index()].opcode(), Some(OpCode::IAdd));
        assert_eq!(arena.nodes[ov_sub.index()].opcode(), Some(OpCode::ISub));
        assert_eq!(arena.nodes[ov_mul.index()].opcode(), Some(OpCode::IMul));
        assert_eq!(arena.nodes[ov_neg.index()].opcode(), Some(OpCode::INeg));
        assert_eq!(arena.nodes[div_zero.index()].opcode(), Some(OpCode::IDivS));
        assert_eq!(arena.nodes[div_ov.index()].opcode(), Some(OpCode::IDivS));
        assert_eq!(arena.nodes[rem_zero.index()].opcode(), Some(OpCode::IRemS));
        assert_eq!(arena.nodes[rem_ov.index()].opcode(), Some(OpCode::IRemS));
    }

    #[test]
    fn algebraic_identity_simplifications_all_ten_rules() {
        // Test neutral-element chain: (((((x + 0) + (0 + _)) ...))) -> x
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let x = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);

        let s1 = b.emit(
            pure_inline(OpCode::IAdd, x.raw(), zero.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // x + 0 -> x
        let s2 = b.emit(
            pure_inline(OpCode::IAdd, zero.raw(), s1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 0 + x -> x
        let s3 = b.emit(
            pure_inline(OpCode::ISub, s2.raw(), zero.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // x - 0 -> x
        let s4 = b.emit(
            pure_inline(OpCode::IMul, s3.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // x * 1 -> x
        let s5 = b.emit(
            pure_inline(OpCode::IMul, one.raw(), s4.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // 1 * x -> x
        let s6 = b.emit(
            pure_inline(OpCode::BitOr, s5.raw(), zero.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        ); // x | 0 -> x
        let ret = b.emit(ret_node(s6), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(4, 0);
        let stats = optimize_function(&mut arena);

        assert!(arena.validate());
        assert_eq!(stats.simplified_identities, 6);
        assert_eq!(arena.nodes[ret.index()].a, x.raw());
        // `zero` and `one` are eliminated by DCE.
        assert_eq!(stats.eliminated_dead_nodes, 2);

        // Test annihilator identities: x * 0, x - x, x ^ x, x & 0 -> 0
        let mut b2 = CfgBuilder::new();
        let e2 = b2.new_block();
        b2.switch_to_block(e2);

        let p = b2.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let z = b2.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        let mul0 = b2.emit(
            pure_inline(OpCode::IMul, p.raw(), z.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sub_self = b2.emit(
            pure_inline(OpCode::ISub, p.raw(), p.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let xor_self = b2.emit(
            pure_inline(OpCode::BitXor, p.raw(), p.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let and0 = b2.emit(
            pure_inline(OpCode::BitAnd, p.raw(), z.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum1 = b2.emit(
            pure_inline(OpCode::IAdd, mul0.raw(), sub_self.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum2 = b2.emit(
            pure_inline(OpCode::IAdd, xor_self.raw(), and0.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let total = b2.emit(
            pure_inline(OpCode::IAdd, sum1.raw(), sum2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(ret_node(total), TY_UNIT, DebugSpan::DUMMY);

        let mut arena2 = b2.finish(5, 0);
        let stats2 = optimize_function(&mut arena2);

        assert!(arena2.validate());
        assert_eq!(stats2.simplified_identities, 4);
        assert_eq!(stats2.folded_constants, 3);
        assert_eq!(arena2.nodes[total.index()].opcode(), Some(OpCode::ConstInt));
        assert_eq!(arena2.nodes[total.index()].imm64(), Some(0));
    }

    #[test]
    fn dce_preserves_side_effects_and_eliminates_unreachable_pure_nodes() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let p0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        // Dead pure chain
        let dead_c1 = b.emit(pure_const_int(7), TY_I64, DebugSpan::DUMMY);
        let dead_add = b.emit(
            pure_inline(OpCode::IAdd, p0.raw(), dead_c1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Live side-effect chain via Store and Assert
        let slot = b.emit(
            impure_inline(OpCode::StackSlot, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let live_val = b.emit(pure_const_int(42), TY_I64, DebugSpan::DUMMY);
        let store = b.emit(
            impure_inline(OpCode::Store, slot.raw(), live_val.raw(), 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let cond = b.emit(pure_const_bool(true), TY_BOOL, DebugSpan::DUMMY);
        let assert_n = b.emit(
            impure_inline(OpCode::Assert, cond.raw(), 1, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let eff_arg = b.emit(pure_const_int(9), TY_I64, DebugSpan::DUMMY);
        let eff = b.emit(
            impure_inline(OpCode::EffPerform, 1, eff_arg.raw(), NodeId::NONE.raw()),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(p0), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(6, 0);
        let stats = optimize_function(&mut arena);

        assert!(arena.validate());
        assert_eq!(stats.eliminated_dead_nodes, 2);
        assert_eq!(arena.nodes[dead_c1.index()].opcode(), Some(OpCode::Nop));
        assert_eq!(arena.nodes[dead_add.index()].opcode(), Some(OpCode::Nop));
        assert_ne!(
            arena.nodes[dead_add.index()].flags & NodeFlags::IS_DEAD_OR_ERASED,
            0
        );
        // Side-effecting nodes and their operands must survive.
        assert_eq!(arena.nodes[slot.index()].opcode(), Some(OpCode::StackSlot));
        assert_eq!(
            arena.nodes[live_val.index()].opcode(),
            Some(OpCode::ConstInt)
        );
        assert_eq!(arena.nodes[store.index()].opcode(), Some(OpCode::Store));
        assert_eq!(arena.nodes[cond.index()].opcode(), Some(OpCode::ConstBool));
        assert_eq!(arena.nodes[assert_n.index()].opcode(), Some(OpCode::Assert));
        assert_eq!(
            arena.nodes[eff_arg.index()].opcode(),
            Some(OpCode::ConstInt)
        );
        assert_eq!(arena.nodes[eff.index()].opcode(), Some(OpCode::EffPerform));
    }

    #[test]
    fn optimize_module_aggregates_stats_across_functions() {
        let mut module = UpqModule::new("opt_test");
        module.intern_default_types();

        // Function 1: constant fold 2 + 3
        let mut b1 = CfgBuilder::new();
        let e1 = b1.new_block();
        b1.switch_to_block(e1);
        let a = b1.emit(pure_const_int(2), TY_I64, DebugSpan::DUMMY);
        let c = b1.emit(pure_const_int(3), TY_I64, DebugSpan::DUMMY);
        let sum = b1.emit(
            pure_inline(OpCode::IAdd, a.raw(), c.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b1.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
        module.functions.push(b1.finish(10, 0));

        // Function 2: algebraic identity x + 0
        let mut b2 = CfgBuilder::new();
        let e2 = b2.new_block();
        b2.switch_to_block(e2);
        let p = b2.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let z = b2.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        let add0 = b2.emit(
            pure_inline(OpCode::IAdd, p.raw(), z.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(ret_node(add0), TY_UNIT, DebugSpan::DUMMY);
        module.functions.push(b2.finish(11, 0));

        let stats = optimize_module(&mut module);
        assert_eq!(stats.folded_constants, 1);
        assert_eq!(stats.simplified_identities, 1);
        assert_eq!(stats.eliminated_dead_nodes, 3);
        assert!(module.functions.iter().all(UpqFunctionArena::validate));
    }
}
