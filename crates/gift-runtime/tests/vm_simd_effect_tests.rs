#![forbid(unsafe_code)]
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Integration tests for deterministic 4-lane `i64` SIMD execution and
//! algebraic effect handling (`EffHandle`/`EffPerform`/`EffResume`/`EffAbort`)
//! in [`gift_runtime::UpqVm`].

use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode,
    ZoneTag,
};
use gift_runtime::{UpqVm, VmError};

fn meta(enc: OperandEnc) -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        enc,
    )
}

fn inline_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
    let flags = if op.is_terminator() {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    } else {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    };
    UpqNode::new(op, meta(OperandEnc::Inline3), flags, a, b, c)
}

fn make_sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count,
        param_types: vec![TY_I64; param_count as usize],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

struct Builder(CfgBuilder);

impl Builder {
    fn entry() -> (Self, BlockId) {
        let mut b = Self(CfgBuilder::new());
        let bb = b.0.new_block();
        b.0.switch_to_block(bb);
        (b, bb)
    }

    fn new_block(&mut self) -> BlockId {
        self.0.new_block()
    }

    fn switch_to(&mut self, bb: BlockId) {
        self.0.switch_to_block(bb);
    }

    fn c(&mut self, val: i64) -> NodeId {
        let n = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u64::from_le_bytes(val.to_le_bytes()),
            0,
        );
        self.0.emit(n, TY_I64, DebugSpan::DUMMY)
    }

    fn i64(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.0
            .emit(inline_node(op, a, b, c), TY_I64, DebugSpan::DUMMY)
    }

    fn unit(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.0
            .emit(inline_node(op, a, b, c), TY_UNIT, DebugSpan::DUMMY)
    }

    fn ret(&mut self, raw: u32) {
        self.unit(OpCode::Return, raw, 0, 0);
    }

    fn single_mod(self, name: &str) -> UpqModule {
        let mut m = UpqModule::new(name);
        m.fn_sigs.push(make_sig(1, "main", 0));
        m.functions.push(self.0.finish(1, 1));
        m.entry_fn_id = Some(1);
        m
    }
}

#[test]
fn simd_splat_binop_and_reduce_all_ops() {
    let vm = UpqVm::new();
    let cases: &[(u32, i64, i64, u32, i64)] = &[
        (0, 10, 3, 0, 52),          // add: [13; 4] -> sum 52
        (1, 10, 3, 0, 28),          // sub: [7; 4] -> sum 28
        (2, 10, 3, 0, 120),         // mul: [30; 4] -> sum 120
        (3, 0b1100, 0b1010, 0, 32), // and: [8; 4] -> sum 32
        (4, 0b1100, 0b1010, 0, 56), // or:  [14; 4] -> sum 56
        (5, 0b1100, 0b1010, 0, 24), // xor: [6; 4] -> sum 24
        (5, 0b1100, 0b1010, 3, 0),  // xor: [6; 4] -> xor-reduce 0
    ];
    for &(bin_op, a, b, red_op, expected) in cases {
        let (mut t, _) = Builder::entry();
        let ca = t.c(a);
        let cb = t.c(b);
        let va = t.i64(OpCode::VecSplat, ca.raw(), 0, 0);
        let vb = t.i64(OpCode::VecSplat, cb.raw(), 0, 0);
        let vc = t.i64(OpCode::VecBinOp, va.raw(), vb.raw(), bin_op);
        let r = t.i64(OpCode::VecReduce, vc.raw(), 0, red_op);
        t.ret(r.raw());
        let res = vm
            .run_module(&t.single_mod("simd_binop"))
            .expect("simd binop run");
        assert_eq!(res.exit_value, expected);
    }
}

#[test]
fn simd_load_store_shuffle_and_min_max_reduce() {
    let vm = UpqVm::new();

    // Load [10, 20, 30, 40], shuffle reverse [40, 30, 20, 10], store to second slot,
    // verify lane 0 (40) * 1000 + lane 3 (10) + min (10) + max (40) + broadcast_lane2_sum (120) = 40180.
    let (mut t, _) = Builder::entry();
    let base = t.i64(OpCode::StackSlot, 0, 0, 0);
    let one = t.c(1);
    let two = t.c(2);
    let three = t.c(3);
    let addr1 = t.i64(OpCode::IAdd, base.raw(), one.raw(), 0);
    let addr2 = t.i64(OpCode::IAdd, base.raw(), two.raw(), 0);
    let addr3 = t.i64(OpCode::IAdd, base.raw(), three.raw(), 0);
    let c10 = t.c(10);
    let c20 = t.c(20);
    let c30 = t.c(30);
    let c40 = t.c(40);
    t.unit(OpCode::Store, base.raw(), c10.raw(), 0);
    t.unit(OpCode::Store, addr1.raw(), c20.raw(), 0);
    t.unit(OpCode::Store, addr2.raw(), c30.raw(), 0);
    t.unit(OpCode::Store, addr3.raw(), c40.raw(), 0);

    let v = t.i64(OpCode::VecLoad, base.raw(), 0, 0);
    let vmin = t.i64(OpCode::VecReduce, v.raw(), 0, 1);
    let vmax = t.i64(OpCode::VecReduce, v.raw(), 0, 2);

    // Reverse mask: lane0=3, lane1=2, lane2=1, lane3=0 => 0b00_01_10_11 = 0x1B
    let rev = t.i64(
        OpCode::VecShuffle,
        v.raw(),
        NodeId::NONE.raw(),
        0b00_01_10_11,
    );
    let dst = t.i64(OpCode::StackSlot, 0, 0, 0);
    t.unit(OpCode::VecStore, dst.raw(), rev.raw(), 0);
    let dst3 = t.i64(OpCode::IAdd, dst.raw(), three.raw(), 0);
    let lane0 = t.i64(OpCode::Load, dst.raw(), 0, 0);
    let lane3 = t.i64(OpCode::Load, dst3.raw(), 0, 0);

    // Broadcast lane 2 (30) across all 4 lanes: 0b10_10_10_10 = 0xAA -> sum = 120
    let bcast = t.i64(
        OpCode::VecShuffle,
        v.raw(),
        NodeId::NONE.raw(),
        0b10_10_10_10,
    );
    let bsum = t.i64(OpCode::VecReduce, bcast.raw(), 0, 0);

    let k1000 = t.c(1000);
    let p0 = t.i64(OpCode::IMul, lane0.raw(), k1000.raw(), 0);
    let p1 = t.i64(OpCode::IAdd, p0.raw(), lane3.raw(), 0);
    let p2 = t.i64(OpCode::IAdd, p1.raw(), vmin.raw(), 0);
    let p3 = t.i64(OpCode::IAdd, p2.raw(), vmax.raw(), 0);
    let total = t.i64(OpCode::IAdd, p3.raw(), bsum.raw(), 0);
    t.ret(total.raw());

    let res = vm
        .run_module(&t.single_mod("simd_load_store_shuffle"))
        .expect("simd shuffle run");
    assert_eq!(res.exit_value, 40 * 1000 + 10 + 10 + 40 + 120);
}

#[test]
fn simd_binop_overflow_fails_closed() {
    let vm = UpqVm::new();
    let (mut t, _) = Builder::entry();
    let max_v = t.c(i64::MAX);
    let one = t.c(1);
    let va = t.i64(OpCode::VecSplat, max_v.raw(), 0, 0);
    let vb = t.i64(OpCode::VecSplat, one.raw(), 0, 0);
    let vc = t.i64(OpCode::VecBinOp, va.raw(), vb.raw(), 0);
    t.ret(vc.raw());
    assert_eq!(
        vm.run_module(&t.single_mod("simd_overflow")),
        Err(VmError::IntOverflow)
    );
}

#[test]
fn effect_handle_perform_and_resume_via_handler_fn() {
    let vm = UpqVm::new();
    let mut module = UpqModule::new("eff_resume");
    module.fn_sigs.push(make_sig(1, "main", 0));
    module.fn_sigs.push(make_sig(2, "handler_add100", 1));

    // fn handler_add100(p0) { EffResume(p0 + 100) }
    let (mut h, _) = Builder::entry();
    let p0 = h.i64(OpCode::Param, 0, 0, 0);
    let c100 = h.c(100);
    let sum = h.i64(OpCode::IAdd, p0.raw(), c100.raw(), 0);
    let resumed = h.i64(OpCode::EffResume, sum.raw(), 0, 0);
    h.ret(resumed.raw());

    // fn main() { EffHandle(tag=7, handler=2, abort_bb=0); let x = EffPerform(7, 42); return x + 8; }
    let (mut m, _) = Builder::entry();
    let _handle = m.i64(OpCode::EffHandle, 7, 2, 0);
    let c42 = m.c(42);
    let perf = m.i64(OpCode::EffPerform, 7, c42.raw(), 0);
    let c8 = m.c(8);
    let out = m.i64(OpCode::IAdd, perf.raw(), c8.raw(), 0);
    m.ret(out.raw());

    module.functions.push(m.0.finish(1, 1));
    module.functions.push(h.0.finish(2, 2));
    module.entry_fn_id = Some(1);

    let res = vm.run_module(&module).expect("effect resume run");
    assert_eq!(res.exit_value, 150);
}

#[test]
fn effect_handle_perform_abort_unwinds_to_abort_block() {
    let vm = UpqVm::new();
    let mut module = UpqModule::new("eff_abort");
    module.fn_sigs.push(make_sig(1, "main", 0));
    module.fn_sigs.push(make_sig(2, "handler_abort_double", 1));

    // fn handler_abort_double(p0) { EffAbort(p0 * 2, tag=9); Trap(999) }
    let (mut h, _) = Builder::entry();
    let p0 = h.i64(OpCode::Param, 0, 0, 0);
    let c2 = h.c(2);
    let doubled = h.i64(OpCode::IMul, p0.raw(), c2.raw(), 0);
    h.unit(OpCode::EffAbort, doubled.raw(), 9, 0);
    h.unit(OpCode::Trap, 999, 0, 0);

    // fn main():
    //   bb0: h = EffHandle(tag=9, handler=2, abort_bb=1); EffPerform(9, 21); Trap(888)
    //   bb1: Return(h)
    let (mut m, _bb0) = Builder::entry();
    let bb1 = m.new_block();
    let h_node = m.i64(OpCode::EffHandle, 9, 2, bb1.raw());
    let c21 = m.c(21);
    let _perf = m.i64(OpCode::EffPerform, 9, c21.raw(), 0);
    m.unit(OpCode::Trap, 888, 0, 0);

    m.switch_to(bb1);
    m.ret(h_node.raw());

    module.functions.push(m.0.finish(1, 1));
    module.functions.push(h.0.finish(2, 2));
    module.entry_fn_id = Some(1);

    let res = vm.run_module(&module).expect("effect abort unwind run");
    assert_eq!(res.exit_value, 42);
}

#[test]
fn unhandled_effect_perform_and_abort_trap_deterministically() {
    let vm = UpqVm::new();

    let (mut t1, _) = Builder::entry();
    let c1 = t1.c(1);
    let _ = t1.i64(OpCode::EffPerform, 5, c1.raw(), 0);
    t1.ret(c1.raw());
    assert_eq!(
        vm.run_module(&t1.single_mod("unhandled_perform")),
        Err(VmError::Trap(5))
    );

    let (mut t2, _) = Builder::entry();
    let c9 = t2.c(9);
    t2.unit(OpCode::EffAbort, c9.raw(), 5, 0);
    assert_eq!(
        vm.run_module(&t2.single_mod("unhandled_abort")),
        Err(VmError::Trap(0xEF02))
    );
}

#[test]
fn fence_opcode_remains_explicitly_unsupported() {
    let vm = UpqVm::new();
    let (mut t, _) = Builder::entry();
    t.i64(OpCode::Fence, 0, 0, 0);
    assert_eq!(
        vm.run_module(&t.single_mod("fence_unsupported")),
        Err(VmError::UnsupportedOp(OpCode::Fence.as_u8()))
    );
}
