//! Pure zero-dependency Windows x86-64 PE32+ (`.exe`) executable emitter and structural validator.
//! Emits deterministic CUI PE32+ binaries with `.text` (RX), `.idata` (RW) importing
//! `kernel32.dll!{ExitProcess, GetStdHandle, WriteFile}`, and optional `.bss` (RW) arena.

use std::fmt;

use gift_ir::module::UpqModule;

use crate::backend_common::{align_up_u64, align_up_usize};
use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

pub const PE64_IMAGE_BASE: u64 = 0x0000_0001_4000_0000;
pub const PE64_SECTION_ALIGNMENT: u32 = 0x1000;
pub const PE64_FILE_ALIGNMENT: u32 = 0x0200;
pub const PE64_E_LFANEW: u32 = 0x0080;
pub const PE64_TEXT_RVA: u32 = 0x1000;
pub const PE64_SIZE_OF_HEADERS: u32 = 0x0200;

pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
pub const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
pub const IMAGE_FILE_LARGE_ADDRESS_AWARE: u16 = 0x0020;
pub const IMAGE_FILE_CHARACTERISTICS_EXE: u16 =
    IMAGE_FILE_EXECUTABLE_IMAGE | IMAGE_FILE_LARGE_ADDRESS_AWARE;

pub const PE32PLUS_MAGIC: u16 = 0x020B;
pub const PE32PLUS_OPTIONAL_HEADER_SIZE: u16 = 240;
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;

pub const IMAGE_DLLCHARACTERISTICS_HIGH_ENTROPY_VA: u16 = 0x0020;
pub const IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE: u16 = 0x0040;
pub const IMAGE_DLLCHARACTERISTICS_NX_COMPAT: u16 = 0x0100;
pub const IMAGE_DLLCHARACTERISTICS_TERMINAL_SERVER_AWARE: u16 = 0x8000;
pub const PE64_DLL_CHARACTERISTICS: u16 = IMAGE_DLLCHARACTERISTICS_HIGH_ENTROPY_VA
    | IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE
    | IMAGE_DLLCHARACTERISTICS_NX_COMPAT
    | IMAGE_DLLCHARACTERISTICS_TERMINAL_SERVER_AWARE;

pub const SCN_TEXT_RX: u32 = 0x6000_0020;
pub const SCN_IDATA_RW: u32 = 0xC000_0040;
pub const SCN_BSS_RW: u32 = 0xC000_0080;
pub const PE64_BSS_ARENA_SIZE: u32 = 0x1_0000;

pub const IAT_SLOT_EXIT_PROCESS: u8 = 0;
pub const IAT_SLOT_GET_STD_HANDLE: u8 = 1;
pub const IAT_SLOT_WRITE_FILE: u8 = 2;
pub const IAT_SLOT_COUNT: u8 = 3;

const IDATA_IMPORT_DESC_SIZE: u32 = 40;
const IDATA_ILT_OFFSET: u32 = 0x28;
const IDATA_IAT_OFFSET: u32 = 0x48;
const IDATA_IAT_SIZE: u32 = 32;
const IDATA_DLL_NAME_OFFSET: u32 = 0x68;
const IDATA_HINT_EXIT_PROCESS: u32 = 0x76;
const IDATA_HINT_GET_STD_HANDLE: u32 = 0x84;
const IDATA_HINT_WRITE_FILE: u32 = 0x94;

const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;
const REQUIRED_DLL_CHARACTERISTICS: u16 = IMAGE_DLLCHARACTERISTICS_HIGH_ENTROPY_VA
    | IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE
    | IMAGE_DLLCHARACTERISTICS_NX_COMPAT;

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum Pe64Error {
    Truncated {
        context: &'static str,
        needed: usize,
        actual: usize,
    },
    InvalidDosMagic([u8; 2]),
    InvalidPeSignature([u8; 4]),
    InvalidMachine(u16),
    InvalidOptionalHeaderMagic(u16),
    InvalidOptionalHeaderSize(u16),
    InvalidCharacteristics(u16),
    InvalidSubsystem(u16),
    InvalidDllCharacteristics(u16),
    AlignmentViolation(String),
    InvalidLayout(String),
    InvalidImportTable(String),
}

impl fmt::Display for Pe64Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                context,
                needed,
                actual,
            } => write!(
                f,
                "PE32+ buffer truncated while reading {context}: needed {needed} bytes, got {actual}"
            ),
            Self::InvalidDosMagic(m) => {
                write!(f, "invalid DOS magic {m:02x?} (expected b\"MZ\")")
            }
            Self::InvalidPeSignature(s) => {
                write!(f, "invalid PE signature {s:02x?} (expected b\"PE\\0\\0\")")
            }
            Self::InvalidMachine(m) => {
                write!(
                    f,
                    "invalid COFF Machine {m:#06x} (expected {IMAGE_FILE_MACHINE_AMD64:#06x})"
                )
            }
            Self::InvalidOptionalHeaderMagic(m) => {
                write!(
                    f,
                    "invalid OptionalHeader Magic {m:#06x} (expected {PE32PLUS_MAGIC:#06x})"
                )
            }
            Self::InvalidOptionalHeaderSize(sz) => write!(
                f,
                "invalid SizeOfOptionalHeader {sz} (expected {PE32PLUS_OPTIONAL_HEADER_SIZE})"
            ),
            Self::InvalidCharacteristics(c) => write!(
                f,
                "COFF Characteristics {c:#06x} missing required bits {IMAGE_FILE_CHARACTERISTICS_EXE:#06x}"
            ),
            Self::InvalidSubsystem(s) => {
                write!(
                    f,
                    "invalid Subsystem {s} (expected {IMAGE_SUBSYSTEM_WINDOWS_CUI})"
                )
            }
            Self::InvalidDllCharacteristics(c) => write!(
                f,
                "DllCharacteristics {c:#06x} missing required bits {REQUIRED_DLL_CHARACTERISTICS:#06x}"
            ),
            Self::AlignmentViolation(msg)
            | Self::InvalidLayout(msg)
            | Self::InvalidImportTable(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for Pe64Error {}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Pe64SectionInfo {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub size_of_raw_data: u32,
    pub pointer_to_raw_data: u32,
    pub characteristics: u32,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Pe64ImportInfo {
    pub dll_name: String,
    pub ilt_rva: u32,
    pub iat_rva: u32,
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Pe64HeaderInfo {
    pub e_lfanew: u32,
    pub machine: u16,
    pub number_of_sections: u16,
    pub characteristics: u16,
    pub magic: u16,
    pub size_of_code: u32,
    pub size_of_initialized_data: u32,
    pub size_of_uninitialized_data: u32,
    pub address_of_entry_point: u32,
    pub base_of_code: u32,
    pub image_base: u64,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub subsystem: u16,
    pub dll_characteristics: u16,
    pub number_of_rva_and_sizes: u32,
    pub import_dir_rva: u32,
    pub import_dir_size: u32,
    pub iat_dir_rva: u32,
    pub iat_dir_size: u32,
    pub sections: Vec<Pe64SectionInfo>,
    pub imports: Vec<Pe64ImportInfo>,
}

#[inline]
fn align_up_u32(value: u32, align: u32) -> u32 {
    u32::try_from(align_up_u64(u64::from(value), u64::from(align)))
        .expect("PE64 u32 alignment overflow")
}

trait LeBytes: Copy {
    fn push_le(self, out: &mut Vec<u8>);
}
impl LeBytes for u16 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u32 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u64 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

fn push_le<T: LeBytes>(out: &mut Vec<u8>, vals: &[T]) {
    for &v in vals {
        v.push_le(out);
    }
}

fn patch_rip_rel32(text: &mut [u8], patch_offset: usize, target_rva: u32, kind: &str) {
    let patch_end = patch_offset
        .checked_add(4)
        .unwrap_or_else(|| panic!("PE64 {kind} patch_offset overflow"));
    let slot = text
        .get_mut(patch_offset..patch_end)
        .unwrap_or_else(|| panic!("PE64 {kind} fixup patch_offset out of bounds for .text"));
    let next_rip_rva = PE64_TEXT_RVA
        .checked_add(
            u32::try_from(patch_end).unwrap_or_else(|_| panic!("PE64 {kind} patch_end overflow")),
        )
        .unwrap_or_else(|| panic!("PE64 {kind} next_rip_rva overflow"));
    let disp32 = i32::try_from(i64::from(target_rva) - i64::from(next_rip_rva))
        .unwrap_or_else(|_| panic!("PE64 {kind} RIP-relative displacement out of i32 range"));
    slot.copy_from_slice(&disp32.to_le_bytes());
}

fn build_idata_section(idata_rva: u32) -> Vec<u8> {
    let mut idata = Vec::with_capacity(0xA0);
    push_le(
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
    push_le(&mut idata, &hint_rvas); // ILT
    push_le(&mut idata, &hint_rvas); // IAT
    // DLL name (14B) + 2-byte-aligned Hint/Name entries:
    // ExitProcess (14B @ 0x76), GetStdHandle (16B @ 0x84), WriteFile (12B @ 0x94).
    idata
        .extend_from_slice(b"kernel32.dll\0\0\0\0ExitProcess\0\0\0GetStdHandle\0\0\0\0WriteFile\0");
    debug_assert_eq!(idata.len(), 0xA0);
    idata
}

/// Emit a complete Windows x86-64 PE32+ `.exe` executable from a compiled [`CompiledX86Image`].
#[must_use]
pub fn emit_pe64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let (mut text, entry_offset) = if image.code.is_empty() {
        (vec![0xC3], 0u32)
    } else {
        let entry = u32::try_from(image.entry_offset).expect("PE64 entry_offset overflow");
        (image.code.clone(), entry)
    };
    let text_vsize = u32::try_from(text.len()).expect("PE64 .text size overflow");
    assert!(
        entry_offset < text_vsize,
        "PE64 entry_offset ({entry_offset:#x}) out of bounds for .text ({text_vsize:#x})"
    );
    let text_raw_size = align_up_u32(text_vsize, PE64_FILE_ALIGNMENT);
    let idata_rva = PE64_TEXT_RVA
        .checked_add(align_up_u32(text_vsize, PE64_SECTION_ALIGNMENT))
        .expect("PE64 .idata RVA overflow");

    for &(patch_offset, iat_slot) in &image.iat_fixups {
        assert!(
            iat_slot < IAT_SLOT_COUNT,
            "PE64 IAT fixup slot {iat_slot} out of bounds (max {IAT_SLOT_COUNT})"
        );
        let target_rva = idata_rva + IDATA_IAT_OFFSET + u32::from(iat_slot) * 8;
        patch_rip_rel32(&mut text, patch_offset, target_rva, "IAT");
    }

    let idata = build_idata_section(idata_rva);
    let idata_vsize = u32::try_from(idata.len()).expect("PE64 .idata size overflow");
    let idata_raw_size = align_up_u32(idata_vsize, PE64_FILE_ALIGNMENT);
    let idata_file_offset = PE64_SIZE_OF_HEADERS
        .checked_add(text_raw_size)
        .expect("PE64 .idata file offset overflow");
    let has_bss = !image.bss_fixups.is_empty();
    let bss_rva = align_up_u32(
        idata_rva
            .checked_add(idata_vsize)
            .expect("PE64 .bss RVA overflow"),
        PE64_SECTION_ALIGNMENT,
    );
    for &patch_offset in &image.bss_fixups {
        patch_rip_rel32(&mut text, patch_offset, bss_rva, "BSS");
    }

    let sections: [(bool, &[u8; 8], [u32; 5], Option<&[u8]>); 3] = [
        (
            true,
            b".text\0\0\0",
            [
                text_vsize,
                PE64_TEXT_RVA,
                text_raw_size,
                PE64_SIZE_OF_HEADERS,
                SCN_TEXT_RX,
            ],
            Some(&text),
        ),
        (
            true,
            b".idata\0\0",
            [
                idata_vsize,
                idata_rva,
                idata_raw_size,
                idata_file_offset,
                SCN_IDATA_RW,
            ],
            Some(&idata),
        ),
        (
            has_bss,
            b".bss\0\0\0\0",
            [PE64_BSS_ARENA_SIZE, bss_rva, 0, 0, SCN_BSS_RW],
            None,
        ),
    ];
    let num_sections = sections.iter().filter(|s| s.0).count() as u16;
    let size_of_uninit_data = if has_bss { PE64_BSS_ARENA_SIZE } else { 0 };
    let last_va_end = if has_bss {
        bss_rva.checked_add(PE64_BSS_ARENA_SIZE)
    } else {
        idata_rva.checked_add(idata_vsize)
    }
    .expect("PE64 SizeOfImage overflow");
    let size_of_image = align_up_u32(last_va_end, PE64_SECTION_ALIGNMENT);
    let total_file_size = usize::try_from(
        idata_file_offset
            .checked_add(idata_raw_size)
            .expect("PE64 total file size overflow"),
    )
    .expect("PE64 total file size exceeds usize");
    let mut out = Vec::with_capacity(total_file_size);

    // 1. DOS Header (128B) + PE Signature (4B) + COFF Header (20B)
    let mut dos = [0u8; PE64_E_LFANEW as usize];
    dos[0..2].copy_from_slice(b"MZ");
    dos[0x3C..0x40].copy_from_slice(&PE64_E_LFANEW.to_le_bytes());
    out.extend_from_slice(&dos);
    out.extend_from_slice(b"PE\0\0");
    push_le(&mut out, &[IMAGE_FILE_MACHINE_AMD64, num_sections]);
    push_le(&mut out, &[0u32, 0, 0]);
    push_le(
        &mut out,
        &[
            PE32PLUS_OPTIONAL_HEADER_SIZE,
            IMAGE_FILE_CHARACTERISTICS_EXE,
        ],
    );

    // 2. PE32+ Optional Header (240B: 24B standard + 88B Windows + 128B data directories)
    let opt_start = out.len();
    push_le(&mut out, &[PE32PLUS_MAGIC]);
    out.extend_from_slice(&[0, 3]);
    push_le(
        &mut out,
        &[
            text_raw_size,
            idata_raw_size,
            size_of_uninit_data,
            PE64_TEXT_RVA + entry_offset,
            PE64_TEXT_RVA,
        ],
    );
    push_le(&mut out, &[PE64_IMAGE_BASE]);
    push_le(&mut out, &[PE64_SECTION_ALIGNMENT, PE64_FILE_ALIGNMENT]);
    push_le(&mut out, &[6u16, 0, 0, 3, 6, 0]);
    push_le(&mut out, &[0u32, size_of_image, PE64_SIZE_OF_HEADERS, 0]);
    push_le(
        &mut out,
        &[IMAGE_SUBSYSTEM_WINDOWS_CUI, PE64_DLL_CHARACTERISTICS],
    );
    push_le(
        &mut out,
        &[0x0010_0000u64, 0x0000_1000, 0x0010_0000, 0x0000_1000],
    );
    push_le(&mut out, &[0u32, 16]);
    for dir_idx in 0..16usize {
        let entry = match dir_idx {
            1 => [idata_rva, IDATA_IMPORT_DESC_SIZE],
            12 => [idata_rva + IDATA_IAT_OFFSET, IDATA_IAT_SIZE],
            _ => [0, 0],
        };
        push_le(&mut out, &entry);
    }
    debug_assert_eq!(
        out.len() - opt_start,
        usize::from(PE32PLUS_OPTIONAL_HEADER_SIZE)
    );

    // 3. Table-driven Section Headers + file-aligned payloads
    for &(_, name, [vsize, vaddr, raw_size, raw_ptr, chars], _) in sections.iter().filter(|s| s.0) {
        out.extend_from_slice(name);
        push_le(&mut out, &[vsize, vaddr, raw_size, raw_ptr, 0, 0, 0, chars]);
    }
    assert!(
        out.len() <= PE64_SIZE_OF_HEADERS as usize,
        "PE64 headers ({}) exceed PE64_SIZE_OF_HEADERS ({})",
        out.len(),
        PE64_SIZE_OF_HEADERS
    );
    out.resize(PE64_SIZE_OF_HEADERS as usize, 0);
    for &(_, _, _, payload) in sections.iter().filter(|s| s.0) {
        if let Some(bytes) = payload {
            out.extend_from_slice(bytes);
            out.resize(align_up_usize(out.len(), PE64_FILE_ALIGNMENT as usize), 0);
        }
    }
    debug_assert_eq!(out.len(), total_file_size);
    out
}

/// Lower an [`UpqModule`] directly to a runnable Windows x86-64 PE32+ `.exe` executable.
pub fn compile_upq_to_windows_pe64(module: &UpqModule) -> Result<Vec<u8>, String> {
    Ok(emit_pe64_from_image(&compile_upq_module_x86_64(
        module,
        X86Abi::Win64,
    )?))
}

fn read_bytes<const N: usize>(
    buf: &[u8],
    off: usize,
    context: &'static str,
) -> Result<[u8; N], Pe64Error> {
    let end = off.checked_add(N).ok_or(Pe64Error::Truncated {
        context,
        needed: usize::MAX,
        actual: buf.len(),
    })?;
    let slice = buf.get(off..end).ok_or(Pe64Error::Truncated {
        context,
        needed: end,
        actual: buf.len(),
    })?;
    let mut arr = [0u8; N];
    arr.copy_from_slice(slice);
    Ok(arr)
}

fn read_u16_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u16, Pe64Error> {
    Ok(u16::from_le_bytes(read_bytes(buf, off, ctx)?))
}

fn read_u32_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u32, Pe64Error> {
    Ok(u32::from_le_bytes(read_bytes(buf, off, ctx)?))
}

fn read_u64_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u64, Pe64Error> {
    Ok(u64::from_le_bytes(read_bytes(buf, off, ctx)?))
}

fn parse_fixed_name_8(bytes: &[u8; 8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(8);
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn read_cstr(buf: &[u8], off: usize, ctx: &'static str) -> Result<String, Pe64Error> {
    let tail = buf.get(off..).ok_or(Pe64Error::Truncated {
        context: ctx,
        needed: off.saturating_add(1),
        actual: buf.len(),
    })?;
    let nul = tail.iter().position(|&b| b == 0).ok_or_else(|| {
        Pe64Error::InvalidImportTable(format!("unterminated NUL string while reading {ctx}"))
    })?;
    if nul == 0 {
        return Err(Pe64Error::InvalidImportTable(format!(
            "empty string while reading {ctx}"
        )));
    }
    Ok(String::from_utf8_lossy(&tail[..nul]).into_owned())
}

fn rva_to_file_offset(sections: &[Pe64SectionInfo], rva: u32) -> Option<usize> {
    for sec in sections {
        if sec.size_of_raw_data == 0 {
            continue;
        }
        let end_rva = sec
            .virtual_address
            .checked_add(sec.virtual_size.max(sec.size_of_raw_data))?;
        if rva >= sec.virtual_address && rva < end_rva {
            let delta = rva - sec.virtual_address;
            if delta < sec.size_of_raw_data {
                return usize::try_from(sec.pointer_to_raw_data.checked_add(delta)?).ok();
            }
        }
    }
    None
}

/// Structurally validates a Windows x86-64 PE32+ executable and returns its parsed metadata.
pub fn validate_pe64(bytes: &[u8]) -> Result<Pe64HeaderInfo, Pe64Error> {
    // 1. DOS Header
    let dos_magic = read_bytes::<2>(bytes, 0, "DOS header magic")?;
    if &dos_magic != b"MZ" {
        return Err(Pe64Error::InvalidDosMagic(dos_magic));
    }
    let e_lfanew = read_u32_le(bytes, 0x3C, "DOS e_lfanew")?;
    if e_lfanew < 0x40 || !e_lfanew.is_multiple_of(8) {
        return Err(Pe64Error::AlignmentViolation(format!(
            "e_lfanew {e_lfanew:#x} must be >= 0x40 and 8-byte aligned"
        )));
    }
    let pe_off = e_lfanew as usize;

    // 2. PE Signature + COFF File Header (24 bytes)
    let pe_sig = read_bytes::<4>(bytes, pe_off, "PE signature")?;
    if &pe_sig != b"PE\0\0" {
        return Err(Pe64Error::InvalidPeSignature(pe_sig));
    }
    let coff_off = pe_off + 4;
    let machine = read_u16_le(bytes, coff_off, "COFF.Machine")?;
    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(Pe64Error::InvalidMachine(machine));
    }
    let number_of_sections = read_u16_le(bytes, coff_off + 2, "COFF.NumberOfSections")?;
    if number_of_sections == 0 {
        return Err(Pe64Error::InvalidLayout(String::from(
            "COFF.NumberOfSections must be >= 1",
        )));
    }
    let opt_size = read_u16_le(bytes, coff_off + 16, "COFF.SizeOfOptionalHeader")?;
    if opt_size != PE32PLUS_OPTIONAL_HEADER_SIZE {
        return Err(Pe64Error::InvalidOptionalHeaderSize(opt_size));
    }
    let characteristics = read_u16_le(bytes, coff_off + 18, "COFF.Characteristics")?;
    if characteristics & IMAGE_FILE_CHARACTERISTICS_EXE != IMAGE_FILE_CHARACTERISTICS_EXE {
        return Err(Pe64Error::InvalidCharacteristics(characteristics));
    }

    // 3. PE32+ Optional Header (240 bytes)
    let opt_off = coff_off + 20;
    let magic = read_u16_le(bytes, opt_off, "OptionalHeader.Magic")?;
    if magic != PE32PLUS_MAGIC {
        return Err(Pe64Error::InvalidOptionalHeaderMagic(magic));
    }
    let size_of_code = read_u32_le(bytes, opt_off + 4, "OptionalHeader.SizeOfCode")?;
    let size_of_initialized_data =
        read_u32_le(bytes, opt_off + 8, "OptionalHeader.SizeOfInitializedData")?;
    let size_of_uninitialized_data = read_u32_le(
        bytes,
        opt_off + 12,
        "OptionalHeader.SizeOfUninitializedData",
    )?;
    let address_of_entry_point =
        read_u32_le(bytes, opt_off + 16, "OptionalHeader.AddressOfEntryPoint")?;
    let base_of_code = read_u32_le(bytes, opt_off + 20, "OptionalHeader.BaseOfCode")?;
    let image_base = read_u64_le(bytes, opt_off + 24, "OptionalHeader.ImageBase")?;
    let section_alignment = read_u32_le(bytes, opt_off + 32, "OptionalHeader.SectionAlignment")?;
    let file_alignment = read_u32_le(bytes, opt_off + 36, "OptionalHeader.FileAlignment")?;
    let size_of_image = read_u32_le(bytes, opt_off + 56, "OptionalHeader.SizeOfImage")?;
    let size_of_headers = read_u32_le(bytes, opt_off + 60, "OptionalHeader.SizeOfHeaders")?;
    let subsystem = read_u16_le(bytes, opt_off + 68, "OptionalHeader.Subsystem")?;
    let dll_characteristics =
        read_u16_le(bytes, opt_off + 70, "OptionalHeader.DllCharacteristics")?;
    let number_of_rva_and_sizes =
        read_u32_le(bytes, opt_off + 108, "OptionalHeader.NumberOfRvaAndSizes")?;

    if image_base == 0 || !image_base.is_multiple_of(0x1_0000) {
        return Err(Pe64Error::AlignmentViolation(format!(
            "ImageBase {image_base:#x} must be non-zero and 64 KiB aligned"
        )));
    }
    if !section_alignment.is_power_of_two()
        || !file_alignment.is_power_of_two()
        || file_alignment < 0x200
        || section_alignment < file_alignment
    {
        return Err(Pe64Error::AlignmentViolation(format!(
            "invalid SectionAlignment ({section_alignment:#x}) / FileAlignment ({file_alignment:#x})"
        )));
    }
    if size_of_image == 0 || !size_of_image.is_multiple_of(section_alignment) {
        return Err(Pe64Error::AlignmentViolation(format!(
            "SizeOfImage ({size_of_image:#x}) must be a non-zero multiple of SectionAlignment ({section_alignment:#x})"
        )));
    }
    if size_of_headers == 0
        || !size_of_headers.is_multiple_of(file_alignment)
        || (size_of_headers as usize) > bytes.len()
    {
        return Err(Pe64Error::AlignmentViolation(format!(
            "SizeOfHeaders ({size_of_headers:#x}) must be a multiple of FileAlignment ({file_alignment:#x}) within file"
        )));
    }
    if subsystem != IMAGE_SUBSYSTEM_WINDOWS_CUI {
        return Err(Pe64Error::InvalidSubsystem(subsystem));
    }
    if dll_characteristics & REQUIRED_DLL_CHARACTERISTICS != REQUIRED_DLL_CHARACTERISTICS {
        return Err(Pe64Error::InvalidDllCharacteristics(dll_characteristics));
    }
    if number_of_rva_and_sizes < 13 {
        return Err(Pe64Error::InvalidLayout(format!(
            "NumberOfRvaAndSizes ({number_of_rva_and_sizes}) must be >= 13 for Import & IAT directories"
        )));
    }

    let data_dir_off = opt_off + 112;
    let import_dir_rva = read_u32_le(bytes, data_dir_off + 8, "DataDirectory[1].VirtualAddress")?;
    let import_dir_size = read_u32_le(bytes, data_dir_off + 12, "DataDirectory[1].Size")?;
    let iat_dir_rva = read_u32_le(
        bytes,
        data_dir_off + 12 * 8,
        "DataDirectory[12].VirtualAddress",
    )?;
    let iat_dir_size = read_u32_le(bytes, data_dir_off + 12 * 8 + 4, "DataDirectory[12].Size")?;

    // 4. Section Table
    let sec_table_off = opt_off + usize::from(opt_size);
    let sec_table_end = sec_table_off
        .checked_add(usize::from(number_of_sections) * 40)
        .ok_or_else(|| Pe64Error::InvalidLayout(String::from("section table size overflow")))?;
    if sec_table_end > size_of_headers as usize {
        return Err(Pe64Error::InvalidLayout(format!(
            "section table end ({sec_table_end:#x}) exceeds SizeOfHeaders ({size_of_headers:#x})"
        )));
    }

    let mut sections = Vec::with_capacity(usize::from(number_of_sections));
    let mut prev_va_end = align_up_u32(size_of_headers, section_alignment);
    for idx in 0..usize::from(number_of_sections) {
        let off = sec_table_off + idx * 40;
        let name_raw = read_bytes::<8>(bytes, off, "SectionHeader.Name")?;
        let name = parse_fixed_name_8(&name_raw);
        let virtual_size = read_u32_le(bytes, off + 8, "SectionHeader.VirtualSize")?;
        let virtual_address = read_u32_le(bytes, off + 12, "SectionHeader.VirtualAddress")?;
        let size_of_raw_data = read_u32_le(bytes, off + 16, "SectionHeader.SizeOfRawData")?;
        let pointer_to_raw_data = read_u32_le(bytes, off + 20, "SectionHeader.PointerToRawData")?;
        let sec_chars = read_u32_le(bytes, off + 36, "SectionHeader.Characteristics")?;

        if !virtual_address.is_multiple_of(section_alignment) || virtual_address < prev_va_end {
            return Err(Pe64Error::AlignmentViolation(format!(
                "section `{name}` VirtualAddress ({virtual_address:#x}) misaligned or overlaps previous ({prev_va_end:#x})"
            )));
        }
        let span = virtual_size.max(size_of_raw_data);
        if span == 0 {
            return Err(Pe64Error::InvalidLayout(format!(
                "section `{name}` has zero virtual/raw size"
            )));
        }
        let va_end = align_up_u32(
            virtual_address.checked_add(span).ok_or_else(|| {
                Pe64Error::InvalidLayout(format!("section `{name}` virtual range overflow"))
            })?,
            section_alignment,
        );
        if va_end > size_of_image {
            return Err(Pe64Error::InvalidLayout(format!(
                "section `{name}` virtual end ({va_end:#x}) exceeds SizeOfImage ({size_of_image:#x})"
            )));
        }
        prev_va_end = va_end;

        if size_of_raw_data == 0 {
            if pointer_to_raw_data != 0 {
                return Err(Pe64Error::InvalidLayout(format!(
                    "uninitialized section `{name}` has non-zero PointerToRawData ({pointer_to_raw_data:#x})"
                )));
            }
        } else {
            if !size_of_raw_data.is_multiple_of(file_alignment)
                || !pointer_to_raw_data.is_multiple_of(file_alignment)
            {
                return Err(Pe64Error::AlignmentViolation(format!(
                    "section `{name}` raw offset/size not aligned to FileAlignment ({file_alignment:#x})"
                )));
            }
            if pointer_to_raw_data < size_of_headers {
                return Err(Pe64Error::InvalidLayout(format!(
                    "section `{name}` PointerToRawData ({pointer_to_raw_data:#x}) overlaps headers ({size_of_headers:#x})"
                )));
            }
            let raw_end = (pointer_to_raw_data as usize)
                .checked_add(size_of_raw_data as usize)
                .ok_or_else(|| {
                    Pe64Error::InvalidLayout(format!("section `{name}` raw range overflow"))
                })?;
            if raw_end > bytes.len() {
                return Err(Pe64Error::Truncated {
                    context: "section raw data",
                    needed: raw_end,
                    actual: bytes.len(),
                });
            }
        }

        sections.push(Pe64SectionInfo {
            name,
            virtual_size,
            virtual_address,
            size_of_raw_data,
            pointer_to_raw_data,
            characteristics: sec_chars,
        });
    }

    if prev_va_end != size_of_image {
        return Err(Pe64Error::InvalidLayout(format!(
            "SizeOfImage ({size_of_image:#x}) does not match end of last section ({prev_va_end:#x})"
        )));
    }

    // Entry point must reside inside an executable section, and BaseOfCode must match .text.
    let entry_in_exec = sections.iter().any(|s| {
        (s.characteristics & IMAGE_SCN_MEM_EXECUTE) != 0
            && address_of_entry_point >= s.virtual_address
            && address_of_entry_point < s.virtual_address.saturating_add(s.virtual_size)
    });
    if !entry_in_exec {
        return Err(Pe64Error::InvalidLayout(format!(
            "AddressOfEntryPoint ({address_of_entry_point:#x}) is not within an executable section"
        )));
    }
    let text_sec = sections
        .iter()
        .find(|s| s.name == ".text")
        .ok_or_else(|| Pe64Error::InvalidLayout(String::from("missing `.text` section")))?;
    if base_of_code != text_sec.virtual_address {
        return Err(Pe64Error::InvalidLayout(format!(
            "BaseOfCode ({base_of_code:#x}) != .text VirtualAddress ({:#x})",
            text_sec.virtual_address
        )));
    }

    // 5. Import Directory (DataDirectory[1]) & IAT (DataDirectory[12])
    if import_dir_rva == 0 || import_dir_size < 40 {
        return Err(Pe64Error::InvalidImportTable(String::from(
            "DataDirectory[1] (Import Table) must have non-zero RVA and size >= 40",
        )));
    }
    if iat_dir_rva == 0 || iat_dir_size < 16 || !iat_dir_size.is_multiple_of(8) {
        return Err(Pe64Error::InvalidImportTable(String::from(
            "DataDirectory[12] (IAT) must have non-zero RVA and 8-byte-aligned size >= 16",
        )));
    }
    let idata_sec = sections
        .iter()
        .find(|s| {
            import_dir_rva >= s.virtual_address
                && import_dir_rva < s.virtual_address.saturating_add(s.virtual_size)
        })
        .ok_or_else(|| {
            Pe64Error::InvalidImportTable(format!(
                "Import Directory RVA ({import_dir_rva:#x}) does not map to any section"
            ))
        })?;
    if idata_sec.characteristics & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE)
        != (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE)
    {
        return Err(Pe64Error::InvalidImportTable(format!(
            "import section `{}` must be readable and writable for IAT binding",
            idata_sec.name
        )));
    }

    let import_off = rva_to_file_offset(&sections, import_dir_rva).ok_or_else(|| {
        Pe64Error::InvalidImportTable(format!(
            "Import Directory RVA ({import_dir_rva:#x}) has no backing file offset"
        ))
    })?;

    let mut imports = Vec::new();
    let mut desc_idx = 0usize;
    loop {
        let off = import_off + desc_idx * 20;
        if (desc_idx + 1) * 20 > import_dir_size as usize {
            return Err(Pe64Error::InvalidImportTable(String::from(
                "Import Directory missing null terminator descriptor within DataDirectory[1].Size",
            )));
        }
        let ilt_rva = read_u32_le(bytes, off, "ImportDescriptor.OriginalFirstThunk")?;
        let ts = read_u32_le(bytes, off + 4, "ImportDescriptor.TimeDateStamp")?;
        let fwd = read_u32_le(bytes, off + 8, "ImportDescriptor.ForwarderChain")?;
        let name_rva = read_u32_le(bytes, off + 12, "ImportDescriptor.Name")?;
        let iat_rva = read_u32_le(bytes, off + 16, "ImportDescriptor.FirstThunk")?;
        if ilt_rva == 0 && ts == 0 && fwd == 0 && name_rva == 0 && iat_rva == 0 {
            break;
        }
        let name_off = rva_to_file_offset(&sections, name_rva).ok_or_else(|| {
            Pe64Error::InvalidImportTable(format!("DLL name RVA ({name_rva:#x}) unmapped"))
        })?;
        let dll_name = read_cstr(bytes, name_off, "ImportDescriptor.Name")?;
        let ilt_off = rva_to_file_offset(&sections, ilt_rva).ok_or_else(|| {
            Pe64Error::InvalidImportTable(format!("ILT RVA ({ilt_rva:#x}) unmapped"))
        })?;
        let iat_off = rva_to_file_offset(&sections, iat_rva).ok_or_else(|| {
            Pe64Error::InvalidImportTable(format!("IAT RVA ({iat_rva:#x}) unmapped"))
        })?;

        let mut symbols = Vec::new();
        let mut thunk_idx = 0usize;
        loop {
            let ilt_entry = read_u64_le(bytes, ilt_off + thunk_idx * 8, "ILT entry")?;
            let iat_entry = read_u64_le(bytes, iat_off + thunk_idx * 8, "IAT entry")?;
            if ilt_entry != iat_entry {
                return Err(Pe64Error::InvalidImportTable(format!(
                    "ILT/IAT mismatch at thunk {thunk_idx}: ILT={ilt_entry:#x}, IAT={iat_entry:#x}"
                )));
            }
            if ilt_entry == 0 {
                break;
            }
            if (ilt_entry & (1u64 << 63)) != 0 {
                return Err(Pe64Error::InvalidImportTable(format!(
                    "ordinal import not expected at thunk {thunk_idx}: {ilt_entry:#x}"
                )));
            }
            let hint_rva = u32::try_from(ilt_entry).map_err(|_| {
                Pe64Error::InvalidImportTable(format!("Hint/Name RVA {ilt_entry:#x} exceeds u32"))
            })?;
            if !hint_rva.is_multiple_of(2) {
                return Err(Pe64Error::AlignmentViolation(format!(
                    "Hint/Name entry RVA ({hint_rva:#x}) must be 2-byte aligned"
                )));
            }
            let hint_off = rva_to_file_offset(&sections, hint_rva).ok_or_else(|| {
                Pe64Error::InvalidImportTable(format!("Hint/Name RVA ({hint_rva:#x}) unmapped"))
            })?;
            let _hint = read_u16_le(bytes, hint_off, "ImportByName.Hint")?;
            let sym = read_cstr(bytes, hint_off + 2, "ImportByName.Name")?;
            symbols.push(sym);
            thunk_idx += 1;
        }
        if symbols.is_empty() {
            return Err(Pe64Error::InvalidImportTable(format!(
                "import descriptor for `{dll_name}` has no symbols"
            )));
        }
        let expected_iat_bytes = u32::try_from((symbols.len() + 1) * 8).unwrap_or(u32::MAX);
        if iat_rva != iat_dir_rva || expected_iat_bytes != iat_dir_size {
            return Err(Pe64Error::InvalidImportTable(format!(
                "DataDirectory[12] ({iat_dir_rva:#x}, {iat_dir_size}B) != descriptor IAT ({iat_rva:#x}, {expected_iat_bytes}B)"
            )));
        }
        imports.push(Pe64ImportInfo {
            dll_name,
            ilt_rva,
            iat_rva,
            symbols,
        });
        desc_idx += 1;
    }

    if imports.is_empty() {
        return Err(Pe64Error::InvalidImportTable(String::from(
            "Import Directory has zero DLL descriptors",
        )));
    }

    Ok(Pe64HeaderInfo {
        e_lfanew,
        machine,
        number_of_sections,
        characteristics,
        magic,
        size_of_code,
        size_of_initialized_data,
        size_of_uninitialized_data,
        address_of_entry_point,
        base_of_code,
        image_base,
        section_alignment,
        file_alignment,
        size_of_image,
        size_of_headers,
        subsystem,
        dll_characteristics,
        number_of_rva_and_sizes,
        import_dir_rva,
        import_dir_size,
        iat_dir_rva,
        iat_dir_size,
        sections,
        imports,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
    };

    fn le_u16(b: &[u8], o: usize) -> u16 {
        u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
    }
    fn le_u32(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn le_i32(b: &[u8], o: usize) -> i32 {
        i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn le_u64(b: &[u8], o: usize) -> u64 {
        u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
    }

    fn pure_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn ext_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        )
    }

    fn term_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        )
    }

    fn pure_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    }
    fn term_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    }

    fn emit_const(cfg: &mut CfgBuilder, val: i64) -> NodeId {
        cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags(),
                val.cast_unsigned(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_param(cfg: &mut CfgBuilder, idx: u32) -> NodeId {
        cfg.emit(
            UpqNode::new(OpCode::Param, pure_meta(), pure_flags(), idx, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_bin(cfg: &mut CfgBuilder, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
        cfg.emit(
            UpqNode::new(op, pure_meta(), pure_flags(), a.raw(), b.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
        cfg.emit(
            UpqNode::new(OpCode::Return, term_meta(), term_flags(), val.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
    }

    fn emit_struct_new(cfg: &mut CfgBuilder, fields: &[NodeId]) -> NodeId {
        let raw: Vec<u32> = fields.iter().map(|id| id.raw()).collect();
        let (off, len) = cfg.push_ext_operands(&raw);
        cfg.emit(
            UpqNode::new(OpCode::StructNew, ext_meta(), pure_flags(), off, len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_struct_proj(cfg: &mut CfgBuilder, base: NodeId, field_idx: u32) -> NodeId {
        cfg.emit(
            UpqNode::new(
                OpCode::StructProj,
                pure_meta(),
                pure_flags(),
                base.raw(),
                field_idx,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_call_2(cfg: &mut CfgBuilder, fn_id: u32, a: NodeId, b: NodeId) -> NodeId {
        cfg.emit(
            UpqNode::new(
                OpCode::Call,
                pure_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
                fn_id,
                a.raw(),
                b.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn make_sig(id: u64, name: &str, params: usize) -> IrFnSig {
        IrFnSig {
            fn_def_id: id,
            name: String::from(name),
            param_count: params as u32,
            param_types: vec![TY_I64; params],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    /// Verifies Win64 `_start` shadow-space prologue (`sub rsp, 40`), RIP-relative IAT calls,
    /// and (when `.bss` is present) RIP-relative BSS arena addressing.
    fn assert_win64_code_and_fixups(pe: &[u8], info: &Pe64HeaderInfo, expect_bss: bool) {
        let text_sec = info
            .sections
            .iter()
            .find(|s| s.name == ".text")
            .expect(".text section");
        let text_off = text_sec.pointer_to_raw_data as usize;
        let text_bytes = &pe[text_off..text_off + text_sec.virtual_size as usize];

        let entry_delta = (info.address_of_entry_point - text_sec.virtual_address) as usize;
        let start_slice = &text_bytes[entry_delta..];
        // `_start` emits `endbr64` (4B), `sub rsp, 40` (48 83 EC 28), `call main` (E8 ..),
        // `mov rcx, rax` (48 89 C1), `call [rip + ExitProcess_IAT]` (FF 15 ..), `ud2` (0F 0B).
        assert!(
            start_slice.len() >= 24,
            "_start stub too short: {} bytes",
            start_slice.len()
        );
        assert_eq!(
            &start_slice[0..4],
            &[0xF3, 0x0F, 0x1E, 0xFA],
            "expected endbr64 at entry"
        );
        assert_eq!(
            &start_slice[4..8],
            &[0x48, 0x83, 0xEC, 0x28],
            "expected Win64 shadow-space `sub rsp, 40` before calling main/ExitProcess"
        );
        assert_eq!(start_slice[8], 0xE8, "expected `call main` in _start");
        assert_eq!(
            &start_slice[13..16],
            &[0x48, 0x89, 0xC1],
            "expected `mov rcx, rax` before ExitProcess"
        );
        assert_eq!(
            &start_slice[16..18],
            &[0xFF, 0x15],
            "expected RIP-relative IAT call to ExitProcess"
        );
        let exit_disp = le_i32(start_slice, 18);
        let exit_next_rip = info.address_of_entry_point + 22;
        let exit_target_rva = (i64::from(exit_next_rip) + i64::from(exit_disp)) as u32;
        assert_eq!(
            exit_target_rva,
            info.iat_dir_rva + u32::from(IAT_SLOT_EXIT_PROCESS) * 8,
            "ExitProcess IAT call must resolve to IAT[0]"
        );

        // Scan `.text` for all 3 IAT slots (`ExitProcess`, `GetStdHandle`, `WriteFile`) via `FF 15`.
        let mut iat_targets = Vec::new();
        for i in 0..text_bytes.len().saturating_sub(5) {
            if text_bytes[i] == 0xFF && text_bytes[i + 1] == 0x15 {
                let disp = le_i32(text_bytes, i + 2);
                let next_rip = text_sec.virtual_address + (i as u32) + 6;
                let target = (i64::from(next_rip) + i64::from(disp)) as u32;
                if target >= info.iat_dir_rva
                    && target < info.iat_dir_rva + u32::from(IAT_SLOT_COUNT) * 8
                {
                    iat_targets.push((target - info.iat_dir_rva) / 8);
                }
            }
        }
        assert!(
            iat_targets.contains(&u32::from(IAT_SLOT_EXIT_PROCESS)),
            "missing ExitProcess IAT call"
        );
        assert!(
            iat_targets.contains(&u32::from(IAT_SLOT_GET_STD_HANDLE)),
            "missing GetStdHandle IAT call"
        );
        assert!(
            iat_targets.contains(&u32::from(IAT_SLOT_WRITE_FILE)),
            "missing WriteFile IAT call"
        );

        // Verify `.bss` section presence & RIP-relative `lea rdx, [rip + disp32]` (`48 8D 15`).
        let bss_sec = info.sections.iter().find(|s| s.name == ".bss");
        if expect_bss {
            let bss = bss_sec.expect("expected `.bss` section for StructNew arena");
            assert_eq!(info.number_of_sections, 3);
            assert_eq!(bss.virtual_size, PE64_BSS_ARENA_SIZE);
            assert_eq!(bss.size_of_raw_data, 0);
            assert_eq!(bss.pointer_to_raw_data, 0);
            assert_eq!(bss.characteristics, SCN_BSS_RW);
            assert_eq!(info.size_of_uninitialized_data, PE64_BSS_ARENA_SIZE);

            let mut bss_refs = 0usize;
            for i in 0..text_bytes.len().saturating_sub(6) {
                if text_bytes[i..i + 3] == [0x48, 0x8D, 0x15] {
                    let disp = le_i32(text_bytes, i + 3);
                    let next_rip = text_sec.virtual_address + (i as u32) + 7;
                    let target = (i64::from(next_rip) + i64::from(disp)) as u32;
                    if target == bss.virtual_address {
                        bss_refs += 1;
                    }
                }
            }
            assert!(
                bss_refs >= 1,
                "expected at least one RIP-relative .bss reference in .text"
            );
        } else {
            assert!(
                bss_sec.is_none(),
                "unexpected `.bss` section when no structs are allocated"
            );
            assert_eq!(info.number_of_sections, 2);
            assert_eq!(info.size_of_uninitialized_data, 0);
        }
    }

    /// Showcase 01: Double-entry payment ledger (`StructNew`, `StructProj`, helper call `transfer`).
    fn build_showcase_01_payment_ledger() -> UpqModule {
        let mut module = UpqModule::new("showcase_01_payment_ledger");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "transfer", 2));
        module.fn_sigs.push(make_sig(2, "main", 0));
        module.entry_fn_id = Some(2);

        // fn transfer(ledger, amount) -> Ledger { Ledger(from - amount, to + amount, total) }
        let mut tcfg = CfgBuilder::new();
        let tb = tcfg.new_block();
        tcfg.switch_to_block(tb);
        let p_ledger = emit_param(&mut tcfg, 0);
        let p_amount = emit_param(&mut tcfg, 1);
        let from_bal = emit_struct_proj(&mut tcfg, p_ledger, 0);
        let to_bal = emit_struct_proj(&mut tcfg, p_ledger, 1);
        let total = emit_struct_proj(&mut tcfg, p_ledger, 2);
        let new_from = emit_bin(&mut tcfg, OpCode::ISub, from_bal, p_amount);
        let new_to = emit_bin(&mut tcfg, OpCode::IAdd, to_bal, p_amount);
        let next_ledger = emit_struct_new(&mut tcfg, &[new_from, new_to, total]);
        emit_ret(&mut tcfg, next_ledger);
        module.functions.push(tcfg.finish(1, 2));

        // fn main() -> I64 { transfer(Ledger(1000, 250, 1250), 150).to_bal }
        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let c1000 = emit_const(&mut mcfg, 1000);
        let c250 = emit_const(&mut mcfg, 250);
        let c1250 = emit_const(&mut mcfg, 1250);
        let c150 = emit_const(&mut mcfg, 150);
        let init_ledger = emit_struct_new(&mut mcfg, &[c1000, c250, c1250]);
        let settled = emit_call_2(&mut mcfg, 1, init_ledger, c150);
        let res = emit_struct_proj(&mut mcfg, settled, 1);
        emit_ret(&mut mcfg, res);
        module.functions.push(mcfg.finish(2, 1));
        module
    }

    /// Showcase 02: Fibonacci compute (loop with `Phi`/`ICmp`/`Branch`/`Jump` + helper `add_pair`).
    fn build_showcase_02_fib_compute() -> UpqModule {
        let mut module = UpqModule::new("showcase_02_fib_compute");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "add_pair", 2));
        module.fn_sigs.push(make_sig(2, "main", 0));
        module.entry_fn_id = Some(2);

        let mut acfg = CfgBuilder::new();
        let ab = acfg.new_block();
        acfg.switch_to_block(ab);
        let pa = emit_param(&mut acfg, 0);
        let pb = emit_param(&mut acfg, 1);
        let sum = emit_bin(&mut acfg, OpCode::IAdd, pa, pb);
        emit_ret(&mut acfg, sum);
        module.functions.push(acfg.finish(1, 2));

        // Iterative fib(8) loop + add_pair(half, half) => 42
        let mut mcfg = CfgBuilder::new();
        let b_entry = mcfg.new_block();
        let b_loop = mcfg.new_block();
        let b_body = mcfg.new_block();
        let b_exit = mcfg.new_block();

        mcfg.switch_to_block(b_entry);
        let c0 = emit_const(&mut mcfg, 0);
        let c1 = emit_const(&mut mcfg, 1);
        let c8 = emit_const(&mut mcfg, 8);
        mcfg.emit(
            UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_loop.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        mcfg.add_edge(b_entry, b_loop);

        mcfg.switch_to_block(b_loop);
        let (phi_i_off, phi_i_len) =
            mcfg.push_ext_operands(&[b_entry.raw(), c0.raw(), b_body.raw(), 0]);
        let phi_i = mcfg.emit(
            UpqNode::new(
                OpCode::Phi,
                ext_meta(),
                pure_flags(),
                phi_i_off,
                phi_i_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (phi_a_off, phi_a_len) =
            mcfg.push_ext_operands(&[b_entry.raw(), c0.raw(), b_body.raw(), 0]);
        let phi_a = mcfg.emit(
            UpqNode::new(
                OpCode::Phi,
                ext_meta(),
                pure_flags(),
                phi_a_off,
                phi_a_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (phi_b_off, phi_b_len) =
            mcfg.push_ext_operands(&[b_entry.raw(), c1.raw(), b_body.raw(), 0]);
        let phi_b = mcfg.emit(
            UpqNode::new(
                OpCode::Phi,
                ext_meta(),
                pure_flags(),
                phi_b_off,
                phi_b_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cmp = mcfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                pure_meta(),
                pure_flags(),
                phi_i.raw(),
                c8.raw(),
                CmpPred::LtS as u32,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        mcfg.emit(
            UpqNode::new(
                OpCode::Branch,
                term_meta(),
                term_flags(),
                cmp.raw(),
                b_body.raw(),
                b_exit.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        mcfg.add_edge(b_loop, b_body);
        mcfg.add_edge(b_loop, b_exit);

        mcfg.switch_to_block(b_body);
        let next_b = emit_call_2(&mut mcfg, 1, phi_a, phi_b);
        let next_i = emit_bin(&mut mcfg, OpCode::IAdd, phi_i, c1);
        mcfg.emit(
            UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_loop.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        mcfg.add_edge(b_body, b_loop);

        mcfg.switch_to_block(b_exit);
        let ans = emit_call_2(&mut mcfg, 1, phi_a, phi_a);
        emit_ret(&mut mcfg, ans);

        let (mut arena, node_map) = mcfg.finish_with_node_map(2, 1);
        arena.ext_operands[phi_i_off as usize + 3] = node_map[next_i.index()].raw();
        arena.ext_operands[phi_a_off as usize + 3] = node_map[phi_b.index()].raw();
        arena.ext_operands[phi_b_off as usize + 3] = node_map[next_b.index()].raw();
        module.functions.push(arena);
        module
    }

    /// Showcase 03: Outcome4 async dispatch (`BufLease` + `Outcome4` structs + multi-way `Branch`).
    fn build_showcase_03_outcome4_async() -> UpqModule {
        let mut module = UpqModule::new("showcase_03_outcome4_async");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "main", 0));
        module.entry_fn_id = Some(1);

        let mut cfg = CfgBuilder::new();
        let b_entry = cfg.new_block();
        let b_ok = cfg.new_block();
        let b_fail = cfg.new_block();
        let b_merge = cfg.new_block();

        cfg.switch_to_block(b_entry);
        let c_handle = emit_const(&mut cfg, 7);
        let c_len = emit_const(&mut cfg, 64);
        let c_epoch = emit_const(&mut cfg, 1);
        let c_zero = emit_const(&mut cfg, 0);
        let c_tag_ok = emit_const(&mut cfg, 1);
        let c_tag_fail = emit_const(&mut cfg, 2);
        let lease = emit_struct_new(&mut cfg, &[c_handle, c_len, c_epoch]);
        let epoch = emit_struct_proj(&mut cfg, lease, 2);
        let is_pos = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                pure_meta(),
                pure_flags(),
                epoch.raw(),
                c_zero.raw(),
                CmpPred::GtS as u32,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                term_meta(),
                term_flags(),
                is_pos.raw(),
                b_ok.raw(),
                b_fail.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.add_edge(b_entry, b_ok);
        cfg.add_edge(b_entry, b_fail);

        cfg.switch_to_block(b_ok);
        let len = emit_struct_proj(&mut cfg, lease, 1);
        let out_ok = emit_struct_new(&mut cfg, &[c_tag_ok, len]);
        cfg.emit(
            UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.add_edge(b_ok, b_merge);

        cfg.switch_to_block(b_fail);
        let out_fail = emit_struct_new(&mut cfg, &[c_tag_fail, c_epoch]);
        cfg.emit(
            UpqNode::new(OpCode::Jump, term_meta(), term_flags(), b_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.add_edge(b_fail, b_merge);

        cfg.switch_to_block(b_merge);
        let (phi_off, phi_len) =
            cfg.push_ext_operands(&[b_ok.raw(), out_ok.raw(), b_fail.raw(), out_fail.raw()]);
        let phi_out = cfg.emit(
            UpqNode::new(OpCode::Phi, ext_meta(), pure_flags(), phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let payload = emit_struct_proj(&mut cfg, phi_out, 1);
        emit_ret(&mut cfg, payload);
        module.functions.push(cfg.finish(1, 1));
        module
    }

    /// Showcase 04: Constant-time MAC verification (4-word `MacTag` struct + XOR/OR + `CtSelect`).
    fn build_showcase_04_ct_mac() -> UpqModule {
        let mut module = UpqModule::new("showcase_04_ct_mac");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "ct_verify_mac", 2));
        module.fn_sigs.push(make_sig(2, "main", 0));
        module.entry_fn_id = Some(2);

        let mut vcfg = CfgBuilder::new();
        let vb = vcfg.new_block();
        vcfg.switch_to_block(vb);
        let exp = emit_param(&mut vcfg, 0);
        let act = emit_param(&mut vcfg, 1);
        let e0 = emit_struct_proj(&mut vcfg, exp, 0);
        let a0 = emit_struct_proj(&mut vcfg, act, 0);
        let d0 = emit_bin(&mut vcfg, OpCode::BitXor, e0, a0);
        let e1 = emit_struct_proj(&mut vcfg, exp, 1);
        let a1 = emit_struct_proj(&mut vcfg, act, 1);
        let d1 = emit_bin(&mut vcfg, OpCode::BitXor, e1, a1);
        let e2 = emit_struct_proj(&mut vcfg, exp, 2);
        let a2 = emit_struct_proj(&mut vcfg, act, 2);
        let d2 = emit_bin(&mut vcfg, OpCode::BitXor, e2, a2);
        let e3 = emit_struct_proj(&mut vcfg, exp, 3);
        let a3 = emit_struct_proj(&mut vcfg, act, 3);
        let d3 = emit_bin(&mut vcfg, OpCode::BitXor, e3, a3);
        let o01 = emit_bin(&mut vcfg, OpCode::BitOr, d0, d1);
        let o23 = emit_bin(&mut vcfg, OpCode::BitOr, d2, d3);
        let diff = emit_bin(&mut vcfg, OpCode::BitOr, o01, o23);
        let c0 = emit_const(&mut vcfg, 0);
        let c1 = emit_const(&mut vcfg, 1);
        // Constant-time branchless select: diff != 0 -> 0 (mismatch), diff == 0 -> 1 (match)
        let verified = vcfg.emit(
            UpqNode::new(
                OpCode::CtSelect,
                pure_meta(),
                pure_flags(),
                diff.raw(),
                c0.raw(),
                c1.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_ret(&mut vcfg, verified);
        module.functions.push(vcfg.finish(1, 2));

        let mut mcfg = CfgBuilder::new();
        let mb = mcfg.new_block();
        mcfg.switch_to_block(mb);
        let w0 = emit_const(&mut mcfg, 101);
        let w1 = emit_const(&mut mcfg, 202);
        let w2 = emit_const(&mut mcfg, 303);
        let w3 = emit_const(&mut mcfg, 404);
        let tag_a = emit_struct_new(&mut mcfg, &[w0, w1, w2, w3]);
        let tag_b = emit_struct_new(&mut mcfg, &[w0, w1, w2, w3]);
        let ok = emit_call_2(&mut mcfg, 1, tag_a, tag_b);
        emit_ret(&mut mcfg, ok);
        module.functions.push(mcfg.finish(2, 1));
        module
    }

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
        assert_eq!(le_u16(&pe, 0x94), PE32PLUS_OPTIONAL_HEADER_SIZE);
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

        let info = validate_pe64(&pe).expect("structural PE32+ validation should pass");
        assert_eq!(info.imports.len(), 1);
        assert_eq!(info.imports[0].dll_name, "kernel32.dll");
        assert_eq!(
            info.imports[0].symbols,
            vec!["ExitProcess", "GetStdHandle", "WriteFile"]
        );
    }

    #[test]
    fn pe64_patches_all_three_iat_slots_and_nonzero_entry_offset() {
        let image = CompiledX86Image {
            code: vec![
                0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0, 0xFF, 0x15, 0, 0, 0, 0,
            ],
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
        let info = validate_pe64(&pe).expect("non-zero entry offset PE32+ should validate");
        assert_eq!(info.address_of_entry_point, 0x1006);
    }

    #[test]
    fn compile_upq_to_windows_pe64_emits_valid_exe() {
        let mut module = UpqModule::new("win64_exit42");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "main", 0));
        module.entry_fn_id = Some(1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let c42 = emit_const(&mut cfg, 42);
        emit_ret(&mut cfg, c42);
        module.functions.push(cfg.finish(1, 1));

        let pe = compile_upq_to_windows_pe64(&module).expect("PE64 compile should succeed");
        let info = validate_pe64(&pe).expect("PE64 validation should succeed");
        assert_eq!(info.machine, IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(info.magic, PE32PLUS_MAGIC);
        assert_win64_code_and_fixups(&pe, &info, false);
    }

    #[test]
    fn showcase_01_payment_ledger_pe64_struct_bss_and_headers() {
        let module = build_showcase_01_payment_ledger();
        let pe = compile_upq_to_windows_pe64(&module).expect("showcase 01 PE64 compile");
        let info = validate_pe64(&pe).expect("showcase 01 PE64 validation");
        assert_eq!(info.image_base, PE64_IMAGE_BASE);
        assert_eq!(info.subsystem, IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert_eq!(info.dll_characteristics, PE64_DLL_CHARACTERISTICS);
        assert_eq!(info.imports[0].dll_name, "kernel32.dll");
        assert_win64_code_and_fixups(&pe, &info, true);
    }

    #[test]
    fn showcase_02_fib_compute_pe64_loop_branches_and_iat() {
        let module = build_showcase_02_fib_compute();
        let pe = compile_upq_to_windows_pe64(&module).expect("showcase 02 PE64 compile");
        let info = validate_pe64(&pe).expect("showcase 02 PE64 validation");
        assert_eq!(info.sections.len(), 2);
        assert_eq!(
            info.imports[0].symbols,
            vec!["ExitProcess", "GetStdHandle", "WriteFile"]
        );
        assert_win64_code_and_fixups(&pe, &info, false);
    }

    #[test]
    fn showcase_03_outcome4_async_pe64_structs_and_branches() {
        let module = build_showcase_03_outcome4_async();
        let pe = compile_upq_to_windows_pe64(&module).expect("showcase 03 PE64 compile");
        let info = validate_pe64(&pe).expect("showcase 03 PE64 validation");
        assert_eq!(info.sections.len(), 3);
        assert_win64_code_and_fixups(&pe, &info, true);
    }

    #[test]
    fn showcase_04_ct_mac_pe64_struct_and_ct_select() {
        let module = build_showcase_04_ct_mac();
        let pe = compile_upq_to_windows_pe64(&module).expect("showcase 04 PE64 compile");
        let info = validate_pe64(&pe).expect("showcase 04 PE64 validation");
        assert_eq!(info.sections.len(), 3);
        assert_win64_code_and_fixups(&pe, &info, true);
    }

    #[test]
    fn pe64_multi_page_text_alignment_and_fixups() {
        let mut code = vec![0x90u8; 0x1234];
        code[0..4].copy_from_slice(&[0x48, 0x83, 0xEC, 0x28]);
        code[4..7].copy_from_slice(&[0x48, 0x8D, 0x15]); // lea rdx, [rip + disp32] @ 7
        code[11..13].copy_from_slice(&[0xFF, 0x15]); // call [rip + disp32] @ 13
        let image = CompiledX86Image {
            code,
            entry_offset: 0,
            iat_fixups: vec![(13, IAT_SLOT_EXIT_PROCESS)],
            bss_fixups: vec![7],
        };
        let pe = emit_pe64_from_image(&image);
        let info = validate_pe64(&pe).expect("multi-page .text PE32+ should validate");
        assert_eq!(info.sections[0].virtual_address, 0x1000);
        assert_eq!(info.sections[0].size_of_raw_data, 0x1400);
        assert_eq!(info.sections[1].virtual_address, 0x3000);
        assert_eq!(info.sections[1].pointer_to_raw_data, 0x1600);
        assert_eq!(info.sections[2].virtual_address, 0x4000);
        assert_eq!(info.size_of_image, 0x1_4000);
        assert_eq!(pe.len(), 0x1800);
        assert_eq!(le_i32(&pe, 0x200 + 7), 0x4000 - (0x1000 + 11));
        assert_eq!(
            le_i32(&pe, 0x200 + 13),
            (0x3000 + IDATA_IAT_OFFSET as i32) - (0x1000 + 17)
        );
    }

    #[test]
    fn validate_pe64_rejects_malformed_binaries() {
        let valid = compile_upq_to_windows_pe64(&build_showcase_01_payment_ledger()).unwrap();
        assert!(matches!(
            validate_pe64(&valid[..16]),
            Err(Pe64Error::Truncated { .. })
        ));

        let mut bad_mz = valid.clone();
        bad_mz[0] = b'X';
        assert!(matches!(
            validate_pe64(&bad_mz),
            Err(Pe64Error::InvalidDosMagic(_))
        ));

        let mut bad_pe = valid.clone();
        bad_pe[0x80] = b'X';
        assert!(matches!(
            validate_pe64(&bad_pe),
            Err(Pe64Error::InvalidPeSignature(_))
        ));

        let mut bad_machine = valid.clone();
        bad_machine[0x84..0x86].copy_from_slice(&0x014Cu16.to_le_bytes());
        assert!(matches!(
            validate_pe64(&bad_machine),
            Err(Pe64Error::InvalidMachine(0x014C))
        ));

        let mut bad_magic = valid.clone();
        bad_magic[0x98..0x9A].copy_from_slice(&0x010Bu16.to_le_bytes());
        assert!(matches!(
            validate_pe64(&bad_magic),
            Err(Pe64Error::InvalidOptionalHeaderMagic(0x010B))
        ));

        let mut bad_subsys = valid.clone();
        bad_subsys[0x98 + 68..0x98 + 70].copy_from_slice(&2u16.to_le_bytes());
        assert!(matches!(
            validate_pe64(&bad_subsys),
            Err(Pe64Error::InvalidSubsystem(2))
        ));

        let mut bad_dll = valid.clone();
        bad_dll[0x98 + 70..0x98 + 72].copy_from_slice(&0u16.to_le_bytes());
        assert!(matches!(
            validate_pe64(&bad_dll),
            Err(Pe64Error::InvalidDllCharacteristics(0))
        ));

        let mut bad_img_size = valid.clone();
        bad_img_size[0x98 + 56..0x98 + 60].copy_from_slice(&0x1234u32.to_le_bytes());
        assert!(matches!(
            validate_pe64(&bad_img_size),
            Err(Pe64Error::AlignmentViolation(_))
        ));
    }

    #[cfg(feature = "cranelift-backend")]
    #[test]
    fn pe64_showcases_parse_with_object_pe_file64() {
        use object::read::pe::{ImageThunkData, PeFile64};
        use object::{Architecture, Object, ObjectSection};

        let cases: [(&str, UpqModule, bool); 4] = [
            (
                "showcase_01_payment_ledger",
                build_showcase_01_payment_ledger(),
                true,
            ),
            (
                "showcase_02_fib_compute",
                build_showcase_02_fib_compute(),
                false,
            ),
            (
                "showcase_03_outcome4_async",
                build_showcase_03_outcome4_async(),
                true,
            ),
            ("showcase_04_ct_mac", build_showcase_04_ct_mac(), true),
        ];

        for (label, module, expect_bss) in cases {
            let pe_bytes = compile_upq_to_windows_pe64(&module)
                .unwrap_or_else(|e| panic!("{label}: compile failed: {e}"));
            let info = validate_pe64(&pe_bytes)
                .unwrap_or_else(|e| panic!("{label}: validate_pe64 failed: {e}"));
            let parsed = PeFile64::parse(pe_bytes.as_slice())
                .unwrap_or_else(|e| panic!("{label}: object::PeFile64::parse failed: {e}"));

            assert_eq!(
                parsed.architecture(),
                Architecture::X86_64,
                "{label}: architecture"
            );
            assert_eq!(
                parsed.entry(),
                PE64_IMAGE_BASE + u64::from(info.address_of_entry_point),
                "{label}: entry VA"
            );

            let sec_names: Vec<String> = parsed
                .sections()
                .map(|s| s.name().expect("section name").to_owned())
                .collect();
            let expected_secs: Vec<&str> = if expect_bss {
                vec![".text", ".idata", ".bss"]
            } else {
                vec![".text", ".idata"]
            };
            assert_eq!(sec_names, expected_secs, "{label}: section table");

            let import_table = parsed
                .import_table()
                .expect("import_table parse")
                .expect("import_table present");
            let mut descs = import_table.descriptors().expect("import descriptors");
            let desc = descs
                .next()
                .expect("descriptor read")
                .expect("kernel32 descriptor present");
            let dll = import_table
                .name(desc.name.get(object::LittleEndian))
                .expect("dll name");
            assert_eq!(dll, b"kernel32.dll", "{label}: imported DLL");

            let mut thunks = import_table
                .thunks(desc.original_first_thunk.get(object::LittleEndian))
                .expect("ILT thunks");
            let mut syms = Vec::new();
            while let Some(thunk) = thunks
                .next::<object::pe::ImageNtHeaders64>()
                .expect("thunk")
            {
                let (_hint, name) = import_table
                    .hint_name(thunk.address())
                    .expect("hint/name entry");
                syms.push(String::from_utf8_lossy(name).into_owned());
            }
            assert_eq!(
                syms,
                vec!["ExitProcess", "GetStdHandle", "WriteFile"],
                "{label}: symbols"
            );
            assert!(
                descs.next().expect("end of descriptors").is_none(),
                "{label}: single DLL"
            );
        }
    }
}
