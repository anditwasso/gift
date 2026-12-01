//! Pure zero-dependency Windows x86-64 PE32+ (`.exe`) executable emitter.
//! Emits deterministic CUI PE32+ binaries with `.text` (RX) and `.idata` (RW) importing
//! `kernel32.dll!{ExitProcess, GetStdHandle, WriteFile}`.

use gift_ir::module::UpqModule;

use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

pub const PE64_IMAGE_BASE: u64 = 0x0000_0001_4000_0000;
pub const PE64_SECTION_ALIGNMENT: u32 = 0x1000;
pub const PE64_FILE_ALIGNMENT: u32 = 0x0200;
pub const PE64_E_LFANEW: u32 = 0x0080;
pub const PE64_TEXT_RVA: u32 = 0x1000;
pub const PE64_SIZE_OF_HEADERS: u32 = 0x0200;

pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
pub const IMAGE_FILE_CHARACTERISTICS_EXE: u16 = 0x0022;
pub const PE32PLUS_MAGIC: u16 = 0x020B;
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
pub const PE64_DLL_CHARACTERISTICS: u16 = 0x8160;
pub const SCN_TEXT_RX: u32 = 0x6000_0020;
pub const SCN_IDATA_RW: u32 = 0xC000_0040;
pub const SCN_BSS_RW: u32 = 0xC000_0080;
const PE64_BSS_ARENA_SIZE: u32 = 0x1_0000;

pub const IAT_SLOT_EXIT_PROCESS: u8 = 0;
pub const IAT_SLOT_GET_STD_HANDLE: u8 = 1;
pub const IAT_SLOT_WRITE_FILE: u8 = 2;

const IDATA_IMPORT_DESC_SIZE: u32 = 40;
const IDATA_ILT_OFFSET: u32 = 0x28;
const IDATA_IAT_OFFSET: u32 = 0x48;
const IDATA_IAT_SIZE: u32 = 32;
const IDATA_DLL_NAME_OFFSET: u32 = 0x68;
const IDATA_HINT_EXIT_PROCESS: u32 = 0x76;
const IDATA_HINT_GET_STD_HANDLE: u32 = 0x84;
const IDATA_HINT_WRITE_FILE: u32 = 0x94;

#[inline]
const fn align_up(value: u32, align: u32) -> u32 {
    let rem = value % align;
    if rem == 0 { value } else { value + (align - rem) }
}

fn push_u16(out: &mut Vec<u8>, vals: &[u16]) {
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn push_u32(out: &mut Vec<u8>, vals: &[u32]) {
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn push_u64(out: &mut Vec<u8>, vals: &[u64]) {
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn build_idata_section(idata_rva: u32) -> Vec<u8> {
    let mut idata = Vec::with_capacity(0xA0);
    push_u32(
        &mut idata,
        &[
            idata_rva + IDATA_ILT_OFFSET,
            0,
            0,
            idata_rva + IDATA_DLL_NAME_OFFSET,
            idata_rva + IDATA_IAT_OFFSET,
        ],
    );
    idata.extend_from_slice(&[0u8; 20]);
    let hint_rvas = [
        u64::from(idata_rva + IDATA_HINT_EXIT_PROCESS),
        u64::from(idata_rva + IDATA_HINT_GET_STD_HANDLE),
        u64::from(idata_rva + IDATA_HINT_WRITE_FILE),
        0,
    ];
    push_u64(&mut idata, &hint_rvas); // ILT
    push_u64(&mut idata, &hint_rvas); // IAT
    // DLL name (14B) + Hint/Name entries for ExitProcess (14B), GetStdHandle (16B), WriteFile (12B)
    idata.extend_from_slice(
        b"kernel32.dll\0\0\0\0ExitProcess\0\0\0GetStdHandle\0\0\0\0WriteFile\0",
    );
    debug_assert_eq!(idata.len(), 0xA0);
    idata
}

fn push_section_header(
    out: &mut Vec<u8>,
    name: &[u8; 8],
    vsize: u32,
    vaddr: u32,
    raw_size: u32,
    raw_ptr: u32,
    characteristics: u32,
) {
    out.extend_from_slice(name);
    push_u32(out, &[vsize, vaddr, raw_size, raw_ptr, 0, 0, 0, characteristics]);
}

/// Emit a complete Windows x86-64 PE32+ `.exe` executable from a compiled [`CompiledX86Image`].
#[must_use]
pub fn emit_pe64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let mut text = if image.code.is_empty() { vec![0xC3] } else { image.code.clone() };
    let entry_offset = u32::try_from(image.entry_offset).expect("PE64 entry_offset overflow");
    let text_vsize = u32::try_from(text.len()).expect("PE64 .text size overflow");
    let text_raw_size = align_up(text_vsize, PE64_FILE_ALIGNMENT);
    let idata_rva = PE64_TEXT_RVA + align_up(text_vsize, PE64_SECTION_ALIGNMENT);

    for &(patch_offset, iat_slot) in &image.iat_fixups {
        if let Some(slot_bytes) = text.get_mut(patch_offset..patch_offset + 4) {
            let target_rva = idata_rva + IDATA_IAT_OFFSET + u32::from(iat_slot) * 8;
            let next_rip_rva = PE64_TEXT_RVA + (patch_offset as u32) + 4;
            let disp32 = (i64::from(target_rva) - i64::from(next_rip_rva)) as i32;
            slot_bytes.copy_from_slice(&disp32.to_le_bytes());
        }
    }

    let idata = build_idata_section(idata_rva);
    let idata_vsize = idata.len() as u32;
    let idata_raw_size = align_up(idata_vsize, PE64_FILE_ALIGNMENT);
    let idata_file_offset = PE64_SIZE_OF_HEADERS + text_raw_size;
    let has_bss = !image.bss_fixups.is_empty();
    let bss_rva = align_up(idata_rva + idata_vsize, PE64_SECTION_ALIGNMENT);
    if has_bss {
        for &patch_offset in &image.bss_fixups {
            if let Some(slot_bytes) = text.get_mut(patch_offset..patch_offset + 4) {
                let next_rip_rva = PE64_TEXT_RVA + (patch_offset as u32) + 4;
                let disp32 = (i64::from(bss_rva) - i64::from(next_rip_rva)) as i32;
                slot_bytes.copy_from_slice(&disp32.to_le_bytes());
            }
        }
    }
    let num_sections: u16 = if has_bss { 3 } else { 2 };
    let size_of_uninit_data = if has_bss { PE64_BSS_ARENA_SIZE } else { 0 };
    let size_of_image = if has_bss {
        align_up(bss_rva + PE64_BSS_ARENA_SIZE, PE64_SECTION_ALIGNMENT)
    } else {
        align_up(idata_rva + idata_vsize, PE64_SECTION_ALIGNMENT)
    };
    let total_file_size = (PE64_SIZE_OF_HEADERS + text_raw_size + idata_raw_size) as usize;
    let mut out = Vec::with_capacity(total_file_size);

    // 1. DOS Header (128B) + PE Signature (4B) + COFF Header (20B)
    let mut dos = [0u8; PE64_E_LFANEW as usize];
    dos[0..2].copy_from_slice(b"MZ");
    dos[0x3C..0x40].copy_from_slice(&PE64_E_LFANEW.to_le_bytes());
    out.extend_from_slice(&dos);
    out.extend_from_slice(b"PE\0\0");
    push_u16(&mut out, &[IMAGE_FILE_MACHINE_AMD64, num_sections]);
    push_u32(&mut out, &[0, 0, 0]);
    push_u16(&mut out, &[240, IMAGE_FILE_CHARACTERISTICS_EXE]);

    // 2. PE32+ Optional Header (240B: 24B standard + 88B Windows + 128B data directories)
    let opt_start = out.len();
    push_u16(&mut out, &[PE32PLUS_MAGIC]);
    out.extend_from_slice(&[0, 3]);
    push_u32(&mut out, &[text_raw_size, idata_raw_size, size_of_uninit_data, PE64_TEXT_RVA + entry_offset, PE64_TEXT_RVA]);
    push_u64(&mut out, &[PE64_IMAGE_BASE]);
    push_u32(&mut out, &[PE64_SECTION_ALIGNMENT, PE64_FILE_ALIGNMENT]);
    push_u16(&mut out, &[6, 0, 0, 3, 6, 0]);
    push_u32(&mut out, &[0, size_of_image, PE64_SIZE_OF_HEADERS, 0]);
    push_u16(&mut out, &[IMAGE_SUBSYSTEM_WINDOWS_CUI, PE64_DLL_CHARACTERISTICS]);
    push_u64(&mut out, &[0x0010_0000, 0x0000_1000, 0x0010_0000, 0x0000_1000]);
    push_u32(&mut out, &[0, 16]);
    for dir_idx in 0..16usize {
        let entry = match dir_idx {
            1 => [idata_rva, IDATA_IMPORT_DESC_SIZE],
            12 => [idata_rva + IDATA_IAT_OFFSET, IDATA_IAT_SIZE],
            _ => [0, 0],
        };
        push_u32(&mut out, &entry);
    }
    debug_assert_eq!(out.len() - opt_start, 240);

    // 3. Section Headers + padded .text & .idata payloads
    push_section_header(
        &mut out, b".text\0\0\0", text_vsize, PE64_TEXT_RVA, text_raw_size, PE64_SIZE_OF_HEADERS, SCN_TEXT_RX,
    );
    push_section_header(
        &mut out, b".idata\0\0", idata_vsize, idata_rva, idata_raw_size, idata_file_offset, SCN_IDATA_RW,
    );
    if has_bss {
        push_section_header(
            &mut out, b".bss\0\0\0\0", PE64_BSS_ARENA_SIZE, bss_rva, 0, 0, SCN_BSS_RW,
        );
    }
    out.resize(PE64_SIZE_OF_HEADERS as usize, 0);
    out.extend_from_slice(&text);
    out.resize((PE64_SIZE_OF_HEADERS + text_raw_size) as usize, 0);
    out.extend_from_slice(&idata);
    out.resize(total_file_size, 0);
    out
}

/// Lower an [`UpqModule`] directly to a runnable Windows x86-64 PE32+ `.exe` executable.
pub fn compile_upq_to_windows_pe64(module: &UpqModule) -> Result<Vec<u8>, String> {
    Ok(emit_pe64_from_image(&compile_upq_module_x86_64(module, X86Abi::Win64)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag};

    fn le_u16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes(b[o..o + 2].try_into().unwrap()) }
    fn le_u32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
    fn le_i32(b: &[u8], o: usize) -> i32 { i32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
    fn le_u64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }

    #[test]
    fn pe64_emits_valid_headers_sections_and_kernel32_imports() {
        let image = CompiledX86Image {
            code: vec![0x48, 0x83, 0xEC, 0x28, 0x31, 0xC9, 0xFF, 0x15, 0, 0, 0, 0],
            entry_offset: 0,
            iat_fixups: vec![(8, IAT_SLOT_EXIT_PROCESS)],
            bss_fixups: Vec::new(),
        };
        let pe = emit_pe64_from_image(&image);
        assert_eq!(&pe[0..2], b"MZ");
        assert_eq!(le_u32(&pe, 0x3C), 0x80);
        assert_eq!(&pe[0x80..0x84], b"PE\0\0");
        assert_eq!(le_u16(&pe, 0x84), IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(le_u16(&pe, 0x86), 2);
        assert_eq!(le_u16(&pe, 0x94), 240);
        assert_eq!(le_u16(&pe, 0x96), IMAGE_FILE_CHARACTERISTICS_EXE);

        assert_eq!(le_u16(&pe, 0x98), PE32PLUS_MAGIC);
        assert_eq!(le_u32(&pe, 0x98 + 16), PE64_TEXT_RVA);
        assert_eq!(le_u64(&pe, 0x98 + 24), PE64_IMAGE_BASE);
        assert_eq!(le_u32(&pe, 0x98 + 32), PE64_SECTION_ALIGNMENT);
        assert_eq!(le_u32(&pe, 0x98 + 36), PE64_FILE_ALIGNMENT);
        assert_eq!(le_u16(&pe, 0x98 + 68), IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert_eq!(le_u16(&pe, 0x98 + 70), PE64_DLL_CHARACTERISTICS);

        let idata_rva = 0x2000u32;
        assert_eq!(le_u32(&pe, 0x110), idata_rva);
        assert_eq!(le_u32(&pe, 0x114), IDATA_IMPORT_DESC_SIZE);
        assert_eq!(le_u32(&pe, 0x168), idata_rva + IDATA_IAT_OFFSET);
        assert_eq!(le_u32(&pe, 0x16C), IDATA_IAT_SIZE);

        assert_eq!(&pe[0x188..0x190], b".text\0\0\0");
        assert_eq!(le_u32(&pe, 0x188 + 12), PE64_TEXT_RVA);
        assert_eq!(le_u32(&pe, 0x188 + 36), SCN_TEXT_RX);
        assert_eq!(&pe[0x1B0..0x1B8], b".idata\0\0");
        assert_eq!(le_u32(&pe, 0x1B0 + 12), idata_rva);
        assert_eq!(le_u32(&pe, 0x1B0 + 36), SCN_IDATA_RW);
        assert_eq!(le_i32(&pe, 0x208), 0x103C);

        let idata_off = 0x400usize;
        assert_eq!(le_u32(&pe, idata_off), idata_rva + IDATA_ILT_OFFSET);
        assert_eq!(le_u32(&pe, idata_off + 12), idata_rva + IDATA_DLL_NAME_OFFSET);
        assert_eq!(le_u32(&pe, idata_off + 16), idata_rva + IDATA_IAT_OFFSET);
        let idata_slice = &pe[idata_off..];
        for sym in [b"kernel32.dll".as_slice(), b"ExitProcess", b"GetStdHandle", b"WriteFile"] {
            assert!(idata_slice.windows(sym.len()).any(|w| w == sym));
        }
    }

    #[test]
    fn pe64_patches_all_three_iat_slots_and_nonzero_entry_offset() {
        let image = CompiledX86Image {
            code: vec![0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0],
            entry_offset: 6,
            iat_fixups: vec![
                (2, IAT_SLOT_GET_STD_HANDLE),
                (8, IAT_SLOT_WRITE_FILE),
                (14, IAT_SLOT_EXIT_PROCESS),
            ],
            bss_fixups: Vec::new(),
        };
        let pe = emit_pe64_from_image(&image);
        assert_eq!(le_u32(&pe, 0x98 + 16), 0x1006);
        assert_eq!(le_i32(&pe, 0x202), 0x2050 - 0x1006);
        assert_eq!(le_i32(&pe, 0x208), 0x2058 - 0x100C);
        assert_eq!(le_i32(&pe, 0x20E), 0x2048 - 0x1012);
    }

    #[test]
    fn compile_upq_to_windows_pe64_emits_valid_exe() {
        let mut module = UpqModule::new("win64_exit42");
        module.intern_default_types();
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1, name: String::from("main"), param_count: 0, param_types: Vec::new(),
            ret_type: TY_I64, zone: ZoneTag::ZoneA, forbid_cow_clone: true,
            declared_effects: Vec::new(), unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let c42 = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind,
                MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), 42, 0,
            ),
            TY_I64, DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                c42.raw(), 0, 0,
            ),
            TY_UNIT, DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(1, 1));

        let pe = compile_upq_to_windows_pe64(&module).expect("PE64 compile should succeed");
        assert_eq!(&pe[0..2], b"MZ");
        assert_eq!(&pe[0x80..0x84], b"PE\0\0");
        assert_eq!(le_u16(&pe, 0x84), IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(le_u16(&pe, 0x98), PE32PLUS_MAGIC);
    }
}
