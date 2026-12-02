// SPDX-License-Identifier: MPL-2.0
//! End-to-End Compiler Algorithm & Multi-Target Parity Suite.
//!
//! Validates the full `gift-ir` + `gift-codegen` optimization, analysis,
//! differential-equivalence, multi-target binary emission, polyglot bindgen,
//! `PersistedCps`, and native SIMD (`AVX2` + `NEON`) pipeline over:
//! - `examples/v1_showcase/01_payment_ledger.gift` (Zone A double-entry ledger)
//! - `examples/v1_showcase/02_fib_compute.gift` (Zone B recursive Fibonacci -> `42`)
//! - An untagged `type` record module (without `#1`/`#2` wire tags) with
//!   4-lane SLP-vectorizable arithmetic
//!
//! Invariants enforced:
//! - `#![forbid(unsafe_code)]`, zero external crates (`std` only)
//! - Zero `HashMap`/`HashSet`/`RandomState` (deterministic `BTreeMap`/`BTreeSet`)
//! - Zero `#[allow(...)]`, clean Rust 2024 passing `clippy --all-targets -- -D warnings`

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use gift_codegen::aarch64::{
    ELF64_A64_TEXT_FILE_OFFSET, ELF64_A64_TEXT_VADDR, EM_AARCH64, emit_elf64_aarch64,
};
use gift_codegen::elf64::{ELF64_TEXT_FILE_OFFSET, ELF64_TEXT_VADDR, compile_upq_to_linux_elf64};
use gift_codegen::macho64::{
    CPU_TYPE_ARM64, MH_EXECUTE, MH_MAGIC_64, emit_macho64_aarch64, validate_macho64,
};
use gift_codegen::pe64::{IMAGE_FILE_MACHINE_AMD64, PE32PLUS_MAGIC, compile_upq_to_windows_pe64};
use gift_codegen::persisted_cps_emit::{
    CpsEmitConfig, check_balanced_delimiters, emit_persisted_cps_rust,
};
use gift_codegen::polyglot_bindgen::{
    emit_python_typing, emit_typescript_dts, emit_wit_interface, has_balanced_delimiters,
};
use gift_codegen::regalloc::{ALLOCATABLE_REGS, allocate_registers};
use gift_codegen::riscv64::{EM_RISCV, emit_elf64_riscv64, validate_elf64_riscv64};
use gift_codegen::rust_bindgen::{emit_rust_2024_interop, has_balanced_braces};
use gift_codegen::rust0_masterpiece::{
    MASTERPIECE_MAX_BPS, MASTERPIECE_RULE_COUNT, VerifiedRangeCert, audit_rust0_masterpiece,
    emit_masterpiece_rust0, emit_single_crate_rust0, verify_three_zone_acyclic_deps,
};
use gift_codegen::simd_native::{emit_slp_packs_a64_neon, emit_slp_packs_x86_avx2};
use gift_codegen::spirv_emit::{
    SPIRV_GENERATOR_GIFT, SPIRV_VERSION_1_6, compile_module_spirv, validate_spirv_binary,
};
use gift_codegen::ssa_graph_color::{
    allocate_registers_irc, build_interference_graph, verify_irc_coloring,
};
use gift_codegen::wasm_emit::{
    WASM_CLIENT_BUDGET_BYTES, WASM_MAGIC, WASM_VERSION, compile_module_wasm32, validate_wasm_binary,
};
use gift_ir::egraph::{EGraphConfig, optimize_module_egraph};
use gift_ir::ipo_inliner::{IpoConfig, inline_small_callees};
use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{
    CfgBuilder, CmpPred, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_I64, TY_UNIT, UpqModule,
};
use gift_ir::opt::optimize_module;
use gift_ir::polyhedral_vec::{SlpWidth, plan_slp_vectorization};
use gift_ir::sccp_gvn_licm::optimize_module_sccp_gvn;
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

/// Real showcase source `01_payment_ledger.gift` embedded at compile time.
const PAYMENT_LEDGER_GIFT_SRC: &str =
    include_str!("../../../examples/v1_showcase/01_payment_ledger.gift");

/// Real showcase source `02_fib_compute.gift` embedded at compile time.
const FIB_COMPUTE_GIFT_SRC: &str =
    include_str!("../../../examples/v1_showcase/02_fib_compute.gift");

/// Untagged `type` record source (no `#1`/`#2` wire tags) for parity testing.
const UNTAGGED_RECORD_GIFT_SRC: &str = "\
type TransferReceipt {
  from_bal: I64
  to_bal: I64
  settled_amount: I64
}

fn scale_add(a: I64, b: I64) -> I64 {
  a + b
}

fn main() -> I64 {
  scale_add(20, 22)
}
";

// ============================================================================
// GPQ-SSA Node Construction Helpers
// ============================================================================

fn emit_const_i64(builder: &mut CfgBuilder, zone: ZoneTag, value: i64) -> NodeId {
    builder.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            zone,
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

fn emit_param(builder: &mut CfgBuilder, zone: ZoneTag, idx: u32, ty: TypeId) -> NodeId {
    builder.emit(
        UpqNode::new(
            OpCode::Param,
            NodeMeta::pack(
                zone,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            idx,
            0,
            0,
        ),
        ty,
        DebugSpan::DUMMY,
    )
}

fn emit_pure_binop(
    builder: &mut CfgBuilder,
    zone: ZoneTag,
    op: OpCode,
    lhs: NodeId,
    rhs: NodeId,
) -> NodeId {
    builder.emit(
        UpqNode::new(
            op,
            NodeMeta::pack(
                zone,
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

fn emit_icmp(
    builder: &mut CfgBuilder,
    zone: ZoneTag,
    pred: CmpPred,
    lhs: NodeId,
    rhs: NodeId,
) -> NodeId {
    builder.emit(
        UpqNode::new(
            OpCode::ICmp,
            NodeMeta::pack(
                zone,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            pred.as_u32(),
        ),
        TY_BOOL,
        DebugSpan::DUMMY,
    )
}

fn emit_call_inline(
    builder: &mut CfgBuilder,
    zone: ZoneTag,
    callee_id: u32,
    args: &[NodeId],
    ty: TypeId,
) -> NodeId {
    let (enc, b, c) = match args {
        [] => (OperandEnc::Inline3, 0, 0),
        [a0] => (OperandEnc::Inline3, a0.raw(), 0),
        [a0, a1] => (OperandEnc::Inline3, a0.raw(), a1.raw()),
        many => {
            let raw_args: Vec<u32> = many.iter().map(|n| n.raw()).collect();
            let (off, len) = builder.push_ext_operands(&raw_args);
            (OperandEnc::ExtSlice, off, len)
        }
    };
    builder.emit(
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(zone, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc),
            NodeFlags::EMPTY,
            callee_id,
            b,
            c,
        ),
        ty,
        DebugSpan::DUMMY,
    )
}

fn emit_branch(
    builder: &mut CfgBuilder,
    zone: ZoneTag,
    cond: NodeId,
    then_bb: BlockId,
    else_bb: BlockId,
) -> NodeId {
    builder.emit(
        UpqNode::new(
            OpCode::Branch,
            NodeMeta::pack(
                zone,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            then_bb.raw(),
            else_bb.raw(),
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    )
}

fn emit_return(builder: &mut CfgBuilder, zone: ZoneTag, value: NodeId) -> NodeId {
    builder.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                zone,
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

// ============================================================================
// Showcase & Untagged-Record UpqModule Builders
// ============================================================================

/// Builds the GPQ-SSA module mirroring `examples/v1_showcase/01_payment_ledger.gift`:
/// - Zone A wire-tagged `Ledger` record (3 `I64` fields, 24 bytes, align 8)
/// - `transfer_to_bal(to_bal, amount) -> I64` small single-block callee (inlined by IPO)
/// - `main() -> I64` computing `transfer_to_bal(250, 150) == 400` with foldable
///   identities and a dead pure subgraph for SCCP/GVN/E-Graph/DCE verification.
fn build_payment_ledger_module() -> UpqModule {
    const TRANSFER_FN_ID: u64 = 1;
    const MAIN_FN_ID: u64 = 2;
    const TY_LEDGER: TypeId = TypeId(6);

    let mut module = UpqModule::new("payment_ledger");
    module.intern_default_types();
    module.types.push(IrTypeInfo {
        id: TY_LEDGER,
        name: String::from("Ledger"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 3,
        size_bytes: 24,
        align_bytes: 8,
    });

    module.contracts.push(ContractDef {
        kind: String::from("always"),
        name: Some(String::from("positive_amount")),
        expr_src: String::from("amount >= 0"),
    });
    module.contracts.push(ContractDef {
        kind: String::from("always"),
        name: Some(String::from("sufficient_funds")),
        expr_src: String::from("ledger.from_bal >= amount"),
    });
    module.contracts.push(ContractDef {
        kind: String::from("never"),
        name: Some(String::from("negative_source")),
        expr_src: String::from("ledger.from_bal - amount < 0"),
    });
    module.contracts.push(ContractDef {
        kind: String::from("keep"),
        name: Some(String::from("conservation_of_money")),
        expr_src: String::from("next.from_bal + next.to_bal == next.total"),
    });

    // fn transfer_to_bal(to_bal: I64, amount: I64) -> I64 { to_bal + amount }
    let mut tb = CfgBuilder::new();
    let t_entry = tb.new_block();
    tb.switch_to_block(t_entry);
    let p_to = emit_param(&mut tb, ZoneTag::ZoneA, 0, TY_I64);
    let p_amt = emit_param(&mut tb, ZoneTag::ZoneA, 1, TY_I64);
    let next_to = emit_pure_binop(&mut tb, ZoneTag::ZoneA, OpCode::IAdd, p_to, p_amt);
    emit_return(&mut tb, ZoneTag::ZoneA, next_to);
    let transfer_arena = tb.finish(TRANSFER_FN_ID, 0);
    assert!(
        transfer_arena.validate(),
        "transfer_to_bal arena must validate"
    );

    // fn main() -> I64 { transfer_to_bal(250, 150) + 0 } -> 400
    let mut mb = CfgBuilder::new();
    let m_entry = mb.new_block();
    mb.switch_to_block(m_entry);
    let initial_to = emit_const_i64(&mut mb, ZoneTag::ZoneA, 250);
    let amount = emit_const_i64(&mut mb, ZoneTag::ZoneA, 150);
    let settled = emit_call_inline(&mut mb, ZoneTag::ZoneA, 1, &[initial_to, amount], TY_I64);
    let zero = emit_const_i64(&mut mb, ZoneTag::ZoneA, 0);
    let normalized = emit_pure_binop(&mut mb, ZoneTag::ZoneA, OpCode::IAdd, settled, zero);
    // Dead pure computation eliminated by DCE.
    let dead_a = emit_const_i64(&mut mb, ZoneTag::ZoneA, 1000);
    let dead_b = emit_const_i64(&mut mb, ZoneTag::ZoneA, 1250);
    let _dead_sum = emit_pure_binop(&mut mb, ZoneTag::ZoneA, OpCode::IAdd, dead_a, dead_b);
    emit_return(&mut mb, ZoneTag::ZoneA, normalized);
    let main_arena = mb.finish(MAIN_FN_ID, 0);
    assert!(
        main_arena.validate(),
        "payment_ledger main arena must validate"
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: TRANSFER_FN_ID,
        name: String::from("transfer_to_bal"),
        param_count: 2,
        param_types: vec![TY_I64, TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: MAIN_FN_ID,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(transfer_arena);
    module.functions.push(main_arena);
    module.entry_fn_id = Some(MAIN_FN_ID);
    module
}

/// Builds the GPQ-SSA module mirroring `examples/v1_showcase/02_fib_compute.gift`:
/// - `add_pair(a: I64, b: I64) -> I64` (small single-block callee, inlined by IPO)
/// - `fib(n: I64) -> I64` (recursive SCC, safely skipped by IPO cycle detection)
/// - `main() -> I64` computing `add_pair(fib(8), fib(8)) == 42` with algebraic
///   identities `(x + 0) * 1` and dead pure nodes for SCCP/GVN/E-Graph/DCE.
fn build_fib_compute_module() -> UpqModule {
    const ADD_PAIR_FN_ID: u64 = 1;
    const FIB_FN_ID: u64 = 2;
    const MAIN_FN_ID: u64 = 3;

    let mut module = UpqModule::new("fib_compute");
    module.intern_default_types();

    // fn add_pair(a: I64, b: I64) -> I64 { a + b }
    let mut ab = CfgBuilder::new();
    let a_entry = ab.new_block();
    ab.switch_to_block(a_entry);
    let p_a = emit_param(&mut ab, ZoneTag::ZoneB, 0, TY_I64);
    let p_b = emit_param(&mut ab, ZoneTag::ZoneB, 1, TY_I64);
    let pair_sum = emit_pure_binop(&mut ab, ZoneTag::ZoneB, OpCode::IAdd, p_a, p_b);
    emit_return(&mut ab, ZoneTag::ZoneB, pair_sum);
    let add_pair_arena = ab.finish(ADD_PAIR_FN_ID, 0);
    assert!(add_pair_arena.validate(), "add_pair arena must validate");

    // fn fib(n: I64) -> I64 { when n <= 1 { n } else { add_pair(fib(n - 1), fib(n - 2)) } }
    let mut fb = CfgBuilder::new();
    let f_entry = fb.new_block();
    let f_base = fb.new_block();
    let f_rec = fb.new_block();
    fb.add_edge(f_entry, f_base);
    fb.add_edge(f_entry, f_rec);

    fb.switch_to_block(f_entry);
    let p_n = emit_param(&mut fb, ZoneTag::ZoneB, 0, TY_I64);
    let c1_cmp = emit_const_i64(&mut fb, ZoneTag::ZoneB, 1);
    let cond = emit_icmp(&mut fb, ZoneTag::ZoneB, CmpPred::LeS, p_n, c1_cmp);
    emit_branch(&mut fb, ZoneTag::ZoneB, cond, f_base, f_rec);

    fb.switch_to_block(f_base);
    emit_return(&mut fb, ZoneTag::ZoneB, p_n);

    fb.switch_to_block(f_rec);
    let c1 = emit_const_i64(&mut fb, ZoneTag::ZoneB, 1);
    let c2 = emit_const_i64(&mut fb, ZoneTag::ZoneB, 2);
    let n_m1 = emit_pure_binop(&mut fb, ZoneTag::ZoneB, OpCode::ISub, p_n, c1);
    let n_m2 = emit_pure_binop(&mut fb, ZoneTag::ZoneB, OpCode::ISub, p_n, c2);
    let f1 = emit_call_inline(&mut fb, ZoneTag::ZoneB, 2, &[n_m1], TY_I64);
    let f2 = emit_call_inline(&mut fb, ZoneTag::ZoneB, 2, &[n_m2], TY_I64);
    let combined = emit_call_inline(&mut fb, ZoneTag::ZoneB, 1, &[f1, f2], TY_I64);
    emit_return(&mut fb, ZoneTag::ZoneB, combined);

    let fib_arena = fb.finish(FIB_FN_ID, 0);
    assert!(fib_arena.validate(), "fib arena must validate");

    // fn main() -> I64 { bind half = fib(8); ((add_pair(half, half) + 0) * 1) } -> 42
    let mut mb = CfgBuilder::new();
    let m_entry = mb.new_block();
    mb.switch_to_block(m_entry);
    let c8 = emit_const_i64(&mut mb, ZoneTag::ZoneB, 8);
    let half = emit_call_inline(&mut mb, ZoneTag::ZoneB, 2, &[c8], TY_I64);
    let answer = emit_call_inline(&mut mb, ZoneTag::ZoneB, 1, &[half, half], TY_I64);
    let zero = emit_const_i64(&mut mb, ZoneTag::ZoneB, 0);
    let one = emit_const_i64(&mut mb, ZoneTag::ZoneB, 1);
    let plus_zero = emit_pure_binop(&mut mb, ZoneTag::ZoneB, OpCode::IAdd, answer, zero);
    let times_one = emit_pure_binop(&mut mb, ZoneTag::ZoneB, OpCode::IMul, plus_zero, one);
    // Dead pure subgraph to exercise DCE.
    let dead_x = emit_const_i64(&mut mb, ZoneTag::ZoneB, 77);
    let dead_y = emit_const_i64(&mut mb, ZoneTag::ZoneB, 99);
    let _dead_z = emit_pure_binop(&mut mb, ZoneTag::ZoneB, OpCode::IMul, dead_x, dead_y);
    emit_return(&mut mb, ZoneTag::ZoneB, times_one);

    let main_arena = mb.finish(MAIN_FN_ID, 0);
    assert!(
        main_arena.validate(),
        "fib_compute main arena must validate"
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: ADD_PAIR_FN_ID,
        name: String::from("add_pair"),
        param_count: 2,
        param_types: vec![TY_I64, TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: FIB_FN_ID,
        name: String::from("fib"),
        param_count: 1,
        param_types: vec![TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: MAIN_FN_ID,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneB,
        forbid_cow_clone: false,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(add_pair_arena);
    module.functions.push(fib_arena);
    module.functions.push(main_arena);
    module.entry_fn_id = Some(MAIN_FN_ID);
    module
}

/// Builds a module containing an untagged `type` record (`TransferReceipt`,
/// without `#1`/`#2` wire tags), a pure helper `scale_add(a, b) -> I64`, and
/// `main() -> I64` returning `42`.
fn build_untagged_record_module() -> UpqModule {
    const SCALE_ADD_FN_ID: u64 = 1;
    const MAIN_FN_ID: u64 = 2;
    const TY_RECEIPT: TypeId = TypeId(6);

    let mut module = UpqModule::new("untagged_receipt");
    module.intern_default_types();
    module.types.push(IrTypeInfo {
        id: TY_RECEIPT,
        name: String::from("TransferReceipt"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 3,
        size_bytes: 24,
        align_bytes: 8,
    });

    // fn scale_add(a: I64, b: I64) -> I64 { a + b }
    let mut sb = CfgBuilder::new();
    let s_entry = sb.new_block();
    sb.switch_to_block(s_entry);
    let p_a = emit_param(&mut sb, ZoneTag::ZoneA, 0, TY_I64);
    let p_b = emit_param(&mut sb, ZoneTag::ZoneA, 1, TY_I64);
    let sum = emit_pure_binop(&mut sb, ZoneTag::ZoneA, OpCode::IAdd, p_a, p_b);
    emit_return(&mut sb, ZoneTag::ZoneA, sum);
    let scale_arena = sb.finish(SCALE_ADD_FN_ID, 0);
    assert!(scale_arena.validate(), "scale_add arena must validate");

    // fn main() -> I64 { scale_add(20, 22) } -> 42
    let mut mb = CfgBuilder::new();
    let m_entry = mb.new_block();
    mb.switch_to_block(m_entry);
    let c20 = emit_const_i64(&mut mb, ZoneTag::ZoneA, 20);
    let c22 = emit_const_i64(&mut mb, ZoneTag::ZoneA, 22);
    let res = emit_call_inline(&mut mb, ZoneTag::ZoneA, 1, &[c20, c22], TY_I64);
    let dup_c20 = emit_const_i64(&mut mb, ZoneTag::ZoneA, 20);
    let dup_c22 = emit_const_i64(&mut mb, ZoneTag::ZoneA, 22);
    let _gvn_dead = emit_pure_binop(&mut mb, ZoneTag::ZoneA, OpCode::IAdd, dup_c20, dup_c22);
    emit_return(&mut mb, ZoneTag::ZoneA, res);
    let main_arena = mb.finish(MAIN_FN_ID, 0);
    assert!(
        main_arena.validate(),
        "untagged_receipt main arena must validate"
    );

    module.fn_sigs.push(IrFnSig {
        fn_def_id: SCALE_ADD_FN_ID,
        name: String::from("scale_add"),
        param_count: 2,
        param_types: vec![TY_I64, TY_I64],
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.fn_sigs.push(IrFnSig {
        fn_def_id: MAIN_FN_ID,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(scale_arena);
    module.functions.push(main_arena);
    module.entry_fn_id = Some(MAIN_FN_ID);
    module
}

/// Builds a 4-lane parameter-fed arithmetic arena specifically designed so
/// `plan_slp_vectorization` produces a 256-bit `SlpWidth::W4` pack for
/// native AVX2 (`VPADDQ` + `VZEROUPPER`) and AArch64 NEON (`ADD.2D`) lowering.
fn build_slp_4lane_arena() -> UpqFunctionArena {
    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let mut lhs = Vec::with_capacity(4);
    let mut rhs = Vec::with_capacity(4);
    for i in 0..4u32 {
        lhs.push(emit_param(&mut builder, ZoneTag::ZoneA, i, TY_I64));
    }
    for i in 4..8u32 {
        rhs.push(emit_param(&mut builder, ZoneTag::ZoneA, i, TY_I64));
    }

    let mut lanes = Vec::with_capacity(4);
    for (&l, &r) in lhs.iter().zip(rhs.iter()) {
        lanes.push(emit_pure_binop(
            &mut builder,
            ZoneTag::ZoneA,
            OpCode::IAdd,
            l,
            r,
        ));
    }

    let sum_lo = emit_pure_binop(
        &mut builder,
        ZoneTag::ZoneA,
        OpCode::IAdd,
        lanes[0],
        lanes[1],
    );
    let sum_hi = emit_pure_binop(
        &mut builder,
        ZoneTag::ZoneA,
        OpCode::IAdd,
        lanes[2],
        lanes[3],
    );
    let total = emit_pure_binop(&mut builder, ZoneTag::ZoneA, OpCode::IAdd, sum_lo, sum_hi);
    emit_return(&mut builder, ZoneTag::ZoneA, total);

    let arena = builder.finish(100, 0);
    assert!(arena.validate(), "SLP 4-lane arena must validate");
    arena
}

/// Builds a workflow arena with an `OpCode::EffPerform` suspension point and
/// live values across the yield boundary for `persisted_cps_emit`.
fn build_persisted_cps_workflow_arena() -> UpqFunctionArena {
    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let p_acct = emit_param(&mut builder, ZoneTag::ZoneB, 0, TY_I64);
    let p_amt = emit_param(&mut builder, ZoneTag::ZoneB, 1, TY_I64);
    let fee = emit_const_i64(&mut builder, ZoneTag::ZoneB, 2);
    let debit = emit_pure_binop(&mut builder, ZoneTag::ZoneB, OpCode::IAdd, p_amt, fee);

    // Algebraic effect suspension point (keeps `p_acct` and `debit` live across yield).
    let eff_token = builder.emit(
        UpqNode::new(
            OpCode::EffPerform,
            NodeMeta::pack(
                ZoneTag::ZoneB,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            7,
            debit.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );

    let after_debit = emit_pure_binop(&mut builder, ZoneTag::ZoneB, OpCode::ISub, p_acct, debit);
    let final_val = emit_pure_binop(
        &mut builder,
        ZoneTag::ZoneB,
        OpCode::IAdd,
        after_debit,
        eff_token,
    );
    emit_return(&mut builder, ZoneTag::ZoneB, final_val);

    let arena = builder.finish(200, 0);
    assert!(
        arena.validate(),
        "PersistedCps workflow arena must validate"
    );
    arena
}

// ============================================================================
// Deterministic GPQ-SSA Differential Oracle Evaluator (Zero HashMap)
// ============================================================================

/// Evaluates an `UpqModule` deterministically from `entry_fn_id`, proving
/// bit-exact semantic equivalence before vs after the full optimization pipeline.
fn eval_upq_module(module: &UpqModule) -> i64 {
    let entry_id = module
        .entry_fn_id
        .expect("UpqModule must specify entry_fn_id");
    let mut fn_by_id: BTreeMap<u64, &UpqFunctionArena> = BTreeMap::new();
    for arena in &module.functions {
        fn_by_id.insert(arena.fn_def_id, arena);
    }
    eval_upq_function(entry_id, &[], &fn_by_id, 0)
}

fn eval_upq_function(
    fn_id: u64,
    args: &[i64],
    fn_by_id: &BTreeMap<u64, &UpqFunctionArena>,
    depth: usize,
) -> i64 {
    assert!(depth < 64, "differential evaluator exceeded recursion fuel");
    let arena = fn_by_id
        .get(&fn_id)
        .copied()
        .expect("callee fn_def_id must exist in module");

    let mut values: Vec<i64> = vec![0; arena.nodes.len()];
    let mut cur_block = 0usize;
    let mut steps = 0usize;

    loop {
        steps += 1;
        assert!(steps < 10_000, "differential evaluator exceeded step fuel");
        let span = arena.block_spans[cur_block];
        let start = span.node_start as usize;
        let end = start + span.node_len as usize;

        let mut next_block: Option<usize> = None;
        for idx in start..end {
            let node = &arena.nodes[idx];
            if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let op = node.opcode().expect("valid UPQ opcode");
            match op {
                OpCode::Nop => {}
                OpCode::ConstUnit | OpCode::ZeroInit => {
                    values[idx] = 0;
                }
                OpCode::ConstInt => {
                    let raw = node.imm64().unwrap_or_else(|| u64::from(node.a));
                    values[idx] = raw.cast_signed();
                }
                OpCode::ConstBool => {
                    values[idx] = i64::from(node.a != 0);
                }
                OpCode::Param => {
                    values[idx] = args[node.a as usize];
                }
                OpCode::IAdd => {
                    values[idx] = values[node.a as usize].wrapping_add(values[node.b as usize]);
                }
                OpCode::ISub => {
                    values[idx] = values[node.a as usize].wrapping_sub(values[node.b as usize]);
                }
                OpCode::IMul => {
                    values[idx] = values[node.a as usize].wrapping_mul(values[node.b as usize]);
                }
                OpCode::IDivS => {
                    values[idx] = values[node.a as usize].wrapping_div(values[node.b as usize]);
                }
                OpCode::IRemS => {
                    values[idx] = values[node.a as usize].wrapping_rem(values[node.b as usize]);
                }
                OpCode::INeg => {
                    values[idx] = values[node.a as usize].wrapping_neg();
                }
                OpCode::BitNot => {
                    values[idx] = !values[node.a as usize];
                }
                OpCode::BitXor => {
                    values[idx] = values[node.a as usize] ^ values[node.b as usize];
                }
                OpCode::BitAnd => {
                    values[idx] = values[node.a as usize] & values[node.b as usize];
                }
                OpCode::BitOr => {
                    values[idx] = values[node.a as usize] | values[node.b as usize];
                }
                OpCode::Shl => {
                    let shift =
                        u32::try_from(values[node.b as usize].cast_unsigned() & 63).unwrap_or(0);
                    values[idx] = values[node.a as usize].wrapping_shl(shift);
                }
                OpCode::ShrS => {
                    let shift =
                        u32::try_from(values[node.b as usize].cast_unsigned() & 63).unwrap_or(0);
                    values[idx] = values[node.a as usize].wrapping_shr(shift);
                }
                OpCode::ShrU => {
                    let shift =
                        u32::try_from(values[node.b as usize].cast_unsigned() & 63).unwrap_or(0);
                    values[idx] = values[node.a as usize]
                        .cast_unsigned()
                        .wrapping_shr(shift)
                        .cast_signed();
                }
                OpCode::ICmp => {
                    let lhs = values[node.a as usize];
                    let rhs = values[node.b as usize];
                    let pred = CmpPred::from_u32(node.c).expect("valid CmpPred");
                    let res = match pred {
                        CmpPred::Eq => lhs == rhs,
                        CmpPred::Ne => lhs != rhs,
                        CmpPred::LtS => lhs < rhs,
                        CmpPred::LeS => lhs <= rhs,
                        CmpPred::GtS => lhs > rhs,
                        CmpPred::GeS => lhs >= rhs,
                        CmpPred::LtU => lhs.cast_unsigned() < rhs.cast_unsigned(),
                        CmpPred::LeU => lhs.cast_unsigned() <= rhs.cast_unsigned(),
                        CmpPred::GtU => lhs.cast_unsigned() > rhs.cast_unsigned(),
                        CmpPred::GeU => lhs.cast_unsigned() >= rhs.cast_unsigned(),
                    };
                    values[idx] = i64::from(res);
                }
                OpCode::Select => {
                    values[idx] = if values[node.a as usize] != 0 {
                        values[node.b as usize]
                    } else {
                        values[node.c as usize]
                    };
                }
                OpCode::Call | OpCode::TailCall => {
                    let callee_id = u64::from(node.a);
                    let callee = fn_by_id
                        .get(&callee_id)
                        .copied()
                        .expect("callee must exist");
                    let param_count = callee
                        .nodes
                        .iter()
                        .filter(|n| {
                            (n.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
                                && n.opcode() == Some(OpCode::Param)
                        })
                        .count();
                    let call_args: Vec<i64> = match node.meta_decoded().operand_enc() {
                        OperandEnc::ExtSlice => arena
                            .ext_slice(node.b, node.c)
                            .expect("valid ext_slice for Call")
                            .iter()
                            .map(|&raw| values[raw as usize])
                            .collect(),
                        _ => match param_count {
                            0 => Vec::new(),
                            1 => vec![values[node.b as usize]],
                            _ => vec![values[node.b as usize], values[node.c as usize]],
                        },
                    };
                    let ret = eval_upq_function(callee_id, &call_args, fn_by_id, depth + 1);
                    if op == OpCode::TailCall {
                        return ret;
                    }
                    values[idx] = ret;
                }
                OpCode::Jump => {
                    next_block = Some(node.a as usize);
                    break;
                }
                OpCode::Branch => {
                    let cond = values[node.a as usize] != 0;
                    next_block = Some(if cond {
                        node.b as usize
                    } else {
                        node.c as usize
                    });
                    break;
                }
                OpCode::Return => {
                    return values[node.a as usize];
                }
                other => {
                    panic!("unexpected opcode in differential oracle: {other:?}");
                }
            }
        }

        cur_block = next_block.expect("basic block must end with a terminator");
    }
}

/// Runs the complete optimization & analysis pipeline in canonical sequence:
/// 1. `ipo_inliner::inline_small_callees`
/// 2. `sccp_gvn_licm::optimize_module_sccp_gvn`
/// 3. `egraph::optimize_module_egraph`
/// 4. `opt::optimize_module`
/// 5. Per-function: `sea_of_nodes_gcm::run_gcm` + `verify_gcm_dominance_soundness`,
///    `polyhedral_vec::plan_slp_vectorization`, `liveness_layout::plan_pettis_hansen_layout`,
///    `regalloc::allocate_registers`, and `ssa_graph_color::allocate_registers_irc` +
///    `verify_irc_coloring`.
fn run_full_optimization_and_analysis_pipeline(module: &mut UpqModule) {
    let _ipo = inline_small_callees(module, IpoConfig::default());
    let _sccp_gvn = optimize_module_sccp_gvn(module);
    let _egraph = optimize_module_egraph(module, EGraphConfig::default());
    let _opt = optimize_module(module);

    for arena in &module.functions {
        assert!(
            arena.validate(),
            "post-optimization arena {} must remain structurally valid",
            arena.fn_def_id
        );

        let gcm_plan = run_gcm(arena);
        assert!(
            verify_gcm_dominance_soundness(arena, &gcm_plan),
            "GCM dominance soundness failed for fn_def_id {}",
            arena.fn_def_id
        );

        let _slp_packs = plan_slp_vectorization(arena);

        let layout = plan_pettis_hansen_layout(arena);
        assert_eq!(
            layout.ordered_blocks.len(),
            arena.block_count(),
            "Pettis-Hansen layout must cover every basic block"
        );

        let ls_plan = allocate_registers(arena);
        assert_eq!(
            ls_plan.locations.len(),
            arena.nodes.len(),
            "linear-scan regalloc must produce 1:1 node locations"
        );

        let graph = build_interference_graph(arena);
        let irc_plan = allocate_registers_irc(arena, ALLOCATABLE_REGS.len());
        assert!(
            verify_irc_coloring(&graph, &irc_plan),
            "George & Appel IRC coloring failed verification for fn_def_id {}",
            arena.fn_def_id
        );
    }
}

/// Verifies all 8 emission targets on a validated `UpqModule`.
fn assert_all_8_targets_valid(module: &UpqModule, label: &str) {
    // 1. ELF64 x86-64
    let elf_x64 = compile_upq_to_linux_elf64(module)
        .unwrap_or_else(|e| panic!("{label}: ELF64 x86-64 failed: {e}"));
    assert!(elf_x64.len() >= 120, "{label}: ELF64 x86-64 too small");
    assert_eq!(&elf_x64[0..4], b"\x7fELF", "{label}: ELF64 x86-64 magic");
    assert_eq!(elf_x64[4], 2, "{label}: ELFCLASS64");
    assert_eq!(
        u16::from_le_bytes([elf_x64[18], elf_x64[19]]),
        62,
        "{label}: EM_X86_64"
    );

    // 2. PE64 x86-64
    let pe_x64 = compile_upq_to_windows_pe64(module)
        .unwrap_or_else(|e| panic!("{label}: PE64 x86-64 failed: {e}"));
    assert_eq!(&pe_x64[0..2], b"MZ", "{label}: PE64 MZ magic");
    let pe_off =
        u32::from_le_bytes([pe_x64[0x3C], pe_x64[0x3D], pe_x64[0x3E], pe_x64[0x3F]]) as usize;
    assert_eq!(
        &pe_x64[pe_off..pe_off + 4],
        b"PE\0\0",
        "{label}: PE signature"
    );
    assert_eq!(
        u16::from_le_bytes([pe_x64[pe_off + 4], pe_x64[pe_off + 5]]),
        IMAGE_FILE_MACHINE_AMD64,
        "{label}: PE64 machine AMD64"
    );
    assert_eq!(
        u16::from_le_bytes([pe_x64[pe_off + 24], pe_x64[pe_off + 25]]),
        PE32PLUS_MAGIC,
        "{label}: PE32+ optional magic"
    );

    // 3. ELF64 AArch64
    let elf_a64 = emit_elf64_aarch64(module)
        .unwrap_or_else(|e| panic!("{label}: ELF64 AArch64 failed: {e:?}"));
    assert_eq!(&elf_a64[0..4], b"\x7fELF", "{label}: ELF64 AArch64 magic");
    assert_eq!(elf_a64[4], 2, "{label}: ELF64 AArch64 class");
    assert_eq!(
        u16::from_le_bytes([elf_a64[18], elf_a64[19]]),
        EM_AARCH64,
        "{label}: EM_AARCH64 (183)"
    );

    // 4. Mach-O64 ARM64
    let macho = emit_macho64_aarch64(module)
        .unwrap_or_else(|e| panic!("{label}: Mach-O64 ARM64 failed: {e:?}"));
    let macho_info = validate_macho64(&macho)
        .unwrap_or_else(|e| panic!("{label}: Mach-O64 validation failed: {e:?}"));
    assert_eq!(macho_info.magic, MH_MAGIC_64, "{label}: MH_MAGIC_64");
    assert_eq!(
        macho_info.cputype, CPU_TYPE_ARM64,
        "{label}: CPU_TYPE_ARM64"
    );
    assert_eq!(macho_info.filetype, MH_EXECUTE, "{label}: MH_EXECUTE");
    assert!(
        macho_info.text_size > 0,
        "{label}: Mach-O64 __text must be non-empty"
    );

    // 5. ELF64 RISC-V 64
    let elf_rv64 = emit_elf64_riscv64(module)
        .unwrap_or_else(|e| panic!("{label}: ELF64 RISC-V 64 failed: {e:?}"));
    let rv_info = validate_elf64_riscv64(&elf_rv64)
        .unwrap_or_else(|e| panic!("{label}: ELF64 RISC-V 64 validation failed: {e:?}"));
    assert_eq!(rv_info.e_machine, EM_RISCV, "{label}: EM_RISCV (243)");
    assert!(
        rv_info.text_size > 0,
        "{label}: RV64 text segment must be non-empty"
    );

    // 6. Wasm32 (< 16 KiB client budget)
    let wasm =
        compile_module_wasm32(module).unwrap_or_else(|e| panic!("{label}: Wasm32 failed: {e:?}"));
    let wasm_info = validate_wasm_binary(&wasm)
        .unwrap_or_else(|e| panic!("{label}: Wasm32 validation failed: {e:?}"));
    assert_eq!(&wasm[0..4], &WASM_MAGIC, "{label}: Wasm magic");
    assert_eq!(wasm_info.version, WASM_VERSION, "{label}: Wasm v1");
    assert!(
        wasm_info.total_bytes < WASM_CLIENT_BUDGET_BYTES,
        "{label}: Wasm32 binary ({} B) must stay under 16 KiB",
        wasm_info.total_bytes
    );
    assert!(
        wasm_info.within_client_budget,
        "{label}: Wasm32 client budget flag"
    );

    // 7. SPIR-V 1.6
    let spv = compile_module_spirv(module)
        .unwrap_or_else(|e| panic!("{label}: SPIR-V 1.6 failed: {e:?}"));
    let spv_info = validate_spirv_binary(&spv)
        .unwrap_or_else(|e| panic!("{label}: SPIR-V 1.6 validation failed: {e:?}"));
    assert_eq!(
        spv_info.version, SPIRV_VERSION_1_6,
        "{label}: SPIR-V 1.6 version"
    );
    assert_eq!(
        spv_info.generator_id, SPIRV_GENERATOR_GIFT,
        "{label}: GIFT generator ID"
    );
    assert!(
        spv_info.entry_point_count >= 1,
        "{label}: SPIR-V entry point required"
    );
    assert!(
        spv_info.function_count >= 1,
        "{label}: SPIR-V functions required"
    );

    // 8. Ejectable Rust-0 + 3-Zone EjectedWorkspace (10,000 bps audit)
    let single_rs = emit_single_crate_rust0(module, &[]);
    let single_report = audit_rust0_masterpiece(&single_rs);
    assert_eq!(
        single_report.score_bps, MASTERPIECE_MAX_BPS,
        "{label}: single-crate Rust-0 violations: {:?}",
        single_report.violations
    );
    assert!(
        single_report.is_masterpiece(),
        "{label}: single-crate Rust-0 must be idiomatic"
    );

    let workspace = emit_masterpiece_rust0(module, &[]);
    assert!(
        verify_three_zone_acyclic_deps(&workspace),
        "{label}: 3-Zone EjectedWorkspace dependency DAG must be strictly acyclic"
    );
    for rs_path in [
        "core_domain/src/lib.rs",
        "app_workflow/src/lib.rs",
        "host_runtime/src/main.rs",
    ] {
        let src = workspace
            .files
            .get(rs_path)
            .unwrap_or_else(|| panic!("{label}: missing workspace file {rs_path}"));
        let report = audit_rust0_masterpiece(src);
        assert_eq!(
            report.score_bps, MASTERPIECE_MAX_BPS,
            "{label}: {rs_path} audit failed with violations: {:?}",
            report.violations
        );
        assert!(
            report.is_masterpiece(),
            "{label}: {rs_path} must score 10,000 bps"
        );
    }
}

// ============================================================================
// Integration Tests
// ============================================================================

#[test]
fn test_showcase_and_untagged_gift_sources_present() {
    assert!(
        PAYMENT_LEDGER_GIFT_SRC.contains("type Ledger")
            && PAYMENT_LEDGER_GIFT_SRC.contains("from_bal: Int")
            && !PAYMENT_LEDGER_GIFT_SRC.contains("#1")
            && PAYMENT_LEDGER_GIFT_SRC.contains("fn transfer("),
        "01_payment_ledger.gift must declare pure-intent untagged Ledger and transfer"
    );
    assert!(
        FIB_COMPUTE_GIFT_SRC.contains("fn add_pair(")
            && FIB_COMPUTE_GIFT_SRC.contains("fn fib(")
            && FIB_COMPUTE_GIFT_SRC.contains("fib(8)"),
        "02_fib_compute.gift must declare add_pair, fib, and fib(8)"
    );
    assert!(
        UNTAGGED_RECORD_GIFT_SRC.contains("type TransferReceipt")
            && !UNTAGGED_RECORD_GIFT_SRC.contains("#1")
            && !UNTAGGED_RECORD_GIFT_SRC.contains("#2"),
        "untagged record source must omit #1/#2 wire tags"
    );
}

#[test]
fn test_full_opt_pipeline_and_bit_exact_differential_parity() {
    // 1. 02_fib_compute.gift: bit-exact exit_value == 42 before vs after full pipeline.
    let fib_pre = build_fib_compute_module();
    let fib_pre_val = eval_upq_module(&fib_pre);
    assert_eq!(fib_pre_val, 42, "pre-opt fib_compute must evaluate to 42");

    let mut fib_post = fib_pre.clone();
    run_full_optimization_and_analysis_pipeline(&mut fib_post);
    let fib_post_val = eval_upq_module(&fib_post);
    assert_eq!(
        fib_post_val, fib_pre_val,
        "post-opt fib_compute must remain bit-exact (42)"
    );

    // Determinism check: identical inputs produce identical post-opt IR.
    let mut fib_post_repeat = fib_pre;
    run_full_optimization_and_analysis_pipeline(&mut fib_post_repeat);
    assert_eq!(
        fib_post, fib_post_repeat,
        "full optimization pipeline must be strictly deterministic"
    );

    // 2. 01_payment_ledger.gift: bit-exact exit_value == 400 before vs after full pipeline.
    let ledger_pre = build_payment_ledger_module();
    let ledger_pre_val = eval_upq_module(&ledger_pre);
    assert_eq!(
        ledger_pre_val, 400,
        "pre-opt payment_ledger must evaluate to 400"
    );

    let mut ledger_post = ledger_pre;
    run_full_optimization_and_analysis_pipeline(&mut ledger_post);
    let ledger_post_val = eval_upq_module(&ledger_post);
    assert_eq!(
        ledger_post_val, ledger_pre_val,
        "post-opt payment_ledger must remain bit-exact (400)"
    );

    // 3. Untagged record module: bit-exact exit_value == 42 before vs after full pipeline.
    let untagged_pre = build_untagged_record_module();
    let untagged_pre_val = eval_upq_module(&untagged_pre);
    assert_eq!(
        untagged_pre_val, 42,
        "pre-opt untagged_receipt must evaluate to 42"
    );

    let mut untagged_post = untagged_pre;
    run_full_optimization_and_analysis_pipeline(&mut untagged_post);
    let untagged_post_val = eval_upq_module(&untagged_post);
    assert_eq!(
        untagged_post_val, untagged_pre_val,
        "post-opt untagged_receipt must remain bit-exact (42)"
    );
}

#[test]
fn test_all_8_targets_multi_arch_and_masterpiece_parity() {
    let mut fib_mod = build_fib_compute_module();
    run_full_optimization_and_analysis_pipeline(&mut fib_mod);
    assert_all_8_targets_valid(&fib_mod, "02_fib_compute");

    let mut ledger_mod = build_payment_ledger_module();
    run_full_optimization_and_analysis_pipeline(&mut ledger_mod);
    assert_all_8_targets_valid(&ledger_mod, "01_payment_ledger");

    let mut untagged_mod = build_untagged_record_module();
    run_full_optimization_and_analysis_pipeline(&mut untagged_mod);
    assert_all_8_targets_valid(&untagged_mod, "untagged_receipt");
}

#[test]
fn test_all_4_polyglot_bindgen_languages_parity() {
    for (label, module, expected_type) in [
        ("01_payment_ledger", build_payment_ledger_module(), "Ledger"),
        (
            "untagged_receipt",
            build_untagged_record_module(),
            "TransferReceipt",
        ),
    ] {
        // 1. Rust 2024
        let rust_src = emit_rust_2024_interop(&module);
        assert!(
            has_balanced_braces(&rust_src),
            "{label}: Rust 2024 bindgen must have balanced braces"
        );
        assert!(
            rust_src.contains(expected_type),
            "{label}: Rust 2024 bindgen must expose {expected_type}"
        );

        // 2. TypeScript (.d.ts)
        let ts_src = emit_typescript_dts(&module);
        assert!(
            has_balanced_delimiters(&ts_src, "//"),
            "{label}: TypeScript bindgen must have balanced delimiters"
        );
        assert!(
            ts_src.contains(expected_type),
            "{label}: TypeScript bindgen must expose {expected_type}"
        );

        // 3. Python (typing)
        let py_src = emit_python_typing(&module);
        assert!(
            has_balanced_delimiters(&py_src, "#"),
            "{label}: Python bindgen must have balanced delimiters"
        );
        assert!(
            py_src.contains(expected_type),
            "{label}: Python bindgen must expose {expected_type}"
        );

        // 4. WIT (Component Model)
        let wit_src = emit_wit_interface(&module);
        assert!(
            has_balanced_delimiters(&wit_src, "//"),
            "{label}: WIT bindgen must have balanced delimiters"
        );
        assert!(
            wit_src.contains("interface"),
            "{label}: WIT bindgen must declare an interface"
        );
    }
}

#[test]
fn test_persisted_cps_and_simd_native_avx2_neon() {
    // 1. PersistedCps resumable state machine emission
    let cps_arena = build_persisted_cps_workflow_arena();
    let cps_cfg = CpsEmitConfig::new("payment_settle", 1);
    let artifact = emit_persisted_cps_rust(&cps_arena, &cps_cfg)
        .expect("emit_persisted_cps_rust must succeed on valid workflow arena");
    assert_eq!(artifact.struct_name, "PaymentSettleCpsState");
    assert!(
        !artifact.frame.suspension_points.is_empty(),
        "PersistedCps must detect EffPerform suspension point"
    );
    assert!(
        !artifact.frame.live_fields.is_empty(),
        "PersistedCps must capture live-across-yield fields"
    );
    assert!(
        artifact.rust_source.contains("#![forbid(unsafe_code)]"),
        "PersistedCps output must forbid unsafe_code"
    );
    assert!(
        check_balanced_delimiters(&artifact.rust_source),
        "PersistedCps output must have balanced delimiters"
    );

    // 2. Native SIMD (AVX2 + AArch64 NEON) from polyhedral SLP packs
    let slp_arena = build_slp_4lane_arena();
    let packs = plan_slp_vectorization(&slp_arena);
    assert!(
        !packs.is_empty(),
        "4-lane independent IAdd arena must produce SLP packs"
    );
    let has_w4 = packs.iter().any(|p| p.width == SlpWidth::W4);
    assert!(has_w4, "4-lane independent IAdd arena must emit a W4 pack");

    let avx2_bytes = emit_slp_packs_x86_avx2(&packs);
    assert!(
        !avx2_bytes.is_empty(),
        "AVX2 emitter must produce machine code"
    );
    assert!(
        avx2_bytes.ends_with(&[0xC5, 0xF8, 0x77]),
        "256-bit AVX2 emission must terminate with VZEROUPPER (C5 F8 77)"
    );

    let neon_bytes = emit_slp_packs_a64_neon(&packs);
    assert!(
        !neon_bytes.is_empty(),
        "AArch64 NEON emitter must produce machine code"
    );
    assert!(
        neon_bytes.len().is_multiple_of(4),
        "AArch64 NEON machine code must be 4-byte instruction-aligned"
    );
}

// ============================================================================
// Machine-Code & Rust-0 Quality Regression Gates (02_fib_compute.gift)
// ============================================================================

/// Builds the optimized `02_fib_compute.gift` module with semantic parameter
/// names (`add_pair(a, b)`, `fib(n)`) preserved for Rust-0 and multi-target gates.
fn build_named_fib_compute_module() -> UpqModule {
    let mut module = build_fib_compute_module();
    module
        .fn_param_names
        .insert(1, vec![String::from("a"), String::from("b")]);
    module.fn_param_names.insert(2, vec![String::from("n")]);
    run_full_optimization_and_analysis_pipeline(&mut module);
    module
}

fn contains_byte_seq(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Wall 2 x86-64 machine-code micro-kernel checks: CET `endbr64` entry landing
/// pad and zero forbidden legacy/timing gadgets (`sysenter`, `int 0x80`, `rdtsc`, `rdtscp`).
fn verify_wall2_x86_64_text(text: &[u8]) {
    const ENDBR64: [u8; 4] = [0xF3, 0x0F, 0x1E, 0xFA];
    assert!(
        text.len() >= ENDBR64.len() && text[..4] == ENDBR64,
        "x86-64 .text must start with CET endbr64 (F3 0F 1E FA)"
    );
    assert!(
        !contains_byte_seq(text, &[0x0F, 0x34]),
        "x86-64 .text must not contain sysenter (0F 34)"
    );
    assert!(
        !contains_byte_seq(text, &[0xCD, 0x80]),
        "x86-64 .text must not contain int 0x80 (CD 80)"
    );
    assert!(
        !contains_byte_seq(text, &[0x0F, 0x31]),
        "x86-64 .text must not contain rdtsc (0F 31)"
    );
    assert!(
        !contains_byte_seq(text, &[0x0F, 0x01, 0xF9]),
        "x86-64 .text must not contain rdtscp (0F 01 F9)"
    );
}

/// Wall 2 AArch64 ELF64 + instruction-stream micro-kernel checks (mirroring `gift-mk-mach-a64`).
fn verify_wall2_aarch64_elf64(elf: &[u8]) {
    const EXC_MASK: u32 = 0xFFE0_001F;
    const EXC_SVC: u32 = 0xD400_0001;
    const EXC_HVC: u32 = 0xD400_0002;
    const EXC_SMC: u32 = 0xD400_0003;
    const EXC_BRK: u32 = 0xD420_0000;
    const EXC_HLT: u32 = 0xD440_0000;

    let text_off = usize::try_from(ELF64_A64_TEXT_FILE_OFFSET).expect("text offset fits usize");
    assert!(
        elf.len() > text_off,
        "AArch64 ELF64 must contain non-empty .text"
    );
    assert_eq!(&elf[0..4], b"\x7fELF", "AArch64 ELF64 magic");
    assert_eq!((elf[4], elf[5]), (2, 1), "AArch64 ELFCLASS64 + ELFDATA2LSB");
    assert_eq!(u16::from_le_bytes([elf[16], elf[17]]), 2, "AArch64 ET_EXEC");
    assert_eq!(
        u16::from_le_bytes([elf[18], elf[19]]),
        EM_AARCH64,
        "AArch64 EM_AARCH64"
    );
    let e_entry = u64::from_le_bytes(elf[24..32].try_into().expect("8B e_entry"));
    assert_eq!(
        e_entry, ELF64_A64_TEXT_VADDR,
        "AArch64 e_entry must point to .text start"
    );
    // PT_LOAD (RX = 5) and PT_GNU_STACK (RW = 6, non-executable stack).
    assert_eq!(
        u32::from_le_bytes(elf[68..72].try_into().expect("4B p_flags")),
        5,
        "AArch64 PT_LOAD must be PF_R|PF_X"
    );
    assert_eq!(
        u32::from_le_bytes(elf[120..124].try_into().expect("4B PT_GNU_STACK")),
        0x6474_E551,
        "AArch64 must emit PT_GNU_STACK"
    );
    assert_eq!(
        u32::from_le_bytes(elf[124..128].try_into().expect("4B stack flags")),
        6,
        "AArch64 PT_GNU_STACK must be non-executable PF_R|PF_W"
    );

    let text = &elf[text_off..];
    assert!(
        text.len().is_multiple_of(4),
        "AArch64 .text must be 4-byte instruction-aligned"
    );
    let (chunks, rem) = text.as_chunks::<4>();
    assert!(
        rem.is_empty(),
        "AArch64 .text must have no trailing partial word"
    );

    let mut svc_count = 0usize;
    let mut brk_count = 0usize;
    for (idx, chunk) in chunks.iter().enumerate() {
        let word = u32::from_le_bytes(*chunk);
        assert_ne!(word, 0, "AArch64 illegal zero UDF word at insn {idx}");
        let masked = word & EXC_MASK;
        assert_ne!(masked, EXC_HVC, "AArch64 forbidden HVC trap at insn {idx}");
        assert_ne!(masked, EXC_SMC, "AArch64 forbidden SMC trap at insn {idx}");
        assert_ne!(masked, EXC_HLT, "AArch64 forbidden HLT trap at insn {idx}");
        if masked == EXC_SVC {
            svc_count += 1;
        } else if masked == EXC_BRK {
            brk_count += 1;
        }
    }
    assert!(
        svc_count <= 2,
        "AArch64 SVC count ({svc_count}) must be bounded to Linux _start/print stubs"
    );
    assert!(
        brk_count <= 2,
        "AArch64 BRK count ({brk_count}) must be bounded to _start/__gift_trap stubs"
    );
}

const fn decode_rv64_b_imm(insn: u32) -> i64 {
    let imm12 = (insn >> 31) & 1;
    let imm11 = (insn >> 7) & 1;
    let imm10_5 = (insn >> 25) & 0x3F;
    let imm4_1 = (insn >> 8) & 0xF;
    let raw = (imm12 << 12) | (imm11 << 11) | (imm10_5 << 5) | (imm4_1 << 1);
    ((raw.cast_signed() << 19) >> 19) as i64
}

const fn decode_rv64_j_imm(insn: u32) -> i64 {
    let imm20 = (insn >> 31) & 1;
    let imm19_12 = (insn >> 12) & 0xFF;
    let imm11 = (insn >> 20) & 1;
    let imm10_1 = (insn >> 21) & 0x3FF;
    let raw = (imm20 << 20) | (imm19_12 << 12) | (imm11 << 11) | (imm10_1 << 1);
    ((raw.cast_signed() << 11) >> 11) as i64
}

/// Wall 2 RV64IM ELF64 + instruction-stream micro-kernel checks (mirroring `gift-mk-mach-rv64`).
fn verify_wall2_rv64_elf64(elf: &[u8]) {
    const OPCODE_BRANCH: u32 = 0x63;
    const OPCODE_JAL: u32 = 0x6F;
    const OPCODE_SYSTEM: u32 = 0x73;
    const INSN_ECALL: u32 = 0x0000_0073;
    const INSN_EBREAK: u32 = 0x0010_0073;

    let info = validate_elf64_riscv64(elf)
        .unwrap_or_else(|e| panic!("RV64 ELF64 structural validation failed: {e:?}"));
    assert_eq!(info.e_machine, EM_RISCV, "RV64 e_machine must be EM_RISCV");
    let text_off =
        usize::try_from(info.text_file_offset).expect("RV64 text_file_offset fits usize");
    let text_len = usize::try_from(info.text_size).expect("RV64 text_size fits usize");
    assert!(
        text_len > 0 && text_len.is_multiple_of(4),
        "RV64 .text must be non-empty and 4-byte aligned"
    );

    let text = &elf[text_off..text_off + text_len];
    let (chunks, rem) = text.as_chunks::<4>();
    assert!(
        rem.is_empty(),
        "RV64 .text must have no trailing partial word"
    );

    let mut ecall_count = 0usize;
    let mut ebreak_count = 0usize;
    for (idx, chunk) in chunks.iter().enumerate() {
        let pc = idx * 4;
        let word = u32::from_le_bytes(*chunk);
        assert_ne!(word, u32::MAX, "RV64 illegal all-ones word at pc {pc:#x}");
        assert_eq!(
            word & 0b11,
            0b11,
            "RV64 word must use 32-bit encoding at pc {pc:#x}"
        );
        assert_ne!(
            word & 0x1F,
            0x1F,
            "RV64 illegal >32-bit encoding at pc {pc:#x}"
        );

        let opcode = word & 0x7F;
        if opcode == OPCODE_SYSTEM {
            if word == INSN_ECALL {
                ecall_count += 1;
            } else if word == INSN_EBREAK {
                ebreak_count += 1;
            } else {
                panic!("RV64 forbidden privileged SYSTEM op {word:#010x} at pc {pc:#x}");
            }
        } else if opcode == OPCODE_BRANCH || opcode == OPCODE_JAL {
            let rel = if opcode == OPCODE_BRANCH {
                decode_rv64_b_imm(word)
            } else {
                decode_rv64_j_imm(word)
            };
            let pc_i64 = i64::try_from(pc).expect("pc fits i64");
            let target = pc_i64
                .checked_add(rel)
                .expect("RV64 branch target overflow");
            let target_usize = usize::try_from(target).unwrap_or_else(|_| {
                panic!("RV64 branch target {target} underflows .text at pc {pc:#x}")
            });
            assert!(
                target_usize < text_len && target_usize.is_multiple_of(4),
                "RV64 branch target {target_usize:#x} out of bounds or misaligned at pc {pc:#x}"
            );
        }
    }
    assert!(
        ecall_count <= 2,
        "RV64 ecall count ({ecall_count}) must be bounded to Linux _start/print stubs"
    );
    assert!(
        ebreak_count <= 2,
        "RV64 ebreak count ({ebreak_count}) must be bounded to _start/__gift_trap stubs"
    );
}

fn read_uleb128_u32(bytes: &[u8], pos: &mut usize) -> u32 {
    let mut result = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *bytes
            .get(*pos)
            .expect("Wasm ULEB128 must not truncate before terminator");
        *pos += 1;
        let low = u32::from(byte & 0x7F);
        assert!(shift < 35, "Wasm ULEB128 overflow");
        if shift == 28 {
            assert!(low <= 0x0F, "Wasm ULEB128 exceeds u32::MAX");
        }
        result |= low << shift;
        if (byte & 0x80) == 0 {
            return result;
        }
        shift += 7;
    }
}

/// Wall 2 Wasm-Det 1.0 binary validator micro-kernel checks (mirroring `gift-mk-mach-wasm`).
fn verify_wall2_wasm32_det(wasm: &[u8]) {
    const DEFAULT_MAX_PAGES: u32 = 256;

    let info = validate_wasm_binary(wasm)
        .unwrap_or_else(|e| panic!("Wasm32 structural validation failed: {e:?}"));
    assert_eq!(&wasm[0..4], &WASM_MAGIC, "Wasm32 magic header");
    assert_eq!(info.version, WASM_VERSION, "Wasm32 version 1");
    assert!(info.within_client_budget, "Wasm32 within client budget");
    assert!(
        info.exports.iter().any(|e| e == "main"),
        "Wasm32 must export `main`"
    );

    let mut pos = 8usize;
    let mut last_rank = 0u8;
    let mut code_bodies = 0usize;
    while pos < wasm.len() {
        let sec_id = wasm[pos];
        pos += 1;
        let rank = match sec_id {
            0..=9 => sec_id,
            12 => 10,
            10 => 11,
            11 => 12,
            other => panic!("Wasm32 unknown section ID {other}"),
        };
        if rank != 0 {
            assert!(
                rank > last_rank,
                "Wasm32 section ID {sec_id} out of ascending order"
            );
            last_rank = rank;
        }
        let sec_len =
            usize::try_from(read_uleb128_u32(wasm, &mut pos)).expect("sec_len fits usize");
        let sec_end = pos
            .checked_add(sec_len)
            .expect("Wasm32 section length overflow");
        assert!(sec_end <= wasm.len(), "Wasm32 truncated section {sec_id}");

        let payload = &wasm[pos..sec_end];
        if sec_id == 5 {
            // Memory section: enforce deterministic non-shared bounded linear memory.
            let mut mpos = 0usize;
            let count = read_uleb128_u32(payload, &mut mpos);
            for _ in 0..count {
                let flags = payload[mpos];
                mpos += 1;
                assert_eq!(flags & 0x02, 0, "Wasm-Det forbids shared memory");
                let min_pages = read_uleb128_u32(payload, &mut mpos);
                assert!(
                    min_pages <= DEFAULT_MAX_PAGES,
                    "Wasm-Det min memory pages ({min_pages}) exceed {DEFAULT_MAX_PAGES}"
                );
                if (flags & 0x01) != 0 {
                    let max_pages = read_uleb128_u32(payload, &mut mpos);
                    assert!(
                        max_pages <= DEFAULT_MAX_PAGES,
                        "Wasm-Det max memory pages ({max_pages}) exceed {DEFAULT_MAX_PAGES}"
                    );
                }
            }
        } else if sec_id == 10 {
            // Code section: verify every body is well-framed and free of atomic 0xFE prefix.
            let mut cpos = 0usize;
            let count = read_uleb128_u32(payload, &mut cpos);
            for _ in 0..count {
                let body_len = usize::try_from(read_uleb128_u32(payload, &mut cpos))
                    .expect("body_len fits usize");
                let body_end = cpos
                    .checked_add(body_len)
                    .expect("Wasm32 body length overflow");
                assert!(body_end <= payload.len(), "Wasm32 truncated code body");
                let body = &payload[cpos..body_end];
                assert!(
                    !body.contains(&0xFE),
                    "Wasm-Det forbids atomic prefix opcode 0xFE"
                );
                code_bodies += 1;
                cpos = body_end;
            }
        }
        pos = sec_end;
    }
    assert!(
        code_bodies >= 1,
        "Wasm32 module must contain at least one code body"
    );
}

#[test]
fn test_fib_compute_x86_64_elf64_size_and_native_upqvm_parity() {
    let fib_mod = build_named_fib_compute_module();
    let expected_val = eval_upq_module(&fib_mod);
    assert_eq!(
        expected_val, 42,
        "02_fib_compute UpqVm oracle must return 42"
    );

    let elf_x64 = compile_upq_to_linux_elf64(&fib_mod)
        .expect("02_fib_compute Linux x86-64 ELF64 compilation must succeed");
    assert!(
        elf_x64.len() <= 4_513,
        "02_fib_compute x86-64 ELF64 binary size ({} B) exceeded 4,513 B regression gate",
        elf_x64.len()
    );

    let text_off = usize::try_from(ELF64_TEXT_FILE_OFFSET).expect("ELF64 text offset fits usize");
    assert!(
        elf_x64.len() > text_off,
        "02_fib_compute x86-64 ELF64 must contain executable .text"
    );
    let text = &elf_x64[text_off..];
    assert!(
        text.len() <= 417,
        "02_fib_compute x86-64 .text size ({} B) exceeded tight 417 B budget",
        text.len()
    );

    let e_entry = u64::from_le_bytes(elf_x64[24..32].try_into().expect("8B e_entry"));
    assert_eq!(
        e_entry, ELF64_TEXT_VADDR,
        "x86-64 ELF64 e_entry must point to .text start"
    );
    verify_wall2_x86_64_text(text);

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        #[path = "../../../tests/support/scratch.rs"]
        mod scratch;

        let dir = scratch::ScratchDir::new("god_tier_fib_parity")
            .expect("create temporary ELF64 parity directory");
        let tmp_path = dir.join("fib.elf");
        std::fs::write(&tmp_path, &elf_x64).expect("write temporary x86-64 ELF64 binary");
        let mut perms = std::fs::metadata(&tmp_path)
            .expect("stat temporary x86-64 ELF64 binary")
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&tmp_path, perms).expect("chmod +x temporary x86-64 ELF64 binary");

        let exec_res = Command::new(&tmp_path).output();

        if let Ok(output) = exec_res {
            let native_exit = output
                .status
                .code()
                .expect("native x86-64 ELF64 must exit normally without signal");
            assert_eq!(
                i64::from(native_exit),
                expected_val,
                "native Linux x86-64 ELF64 exit status must match UpqVm bit-for-bit"
            );
        }
    }
}

#[test]
fn test_fib_compute_aarch64_rv64_wasm32_compact_and_wall2_microkernels() {
    let fib_mod = build_named_fib_compute_module();

    // 1. AArch64 ELF64 compactness + Wall 2 micro-kernel
    let elf_a64 = emit_elf64_aarch64(&fib_mod)
        .unwrap_or_else(|e| panic!("02_fib_compute AArch64 ELF64 failed: {e:?}"));
    assert!(
        elf_a64.len() <= 6_144,
        "02_fib_compute AArch64 ELF64 binary ({} B) exceeded 6 KiB compactness gate",
        elf_a64.len()
    );
    verify_wall2_aarch64_elf64(&elf_a64);

    // 2. RV64 ELF64 compactness + Wall 2 micro-kernel
    let elf_rv64 = emit_elf64_riscv64(&fib_mod)
        .unwrap_or_else(|e| panic!("02_fib_compute RV64 ELF64 failed: {e:?}"));
    assert!(
        elf_rv64.len() <= 6_144,
        "02_fib_compute RV64 ELF64 binary ({} B) exceeded 6 KiB compactness gate",
        elf_rv64.len()
    );
    verify_wall2_rv64_elf64(&elf_rv64);

    // 3. Wasm32 1.0 compactness (<= 252 bytes) + Wall 2 micro-kernel
    let wasm = compile_module_wasm32(&fib_mod)
        .unwrap_or_else(|e| panic!("02_fib_compute Wasm32 failed: {e:?}"));
    assert!(
        wasm.len() <= 252,
        "02_fib_compute Wasm32 1.0 binary ({} B) exceeded 252 B regression gate",
        wasm.len()
    );
    verify_wall2_wasm32_det(&wasm);
}

#[test]
fn test_fib_compute_rust0_semantic_fib_proof_erasure_and_zero_dead_boilerplate() {
    let fib_mod = build_named_fib_compute_module();
    let fib_arena = fib_mod
        .find_fn_by_name("fib")
        .expect("02_fib_compute module must retain recursive `fib` arena");

    // Attach compiler-side range metadata to arithmetic nodes in `fib`.
    let certs: Vec<VerifiedRangeCert> = fib_arena
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
                && matches!(node.opcode(), Some(OpCode::IAdd | OpCode::ISub))
        })
        .map(|(idx, _)| VerifiedRangeCert {
            node_id: u32::try_from(idx).expect("node index fits u32"),
            min: 0,
            max: 1_000_000,
            proof_cert_id: String::from("wall2_fib_range_ok"),
        })
        .collect();
    assert!(
        !certs.is_empty(),
        "02_fib_compute `fib` arena must expose live arithmetic nodes for VerifiedRange erasure"
    );

    let workspace = emit_masterpiece_rust0(&fib_mod, &certs);
    assert!(
        verify_three_zone_acyclic_deps(&workspace),
        "02_fib_compute 3-Zone Rust-0 workspace must remain strictly acyclic"
    );

    let core_lib = workspace
        .files
        .get("core_domain/src/lib.rs")
        .expect("3-Zone Rust-0 workspace must emit core_domain/src/lib.rs");

    // 1. Semantic signature preservation (`pub fn fib(n: i64)`, not fallback `p0`).
    assert!(
        core_lib.contains("pub fn fib(n: i64) -> Result<i64, DomainError>"),
        "core_domain/src/lib.rs must preserve semantic `pub fn fib(n: i64)` signature"
    );
    assert!(
        !core_lib.contains("pub fn fib(p0: i64)"),
        "core_domain/src/lib.rs must not regress to generic `p0` parameter name"
    );

    // 2. Range annotations and branchless wrapping arithmetic.
    assert!(
        core_lib.contains("/* proof_cert: wall2_fib_range_ok */"),
        "core_domain/src/lib.rs must emit VerifiedRange proof erasure comments"
    );
    assert!(
        core_lib.contains(".wrapping_sub(") || core_lib.contains(".wrapping_add("),
        "core_domain/src/lib.rs must erase proven overflow checks into wrapping arithmetic"
    );

    // 3. 10,000 bps R01-R16 Rust-0 quality audit.
    let report = audit_rust0_masterpiece(core_lib);
    assert_eq!(
        report.score_bps, MASTERPIECE_MAX_BPS,
        "core_domain/src/lib.rs R01-R16 audit violations: {:?}",
        report.violations
    );
    assert_eq!(
        report.rules_passed, MASTERPIECE_RULE_COUNT,
        "core_domain/src/lib.rs must pass all 16 R01-R16 rules"
    );
    assert_eq!(
        report.total_rules, MASTERPIECE_RULE_COUNT,
        "R01-R16 auditor must evaluate all 16 rules"
    );
    assert!(
        report.is_masterpiece(),
        "core_domain/src/lib.rs must be 10,000 bps idiomatic"
    );

    // 4. Zero unnecessary dead boilerplate (DCE, structured CFG, no_std hygiene).
    assert!(
        core_lib.contains("#![no_std]"),
        "core_domain/src/lib.rs must be #![no_std]"
    );
    assert!(
        core_lib.contains("#![forbid(unsafe_code)]"),
        "core_domain/src/lib.rs must forbid unsafe_code"
    );
    assert!(
        (core_lib.contains("if n <= 1 {") || core_lib.contains("if n <= 1i64")),
        "core_domain/src/lib.rs must emit structured `if n <= 1i64` control flow for `fib`"
    );
    for forbidden in [
        "77i64",
        "99i64",
        "match __pc",
        "__prev_bb",
        "use std::",
        "#[allow(",
        "#![allow(",
        "todo!(",
        "unimplemented!(",
        "panic!(",
        "unreachable!(",
        ".unwrap(",
        ".expect(",
        "HashMap",
        "HashSet",
    ] {
        assert!(
            !core_lib.contains(forbidden),
            "core_domain/src/lib.rs must not contain dead or forbidden boilerplate `{forbidden}`"
        );
    }
}

// ============================================================================
// Full Anti-NIH Industrial Crate Stack Parity Gate (02_fib_compute.gift)
// ============================================================================

#[cfg(all(feature = "cranelift-backend", feature = "wasm-wheels"))]
#[test]
fn test_fib_compute_full_industrial_wheel_stack() {
    use gift_codegen::cranelift_backend::{
        CraneliftTarget, compile_module_cranelift, inspect_cranelift_object,
    };
    use gift_codegen::wasm_emit::validate_wasm_with_wasmparser;
    use gift_ir::egraph::simplify_sexpr_with_egg;
    use gift_ir::hash::blake3_256;

    const BLAKE3_EMPTY_VECTOR: [u8; 32] = [
        0xaf, 0x13, 0x49, 0xb9, 0xf5, 0xf9, 0xa1, 0xa6, 0xa0, 0x40, 0x4d, 0xea, 0x36, 0xdc, 0xc9,
        0x49, 0x9b, 0xcb, 0x25, 0xc9, 0xad, 0xc1, 0x12, 0xb7, 0xcc, 0x9a, 0x93, 0xca, 0xe4, 0x1f,
        0x32, 0x62,
    ];

    assert!(
        FIB_COMPUTE_GIFT_SRC.contains("fn fib(") && FIB_COMPUTE_GIFT_SRC.contains("fn main("),
        "02_fib_compute.gift must declare fib and main"
    );

    let fib_mod = build_named_fib_compute_module();
    assert_eq!(
        eval_upq_module(&fib_mod),
        42,
        "02_fib_compute UpqVm oracle must evaluate to 42"
    );

    // 1. Cranelift Tier-2 x86-64 ELF64 `.o` emission + `object` crate inspection
    let clif = compile_module_cranelift(&fib_mod, CraneliftTarget::X86_64Linux)
        .unwrap_or_else(|e| panic!("Cranelift x86-64 compilation failed for 02_fib_compute: {e}"));
    assert!(
        clif.object_bytes.starts_with(b"\x7fELF"),
        "Cranelift output must start with ELF64 magic"
    );
    assert_eq!(
        clif.opt_level, "speed",
        "Cranelift ISA must use opt_level=speed"
    );
    assert!(
        clif.target_triple.contains("x86_64"),
        "Cranelift target triple must be x86_64, got {}",
        clif.target_triple
    );

    let obj_summary = inspect_cranelift_object(&clif.object_bytes)
        .unwrap_or_else(|e| panic!("inspect_cranelift_object failed for 02_fib_compute: {e}"));
    assert_eq!(
        obj_summary.architecture, "X86_64",
        "Cranelift ELF64 object architecture must be X86_64"
    );
    assert!(
        obj_summary.text_bytes > 0,
        "Cranelift ELF64 .text section must be non-empty"
    );
    assert!(
        obj_summary.exported_symbols.contains(&String::from("fib")),
        "Cranelift ELF64 object must export `fib`, got {:?}",
        obj_summary.exported_symbols
    );
    assert!(
        obj_summary.exported_symbols.contains(&String::from("main")),
        "Cranelift ELF64 object must export `main`, got {:?}",
        obj_summary.exported_symbols
    );

    // 2. Wasm32 1.0 emission + official Bytecode Alliance `wasmparser` validation + <= 252 B budget
    let wasm = compile_module_wasm32(&fib_mod)
        .unwrap_or_else(|e| panic!("02_fib_compute Wasm32 compilation failed: {e:?}"));
    assert!(
        wasm.len() <= 252,
        "02_fib_compute Wasm32 1.0 binary ({} B) exceeded 252 B regression gate",
        wasm.len()
    );
    validate_wasm_with_wasmparser(&wasm)
        .unwrap_or_else(|e| panic!("wasmparser validation failed for 02_fib_compute: {e}"));

    // 3. `egg` equality saturation industrial wheel
    assert_eq!(
        simplify_sexpr_with_egg("(* (+ n 0) 2)"),
        Ok("(<< n 1)".to_string()),
        "egg equality saturation must simplify `(* (+ n 0) 2)` to `(<< n 1)`"
    );

    // 4. `blake3` industrial cryptographic hash wheel (official empty-input vector)
    assert_eq!(
        blake3_256(b""),
        BLAKE3_EMPTY_VECTOR,
        "blake3_256(b\"\") must match the official BLAKE3 test vector"
    );
}
