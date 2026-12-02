// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `macho64` (part 1).

use super::*;
use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
};

pub(super) fn sample_module() -> UpqModule {
    let mut module = UpqModule::new("macho64_test");
    module.intern_default_types();
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let c = cfg.emit(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            7,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    cfg.emit(
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            c.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    module.fn_sigs.push(IrFnSig {
        fn_def_id: 1,
        name: String::from("main"),
        param_count: 0,
        param_types: Vec::new(),
        ret_type: TY_I64,
        zone: ZoneTag::ZoneA,
        forbid_cow_clone: true,
        declared_effects: Vec::new(),
        unwind_tier: UnwindTier::NoUnwind,
    });
    module.functions.push(cfg.finish(1, 1));
    module.entry_fn_id = Some(1);
    module
}

#[test]
fn macho64_emits_valid_apple_silicon_executable_and_passes_validator() {
    let macho = emit_macho64_aarch64(&sample_module()).expect("Mach-O 64 emission must succeed");
    assert!((macho.len() as u64).is_multiple_of(MACHO_PAGE_SIZE));
    assert!(macho.len() >= (MACHO_PAGE_SIZE * 2) as usize);

    let info = validate_macho64(&macho).expect("Mach-O 64 structural validation must pass");
    assert_eq!(
        (
            info.magic,
            info.cputype,
            info.cpusubtype,
            info.filetype,
            info.ncmds,
            info.flags
        ),
        (
            MH_MAGIC_64,
            CPU_TYPE_ARM64,
            CPU_SUBTYPE_ARM64_ALL,
            MH_EXECUTE,
            7,
            MH_FLAGS_DEFAULT
        )
    );
    assert_eq!(
        (info.text_vmaddr, info.text_fileoff, info.entryoff),
        (
            MACHO_TEXT_VMADDR,
            MACHO_TEXT_FILE_OFFSET,
            MACHO_TEXT_FILE_OFFSET
        )
    );
    assert!(info.text_size > 0 && info.text_size.is_multiple_of(4));
    assert_eq!(info.dylinker, "/usr/lib/dyld");
    assert_eq!(
        info.dylibs,
        vec![String::from("/usr/lib/libSystem.B.dylib")]
    );
    assert_eq!(info.segments, vec!["__PAGEZERO", "__TEXT", "__LINKEDIT"]);
    assert!(u64::from(info.code_signature_offset).is_multiple_of(16));
    assert!(info.code_signature_size > CS_SUPERBLOB_HEADER_SIZE as u32);

    let off = info.entryoff as usize;
    let w: Vec<u32> = macho[off..off + 12]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| u32::from_le_bytes(b))
        .collect();
    assert_eq!(w[0] >> 26, 0b100101);
    assert_eq!(w[1], 0xD280_0030);
    assert_eq!(w[2], 0xD400_1001);
}

#[test]
fn validate_macho64_rejects_corrupted_magic_and_cpu_type() {
    let module = sample_module();
    let mut macho = emit_macho64_aarch64(&module).expect("Mach-O emission");
    macho[0] = 0x00;
    assert!(matches!(
        validate_macho64(&macho),
        Err(MachoError::InvalidMagic(_))
    ));

    let mut bad_cpu = emit_macho64_aarch64(&module).expect("Mach-O emission");
    bad_cpu[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes());
    assert!(matches!(
        validate_macho64(&bad_cpu),
        Err(MachoError::InvalidCpuType(0x0100_0007))
    ));
}
