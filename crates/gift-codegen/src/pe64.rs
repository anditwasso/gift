// SPDX-License-Identifier: MPL-2.0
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

/// Lowers an [`UpqModule`] directly to a runnable Windows x86-64 PE32+ `.exe` executable.
///
/// # Errors
///
/// Propagates any compilation error string from [`compile_upq_module_x86_64`].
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
///
/// # Errors
///
/// Returns [`Pe64Error`] if the buffer is truncated or violates DOS/COFF/PE32+ headers,
/// section alignment, entry-point placement, or Import/IAT directory invariants.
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
#[path = "pe64_p1_tests.rs"]
mod p1_tests;
#[cfg(test)]
#[path = "pe64_p2_tests.rs"]
mod p2_tests;
#[cfg(test)]
#[path = "pe64_p3_tests.rs"]
mod p3_tests;
#[cfg(test)]
#[path = "pe64_p4_tests.rs"]
mod p4_tests;
#[cfg(all(test, feature = "cranelift-backend"))]
#[path = "pe64_p5_tests.rs"]
mod p5_tests;
