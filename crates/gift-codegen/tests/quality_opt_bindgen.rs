// SPDX-License-Identifier: MPL-2.0
//! Integration tests for GPQ-SSA optimization (`gift_ir::opt`),
//! linear-scan register allocation (`gift_codegen::regalloc`), and Rust 2024
//! `GFABI1` host-interop bindgen (`gift_codegen::rust_bindgen`).

#![forbid(unsafe_code)]

use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::regalloc::{
    ALLOCATABLE_REGS, CALLEE_SAVED_REGS, LiveInterval, Location, RegAllocPlan, allocate_registers,
    compute_live_intervals,
};
use gift_codegen::rust_bindgen::{emit_rust_2024_interop, has_balanced_braces};
use gift_ir::module::{
    CfgBuilder, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_I64, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::opt::optimize_module;
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

fn emit_const_i64(builder: &mut CfgBuilder, value: i64) -> NodeId {
    builder.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            value.cast_unsigned(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn emit_pure_binop(builder: &mut CfgBuilder, op: OpCode, lhs: NodeId, rhs: NodeId) -> NodeId {
    builder.emit(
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
        ),
        TY_I64,
        DebugSpan::DUMMY,
    )
}

fn emit_return(builder: &mut CfgBuilder, value: NodeId) -> NodeId {
    builder.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            value.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    )
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle))
}

fn assert_no_register_interference(intervals: &[LiveInterval], plan: &RegAllocPlan) {
    for (i, iv_a) in intervals.iter().enumerate() {
        let Some(Location::Reg(reg_a)) = plan.locations[iv_a.node_id as usize] else {
            continue;
        };
        for iv_b in &intervals[i + 1..] {
            if iv_b.start > iv_a.end {
                break;
            }
            if iv_a.start <= iv_b.end
                && iv_b.start <= iv_a.end
                && let Some(Location::Reg(reg_b)) = plan.locations[iv_b.node_id as usize]
            {
                assert_ne!(
                    reg_a, reg_b,
                    "overlapping intervals {:?} and {:?} must not share hardware register {}",
                    iv_a, iv_b, reg_a
                );
            }
        }
    }
}

/// Constructs `fn main() -> I64` with foldable `10 + 32` and unreachable dead pure nodes.
fn build_const_fold_and_dce_module() -> (UpqModule, NodeId, [NodeId; 3]) {
    const MAIN_FN_ID: u64 = 1;

    let mut module = UpqModule::new("opt_const_fold_dce");
    module.intern_default_types();

    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let c10 = emit_const_i64(&mut builder, 10);
    let c32 = emit_const_i64(&mut builder, 32);
    let sum = emit_pure_binop(&mut builder, OpCode::IAdd, c10, c32);

    // Dead pure subgraph that must be eliminated by DCE.
    let dead_lhs = emit_const_i64(&mut builder, 999);
    let dead_rhs = emit_const_i64(&mut builder, 1001);
    let dead_prod = emit_pure_binop(&mut builder, OpCode::IMul, dead_lhs, dead_rhs);

    emit_return(&mut builder, sum);

    let arena = builder.finish(MAIN_FN_ID, 0);
    assert!(
        arena.validate(),
        "pre-optimization UpqFunctionArena must pass structural validation"
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: MAIN_FN_ID,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(arena);
    module.entry_fn_id = Some(MAIN_FN_ID);

    (module, sum, [dead_lhs, dead_rhs, dead_prod])
}

/// Builds a multi-op arithmetic function with low simultaneous live pressure.
fn build_multi_op_arithmetic_arena() -> UpqFunctionArena {
    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let c1 = emit_const_i64(&mut builder, 7);
    let c2 = emit_const_i64(&mut builder, 5);
    let mut acc = emit_pure_binop(&mut builder, OpCode::IAdd, c1, c2);

    let ops = [
        (OpCode::IMul, 3),
        (OpCode::ISub, 4),
        (OpCode::IAdd, 19),
        (OpCode::BitXor, 0x5A),
        (OpCode::IAdd, 11),
        (OpCode::IMul, 2),
        (OpCode::ISub, 9),
        (OpCode::IAdd, 6),
    ];

    for (op, rhs_val) in ops {
        let rhs = emit_const_i64(&mut builder, rhs_val);
        acc = emit_pure_binop(&mut builder, op, acc, rhs);
    }

    emit_return(&mut builder, acc);
    let arena = builder.finish(10, 0);
    assert!(
        arena.validate(),
        "multi-op arithmetic arena must pass structural validation"
    );
    arena
}

/// Builds a function with 12 simultaneously live values to exercise spilling past 9 registers.
fn build_high_pressure_spill_arena() -> UpqFunctionArena {
    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let mut live_vals = Vec::with_capacity(12);
    for idx in 1..=12_i64 {
        live_vals.push(emit_const_i64(&mut builder, idx * 10));
    }

    let mut acc = emit_pure_binop(&mut builder, OpCode::IAdd, live_vals[0], live_vals[1]);
    for &val in &live_vals[2..] {
        acc = emit_pure_binop(&mut builder, OpCode::IAdd, acc, val);
    }

    emit_return(&mut builder, acc);
    let arena = builder.finish(11, 0);
    assert!(
        arena.validate(),
        "high-pressure spill arena must pass structural validation"
    );
    arena
}

/// Builds a representative `UpqModule` with custom types, effects, contracts, and functions.
fn build_rust_bindgen_module() -> UpqModule {
    const TY_LEDGER_ENTRY: TypeId = TypeId(10);
    const TY_VAULT_TOKEN: TypeId = TypeId(11);
    const TY_SECRET_KEY: TypeId = TypeId(12);

    let mut module = UpqModule::new("ledger_vault");
    module.intern_default_types();

    module.types.push(IrTypeInfo {
        id: TY_LEDGER_ENTRY,
        name: String::from("LedgerEntry"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 2,
        size_bytes: 16,
        align_bytes: 8,
    });
    module.types.push(IrTypeInfo {
        id: TY_VAULT_TOKEN,
        name: String::from("VaultToken"),
        is_copy: false,
        is_linear: true,
        is_secret: false,
        field_count: 0,
        size_bytes: 0,
        align_bytes: 1,
    });
    module.types.push(IrTypeInfo {
        id: TY_SECRET_KEY,
        name: String::from("SecretKey"),
        is_copy: false,
        is_linear: false,
        is_secret: true,
        field_count: 1,
        size_bytes: 32,
        align_bytes: 8,
    });

    module.effect_names.push(String::from("LedgerWrite"));
    module.effect_names.push(String::from("AuditLog"));

    module.contracts.push(ContractDef {
        kind: String::from("invariant"),
        name: None,
        expr_src: String::from("total_balance >= 0"),
    });
    module.contracts.push(ContractDef {
        kind: String::from("requires"),
        name: Some(String::from("commit_transfer")),
        expr_src: String::from("arg1 > 0"),
    });

    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);
    let zero = emit_const_i64(&mut builder, 0);
    emit_return(&mut builder, zero);
    let stub_arena = builder.finish(100, 1);
    assert!(stub_arena.validate());

    module.fn_sigs.push(IrFnSig {
        fn_def_id: 100,
        name: String::from("compute_fee"),
        param_count: 1,
        param_types: vec![TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: 101,
        name: String::from("commit_transfer"),
        param_count: 2,
        param_types: vec![TY_LEDGER_ENTRY, TY_U64],
        ret_type: TY_BOOL,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: vec![0, 1],
        unwind_tier: UnwindTier::TypedErr,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: 102,
        name: String::from("verify_secret"),
        param_count: 1,
        param_types: vec![TY_SECRET_KEY],
        ret_type: TY_BOOL,
        zone: ZoneTag::ZoneC,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::HostPanic,
    });

    module.functions.push(stub_arena);
    module.entry_fn_id = Some(100);
    module
}

#[test]
fn opt_folds_10_plus_32_and_eliminates_dead_pure_nodes_with_valid_elf64_and_pe64() {
    let (mut module, sum_id, dead_ids) = build_const_fold_and_dce_module();

    let stats = optimize_module(&mut module);
    assert!(
        stats.folded_constants >= 1,
        "expected constant folding to fold 10 + 32, got stats: {:?}",
        stats
    );
    assert!(
        stats.eliminated_dead_nodes >= 3,
        "expected DCE to eliminate dead pure nodes, got stats: {:?}",
        stats
    );
    assert!(
        module.functions[0].validate(),
        "post-optimization UpqFunctionArena must remain structurally valid"
    );

    let folded_sum = module.functions[0].nodes[sum_id.index()];
    assert_eq!(
        folded_sum.opcode(),
        Some(OpCode::ConstInt),
        "10 + 32 node must fold into OpCode::ConstInt"
    );
    assert_eq!(
        folded_sum.imm64(),
        Some(42),
        "folded constant value for 10 + 32 must equal 42"
    );

    for dead_id in dead_ids {
        let dead_node = module.functions[0].nodes[dead_id.index()];
        assert_eq!(
            dead_node.opcode(),
            Some(OpCode::Nop),
            "dead pure node {:?} must be rewritten in-place to OpCode::Nop",
            dead_id
        );
        assert_ne!(
            dead_node.flags & NodeFlags::IS_DEAD_OR_ERASED,
            0,
            "eliminated node {:?} must carry NodeFlags::IS_DEAD_OR_ERASED",
            dead_id
        );
    }

    // Verify Linux x86-64 ELF64 binary emission succeeds on the optimized module.
    let elf = compile_upq_to_linux_elf64(&module)
        .expect("compile_upq_to_linux_elf64 must emit a valid ELF64 binary after optimization");
    assert!(
        elf.len() >= 120,
        "ELF64 image must include ELF header, program header, and machine code"
    );
    assert_eq!(&elf[0..4], b"\x7fELF", "ELF magic bytes mismatch");
    assert_eq!(elf[4], 2, "ELF class must be ELFCLASS64 (2)");
    assert_eq!(elf[5], 1, "ELF data encoding must be little-endian (1)");
    assert_eq!(
        u16::from_le_bytes([elf[16], elf[17]]),
        2,
        "ELF e_type must be ET_EXEC (2)"
    );
    assert_eq!(
        u16::from_le_bytes([elf[18], elf[19]]),
        62,
        "ELF e_machine must be EM_X86_64 (62)"
    );
    let e_entry = u64::from_le_bytes([
        elf[24], elf[25], elf[26], elf[27], elf[28], elf[29], elf[30], elf[31],
    ]);
    assert!(
        e_entry >= 0x0040_0000,
        "ELF e_entry must point into loadable virtual address space"
    );

    // Verify Windows x86-64 PE32+ binary emission succeeds on the optimized module.
    let pe = compile_upq_to_windows_pe64(&module).expect(
        "compile_upq_to_windows_pe64 must emit a valid PE32+ executable after optimization",
    );
    assert!(
        pe.len() >= 0x100,
        "PE32+ image must include DOS, COFF, Optional, and section headers"
    );
    assert_eq!(&pe[0..2], b"MZ", "DOS header magic must be MZ");
    let pe_off = u32::from_le_bytes([pe[0x3C], pe[0x3D], pe[0x3E], pe[0x3F]]) as usize;
    assert!(
        pe_off + 26 <= pe.len(),
        "e_lfanew must point inside PE image"
    );
    assert_eq!(
        &pe[pe_off..pe_off + 4],
        b"PE\0\0",
        "NT signature must be PE\\0\\0"
    );
    assert_eq!(
        u16::from_le_bytes([pe[pe_off + 4], pe[pe_off + 5]]),
        0x8664,
        "COFF machine must be IMAGE_FILE_MACHINE_AMD64 (0x8664)"
    );
    assert_eq!(
        u16::from_le_bytes([pe[pe_off + 24], pe[pe_off + 25]]),
        0x020B,
        "Optional header magic must be PE32+ (0x020B)"
    );
    assert!(
        contains_ascii_case_insensitive(&pe, b"kernel32.dll"),
        "PE32+ import table must reference kernel32.dll"
    );
    assert!(
        contains_subslice(&pe, b"ExitProcess"),
        "PE32+ import table must reference ExitProcess"
    );
}

#[test]
fn regalloc_multi_op_arithmetic_achieves_at_least_80_pct_hit_rate() {
    let arena = build_multi_op_arithmetic_arena();
    let intervals = compute_live_intervals(&arena);
    let plan = allocate_registers(&arena);

    assert_eq!(plan.locations.len(), arena.nodes.len());
    assert!(
        plan.total_values >= 10,
        "multi-op arithmetic arena should produce at least 10 SSA values, got {}",
        plan.total_values
    );
    assert!(
        plan.register_hit_rate_pct() >= 80,
        "expected >= 80% register hit rate on multi-op arithmetic, got {}% ({}/{})",
        plan.register_hit_rate_pct(),
        plan.register_assigned,
        plan.total_values
    );
    assert_eq!(
        plan.spill_slots, 0,
        "sequential multi-op arithmetic should not require stack spills"
    );

    for loc in plan.locations.iter().flatten() {
        if let Location::Reg(reg) = *loc {
            assert!(
                ALLOCATABLE_REGS.contains(&reg),
                "allocated register {reg} must belong to ALLOCATABLE_REGS"
            );
        }
    }

    assert_no_register_interference(&intervals, &plan);
}

#[test]
fn regalloc_spills_cleanly_when_more_than_nine_values_simultaneously_live() {
    let arena = build_high_pressure_spill_arena();
    let intervals = compute_live_intervals(&arena);
    let plan = allocate_registers(&arena);

    assert_eq!(plan.locations.len(), arena.nodes.len());
    assert!(
        plan.spill_slots >= 3,
        "12 simultaneously live values over 9 registers must spill at least 3 slots, got {}",
        plan.spill_slots
    );

    let mut reg_count = 0usize;
    let mut spill_count = 0usize;
    for iv in &intervals {
        match plan.locations[iv.node_id as usize] {
            Some(Location::Reg(reg)) => {
                assert!(
                    ALLOCATABLE_REGS.contains(&reg),
                    "allocated register {reg} must belong to ALLOCATABLE_REGS"
                );
                reg_count += 1;
            }
            Some(Location::SpillSlot(slot)) => {
                assert!(
                    slot < plan.spill_slots,
                    "spill slot {slot} must be strictly less than spill_slots ({})",
                    plan.spill_slots
                );
                spill_count += 1;
            }
            None => panic!(
                "live value node {} must receive either a register or spill slot",
                iv.node_id
            ),
        }
    }

    assert_eq!(reg_count, plan.register_assigned);
    assert_eq!(reg_count + spill_count, plan.total_values);
    assert!(
        !plan.used_callee_saved.is_empty(),
        "high-pressure allocation must track used callee-saved registers"
    );
    for &reg in &plan.used_callee_saved {
        assert!(
            CALLEE_SAVED_REGS.contains(&reg),
            "callee-saved entry {reg} must belong to CALLEE_SAVED_REGS"
        );
    }

    assert_no_register_interference(&intervals, &plan);
}

#[test]
fn rust_bindgen_emits_forbid_unsafe_repr_c_outcome4_abi_and_adapter_trait() {
    let module = build_rust_bindgen_module();
    let emitted = emit_rust_2024_interop(&module);
    let emitted_again = emit_rust_2024_interop(&module);

    assert_eq!(
        emitted, emitted_again,
        "Rust 2024 bindgen emission must be deterministic"
    );
    assert!(
        emitted.starts_with("#![forbid(unsafe_code)]"),
        "generated Rust 2024 interop must start with #![forbid(unsafe_code)]"
    );
    assert!(
        !emitted.contains("unsafe {"),
        "generated Rust 2024 interop must not emit unsafe blocks"
    );
    assert!(
        has_balanced_braces(&emitted),
        "generated Rust 2024 interop must have balanced delimiters"
    );

    // Canonical GFABI1 24-byte Outcome4Abi with explicit 7-byte zero padding.
    assert!(emitted.contains("#[repr(u8)]"));
    assert!(emitted.contains("pub enum Outcome4Tag"));
    assert!(emitted.contains("#[repr(C)]"));
    assert!(emitted.contains("pub struct Outcome4Abi"));
    assert!(emitted.contains("pub _pad: [u8; 7],"));
    assert!(emitted.contains("const _: () = assert!(core::mem::size_of::<Outcome4Abi>() == 24);"));
    assert!(emitted.contains("const _: () = assert!(core::mem::align_of::<Outcome4Abi>() == 8);"));

    // Non-primitive module types lowered to GFABI1 structs.
    assert!(emitted.contains("pub struct LedgerEntry"));
    assert!(emitted.contains("pub struct VaultToken"));
    assert!(emitted.contains("pub struct SecretKey"));

    // Clean Rust 2024 host adapter trait with Zone/Effect/Unwind signatures.
    assert!(emitted.contains("pub trait LedgerVaultHostAdapter"));
    assert!(emitted.contains("fn compute_fee(&self, arg0: i64) -> i64;"));
    assert!(emitted.contains(
        "fn commit_transfer(&mut self, arg0: LedgerEntry, arg1: u64) -> Result<bool, Outcome4Abi>;"
    ));
    assert!(
        emitted
            .contains("fn verify_secret(&mut self, arg0: SecretKey) -> Result<bool, Outcome4Abi>;")
    );
    assert!(emitted.contains("`LedgerWrite`, `AuditLog`"));
    assert!(emitted.contains("total_balance >= 0"));
}
