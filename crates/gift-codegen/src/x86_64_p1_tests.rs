// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `x86_64` (part 1).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{BlockId, MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

pub(super) fn pure_meta() -> NodeMeta {
    NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    )
}

pub(super) fn emit_const(cfg: &mut CfgBuilder, v: u64) -> NodeId {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            flags,
            v,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32) -> NodeId {
    emit_pure3(cfg, op, a, b, 0)
}

pub(super) fn emit_pure3(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    cfg.emit(
        UpqNode::new(op, pure_meta(), flags, a, b, c),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_call(cfg: &mut CfgBuilder, callee: u32, a: u32, b: u32) -> NodeId {
    cfg.emit(
        UpqNode::new(OpCode::Call, pure_meta(), NodeFlags::EMPTY, callee, a, b),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

pub(super) fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) {
    let meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
    cfg.emit(
        UpqNode::new(op, meta, flags, a, b, c),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
}

pub(super) fn emit_branch(
    cfg: &mut CfgBuilder,
    from: BlockId,
    cond: NodeId,
    then_b: BlockId,
    else_b: BlockId,
) {
    emit_term(cfg, OpCode::Branch, cond.raw(), then_b.raw(), else_b.raw());
    cfg.add_edge(from, then_b);
    cfg.add_edge(from, else_b);
}

pub(super) fn make_sig(fn_def_id: u64, name: &str, param_count: u16) -> IrFnSig {
    IrFnSig {
        fn_def_id,
        name: String::from(name),
        param_count: u32::from(param_count),
        param_types: vec![TY_I64; param_count as usize],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    }
}

pub(super) fn make_module(
    name: &str,
    entry_id: u64,
    fns: Vec<(IrFnSig, UpqFunctionArena)>,
) -> UpqModule {
    let mut module = UpqModule::new(name);
    module.intern_default_types();
    for (sig, arena) in fns {
        module.fn_sigs.push(sig);
        module.functions.push(arena);
    }
    module.entry_fn_id = Some(entry_id);
    module
}

pub(super) fn build_inc_helper(fn_id: u64) -> UpqFunctionArena {
    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let x = emit_pure(&mut cfg, OpCode::Param, 0, 0);
    let c1 = emit_const(&mut cfg, 1);
    let sum = emit_pure(&mut cfg, OpCode::IAdd, x.raw(), c1.raw());
    emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);
    cfg.finish(fn_id, 1)
}

pub(super) fn asm_bytes(f: impl FnOnce(&mut X86Asm)) -> Vec<u8> {
    let mut asm = X86Asm::new();
    f(&mut asm);
    asm.finish(0).expect("snippet finish").code
}

pub(super) fn lower_single_sysv(
    module: &UpqModule,
    arena: &UpqFunctionArena,
) -> (usize, CompiledX86Image) {
    let mut asm = X86Asm::new();
    let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
    let fn_labels = BTreeMap::from([(arena.fn_def_id, fn_lbl)]);
    lower_function(
        &mut asm,
        module,
        arena,
        X86Abi::SysV,
        fn_lbl,
        &fn_labels,
        print_lbl,
        trap_lbl,
    )
    .expect("single-function lowering must succeed");
    let fixup_count = asm.fixups.len();
    asm.bind_label(print_lbl);
    asm.bind_label(trap_lbl);
    (fixup_count, asm.finish(0).expect("fixups must resolve"))
}

#[test]
fn x86_asm_encodes_core_instructions_and_rel32_fixups() {
    let mut asm = X86Asm::new();
    let target = asm.new_label();
    asm.endbr64();
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    asm.mov_ri64(Reg::Rax, 42);
    asm.mov_store_rbp(-8, Reg::Rax);
    asm.mov_load_rbp(Reg::Rcx, -8);
    asm.add_rr(Reg::Rax, Reg::Rcx);
    asm.cmp_rr(Reg::Rax, Reg::Rcx);
    asm.setcc_al(Cc::G);
    asm.movzx_rax_al();
    asm.jmp(target);
    asm.ud2();
    asm.bind_label(target);
    asm.pop(Reg::Rbp);
    asm.ret();

    let img = asm.finish(0).expect("label fixup must resolve");
    assert_eq!(&img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
    assert_eq!(img.code[4], 0x55);
    assert_eq!(&img.code[5..8], &[0x48, 0x89, 0xE5]);
    assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
    assert!(img.iat_fixups.is_empty());
}

#[test]
fn compile_win64_records_all_three_iat_fixup_slots() {
    let mut cfg = CfgBuilder::new();
    let b0 = cfg.new_block();
    cfg.switch_to_block(b0);
    let c = emit_const(&mut cfg, 7);
    emit_term(&mut cfg, OpCode::Return, c.raw(), 0, 0);
    let module = make_module(
        "win64_demo",
        1,
        vec![(make_sig(1, "main", 0), cfg.finish(1, 1))],
    );

    let img = compile_upq_module_x86_64(&module, X86Abi::Win64).expect("win64 codegen");
    assert_eq!(img.entry_offset, 0);
    let slots: Vec<u8> = img.iat_fixups.iter().map(|&(_, s)| s).collect();
    for expected in [
        IAT_SLOT_EXIT_PROCESS,
        IAT_SLOT_GET_STD_HANDLE,
        IAT_SLOT_WRITE_FILE,
    ] {
        assert!(slots.contains(&expected));
    }
}
