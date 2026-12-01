//! Reusable GPQ-SSA IR graph builder for unit and integration tests across
//! `gift-ir` and downstream crates.
//!
//! Wraps [`CfgBuilder`] with concise fluent helpers for constructing valid
//! [`UpqFunctionArena`]s and [`UpqModule`]s without repeating boilerplate
//! [`NodeMeta`], [`NodeFlags`], or [`DebugSpan`] packing.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

use crate::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use crate::span::DebugSpan;
use crate::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

/// Concise fluent builder over [`CfgBuilder`] for constructing valid
/// [`UpqFunctionArena`]s in tests.
#[derive(Debug, Clone, Default)]
pub struct IrTestBuilder {
    inner: CfgBuilder,
}

impl IrTestBuilder {
    /// Creates an empty test IR builder with no blocks.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: CfgBuilder::new(),
        }
    }

    /// Returns a shared reference to the underlying [`CfgBuilder`].
    #[must_use]
    pub const fn inner(&self) -> &CfgBuilder {
        &self.inner
    }

    /// Returns a mutable reference to the underlying [`CfgBuilder`].
    pub const fn inner_mut(&mut self) -> &mut CfgBuilder {
        &mut self.inner
    }

    /// Allocates and returns a new empty basic block.
    pub fn block(&mut self) -> BlockId {
        self.inner.new_block()
    }

    /// Switches emission to `block` and returns `&mut Self` for fluent chaining.
    pub fn switch(&mut self, block: BlockId) -> &mut Self {
        self.inner.switch_to_block(block);
        self
    }

    /// Adds a directed CFG edge `from -> to` and returns `&mut Self`.
    pub fn edge(&mut self, from: BlockId, to: BlockId) -> &mut Self {
        self.inner.add_edge(from, to);
        self
    }

    /// Adds a batch of directed CFG edges and returns `&mut Self`.
    pub fn edges(&mut self, edges: &[(BlockId, BlockId)]) -> &mut Self {
        for &(from, to) in edges {
            self.inner.add_edge(from, to);
        }
        self
    }

    /// Emits an `OpCode::Param` node for parameter index `idx` typed as `TY_I64`.
    pub fn param(&mut self, idx: u32) -> NodeId {
        self.emit_pure(OpCode::Param, OperandEnc::Inline3, idx, 0, 0, TY_I64)
    }

    /// Emits an `OpCode::ConstInt` node carrying a 64-bit immediate typed as `TY_I64`.
    pub fn const_i64(&mut self, val: i64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val.cast_unsigned(),
            0,
        );
        self.inner.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    /// Emits an `OpCode::ConstBool` node typed as `TY_BOOL`.
    pub fn const_bool(&mut self, val: bool) -> NodeId {
        self.emit_pure(
            OpCode::ConstBool,
            OperandEnc::Inline3,
            u32::from(val),
            0,
            0,
            TY_BOOL,
        )
    }

    /// Emits a binary operation `op(a, b)` typed as `TY_I64`.
    ///
    /// Automatically sets `NodeFlags::IS_PURE` when `op.is_pure()` holds.
    pub fn bin(&mut self, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
        let flags = if op.is_pure() {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        } else {
            NodeFlags::EMPTY
        };
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        self.inner.emit(
            UpqNode::new(op, meta, flags, a.raw(), b.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    /// Emits an `OpCode::ICmp` node comparing `a` and `b` under `pred`, typed as `TY_BOOL`.
    pub fn icmp(&mut self, pred: CmpPred, a: NodeId, b: NodeId) -> NodeId {
        self.emit_pure(
            OpCode::ICmp,
            OperandEnc::Inline3,
            a.raw(),
            b.raw(),
            pred.as_u32(),
            TY_BOOL,
        )
    }

    /// Emits an `OpCode::Select` node selecting `t` when `c` is true or `f` otherwise,
    /// typed as `TY_I64`.
    pub fn select(&mut self, c: NodeId, t: NodeId, f: NodeId) -> NodeId {
        self.emit_pure(
            OpCode::Select,
            OperandEnc::Inline3,
            c.raw(),
            t.raw(),
            f.raw(),
            TY_I64,
        )
    }

    /// Emits an inline 2-argument `OpCode::Call` to `callee` with arguments `(a, b)`,
    /// typed as `TY_I64`.
    pub fn call(&mut self, callee: u32, a: NodeId, b: NodeId) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        self.inner.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY,
                callee,
                a.raw(),
                b.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    /// Emits an `OpCode::Phi` node over `(predecessor_block, incoming_value)` pairs
    /// encoded in `ext_operands`, typed as `TY_I64`.
    pub fn phi(&mut self, incoming: &[(BlockId, NodeId)]) -> NodeId {
        let raw: Vec<u32> = incoming
            .iter()
            .flat_map(|&(blk, val)| [blk.raw(), val.raw()])
            .collect();
        let (offset, len) = self.inner.push_ext_operands(&raw);
        self.emit_pure(OpCode::Phi, OperandEnc::ExtSlice, offset, len, 0, TY_I64)
    }

    /// Emits an `OpCode::Branch` terminator jumping to `t` if `c` is true else `e`.
    pub fn branch(&mut self, c: NodeId, t: BlockId, e: BlockId) -> NodeId {
        self.emit_term(OpCode::Branch, c.raw(), t.raw(), e.raw())
    }

    /// Emits an unconditional `OpCode::Jump` terminator to block `t`.
    pub fn jump(&mut self, t: BlockId) -> NodeId {
        self.emit_term(OpCode::Jump, t.raw(), 0, 0)
    }

    /// Emits an `OpCode::Return` terminator returning value `v`.
    pub fn ret(&mut self, v: NodeId) -> NodeId {
        self.emit_term(OpCode::Return, v.raw(), 0, 0)
    }

    /// Flattens all buffered blocks into a contiguous [`UpqFunctionArena`].
    #[must_use]
    pub fn finish(self, fn_id: u64, arity: u64) -> UpqFunctionArena {
        self.inner.finish(fn_id, arity)
    }

    /// Flattens all buffered blocks into a contiguous [`UpqFunctionArena`] along with
    /// the provisional-to-final [`NodeId`] remapping table.
    #[must_use]
    pub fn finish_with_node_map(self, fn_id: u64, arity: u64) -> (UpqFunctionArena, Vec<NodeId>) {
        self.inner.finish_with_node_map(fn_id, arity)
    }

    /// Finishes this function, appends its [`IrFnSig`] and [`UpqFunctionArena`] to
    /// `module`, and returns a reference to the newly inserted arena.
    pub fn finish_into_module<'m>(
        self,
        module: &'m mut UpqModule,
        fn_id: u64,
        name: &str,
        arity: u32,
    ) -> &'m UpqFunctionArena {
        module.fn_sigs.push(make_fn_sig(fn_id, name, arity, TY_I64));
        module.functions.push(self.finish(fn_id, u64::from(arity)));
        module
            .functions
            .last()
            .expect("just pushed function arena into module")
    }

    fn emit_pure(
        &mut self,
        op: OpCode,
        enc: OperandEnc,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        );
        self.inner.emit(
            UpqNode::new(op, meta, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), a, b, c),
            ty,
            DebugSpan::DUMMY,
        )
    }

    fn emit_term(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        self.inner.emit(
            UpqNode::new(op, meta, flags, a, b, c),
            TY_UNIT,
            DebugSpan::DUMMY,
        )
    }
}

/// Builds a canonical Zone A [`IrFnSig`] with `arity` `TY_I64` parameters and return
/// type `ret_type`.
#[must_use]
pub fn make_fn_sig(fn_def_id: u64, name: &str, arity: u32, ret_type: TypeId) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: arity,
        param_types: vec![TY_I64; arity as usize],
        ret_type,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

/// Creates a new [`UpqModule`] with the 6 canonical primitive types already interned.
#[must_use]
pub fn make_test_module(name: &str) -> UpqModule {
    let mut module = UpqModule::new(name);
    module.intern_default_types();
    module
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_block_arith_and_call_validates() {
        let mut b = IrTestBuilder::new();
        let entry = b.block();
        b.switch(entry);
        let p0 = b.param(0);
        let p1 = b.param(1);
        let c7 = b.const_i64(7);
        let sum = b.bin(OpCode::IAdd, p0, p1);
        let called = b.call(2, sum, c7);
        let quot = b.bin(OpCode::IDivS, called, c7);
        b.ret(quot);

        let arena = b.finish(1, 2);
        assert!(arena.validate());
        assert_eq!(arena.fn_def_id, 1);
        assert_eq!(arena.spine_epoch, 2);
        assert_eq!(arena.block_count(), 1);
        assert_eq!(arena.node_count(), 7);
        assert_eq!(arena.node(c7).and_then(|n| n.imm64()), Some(7));
        assert_eq!(arena.node_type(c7), Some(TY_I64));
        assert_eq!(
            arena.node(called).and_then(|n| n.opcode()),
            Some(OpCode::Call)
        );
        assert_eq!(
            arena.node(called).map(|n| (n.a, n.b, n.c)),
            Some((2, sum.raw(), c7.raw()))
        );
        assert_eq!(
            arena
                .node(quot)
                .map(|n| (n.flags & NodeFlags::IS_PURE) != 0),
            Some(false)
        );
    }

    #[test]
    fn diamond_cfg_branch_icmp_select_phi_validates() {
        let mut b = IrTestBuilder::new();
        let (b0, b1, b2, b3) = (b.block(), b.block(), b.block(), b.block());

        b.switch(b0);
        let x = b.param(0);
        let zero = b.const_i64(0);
        let flag = b.const_bool(true);
        let is_pos = b.icmp(CmpPred::GtS, x, zero);
        b.branch(is_pos, b1, b2);

        b.switch(b1);
        let one = b.const_i64(1);
        let inc = b.bin(OpCode::IAdd, x, one);
        let picked = b.select(flag, inc, zero);
        b.jump(b3);

        b.switch(b2);
        let neg_one = b.const_i64(-1);
        let dec = b.bin(OpCode::IAdd, x, neg_one);
        b.jump(b3);

        b.switch(b3);
        let merged = b.phi(&[(b1, picked), (b2, dec)]);
        b.ret(merged);

        b.edge(b0, b1).edge(b0, b2).edge(b1, b3).edge(b2, b3);

        let arena = b.finish(10, 1);
        assert!(arena.validate());
        assert_eq!(arena.block_count(), 4);

        let span0 = arena.block(b0).expect("entry block span");
        let succs0 = arena
            .ext_slice(span0.succ_start, span0.succ_len)
            .expect("entry succs");
        assert!(succs0.contains(&b1.raw()));
        assert!(succs0.contains(&b2.raw()));

        let span3 = arena.block(b3).expect("merge block span");
        let preds3 = arena
            .ext_slice(span3.pred_start, span3.pred_len)
            .expect("merge preds");
        assert!(preds3.contains(&b1.raw()));
        assert!(preds3.contains(&b2.raw()));

        assert_eq!(arena.node_type(flag), Some(TY_BOOL));
        assert_eq!(arena.node_type(is_pos), Some(TY_BOOL));
        assert_eq!(
            arena.node(is_pos).and_then(|n| CmpPred::from_u32(n.c)),
            Some(CmpPred::GtS)
        );
    }

    #[test]
    fn module_helper_attaches_valid_arena_and_signature() {
        let mut module = make_test_module("test_support_demo");
        assert_eq!(module.types.len(), 6);

        let mut b = IrTestBuilder::new();
        let entry = b.block();
        b.switch(entry);
        let p0 = b.param(0);
        let c42 = b.const_i64(42);
        let out = b.bin(OpCode::IAdd, p0, c42);
        b.ret(out);

        let arena = b.finish_into_module(&mut module, 7, "add42", 1);
        assert!(arena.validate());
        assert_eq!(
            module.find_fn_by_id(7).map(UpqFunctionArena::node_count),
            Some(4)
        );
        let sig = module.find_sig_by_name("add42").expect("add42 signature");
        assert_eq!(sig.fn_def_id, 7);
        assert_eq!(sig.param_count, 1);
        assert_eq!(sig.param_types, vec![TY_I64]);
        assert_eq!(sig.ret_type, TY_I64);
    }
}
