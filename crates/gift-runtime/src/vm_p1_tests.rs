// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `vm` (part 1).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

pub(super) fn temp_sandbox_dir(tag: &str) -> PathBuf {
    let id = SANDBOX_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "gift_runtime_host_test_{}_{}_{}",
        tag,
        std::process::id(),
        id
    ));
    std::fs::create_dir_all(&dir).expect("create temp sandbox dir");
    dir
}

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

pub(super) fn ext_node(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
    UpqNode::new(op, meta(OperandEnc::ExtSlice), NodeFlags::EMPTY, a, b, c)
}

pub(super) fn sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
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

pub(super) struct Tb(pub(super) CfgBuilder);

impl Tb {
    pub(super) fn new() -> Self {
        Self(CfgBuilder::new())
    }
    pub(super) fn entry() -> (Self, BlockId) {
        let mut t = Self::new();
        let bb = t.0.new_block();
        t.0.switch_to_block(bb);
        (t, bb)
    }
    pub(super) fn c(&mut self, val: i64) -> NodeId {
        let n = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        );
        self.0.emit(n, TY_I64, DebugSpan::DUMMY)
    }
    pub(super) fn i64(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.0
            .emit(inline_node(op, a, b, c), TY_I64, DebugSpan::DUMMY)
    }
    pub(super) fn bool(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.0
            .emit(inline_node(op, a, b, c), TY_BOOL, DebugSpan::DUMMY)
    }
    pub(super) fn unit(&mut self, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        self.0
            .emit(inline_node(op, a, b, c), TY_UNIT, DebugSpan::DUMMY)
    }
    pub(super) fn ret(&mut self, raw: u32) {
        self.unit(OpCode::Return, raw, 0, 0);
    }
    pub(super) fn call_ext(&mut self, fn_id: u64, args: &[u32], is_unit: bool) -> NodeId {
        let (off, len) = self.0.push_ext_operands(args);
        let ty = if is_unit { TY_UNIT } else { TY_I64 };
        self.0.emit(
            ext_node(OpCode::Call, fn_id as u32, off, len),
            ty,
            DebugSpan::DUMMY,
        )
    }
    pub(super) fn agg(&mut self, op: OpCode, fields: &[u32]) -> NodeId {
        let (off, len) = self.0.push_ext_operands(fields);
        self.0
            .emit(ext_node(op, off, len, 0), TY_UNIT, DebugSpan::DUMMY)
    }
    pub(super) fn single_mod(self, name: &str, set_entry: bool) -> UpqModule {
        let mut m = UpqModule::new(name);
        m.fn_sigs.push(sig(1, "main", 0));
        m.functions.push(self.0.finish(1, 1));
        if set_entry {
            m.entry_fn_id = Some(1);
        }
        m
    }
}

pub(super) fn one_bb_mod(name: &str, build: impl FnOnce(&mut Tb, BlockId)) -> UpqModule {
    let (mut t, bb) = Tb::entry();
    build(&mut t, bb);
    t.single_mod(name, false)
}

#[test]
fn executes_arithmetic_and_bitwise_operations() {
    // (((10 + 25) - 5) * 4 / 3 % 11) negated, then ((-7 & 0xFF) | 0x100) ^ 0x05 == 508
    let (mut t, _) = Tb::entry();
    let [c10, c25, c5, c4, c3, c11, cmask, cbit, cxor] =
        [10, 25, 5, 4, 3, 11, 0xFF, 0x100, 0x05].map(|v| t.c(v));
    let v = t.i64(OpCode::IAdd, c10.raw(), c25.raw(), 0);
    let v = t.i64(OpCode::ISub, v.raw(), c5.raw(), 0);
    let v = t.i64(OpCode::IMul, v.raw(), c4.raw(), 0);
    let v = t.i64(OpCode::IDivS, v.raw(), c3.raw(), 0);
    let v = t.i64(OpCode::IRemS, v.raw(), c11.raw(), 0);
    let v = t.i64(OpCode::INeg, v.raw(), 0, 0);
    let v = t.i64(OpCode::BitAnd, v.raw(), cmask.raw(), 0);
    let v = t.i64(OpCode::BitOr, v.raw(), cbit.raw(), 0);
    let v = t.i64(OpCode::BitXor, v.raw(), cxor.raw(), 0);
    t.ret(v.raw());

    let mut module = t.single_mod("arith_test", true);
    module.intern_default_types();
    let res = UpqVm::new().run_module(&module).expect("arith run failed");
    assert_eq!(res.exit_value, 508);
    assert!(res.stdout.is_empty());
    assert_eq!(res.steps, 19);
}

#[test]
fn detects_div_by_zero_and_checked_overflow() {
    let vm = UpqVm::new();
    for (name, op, lhs_v, rhs_opt, expected) in [
        ("div0", OpCode::IDivS, 42, Some(0), VmError::DivByZero),
        (
            "ovf_add",
            OpCode::IAdd,
            i64::MAX,
            Some(1),
            VmError::IntOverflow,
        ),
        (
            "ovf_div",
            OpCode::IDivS,
            i64::MIN,
            Some(-1),
            VmError::IntOverflow,
        ),
        (
            "ovf_neg",
            OpCode::INeg,
            i64::MIN,
            None,
            VmError::IntOverflow,
        ),
    ] {
        let m = one_bb_mod(name, |t, _| {
            let lhs = t.c(lhs_v);
            let rhs_raw = rhs_opt.map_or(0, |r| t.c(r).raw());
            let out = t.i64(op, lhs.raw(), rhs_raw, 0);
            t.ret(out.raw());
        });
        assert_eq!(vm.run_module(&m), Err(expected));
    }
}
