//! Unified GPQ-SSA intra-procedural optimizer for [`UpqFunctionArena`] and
//! [`UpqModule`].
//!
//! Composes three deterministic, semantics-preserving passes in sequence:
//! 1. **SCCP + GVN** ([`crate::sccp_gvn_licm::optimize_function_sccp_gvn`]):
//!    Wegman-Zadeck sparse conditional constant propagation, fail-closed
//!    constant folding, branch simplification, and dominator-scoped GVN.
//! 2. **E-Graph Equality Saturation** ([`crate::egraph::optimize_function_egraph`]):
//!    fuel-bounded algebraic simplification (`x + 0`, `x * 1`, `x * 0`, `x - x`,
//!    strength reduction, factoring) and cost-guided extraction.
//! 3. **Dead Pure Node Elimination** (`run_dce`): marks nodes reachable from
//!    terminators, calls, stores, assertions/assumptions, effect operations,
//!    parameters, and non-`IS_PURE` / pinned nodes; rewrites unreachable pure
//!    nodes in place to [`OpCode::Nop`] (`IS_PURE | IS_DEAD_OR_ERASED`).
//!
//! Zero external dependencies; strictly safe Rust; zero randomized hash maps.

use crate::egraph::{EGraphConfig, optimize_function_egraph};
use crate::module::UpqModule;
use crate::sccp_gvn_licm::optimize_function_sccp_gvn;
use crate::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqFunctionArena,
    UpqNode,
};

/// Summary counters returned by [`optimize_function`] and [`optimize_module`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OptStats {
    /// Number of constant expressions folded into `ConstInt` or `ConstBool`.
    pub folded_constants: usize,
    /// Number of algebraic identity / GVN / branch simplifications performed.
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

/// Runs SCCP + GVN, fuel-bounded E-Graph equality saturation, and dead pure
/// node elimination on a single [`UpqFunctionArena`] in place.
pub fn optimize_function(arena: &mut UpqFunctionArena) -> OptStats {
    if arena.nodes.is_empty() {
        return OptStats::default();
    }

    let sg = optimize_function_sccp_gvn(arena);
    let eg = optimize_function_egraph(arena, EGraphConfig::default());
    let eliminated_dead_nodes = run_dce(arena);

    if eliminated_dead_nodes > 0 {
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }

    OptStats {
        folded_constants: sg.sccp.folded_constants + sg.sccp.folded_phis,
        simplified_identities: sg.sccp.branches_simplified
            + sg.sccp.folded_constants
            + sg.gvn.eliminated_expressions
            + sg.gvn.rewritten_uses
            + eg.nodes_rewritten,
        eliminated_dead_nodes,
    }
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

fn make_nop(orig: &UpqNode) -> UpqNode {
    let meta = NodeMeta::pack(
        orig.meta_decoded().zone(),
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_DEAD_OR_ERASED);
    UpqNode::new(OpCode::Nop, meta, flags, 0, 0, 0)
}

fn is_dce_root(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return true;
    };
    if op == OpCode::Nop {
        return false;
    }
    let pinned = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    op.is_terminator()
        || !op.is_pure()
        || (node.flags & NodeFlags::IS_PURE) == 0
        || (node.flags & pinned) != 0
        || matches!(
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
        )
}

fn visit_node_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    use OpCode::*;

    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    match op {
        Nop | Param | Jump | Trap | Unreachable | ConstInt | ConstFloat | ConstBool | ConstSym
        | ConstUnit | ZeroInit | StackSlot | Fence | EvidenceGet | EvidencePop | EpochBarrier
        | CostTick | PotentialShift => {}

        Branch | Switch | Return | SExt | ZExt | Trunc | BitCast | IntToFloat | FloatToInt
        | INeg | FNeg | BitNot | Load | FieldAddr | BorrowShared | BorrowMut | EndLoan | Alloc
        | Dup | Drop | DropReuse | CowCheck | TupleProj | StructProj | EnumTag | EnumPayload
        | SliceLen | EffResume | EffAbort | ClosureEnv | Assert | Assume | ProofWitness
        | GhostEval | CtDeclassify | ZoneBridge | VecSplat | VecLoad | VecReduce => visit(node.a),

        IAdd | ISub | IMul | IDivS | IDivU | IRemS | IRemU | FAdd | FSub | FMul | FDiv | FRem
        | BitAnd | BitOr | BitXor | Shl | ShrU | ShrS | ICmp | FCmp | Store | IndexAddr
        | SliceNew | SliceGet | EvidencePush | VecStore | VecBinOp | VecShuffle => {
            visit(node.a);
            visit(node.b);
        }

        Select | CtSelect | MemCopy | ReuseConstruct | SliceSet => {
            visit(node.a);
            visit(node.b);
            visit(node.c);
        }

        Call | TailCall | EffPerform | EffHandle | CallIndirect => {
            if op == CallIndirect {
                visit(node.a);
            }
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

        Phi => {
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

        TupleNew | StructNew | ArrayNew | ClosureNew | EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else if op == EnumNew {
                visit(node.b);
            } else {
                visit(node.a);
                visit(node.b);
                visit(node.c);
            }
        }
    }
}

fn run_dce(arena: &mut UpqFunctionArena) -> usize {
    let n = arena.nodes.len();
    let mut live = vec![false; n];
    let mut worklist = Vec::new();
    for (i, node) in arena.nodes.iter().enumerate() {
        if is_dce_root(node) {
            live[i] = true;
            worklist.push(i);
        }
    }
    while let Some(idx) = worklist.pop() {
        let node = arena.nodes[idx];
        visit_node_operands(arena, &node, |raw| {
            let target = raw as usize;
            if raw != NodeId::NONE.raw() && target < n && !live[target] {
                live[target] = true;
                worklist.push(target);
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

    fn entry_builder() -> CfgBuilder {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        b
    }

    fn pure_const(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val.cast_unsigned(),
            0,
        )
    }

    fn inline_node(op: OpCode, mult: MultGrade, flags: NodeFlags, a: u32, b: u32) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            mult,
            OperandEnc::Inline3,
        );
        UpqNode::new(op, meta, flags, a, b, 0)
    }

    fn pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        inline_node(
            op,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
        )
    }

    fn param_node(index: u32) -> UpqNode {
        inline_node(
            OpCode::Param,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            index,
            0,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        inline_node(OpCode::Return, MultGrade::Zero, flags, val.raw(), 0)
    }

    #[test]
    fn folds_10_plus_32_and_eliminates_dead_pure_nodes() {
        let mut b = entry_builder();
        let c10 = b.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
        let c32 = b.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
        let sum = b.emit(pure_binop(OpCode::IAdd, c10, c32), TY_I64, DebugSpan::DUMMY);
        let d1 = b.emit(pure_const(99), TY_I64, DebugSpan::DUMMY);
        let d2 = b.emit(pure_const(101), TY_I64, DebugSpan::DUMMY);
        let d_mul = b.emit(pure_binop(OpCode::IMul, d1, d2), TY_I64, DebugSpan::DUMMY);
        b.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(1, 0);
        let stats = optimize_function(&mut arena);
        assert!(stats.folded_constants >= 1);
        assert!(stats.eliminated_dead_nodes >= 3);
        assert!(arena.validate());
        assert_eq!(arena.nodes[sum.index()].opcode(), Some(OpCode::ConstInt));
        assert_eq!(arena.nodes[sum.index()].imm64(), Some(42));
        for dead in [d1, d2, d_mul] {
            let n = arena.nodes[dead.index()];
            assert_eq!(n.opcode(), Some(OpCode::Nop));
            assert_ne!(n.flags & NodeFlags::IS_DEAD_OR_ERASED, 0);
        }
    }

    #[test]
    fn simplifies_algebraic_identities_add_zero_and_mul_one() {
        let mut b = entry_builder();
        let x = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
        let one = b.emit(pure_const(1), TY_I64, DebugSpan::DUMMY);
        let add0 = b.emit(pure_binop(OpCode::IAdd, x, zero), TY_I64, DebugSpan::DUMMY);
        let mul1 = b.emit(
            pure_binop(OpCode::IMul, add0, one),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(mul1), TY_UNIT, DebugSpan::DUMMY);

        let mut arena = b.finish(2, 1);
        let stats = optimize_function(&mut arena);
        assert!(stats.simplified_identities >= 2);
        assert!(arena.validate());
        let ret = arena
            .nodes
            .iter()
            .find(|n| n.opcode() == Some(OpCode::Return))
            .expect("return");
        assert_eq!(arena.nodes[ret.a as usize].opcode(), Some(OpCode::Param));
    }

    #[test]
    fn optimize_module_aggregates_stats_across_functions() {
        let mut module = UpqModule::new("opt_unified");
        module.intern_default_types();

        let mut b1 = entry_builder();
        let c10 = b1.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
        let c32 = b1.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
        let sum = b1.emit(pure_binop(OpCode::IAdd, c10, c32), TY_I64, DebugSpan::DUMMY);
        b1.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);
        module.functions.push(b1.finish(10, 0));

        let mut b2 = entry_builder();
        let x = b2.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b2.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
        let add0 = b2.emit(pure_binop(OpCode::IAdd, x, zero), TY_I64, DebugSpan::DUMMY);
        b2.emit(ret_node(add0), TY_UNIT, DebugSpan::DUMMY);
        module.functions.push(b2.finish(11, 1));

        let stats = optimize_module(&mut module);
        assert!(stats.folded_constants >= 1);
        assert!(stats.simplified_identities >= 1);
        assert!(stats.eliminated_dead_nodes >= 2);
        assert!(stats.total_changes() >= 4);
        assert!(module.functions.iter().all(UpqFunctionArena::validate));
    }
}
