// SPDX-License-Identifier: MPL-2.0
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
        | NodeFlags::IS_CT_SECRET
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK
        | NodeFlags::HAS_PROOF_OBL
        | NodeFlags::HAS_RES_CONS;
    op.is_terminator()
        || !op.is_pure()
        || node.meta_decoded().unwind_tier() != UnwindTier::NoUnwind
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
                | OpCode::FloatToInt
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
                let slice = if op == EnumNew {
                    arena.ext_slice(node.b, node.c)
                } else {
                    arena.ext_slice(node.a, node.b)
                };
                if let Some(slice) = slice {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else if op == EnumNew {
                visit(node.b);
                visit(node.c);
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
#[path = "opt_tests.rs"]
mod tests;
