//! Pure zero-dependency Windows x86-64 PE32+ (`.exe`) executable emitter.
//!
//! Emits a self-contained, deterministic Windows CUI (`Subsystem = 3`) PE32+
//! binary with two sections:
//! - `.text` (`RVA 0x1000`, `RX 0x6000_0020`) containing compiled x86-64 machine
//!   code with RIP-relative IAT calls patched to `.idata` IAT slots:
//!   - Slot 0: `kernel32.dll!ExitProcess`
//!   - Slot 1: `kernel32.dll!GetStdHandle`
//!   - Slot 2: `kernel32.dll!WriteFile`
//! - `.idata` (next 4 KiB-aligned RVA, `RW 0xC000_0040`) containing the
//!   `IMAGE_IMPORT_DESCRIPTOR` table, ILT, IAT, DLL name, and
//!   `IMAGE_IMPORT_BY_NAME` entries.

use gift_ir::module::UpqModule;

use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

/// Standard Windows x86-64 PE32+ preferred load address (`0x0000_0001_4000_0000`).
pub const PE64_IMAGE_BASE: u64 = 0x0000_0001_4000_0000;
/// In-memory section alignment (4 KiB).
pub const PE64_SECTION_ALIGNMENT: u32 = 0x1000;
/// On-disk file alignment (512 bytes).
pub const PE64_FILE_ALIGNMENT: u32 = 0x0200;
/// Offset to the PE signature (`e_lfanew = 0x80`).
pub const PE64_E_LFANEW: u32 = 0x0080;
/// RVA of the `.text` code section.
pub const PE64_TEXT_RVA: u32 = 0x1000;
/// File-aligned total header size (DOS + PE + COFF + Optional + 2 Section Headers = 472 <= 512).
pub const PE64_SIZE_OF_HEADERS: u32 = 0x0200;

/// COFF `Machine` constant for AMD64 / x86-64.
pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
/// COFF `Characteristics`: `EXECUTABLE_IMAGE (0x0002) | LARGE_ADDRESS_AWARE (0x0020)`.
pub const IMAGE_FILE_CHARACTERISTICS_EXE: u16 = 0x0022;
/// PE32+ Optional Header `Magic`.
pub const PE32PLUS_MAGIC: u16 = 0x020B;
/// Windows Console User Interface subsystem (`IMAGE_SUBSYSTEM_WINDOWS_CUI`).
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
/// `HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT | TERMINAL_SERVER_AWARE`.
pub const PE64_DLL_CHARACTERISTICS: u16 = 0x8160;
/// `.text` characteristics: `CNT_CODE | MEM_EXECUTE | MEM_READ`.
pub const SCN_TEXT_RX: u32 = 0x6000_0020;
/// `.idata` characteristics: `CNT_INITIALIZED_DATA | MEM_READ | MEM_WRITE`.
pub const SCN_IDATA_RW: u32 = 0xC000_0040;

/// Canonical IAT slot index for `kernel32.dll!ExitProcess`.
pub const IAT_SLOT_EXIT_PROCESS: u8 = 0;
/// Canonical IAT slot index for `kernel32.dll!GetStdHandle`.
pub const IAT_SLOT_GET_STD_HANDLE: u8 = 1;
/// Canonical IAT slot index for `kernel32.dll!WriteFile`.
pub const IAT_SLOT_WRITE_FILE: u8 = 2;

// Fixed offsets within `.idata` (relative to `idata_rva`):
//   0x00..0x28 : Import Directory Table (2 x 20B IMAGE_IMPORT_DESCRIPTOR)
//   0x28..0x48 : Import Lookup Table (ILT: 4 x 8B)
//   0x48..0x68 : Import Address Table (IAT: 4 x 8B)
//   0x68..0x76 : "kernel32.dll\0\0" (14B, 2B-aligned)
//   0x76..0x84 : Hint(0u16) + "ExitProcess\0" (14B, 2B-aligned)
//   0x84..0x94 : Hint(0u16) + "GetStdHandle\0\0" (16B, 2B-aligned)
//   0x94..0xA0 : Hint(0u16) + "WriteFile\0" (12B, 2B-aligned)
const IDATA_IMPORT_DESC_SIZE: u32 = 40;
const IDATA_ILT_OFFSET: u32 = 0x28;
const IDATA_IAT_OFFSET: u32 = 0x48;
const IDATA_IAT_SIZE: u32 = 32;
const IDATA_DLL_NAME_OFFSET: u32 = 0x68;
const IDATA_HINT_EXIT_PROCESS: u32 = 0x76;
const IDATA_HINT_GET_STD_HANDLE: u32 = 0x84;
const IDATA_HINT_WRITE_FILE: u32 = 0x94;

/// Round `value` up to the next multiple of power-of-two `align`.
#[inline]
const fn align_up(value: u32, align: u32) -> u32 {
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value + (align - rem)
    }
}

/// Build the `.idata` section payload for `kernel32.dll` importing
/// `ExitProcess` (slot 0), `GetStdHandle` (slot 1), and `WriteFile` (slot 2).
fn build_idata_section(idata_rva: u32) -> Vec<u8> {
    let mut idata = Vec::with_capacity(0xA0);

    // 1. IMAGE_IMPORT_DESCRIPTOR[0] for kernel32.dll (20 bytes)
    idata.extend_from_slice(&(idata_rva + IDATA_ILT_OFFSET).to_le_bytes()); // OriginalFirstThunk (ILT)
    idata.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    idata.extend_from_slice(&0u32.to_le_bytes()); // ForwarderChain
    idata.extend_from_slice(&(idata_rva + IDATA_DLL_NAME_OFFSET).to_le_bytes()); // Name RVA
    idata.extend_from_slice(&(idata_rva + IDATA_IAT_OFFSET).to_le_bytes()); // FirstThunk (IAT)

    // 2. IMAGE_IMPORT_DESCRIPTOR[1] null terminator (20 bytes)
    idata.extend_from_slice(&[0u8; 20]);
    debug_assert_eq!(idata.len(), IDATA_ILT_OFFSET as usize);

    // 3. Import Lookup Table (ILT: 4 x u64)
    let hint_rvas: [u64; 4] = [
        u64::from(idata_rva + IDATA_HINT_EXIT_PROCESS),
        u64::from(idata_rva + IDATA_HINT_GET_STD_HANDLE),
        u64::from(idata_rva + IDATA_HINT_WRITE_FILE),
        0,
    ];
    for rva in hint_rvas {
        idata.extend_from_slice(&rva.to_le_bytes());
    }
    debug_assert_eq!(idata.len(), IDATA_IAT_OFFSET as usize);

    // 4. Import Address Table (IAT: 4 x u64, mirrors ILT on disk)
    for rva in hint_rvas {
        idata.extend_from_slice(&rva.to_le_bytes());
    }
    debug_assert_eq!(idata.len(), IDATA_DLL_NAME_OFFSET as usize);

    // 5. DLL name ("kernel32.dll\0" + 1 pad byte -> 14 bytes, ends at 0x76)
    idata.extend_from_slice(b"kernel32.dll\0\0");
    debug_assert_eq!(idata.len(), IDATA_HINT_EXIT_PROCESS as usize);

    // 6. IMAGE_IMPORT_BY_NAME: ExitProcess (2 + 12 = 14 bytes, ends at 0x84)
    idata.extend_from_slice(&0u16.to_le_bytes());
    idata.extend_from_slice(b"ExitProcess\0");
    debug_assert_eq!(idata.len(), IDATA_HINT_GET_STD_HANDLE as usize);

    // 7. IMAGE_IMPORT_BY_NAME: GetStdHandle (2 + 13 + 1 pad = 16 bytes, ends at 0x94)
    idata.extend_from_slice(&0u16.to_le_bytes());
    idata.extend_from_slice(b"GetStdHandle\0\0");
    debug_assert_eq!(idata.len(), IDATA_HINT_WRITE_FILE as usize);

    // 8. IMAGE_IMPORT_BY_NAME: WriteFile (2 + 10 = 12 bytes, ends at 0xA0)
    idata.extend_from_slice(&0u16.to_le_bytes());
    idata.extend_from_slice(b"WriteFile\0");
    debug_assert_eq!(idata.len(), 0xA0);

    idata
}

/// Emit a 40-byte PE `IMAGE_SECTION_HEADER`.
fn push_section_header(
    out: &mut Vec<u8>,
    name: &[u8; 8],
    virtual_size: u32,
    virtual_address: u32,
    size_of_raw_data: u32,
    pointer_to_raw_data: u32,
    characteristics: u32,
) {
    out.extend_from_slice(name);
    out.extend_from_slice(&virtual_size.to_le_bytes());
    out.extend_from_slice(&virtual_address.to_le_bytes());
    out.extend_from_slice(&size_of_raw_data.to_le_bytes());
    out.extend_from_slice(&pointer_to_raw_data.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // PointerToRelocations
    out.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    out.extend_from_slice(&0u16.to_le_bytes()); // NumberOfRelocations
    out.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    out.extend_from_slice(&characteristics.to_le_bytes());
}

/// Emit a complete Windows x86-64 PE32+ `.exe` executable from a compiled
/// [`CompiledX86Image`], patching all `image.iat_fixups` to `.idata` IAT slots.
#[must_use]
pub fn emit_pe64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let mut text = if image.code.is_empty() {
        vec![0xC3] // minimal `ret` if empty
    } else {
        image.code.clone()
    };

    let entry_offset = u32::try_from(image.entry_offset).expect("PE64 entry_offset overflow");
    let text_virtual_size = u32::try_from(text.len()).expect("PE64 .text size overflow");
    let text_raw_size = align_up(text_virtual_size, PE64_FILE_ALIGNMENT);
    let idata_rva = PE64_TEXT_RVA + align_up(text_virtual_size, PE64_SECTION_ALIGNMENT);

    // Patch RIP-relative `call qword ptr [rip + disp32]` fixups to exact .idata IAT slots.
    for &(patch_offset, iat_slot) in &image.iat_fixups {
        if let Some(slot_bytes) = text.get_mut(patch_offset..patch_offset + 4) {
            let target_rva = idata_rva + IDATA_IAT_OFFSET + u32::from(iat_slot) * 8;
            let next_rip_rva = PE64_TEXT_RVA + (patch_offset as u32) + 4;
            let disp32 = (i64::from(target_rva) - i64::from(next_rip_rva)) as i32;
            slot_bytes.copy_from_slice(&disp32.to_le_bytes());
        }
    }

    let idata = build_idata_section(idata_rva);
    let idata_virtual_size = idata.len() as u32;
    let idata_raw_size = align_up(idata_virtual_size, PE64_FILE_ALIGNMENT);
    let idata_file_offset = PE64_SIZE_OF_HEADERS + text_raw_size;
    let size_of_image = align_up(idata_rva + idata_virtual_size, PE64_SECTION_ALIGNMENT);

    let total_file_size = (PE64_SIZE_OF_HEADERS + text_raw_size + idata_raw_size) as usize;
    let mut out = Vec::with_capacity(total_file_size);

    // 1. DOS Header (128 bytes, e_lfanew = 0x80)
    let mut dos = [0u8; PE64_E_LFANEW as usize];
    dos[0] = b'M';
    dos[1] = b'Z';
    dos[0x3C..0x40].copy_from_slice(&PE64_E_LFANEW.to_le_bytes());
    out.extend_from_slice(&dos);

    // 2. PE Signature (4 bytes)
    out.extend_from_slice(b"PE\0\0");

    // 3. COFF File Header (20 bytes)
    out.extend_from_slice(&IMAGE_FILE_MACHINE_AMD64.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // NumberOfSections = 2 (.text, .idata)
    out.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp (deterministic)
    out.extend_from_slice(&0u32.to_le_bytes()); // PointerToSymbolTable
    out.extend_from_slice(&0u32.to_le_bytes()); // NumberOfSymbols
    out.extend_from_slice(&240u16.to_le_bytes()); // SizeOfOptionalHeader (PE32+ = 240B)
    out.extend_from_slice(&IMAGE_FILE_CHARACTERISTICS_EXE.to_le_bytes());

    // 4. PE32+ Optional Header (240 bytes)
    let opt_start = out.len();
    // Standard fields (24 bytes)
    out.extend_from_slice(&PE32PLUS_MAGIC.to_le_bytes());
    out.push(0); // MajorLinkerVersion
    out.push(3); // MinorLinkerVersion
    out.extend_from_slice(&text_raw_size.to_le_bytes()); // SizeOfCode
    out.extend_from_slice(&idata_raw_size.to_le_bytes()); // SizeOfInitializedData
    out.extend_from_slice(&0u32.to_le_bytes()); // SizeOfUninitializedData
    out.extend_from_slice(&(PE64_TEXT_RVA + entry_offset).to_le_bytes()); // AddressOfEntryPoint
    out.extend_from_slice(&PE64_TEXT_RVA.to_le_bytes()); // BaseOfCode

    // Windows-specific fields (88 bytes)
    out.extend_from_slice(&PE64_IMAGE_BASE.to_le_bytes());
    out.extend_from_slice(&PE64_SECTION_ALIGNMENT.to_le_bytes());
    out.extend_from_slice(&PE64_FILE_ALIGNMENT.to_le_bytes());
    out.extend_from_slice(&6u16.to_le_bytes()); // MajorOperatingSystemVersion
    out.extend_from_slice(&0u16.to_le_bytes()); // MinorOperatingSystemVersion
    out.extend_from_slice(&0u16.to_le_bytes()); // MajorImageVersion
    out.extend_from_slice(&3u16.to_le_bytes()); // MinorImageVersion
    out.extend_from_slice(&6u16.to_le_bytes()); // MajorSubsystemVersion
    out.extend_from_slice(&0u16.to_le_bytes()); // MinorSubsystemVersion
    out.extend_from_slice(&0u32.to_le_bytes()); // Win32VersionValue
    out.extend_from_slice(&size_of_image.to_le_bytes());
    out.extend_from_slice(&PE64_SIZE_OF_HEADERS.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // CheckSum
    out.extend_from_slice(&IMAGE_SUBSYSTEM_WINDOWS_CUI.to_le_bytes());
    out.extend_from_slice(&PE64_DLL_CHARACTERISTICS.to_le_bytes());
    out.extend_from_slice(&0x0010_0000u64.to_le_bytes()); // SizeOfStackReserve (1 MiB)
    out.extend_from_slice(&0x0000_1000u64.to_le_bytes()); // SizeOfStackCommit (4 KiB)
    out.extend_from_slice(&0x0010_0000u64.to_le_bytes()); // SizeOfHeapReserve (1 MiB)
    out.extend_from_slice(&0x0000_1000u64.to_le_bytes()); // SizeOfHeapCommit (4 KiB)
    out.extend_from_slice(&0u32.to_le_bytes()); // LoaderFlags
    out.extend_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes

    // Data Directories (16 x 8 = 128 bytes)
    for dir_idx in 0..16usize {
        match dir_idx {
            1 => {
                // DataDirectory[1]: Import Table
                out.extend_from_slice(&idata_rva.to_le_bytes());
                out.extend_from_slice(&IDATA_IMPORT_DESC_SIZE.to_le_bytes());
            }
            12 => {
                // DataDirectory[12]: Import Address Table (IAT)
                out.extend_from_slice(&(idata_rva + IDATA_IAT_OFFSET).to_le_bytes());
                out.extend_from_slice(&IDATA_IAT_SIZE.to_le_bytes());
            }
            _ => {
                out.extend_from_slice(&0u32.to_le_bytes());
                out.extend_from_slice(&0u32.to_le_bytes());
            }
        }
    }
    debug_assert_eq!(out.len() - opt_start, 240);

    // 5. Section Headers (2 x 40 = 80 bytes)
    push_section_header(
        &mut out,
        b".text\0\0\0",
        text_virtual_size,
        PE64_TEXT_RVA,
        text_raw_size,
        PE64_SIZE_OF_HEADERS,
        SCN_TEXT_RX,
    );
    push_section_header(
        &mut out,
        b".idata\0\0",
        idata_virtual_size,
        idata_rva,
        idata_raw_size,
        idata_file_offset,
        SCN_IDATA_RW,
    );

    // Pad headers to SizeOfHeaders (0x200)
    out.resize(PE64_SIZE_OF_HEADERS as usize, 0);

    // 6. Section 1: .text (file-aligned)
    out.extend_from_slice(&text);
    out.resize((PE64_SIZE_OF_HEADERS + text_raw_size) as usize, 0);

    // 7. Section 2: .idata (file-aligned)
    out.extend_from_slice(&idata);
    out.resize(total_file_size, 0);

    out
}

/// Lower an [`UpqModule`] directly to a runnable Windows x86-64 PE32+ `.exe`
/// executable (0-`rustc` main path, Microsoft x64 ABI).
pub fn compile_upq_to_windows_pe64(module: &UpqModule) -> Result<Vec<u8>, String> {
    let image = compile_upq_module_x86_64(module, X86Abi::Win64)?;
    Ok(emit_pe64_from_image(&image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
    };

    fn read_u16_le(buf: &[u8], off: usize) -> u16 {
        u16::from_le_bytes([buf[off], buf[off + 1]])
    }

    fn read_u32_le(buf: &[u8], off: usize) -> u32 {
        u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn read_u64_le(buf: &[u8], off: usize) -> u64 {
        u64::from_le_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
            buf[off + 4],
            buf[off + 5],
            buf[off + 6],
            buf[off + 7],
        ])
    }

    #[test]
    fn pe64_emits_valid_headers_sections_and_kernel32_imports() {
        // Minimal Win64 stub:
        //   sub rsp, 0x28          (48 83 EC 28)
        //   xor ecx, ecx           (31 C9)
        //   call [rip + disp32]    (FF 15 00 00 00 00) -> ExitProcess (slot 0)
        let image = CompiledX86Image {
            code: vec![
                0x48, 0x83, 0xEC, 0x28, 0x31, 0xC9, 0xFF, 0x15, 0x00, 0x00, 0x00, 0x00,
            ],
            entry_offset: 0,
            iat_fixups: vec![(8, IAT_SLOT_EXIT_PROCESS)],
        };
        let pe = emit_pe64_from_image(&image);

        // DOS header: MZ + e_lfanew = 0x80
        assert_eq!(&pe[0..2], b"MZ");
        assert_eq!(read_u32_le(&pe, 0x3C), 0x80);

        // PE signature at 0x80
        assert_eq!(&pe[0x80..0x84], b"PE\0\0");

        // COFF header at 0x84
        assert_eq!(read_u16_le(&pe, 0x84), IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(read_u16_le(&pe, 0x86), 2); // NumberOfSections
        assert_eq!(read_u16_le(&pe, 0x94), 240); // SizeOfOptionalHeader
        assert_eq!(read_u16_le(&pe, 0x96), IMAGE_FILE_CHARACTERISTICS_EXE);

        // Optional header (PE32+) at 0x98
        assert_eq!(read_u16_le(&pe, 0x98), PE32PLUS_MAGIC);
        assert_eq!(read_u32_le(&pe, 0x98 + 16), PE64_TEXT_RVA); // AddressOfEntryPoint
        assert_eq!(read_u64_le(&pe, 0x98 + 24), PE64_IMAGE_BASE);
        assert_eq!(read_u32_le(&pe, 0x98 + 32), PE64_SECTION_ALIGNMENT);
        assert_eq!(read_u32_le(&pe, 0x98 + 36), PE64_FILE_ALIGNMENT);
        assert_eq!(read_u16_le(&pe, 0x98 + 68), IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert_eq!(read_u16_le(&pe, 0x98 + 70), PE64_DLL_CHARACTERISTICS);

        // DataDirectory[1] (Import Table) at 0x98 + 112 + 8 = 0x110
        let idata_rva = 0x2000u32;
        assert_eq!(read_u32_le(&pe, 0x110), idata_rva);
        assert_eq!(read_u32_le(&pe, 0x114), IDATA_IMPORT_DESC_SIZE);

        // DataDirectory[12] (IAT) at 0x98 + 112 + 12*8 = 0x168
        assert_eq!(read_u32_le(&pe, 0x168), idata_rva + IDATA_IAT_OFFSET);
        assert_eq!(read_u32_le(&pe, 0x16C), IDATA_IAT_SIZE);

        // Section headers at 0x188 (.text) and 0x1B0 (.idata)
        assert_eq!(&pe[0x188..0x190], b".text\0\0\0");
        assert_eq!(read_u32_le(&pe, 0x188 + 12), PE64_TEXT_RVA);
        assert_eq!(read_u32_le(&pe, 0x188 + 36), SCN_TEXT_RX);

        assert_eq!(&pe[0x1B0..0x1B8], b".idata\0\0");
        assert_eq!(read_u32_le(&pe, 0x1B0 + 12), idata_rva);
        assert_eq!(read_u32_le(&pe, 0x1B0 + 36), SCN_IDATA_RW);

        // Verify RIP-relative patch in .text (at file offset 0x200 + 8):
        // next_rip_rva = 0x1000 + 8 + 4 = 0x100C
        // target_rva   = 0x2000 + 0x48 = 0x2048 (IAT slot 0: ExitProcess)
        // expected disp32 = 0x2048 - 0x100C = 0x103C
        let patched_disp = i32::from_le_bytes([pe[0x208], pe[0x209], pe[0x20A], pe[0x20B]]);
        assert_eq!(patched_disp, 0x103C);

        // Verify .idata contains kernel32.dll and all 3 imported symbols
        let idata_off = 0x400usize;
        assert_eq!(read_u32_le(&pe, idata_off), idata_rva + IDATA_ILT_OFFSET);
        assert_eq!(
            read_u32_le(&pe, idata_off + 12),
            idata_rva + IDATA_DLL_NAME_OFFSET
        );
        assert_eq!(
            read_u32_le(&pe, idata_off + 16),
            idata_rva + IDATA_IAT_OFFSET
        );
        let idata_slice = &pe[idata_off..];
        assert!(idata_slice.windows(12).any(|w| w == b"kernel32.dll"));
        assert!(idata_slice.windows(11).any(|w| w == b"ExitProcess"));
        assert!(idata_slice.windows(12).any(|w| w == b"GetStdHandle"));
        assert!(idata_slice.windows(9).any(|w| w == b"WriteFile"));
    }

    #[test]
    fn pe64_patches_all_three_iat_slots_and_nonzero_entry_offset() {
        let image = CompiledX86Image {
            code: vec![
                0xFF, 0x15, 0x00, 0x00, 0x00, 0x00, // slot 1: GetStdHandle (patch @ 2)
                0xFF, 0x15, 0x00, 0x00, 0x00, 0x00, // slot 2: WriteFile    (patch @ 8)
                0xFF, 0x15, 0x00, 0x00, 0x00, 0x00, // slot 0: ExitProcess  (patch @ 14)
            ],
            entry_offset: 6,
            iat_fixups: vec![
                (2, IAT_SLOT_GET_STD_HANDLE),
                (8, IAT_SLOT_WRITE_FILE),
                (14, IAT_SLOT_EXIT_PROCESS),
            ],
        };
        let pe = emit_pe64_from_image(&image);

        // AddressOfEntryPoint = 0x1000 + 6
        assert_eq!(read_u32_le(&pe, 0x98 + 16), 0x1006);

        let d0 = i32::from_le_bytes([pe[0x202], pe[0x203], pe[0x204], pe[0x205]]);
        let d1 = i32::from_le_bytes([pe[0x208], pe[0x209], pe[0x20A], pe[0x20B]]);
        let d2 = i32::from_le_bytes([pe[0x20E], pe[0x20F], pe[0x210], pe[0x211]]);

        assert_eq!(d0, 0x2050i32 - 0x1006i32); // GetStdHandle (slot 1 @ 0x2050)
        assert_eq!(d1, 0x2058i32 - 0x100Ci32); // WriteFile    (slot 2 @ 0x2058)
        assert_eq!(d2, 0x2048i32 - 0x1012i32); // ExitProcess  (slot 0 @ 0x2048)
    }

    #[test]
    fn compile_upq_to_windows_pe64_emits_valid_exe() {
        let mut module = UpqModule::new("win64_exit42");
        module.intern_default_types();
        let fn_id = 1u64;
        module.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(fn_id);

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let c42 = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                42,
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
                c42.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(fn_id, 1));

        let pe = compile_upq_to_windows_pe64(&module).expect("PE64 compile should succeed");
        assert_eq!(&pe[0..2], b"MZ");
        assert_eq!(&pe[0x80..0x84], b"PE\0\0");
        assert_eq!(read_u16_le(&pe, 0x84), IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(read_u16_le(&pe, 0x98), PE32PLUS_MAGIC);
    }
}
