// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
#![forbid(unsafe_code)]
//! Regression tests for `UpqVm` P0/P1 memory-safety and bounds-checking fixes:
//! 1. `OpCode::Alloc` enforcing `DEFAULT_ARENA_MAX_BYTES` quota (blocking single-step
//!    `u32::MAX * 8B` OOM and cumulative heap exhaustion).
//! 2. `TY_STR` `OpCode::IndexAddr` interned buffer reuse (zero per-call `Vec<i64>` leak)
//!    and fail-closed immutability on `OpCode::Store`.
//! 3. `OpCode::IndexAddr` strict `idx >= len` rejection and parent-subslice upper-bound
//!    preservation in `OpCode::SliceNew` (blocking subslice escape).
//! 4. `OpCode::MemCopy` fail-closed trapping on invalid handles, read-only destinations,
//!    and out-of-bounds copy lengths.

use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_I64, TY_STR, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode,
    ZoneTag,
};
use gift_runtime::vm::DEFAULT_ARENA_MAX_BYTES;
use gift_runtime::{UpqVm, VmError};

const BOUNDS_FAULT: u16 = 0x0015;
const ARENA_QUOTA_FAULT: u16 = 0x0016;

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

    fn str_sym(&mut self, sym_id: u32) -> NodeId {
        self.0.emit(
            inline_node(OpCode::ConstSym, sym_id, 0, 0),
            TY_STR,
            DebugSpan::DUMMY,
        )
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
fn p0_alloc_exceeding_default_arena_quota_traps_without_oom() {
    let vm = UpqVm::new();

    // Case 1: Single-step u32::MAX allocation (~32 GiB) must trap before allocating.
    let (mut t, _) = Builder::entry();
    let h = t.i64(OpCode::Alloc, u32::MAX, 0, 0);
    t.ret(h.raw());
    assert_eq!(
        vm.run_module(&t.single_mod("alloc_u32_max")),
        Err(VmError::Trap(ARENA_QUOTA_FAULT))
    );

    // Case 2: Just over DEFAULT_ARENA_MAX_BYTES / 8 words traps fail-closed.
    let over_words = u32::try_from(DEFAULT_ARENA_MAX_BYTES / std::mem::size_of::<i64>() + 1)
        .expect("quota word count fits in u32");
    let (mut t2, _) = Builder::entry();
    let h2 = t2.i64(OpCode::Alloc, over_words, 0, 0);
    t2.ret(h2.raw());
    assert_eq!(
        vm.run_module(&t2.single_mod("alloc_just_over_quota")),
        Err(VmError::Trap(ARENA_QUOTA_FAULT))
    );

    // Case 3: Repeated smaller allocations cumulatively exceeding DEFAULT_ARENA_MAX_BYTES trap.
    let (mut t3, _) = Builder::entry();
    let loop_bb = t3.new_block();
    let exit_bb = t3.new_block();
    let idx_slot = t3.i64(OpCode::StackSlot, 0, 0, 0);
    let zero = t3.c(0);
    let one = t3.c(1);
    let limit = t3.c(20);
    t3.unit(OpCode::Store, idx_slot.raw(), zero.raw(), 0);
    t3.unit(OpCode::Jump, loop_bb.raw(), 0, 0);

    t3.switch_to(loop_bb);
    // 131_072 * 8B = 1 MiB per iteration; 17 iterations exceed 16 MiB quota.
    let _ = t3.i64(OpCode::Alloc, 131_072, 0, 0);
    let cur = t3.i64(OpCode::Load, idx_slot.raw(), 0, 0);
    let next = t3.i64(OpCode::IAdd, cur.raw(), one.raw(), 0);
    t3.unit(OpCode::Store, idx_slot.raw(), next.raw(), 0);
    let cond = t3.i64(OpCode::ICmp, next.raw(), limit.raw(), CmpPred::LtS as u32);
    t3.unit(OpCode::Branch, cond.raw(), loop_bb.raw(), exit_bb.raw());

    t3.switch_to(exit_bb);
    t3.ret(zero.raw());

    assert_eq!(
        vm.run_module(&t3.single_mod("alloc_cumulative_quota")),
        Err(VmError::Trap(ARENA_QUOTA_FAULT))
    );
}

#[test]
fn p0_str_index_addr_reuses_interned_buffer_without_leak_and_blocks_writes() {
    // 4096-byte string = 32 KiB per materialized Vec<i64>.
    // 1,000 iterations would leak 32 MiB (> 16 MiB quota) without interning,
    // but with interning only 32 KiB is charged once.
    let big_str = "x".repeat(4096);
    let vm = UpqVm::new().with_sym_table(vec![big_str]);

    let (mut t, _) = Builder::entry();
    let loop_bb = t.new_block();
    let exit_bb = t.new_block();
    let s = t.str_sym(0);
    let idx_slot = t.i64(OpCode::StackSlot, 0, 0, 0);
    let out_slot = t.i64(OpCode::StackSlot, 0, 0, 0);
    let zero = t.c(0);
    let one = t.c(1);
    let limit = t.c(1_000);
    t.unit(OpCode::Store, idx_slot.raw(), zero.raw(), 0);
    t.unit(OpCode::Store, out_slot.raw(), zero.raw(), 0);
    t.unit(OpCode::Jump, loop_bb.raw(), 0, 0);

    t.switch_to(loop_bb);
    let ptr = t.i64(OpCode::IndexAddr, s.raw(), zero.raw(), 0);
    let ch = t.i64(OpCode::Load, ptr.raw(), 0, 0);
    t.unit(OpCode::Store, out_slot.raw(), ch.raw(), 0);
    let cur = t.i64(OpCode::Load, idx_slot.raw(), 0, 0);
    let next = t.i64(OpCode::IAdd, cur.raw(), one.raw(), 0);
    t.unit(OpCode::Store, idx_slot.raw(), next.raw(), 0);
    let cond = t.i64(OpCode::ICmp, next.raw(), limit.raw(), CmpPred::LtS as u32);
    t.unit(OpCode::Branch, cond.raw(), loop_bb.raw(), exit_bb.raw());

    t.switch_to(exit_bb);
    let res_val = t.i64(OpCode::Load, out_slot.raw(), 0, 0);
    t.ret(res_val.raw());

    let run = vm
        .run_module(&t.single_mod("str_index_addr_interned"))
        .expect("interned string IndexAddr loop should not exhaust arena quota");
    assert_eq!(run.exit_value, i64::from(b'x'));

    // Attempting to mutate a TY_STR element via Store must trap fail-closed.
    let (mut t_write, _) = Builder::entry();
    let sw = t_write.str_sym(0);
    let z = t_write.c(0);
    let replacement = t_write.c(i64::from(b'Z'));
    let ptr_w = t_write.i64(OpCode::IndexAddr, sw.raw(), z.raw(), 0);
    t_write.unit(OpCode::Store, ptr_w.raw(), replacement.raw(), 0);
    t_write.ret(z.raw());
    assert_eq!(
        vm.run_module(&t_write.single_mod("str_index_addr_immutable_store")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // IndexAddr at idx == s.len() on TY_STR must also trap with BOUNDS_FAULT.
    let (mut t_oob, _) = Builder::entry();
    let so = t_oob.str_sym(0);
    let end_idx = t_oob.c(4096);
    let ptr_o = t_oob.i64(OpCode::IndexAddr, so.raw(), end_idx.raw(), 0);
    t_oob.ret(ptr_o.raw());
    assert_eq!(
        vm.run_module(&t_oob.single_mod("str_index_addr_eq_len")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );
}

#[test]
fn p1_index_addr_rejects_idx_eq_len_and_blocks_subslice_escape() {
    let vm = UpqVm::new();

    // Case 1: IndexAddr(arr, len) where arr has len 3 must trap BOUNDS_FAULT.
    let (mut t1, _) = Builder::entry();
    let c10 = t1.c(10);
    let c20 = t1.c(20);
    let c30 = t1.c(30);
    let arr = t1.i64(OpCode::ArrayNew, c10.raw(), c20.raw(), c30.raw());
    let idx_eq_len = t1.c(3);
    let ptr = t1.i64(OpCode::IndexAddr, arr.raw(), idx_eq_len.raw(), 0);
    t1.ret(ptr.raw());
    assert_eq!(
        vm.run_module(&t1.single_mod("index_addr_eq_len_array")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 2: Subslice [10, 20] from [10, 20, 30]; IndexAddr(sub, 2) must trap BOUNDS_FAULT
    // instead of forming a pointer to sibling element 30.
    let (mut t2, _) = Builder::entry();
    let a10 = t2.c(10);
    let a20 = t2.c(20);
    let a30 = t2.c(30);
    let arr2 = t2.i64(OpCode::ArrayNew, a10.raw(), a20.raw(), a30.raw());
    let zero = t2.c(0);
    let two = t2.c(2);
    let base0 = t2.i64(OpCode::IndexAddr, arr2.raw(), zero.raw(), 0);
    let sub = t2.i64(OpCode::SliceNew, base0.raw(), two.raw(), 0);
    let bad_ptr = t2.i64(OpCode::IndexAddr, sub.raw(), two.raw(), 0);
    t2.ret(bad_ptr.raw());
    assert_eq!(
        vm.run_module(&t2.single_mod("index_addr_eq_len_subslice")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 3: Subslice escape via IndexAddr(sub, 0) + SliceNew(ptr, 3) must trap BOUNDS_FAULT
    // because parent_end is 2 even though backing buffer length is 3.
    let (mut t3, _) = Builder::entry();
    let b10 = t3.c(10);
    let b20 = t3.c(20);
    let b30 = t3.c(30);
    let arr3 = t3.i64(OpCode::ArrayNew, b10.raw(), b20.raw(), b30.raw());
    let z3 = t3.c(0);
    let len2 = t3.c(2);
    let len3 = t3.c(3);
    let p0 = t3.i64(OpCode::IndexAddr, arr3.raw(), z3.raw(), 0);
    let sub3 = t3.i64(OpCode::SliceNew, p0.raw(), len2.raw(), 0);
    let sub_p0 = t3.i64(OpCode::IndexAddr, sub3.raw(), z3.raw(), 0);
    let escaped = t3.i64(OpCode::SliceNew, sub_p0.raw(), len3.raw(), 0);
    t3.ret(escaped.raw());
    assert_eq!(
        vm.run_module(&t3.single_mod("subslice_escape_via_slice_new")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 4: Valid subslice [20, 30] from [10, 20, 30] still works cleanly.
    let (mut t4, _) = Builder::entry();
    let d10 = t4.c(10);
    let d20 = t4.c(20);
    let d30 = t4.c(30);
    let arr4 = t4.i64(OpCode::ArrayNew, d10.raw(), d20.raw(), d30.raw());
    let i0 = t4.c(0);
    let i1 = t4.c(1);
    let l2 = t4.c(2);
    let p1 = t4.i64(OpCode::IndexAddr, arr4.raw(), i1.raw(), 0);
    let sub4 = t4.i64(OpCode::SliceNew, p1.raw(), l2.raw(), 0);
    let e0 = t4.i64(OpCode::SliceGet, sub4.raw(), i0.raw(), 0);
    let e1 = t4.i64(OpCode::SliceGet, sub4.raw(), i1.raw(), 0);
    let sum = t4.i64(OpCode::IAdd, e0.raw(), e1.raw(), 0);
    t4.ret(sum.raw());
    let ok = vm
        .run_module(&t4.single_mod("valid_subslice_sum"))
        .expect("valid subslice should succeed");
    assert_eq!(ok.exit_value, 50);
}

#[test]
fn p1_memcopy_fails_closed_on_invalid_handles_and_oob_count() {
    let vm = UpqVm::new();

    // Case 1: Invalid destination handle must trap BOUNDS_FAULT instead of silently returning 0.
    let (mut t1, _) = Builder::entry();
    let c1 = t1.c(33);
    let c2 = t1.c(44);
    let bad_dst = t1.c(999);
    let src = t1.i64(OpCode::ArrayNew, c1.raw(), c2.raw(), NodeId::NONE.raw());
    let res = t1.i64(OpCode::MemCopy, bad_dst.raw(), src.raw(), 0);
    t1.ret(res.raw());
    assert_eq!(
        vm.run_module(&t1.single_mod("memcopy_invalid_dst")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 2: Invalid source handle must trap BOUNDS_FAULT.
    let (mut t2, _) = Builder::entry();
    let d1 = t2.c(0);
    let d2 = t2.c(0);
    let dst = t2.i64(OpCode::ArrayNew, d1.raw(), d2.raw(), NodeId::NONE.raw());
    let bad_src = t2.c(1234);
    let res2 = t2.i64(OpCode::MemCopy, dst.raw(), bad_src.raw(), 0);
    t2.ret(res2.raw());
    assert_eq!(
        vm.run_module(&t2.single_mod("memcopy_invalid_src")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 3: Explicit copy count exceeding slice length must trap BOUNDS_FAULT.
    let (mut t3, _) = Builder::entry();
    let z = t3.c(0);
    let a = t3.c(10);
    let b = t3.c(20);
    let dst3 = t3.i64(OpCode::ArrayNew, z.raw(), z.raw(), NodeId::NONE.raw());
    let src3 = t3.i64(OpCode::ArrayNew, a.raw(), b.raw(), NodeId::NONE.raw());
    let oob_count = t3.c(5);
    let res3 = t3.i64(OpCode::MemCopy, dst3.raw(), src3.raw(), oob_count.raw());
    t3.ret(res3.raw());
    assert_eq!(
        vm.run_module(&t3.single_mod("memcopy_oob_count")),
        Err(VmError::Trap(BOUNDS_FAULT))
    );

    // Case 4: Valid MemCopy copies both elements deterministically.
    let (mut t4, _) = Builder::entry();
    let z4 = t4.c(0);
    let i1 = t4.c(1);
    let v1 = t4.c(33);
    let v2 = t4.c(44);
    let dst4 = t4.i64(OpCode::ArrayNew, z4.raw(), z4.raw(), NodeId::NONE.raw());
    let src4 = t4.i64(OpCode::ArrayNew, v1.raw(), v2.raw(), NodeId::NONE.raw());
    t4.unit(OpCode::MemCopy, dst4.raw(), src4.raw(), 0);
    let r0 = t4.i64(OpCode::SliceGet, dst4.raw(), z4.raw(), 0);
    let r1 = t4.i64(OpCode::SliceGet, dst4.raw(), i1.raw(), 0);
    let total = t4.i64(OpCode::IAdd, r0.raw(), r1.raw(), 0);
    t4.ret(total.raw());
    let ok = vm
        .run_module(&t4.single_mod("memcopy_valid"))
        .expect("valid MemCopy should succeed");
    assert_eq!(ok.exit_value, 77);
}
