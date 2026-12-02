// SPDX-License-Identifier: MPL-2.0
//! End-to-end native & Wasm-Det codegen integration tests for `UpqModule`.
//!
//! Builds a real `gift_ir::module::UpqModule` (`fn main() -> I64 { 20 + 22 }`)
//! and verifies direct 0-`rustc` binary emission across:
//! - Linux x86-64 ELF64 (`compile_upq_to_linux_elf64`)
//! - Windows x86-64 PE32+ `.exe` (`compile_upq_to_windows_pe64`)
//! - Deterministic WebAssembly v1 (`compile_module_wasm32`)

#![forbid(unsafe_code)]

use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::wasm_emit::compile_module_wasm32;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

/// Constructs a real `UpqModule` representing `fn main() -> I64 { 20 + 22 }`.
fn build_add_20_22_module() -> UpqModule {
    const MAIN_FN_ID: u64 = 1;

    let mut module = UpqModule::new("e2e_add_20_22");
    module.intern_default_types();

    let mut builder = CfgBuilder::new();
    let entry = builder.new_block();
    builder.switch_to_block(entry);

    let c20 = builder.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            20,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let c22 = builder.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            22,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let sum = builder.emit(
        UpqNode::new(
            OpCode::IAdd,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            c20.raw(),
            c22.raw(),
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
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
            sum.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );

    let arena = builder.finish(MAIN_FN_ID, 0);
    assert!(
        arena.validate(),
        "constructed UpqFunctionArena must pass structural validation"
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
    module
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

#[test]
fn e2e_upq_to_linux_elf64_valid_header_and_machine() {
    let module = build_add_20_22_module();
    let elf = compile_upq_to_linux_elf64(&module)
        .expect("compile_upq_to_linux_elf64 should emit a valid ELF64 binary");

    assert!(
        elf.len() >= 120,
        "ELF64 image must include 64B ehdr + 56B phdr + code"
    );
    assert_eq!(&elf[0..4], b"\x7fELF", "ELF magic bytes mismatch");
    assert_eq!(elf[4], 2, "ELF class must be ELFCLASS64 (2)");
    assert_eq!(elf[5], 1, "ELF data encoding must be little-endian (1)");

    let e_type = u16::from_le_bytes([elf[16], elf[17]]);
    assert_eq!(e_type, 2, "ELF e_type must be ET_EXEC (2)");

    let e_machine = u16::from_le_bytes([elf[18], elf[19]]);
    assert_eq!(e_machine, 62, "ELF e_machine must be EM_X86_64 (62)");

    let e_entry = u64::from_le_bytes([
        elf[24], elf[25], elf[26], elf[27], elf[28], elf[29], elf[30], elf[31],
    ]);
    assert!(
        e_entry >= 0x0040_0000,
        "ELF e_entry must point into loadable virtual address space"
    );
}

#[test]
fn e2e_upq_to_windows_pe64_valid_headers_and_kernel32_imports() {
    let module = build_add_20_22_module();
    let pe = compile_upq_to_windows_pe64(&module)
        .expect("compile_upq_to_windows_pe64 should emit a valid PE32+ executable");

    assert!(
        pe.len() >= 0x100,
        "PE32+ image must contain DOS, COFF, Optional, and section headers"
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

    let machine = u16::from_le_bytes([pe[pe_off + 4], pe[pe_off + 5]]);
    assert_eq!(
        machine, 0x8664,
        "COFF Machine must be IMAGE_FILE_MACHINE_AMD64 (0x8664)"
    );

    let opt_off = pe_off + 24;
    let opt_magic = u16::from_le_bytes([pe[opt_off], pe[opt_off + 1]]);
    assert_eq!(
        opt_magic, 0x020B,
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
    assert!(
        contains_subslice(&pe, b"GetStdHandle"),
        "PE32+ import table must reference GetStdHandle"
    );
    assert!(
        contains_subslice(&pe, b"WriteFile"),
        "PE32+ import table must reference WriteFile"
    );
}

#[test]
fn e2e_upq_to_wasm_det_valid_v1_module() {
    let module = build_add_20_22_module();
    let wasm = compile_module_wasm32(&module)
        .expect("compile_module_wasm32 should emit a valid Wasm-Det v1 module");

    assert!(
        wasm.len() >= 8,
        "Wasm-Det binary must contain 8-byte header"
    );
    assert_eq!(&wasm[0..4], b"\0asm", "Wasm magic bytes must be \\0asm");
    assert_eq!(
        &wasm[4..8],
        &1u32.to_le_bytes(),
        "Wasm binary version must be 1"
    );
    assert!(
        contains_subslice(&wasm, b"main"),
        "Wasm-Det module must export the main entry function"
    );
}
