//! macOS ARM64 (Apple Silicon) Mach-O 64-bit executable emitter and structural validator.
//!
//! Emits standalone 0-`rustc` macOS ARM64 Mach-O binaries (`MH_MAGIC_64`,
//! `CPU_TYPE_ARM64`, `MH_EXECUTE`) with 16 KiB (`0x4000`) Apple Silicon page
//! alignment, `__PAGEZERO`, `__TEXT` (`__text`), `__LINKEDIT`, `LC_LOAD_DYLINKER`
//! (`/usr/lib/dyld`), `LC_LOAD_DYLIB` (`/usr/lib/libSystem.B.dylib`), and `LC_MAIN`.
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::fmt;

use gift_ir::module::UpqModule;

use crate::aarch64::{A64Error, A64TargetOs, CompiledA64, compile_module_aarch64};

/// 64-bit little-endian Mach-O magic number (`0xFEEDFACF`).
pub const MH_MAGIC_64: u32 = 0xFEED_FACF;
/// Apple Silicon / ARM64 CPU type (`CPU_TYPE_ARM | CPU_ARCH_ABI64 = 0x0100000C`).
pub const CPU_TYPE_ARM64: u32 = 0x0100_000C;
/// Generic ARM64 CPU subtype (`CPU_SUBTYPE_ARM64_ALL = 0`).
pub const CPU_SUBTYPE_ARM64_ALL: u32 = 0;
/// Executable Mach-O file type (`MH_EXECUTE = 2`).
pub const MH_EXECUTE: u32 = 2;

/// Mach-O header flags (`MH_NOUNDEFS | MH_DYLDLINK | MH_TWOLEVEL | MH_PIE`).
pub const MH_FLAGS_DEFAULT: u32 = 0x0020_0085;

/// Size of `mach_header_64` in bytes (`32`).
pub const MACHO_HEADER64_SIZE: usize = 32;
/// Size of `segment_command_64` in bytes (`72`).
pub const MACHO_SEGMENT64_SIZE: usize = 72;
/// Size of `section_64` in bytes (`80`).
pub const MACHO_SECTION64_SIZE: usize = 80;
/// Size of `entry_point_command` (`LC_MAIN`) in bytes (`24`).
pub const MACHO_MAIN_CMD_SIZE: usize = 24;

/// Apple Silicon virtual memory page size (`16 KiB = 0x4000`).
pub const MACHO_PAGE_SIZE: u64 = 0x4000;
/// Standard 64-bit `__PAGEZERO` size and `__TEXT` base address (`4 GiB = 0x100000000`).
pub const MACHO_TEXT_VMADDR: u64 = 0x0000_0001_0000_0000;
/// File offset of the `__text` section inside `__TEXT` (16 KiB page-aligned).
pub const MACHO_TEXT_FILE_OFFSET: u64 = MACHO_PAGE_SIZE;

/// Load command: 64-bit segment (`LC_SEGMENT_64 = 0x19`).
pub const LC_SEGMENT_64: u32 = 0x19;
/// Load command: dynamic library dependency (`LC_LOAD_DYLIB = 0x0C`).
pub const LC_LOAD_DYLIB: u32 = 0x0C;
/// Load command: dynamic linker path (`LC_LOAD_DYLINKER = 0x0E`).
pub const LC_LOAD_DYLINKER: u32 = 0x0E;
/// Load command: entry point offset (`LC_MAIN = 0x80000028`).
pub const LC_MAIN: u32 = 0x8000_0028;

const VM_PROT_NONE: u32 = 0;
const VM_PROT_READ: u32 = 1;
const VM_PROT_EXECUTE: u32 = 4;

const S_REGULAR: u32 = 0x0;
const S_ATTR_PURE_INSTRUCTIONS: u32 = 0x8000_0000;
const S_ATTR_SOME_INSTRUCTIONS: u32 = 0x0000_0400;

const DYLD_PATH: &str = "/usr/lib/dyld";
const LIBSYSTEM_PATH: &str = "/usr/lib/libSystem.B.dylib";

/// Errors produced during Mach-O 64-bit emission or structural validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum MachoError {
    /// Underlying AArch64 compilation failure.
    Codegen(A64Error),
    /// Input buffer is too small to contain the expected Mach-O structure.
    Truncated {
        /// Human-readable structure name.
        context: &'static str,
        /// Minimum required bytes.
        needed: usize,
        /// Actual available bytes.
        actual: usize,
    },
    /// Header magic does not equal `MH_MAGIC_64` (`0xFEEDFACF`).
    InvalidMagic(u32),
    /// Header `cputype` does not equal `CPU_TYPE_ARM64` (`0x0100000C`).
    InvalidCpuType(u32),
    /// Header `filetype` does not equal `MH_EXECUTE` (`2`).
    InvalidFileType(u32),
    /// A load command has an invalid size, alignment, or out-of-bounds payload.
    InvalidLoadCommand(String),
    /// A segment or section violates Apple Silicon 16 KiB page alignment or file bounds.
    AlignmentViolation(String),
    /// Required Mach-O load command or segment was missing.
    MissingRequiredCommand(&'static str),
}

impl fmt::Display for MachoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codegen(err) => write!(f, "AArch64 codegen error: {err}"),
            Self::Truncated {
                context,
                needed,
                actual,
            } => write!(
                f,
                "Mach-O buffer truncated while reading {context}: needed {needed} bytes, got {actual}"
            ),
            Self::InvalidMagic(m) => {
                write!(f, "invalid Mach-O magic {m:#010x} (expected {MH_MAGIC_64:#010x})")
            }
            Self::InvalidCpuType(cpu) => {
                write!(f, "invalid Mach-O cputype {cpu:#010x} (expected {CPU_TYPE_ARM64:#010x})")
            }
            Self::InvalidFileType(ft) => {
                write!(f, "invalid Mach-O filetype {ft} (expected {MH_EXECUTE})")
            }
            Self::InvalidLoadCommand(msg) | Self::AlignmentViolation(msg) => f.write_str(msg),
            Self::MissingRequiredCommand(name) => {
                write!(f, "missing required Mach-O load command or segment: {name}")
            }
        }
    }
}

impl std::error::Error for MachoError {}

impl From<A64Error> for MachoError {
    fn from(value: A64Error) -> Self {
        Self::Codegen(value)
    }
}

/// Validated metadata extracted from a macOS ARM64 Mach-O 64-bit executable.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MachoHeaderInfo {
    /// Mach-O magic (`0xFEEDFACF`).
    pub magic: u32,
    /// CPU type (`CPU_TYPE_ARM64 = 0x0100000C`).
    pub cputype: u32,
    /// CPU subtype (`0`).
    pub cpusubtype: u32,
    /// Mach-O file type (`MH_EXECUTE = 2`).
    pub filetype: u32,
    /// Total number of load commands.
    pub ncmds: u32,
    /// Total byte size of all load commands.
    pub sizeofcmds: u32,
    /// Mach-O header flags.
    pub flags: u32,
    /// File offset of `_start` from `LC_MAIN`.
    pub entryoff: u64,
    /// Virtual address of `__TEXT` segment.
    pub text_vmaddr: u64,
    /// File offset of `__text` section.
    pub text_fileoff: u64,
    /// Byte length of `__text` section.
    pub text_size: u64,
    /// Dynamic linker path from `LC_LOAD_DYLINKER`.
    pub dylinker: String,
    /// Dynamic library paths from `LC_LOAD_DYLIB`.
    pub dylibs: Vec<String>,
    /// Segment names in load-command order.
    pub segments: Vec<String>,
}

#[inline]
const fn align_up_u64(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

#[inline]
const fn align_up_8(val: usize) -> usize {
    (val + 7) & !7
}

fn fixed_name_16(name: &str) -> [u8; 16] {
    let mut buf = [0u8; 16];
    let bytes = name.as_bytes();
    let len = bytes.len().min(16);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf
}

fn parse_fixed_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn read_u32_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u32, MachoError> {
    let end = off
        .checked_add(4)
        .ok_or(MachoError::Truncated {
            context: ctx,
            needed: usize::MAX,
            actual: buf.len(),
        })?;
    if end > buf.len() {
        return Err(MachoError::Truncated {
            context: ctx,
            needed: end,
            actual: buf.len(),
        });
    }
    Ok(u32::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
    ]))
}

fn read_u64_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u64, MachoError> {
    let end = off
        .checked_add(8)
        .ok_or(MachoError::Truncated {
            context: ctx,
            needed: usize::MAX,
            actual: buf.len(),
        })?;
    if end > buf.len() {
        return Err(MachoError::Truncated {
            context: ctx,
            needed: end,
            actual: buf.len(),
        });
    }
    Ok(u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ]))
}

/// Emits a complete macOS ARM64 Mach-O 64-bit executable from a compiled [`CompiledA64`] image.
///
/// Layout (16 KiB Apple Silicon page-aligned):
/// - `0x0000..0x0020`: `mach_header_64` (32 bytes)
/// - `0x0020..`: 6 load commands (`__PAGEZERO`, `__TEXT` + `__text`, `__LINKEDIT`,
///   `LC_LOAD_DYLINKER`, `LC_LOAD_DYLIB`, `LC_MAIN`)
/// - `0x4000..`: `__text` machine code (`image.code`), padded to a 16 KiB page boundary
/// - `text_seg_size..text_seg_size + 0x4000`: `__LINKEDIT` page
#[must_use]
pub fn emit_macho64_from_image(image: &CompiledA64) -> Vec<u8> {
    let dylinker_cmd_size = align_up_8(12 + DYLD_PATH.len() + 1);
    let dylib_cmd_size = align_up_8(24 + LIBSYSTEM_PATH.len() + 1);
    let text_cmd_size = MACHO_SEGMENT64_SIZE + MACHO_SECTION64_SIZE;

    let ncmds: u32 = 6;
    let sizeofcmds: u32 = (MACHO_SEGMENT64_SIZE
        + text_cmd_size
        + MACHO_SEGMENT64_SIZE
        + dylinker_cmd_size
        + dylib_cmd_size
        + MACHO_MAIN_CMD_SIZE) as u32;

    let code_len = image.code.len() as u64;
    let text_seg_size = align_up_u64(MACHO_TEXT_FILE_OFFSET + code_len, MACHO_PAGE_SIZE);
    let linkedit_vmaddr = MACHO_TEXT_VMADDR + text_seg_size;
    let linkedit_fileoff = text_seg_size;
    let linkedit_size = MACHO_PAGE_SIZE;
    let total_file_size = (linkedit_fileoff + linkedit_size) as usize;

    let entryoff = MACHO_TEXT_FILE_OFFSET + (image.entry_offset as u64);

    let mut out = Vec::with_capacity(total_file_size);

    // --- mach_header_64 (32 bytes) ---
    out.extend_from_slice(&MH_MAGIC_64.to_le_bytes());
    out.extend_from_slice(&CPU_TYPE_ARM64.to_le_bytes());
    out.extend_from_slice(&CPU_SUBTYPE_ARM64_ALL.to_le_bytes());
    out.extend_from_slice(&MH_EXECUTE.to_le_bytes());
    out.extend_from_slice(&ncmds.to_le_bytes());
    out.extend_from_slice(&sizeofcmds.to_le_bytes());
    out.extend_from_slice(&MH_FLAGS_DEFAULT.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved

    // --- Load Command 0: LC_SEGMENT_64 (__PAGEZERO) ---
    out.extend_from_slice(&LC_SEGMENT_64.to_le_bytes());
    out.extend_from_slice(&(MACHO_SEGMENT64_SIZE as u32).to_le_bytes());
    out.extend_from_slice(&fixed_name_16("__PAGEZERO"));
    out.extend_from_slice(&0u64.to_le_bytes()); // vmaddr
    out.extend_from_slice(&MACHO_TEXT_VMADDR.to_le_bytes()); // vmsize (4 GiB)
    out.extend_from_slice(&0u64.to_le_bytes()); // fileoff
    out.extend_from_slice(&0u64.to_le_bytes()); // filesize
    out.extend_from_slice(&VM_PROT_NONE.to_le_bytes()); // maxprot
    out.extend_from_slice(&VM_PROT_NONE.to_le_bytes()); // initprot
    out.extend_from_slice(&0u32.to_le_bytes()); // nsects
    out.extend_from_slice(&0u32.to_le_bytes()); // flags

    // --- Load Command 1: LC_SEGMENT_64 (__TEXT) + section_64 (__text) ---
    out.extend_from_slice(&LC_SEGMENT_64.to_le_bytes());
    out.extend_from_slice(&(text_cmd_size as u32).to_le_bytes());
    out.extend_from_slice(&fixed_name_16("__TEXT"));
    out.extend_from_slice(&MACHO_TEXT_VMADDR.to_le_bytes()); // vmaddr
    out.extend_from_slice(&text_seg_size.to_le_bytes()); // vmsize
    out.extend_from_slice(&0u64.to_le_bytes()); // fileoff
    out.extend_from_slice(&text_seg_size.to_le_bytes()); // filesize
    out.extend_from_slice(&(VM_PROT_READ | VM_PROT_EXECUTE).to_le_bytes()); // maxprot
    out.extend_from_slice(&(VM_PROT_READ | VM_PROT_EXECUTE).to_le_bytes()); // initprot
    out.extend_from_slice(&1u32.to_le_bytes()); // nsects
    out.extend_from_slice(&0u32.to_le_bytes()); // flags

    // section_64 (__text)
    out.extend_from_slice(&fixed_name_16("__text"));
    out.extend_from_slice(&fixed_name_16("__TEXT"));
    out.extend_from_slice(&(MACHO_TEXT_VMADDR + MACHO_TEXT_FILE_OFFSET).to_le_bytes()); // addr
    out.extend_from_slice(&code_len.to_le_bytes()); // size
    out.extend_from_slice(&(MACHO_TEXT_FILE_OFFSET as u32).to_le_bytes()); // offset
    out.extend_from_slice(&2u32.to_le_bytes()); // align (2^2 = 4-byte ARM64 instruction alignment)
    out.extend_from_slice(&0u32.to_le_bytes()); // reloff
    out.extend_from_slice(&0u32.to_le_bytes()); // nreloc
    out.extend_from_slice(
        &(S_REGULAR | S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS).to_le_bytes(),
    ); // flags
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved1
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved2
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved3

    // --- Load Command 2: LC_SEGMENT_64 (__LINKEDIT) ---
    out.extend_from_slice(&LC_SEGMENT_64.to_le_bytes());
    out.extend_from_slice(&(MACHO_SEGMENT64_SIZE as u32).to_le_bytes());
    out.extend_from_slice(&fixed_name_16("__LINKEDIT"));
    out.extend_from_slice(&linkedit_vmaddr.to_le_bytes()); // vmaddr
    out.extend_from_slice(&linkedit_size.to_le_bytes()); // vmsize
    out.extend_from_slice(&linkedit_fileoff.to_le_bytes()); // fileoff
    out.extend_from_slice(&linkedit_size.to_le_bytes()); // filesize
    out.extend_from_slice(&VM_PROT_READ.to_le_bytes()); // maxprot
    out.extend_from_slice(&VM_PROT_READ.to_le_bytes()); // initprot
    out.extend_from_slice(&0u32.to_le_bytes()); // nsects
    out.extend_from_slice(&0u32.to_le_bytes()); // flags

    // --- Load Command 3: LC_LOAD_DYLINKER (/usr/lib/dyld) ---
    let dylinker_start = out.len();
    out.extend_from_slice(&LC_LOAD_DYLINKER.to_le_bytes());
    out.extend_from_slice(&(dylinker_cmd_size as u32).to_le_bytes());
    out.extend_from_slice(&12u32.to_le_bytes()); // name.offset
    out.extend_from_slice(DYLD_PATH.as_bytes());
    out.push(0);
    out.resize(dylinker_start + dylinker_cmd_size, 0);

    // --- Load Command 4: LC_LOAD_DYLIB (/usr/lib/libSystem.B.dylib) ---
    let dylib_start = out.len();
    out.extend_from_slice(&LC_LOAD_DYLIB.to_le_bytes());
    out.extend_from_slice(&(dylib_cmd_size as u32).to_le_bytes());
    out.extend_from_slice(&24u32.to_le_bytes()); // dylib.name.offset
    out.extend_from_slice(&2u32.to_le_bytes()); // timestamp
    out.extend_from_slice(&0x0527_0000u32.to_le_bytes()); // current_version (1319.0.0)
    out.extend_from_slice(&0x0001_0000u32.to_le_bytes()); // compatibility_version (1.0.0)
    out.extend_from_slice(LIBSYSTEM_PATH.as_bytes());
    out.push(0);
    out.resize(dylib_start + dylib_cmd_size, 0);

    // --- Load Command 5: LC_MAIN ---
    out.extend_from_slice(&LC_MAIN.to_le_bytes());
    out.extend_from_slice(&(MACHO_MAIN_CMD_SIZE as u32).to_le_bytes());
    out.extend_from_slice(&entryoff.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // stacksize (default)

    // Pad to 16 KiB page boundary for `__text`, append machine code, and pad through `__LINKEDIT`.
    out.resize(MACHO_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&image.code);
    out.resize(total_file_size, 0);

    out
}

/// Compiles `module` for macOS ARM64 and emits a complete Mach-O 64-bit executable.
pub fn emit_macho64_aarch64(module: &UpqModule) -> Result<Vec<u8>, MachoError> {
    let image = compile_module_aarch64(module, A64TargetOs::MacOs)?;
    Ok(emit_macho64_from_image(&image))
}

/// Structurally validates a macOS ARM64 Mach-O 64-bit executable and returns its parsed metadata.
pub fn validate_macho64(bytes: &[u8]) -> Result<MachoHeaderInfo, MachoError> {
    if bytes.len() < MACHO_HEADER64_SIZE {
        return Err(MachoError::Truncated {
            context: "mach_header_64",
            needed: MACHO_HEADER64_SIZE,
            actual: bytes.len(),
        });
    }

    let magic = read_u32_le(bytes, 0, "magic")?;
    if magic != MH_MAGIC_64 {
        return Err(MachoError::InvalidMagic(magic));
    }
    let cputype = read_u32_le(bytes, 4, "cputype")?;
    if cputype != CPU_TYPE_ARM64 {
        return Err(MachoError::InvalidCpuType(cputype));
    }
    let cpusubtype = read_u32_le(bytes, 8, "cpusubtype")?;
    let filetype = read_u32_le(bytes, 12, "filetype")?;
    if filetype != MH_EXECUTE {
        return Err(MachoError::InvalidFileType(filetype));
    }
    let ncmds = read_u32_le(bytes, 16, "ncmds")?;
    let sizeofcmds = read_u32_le(bytes, 20, "sizeofcmds")?;
    let flags = read_u32_le(bytes, 24, "flags")?;

    let cmds_end = MACHO_HEADER64_SIZE
        .checked_add(sizeofcmds as usize)
        .ok_or_else(|| MachoError::InvalidLoadCommand(String::from("sizeofcmds overflow")))?;
    if cmds_end > bytes.len() {
        return Err(MachoError::Truncated {
            context: "load commands",
            needed: cmds_end,
            actual: bytes.len(),
        });
    }

    let mut cursor = MACHO_HEADER64_SIZE;
    let mut entryoff: Option<u64> = None;
    let mut text_vmaddr: Option<u64> = None;
    let mut text_fileoff: Option<u64> = None;
    let mut text_size: Option<u64> = None;
    let mut dylinker: Option<String> = None;
    let mut dylibs: Vec<String> = Vec::new();
    let mut segments: Vec<String> = Vec::new();

    for cmd_idx in 0..ncmds {
        if cursor + 8 > cmds_end {
            return Err(MachoError::InvalidLoadCommand(format!(
                "load command {cmd_idx} header exceeds sizeofcmds"
            )));
        }
        let cmd = read_u32_le(bytes, cursor, "load_command.cmd")?;
        let cmdsize = read_u32_le(bytes, cursor + 4, "load_command.cmdsize")? as usize;
        if cmdsize < 8 || !cmdsize.is_multiple_of(8) || cursor + cmdsize > cmds_end {
            return Err(MachoError::InvalidLoadCommand(format!(
                "load command {cmd_idx} ({cmd:#x}) has invalid cmdsize {cmdsize}"
            )));
        }

        match cmd {
            LC_SEGMENT_64 => {
                if cmdsize < MACHO_SEGMENT64_SIZE {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_SEGMENT_64 cmdsize {cmdsize} < {MACHO_SEGMENT64_SIZE}"
                    )));
                }
                let segname = parse_fixed_cstr(&bytes[cursor + 8..cursor + 24]);
                let vmaddr = read_u64_le(bytes, cursor + 24, "segment.vmaddr")?;
                let vmsize = read_u64_le(bytes, cursor + 32, "segment.vmsize")?;
                let fileoff = read_u64_le(bytes, cursor + 40, "segment.fileoff")?;
                let filesize = read_u64_le(bytes, cursor + 48, "segment.filesize")?;
                let nsects = read_u32_le(bytes, cursor + 64, "segment.nsects")? as usize;

                if !vmsize.is_multiple_of(MACHO_PAGE_SIZE) {
                    return Err(MachoError::AlignmentViolation(format!(
                        "segment `{segname}` vmsize {vmsize:#x} not aligned to {MACHO_PAGE_SIZE:#x}"
                    )));
                }
                if !fileoff.is_multiple_of(MACHO_PAGE_SIZE) {
                    return Err(MachoError::AlignmentViolation(format!(
                        "segment `{segname}` fileoff {fileoff:#x} not aligned to {MACHO_PAGE_SIZE:#x}"
                    )));
                }
                let seg_end = fileoff
                    .checked_add(filesize)
                    .ok_or_else(|| {
                        MachoError::AlignmentViolation(format!(
                            "segment `{segname}` file range overflow"
                        ))
                    })?;
                if seg_end > bytes.len() as u64 {
                    return Err(MachoError::AlignmentViolation(format!(
                        "segment `{segname}` file range {fileoff:#x}..{seg_end:#x} exceeds file size {:#x}",
                        bytes.len()
                    )));
                }

                let expected_size = MACHO_SEGMENT64_SIZE + nsects * MACHO_SECTION64_SIZE;
                if cmdsize != expected_size {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_SEGMENT_64 `{segname}` cmdsize {cmdsize} != expected {expected_size}"
                    )));
                }

                if segname == "__TEXT" {
                    text_vmaddr = Some(vmaddr);
                }

                for s in 0..nsects {
                    let s_off = cursor + MACHO_SEGMENT64_SIZE + s * MACHO_SECTION64_SIZE;
                    let sectname = parse_fixed_cstr(&bytes[s_off..s_off + 16]);
                    let sect_size = read_u64_le(bytes, s_off + 40, "section.size")?;
                    let sect_fileoff = u64::from(read_u32_le(bytes, s_off + 48, "section.offset")?);
                    if sect_fileoff + sect_size > bytes.len() as u64 {
                        return Err(MachoError::AlignmentViolation(format!(
                            "section `{sectname}` exceeds file bounds"
                        )));
                    }
                    if segname == "__TEXT" && sectname == "__text" {
                        text_fileoff = Some(sect_fileoff);
                        text_size = Some(sect_size);
                    }
                }

                segments.push(segname);
            }
            LC_MAIN => {
                if cmdsize != MACHO_MAIN_CMD_SIZE {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_MAIN cmdsize {cmdsize} != {MACHO_MAIN_CMD_SIZE}"
                    )));
                }
                let off = read_u64_le(bytes, cursor + 8, "LC_MAIN.entryoff")?;
                if off >= bytes.len() as u64 || !off.is_multiple_of(4) {
                    return Err(MachoError::AlignmentViolation(format!(
                        "LC_MAIN entryoff {off:#x} out of bounds or not 4-byte aligned"
                    )));
                }
                entryoff = Some(off);
            }
            LC_LOAD_DYLINKER => {
                let name_off = read_u32_le(bytes, cursor + 8, "dylinker.name.offset")? as usize;
                if name_off < 12 || name_off >= cmdsize {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_LOAD_DYLINKER name offset {name_off} out of bounds"
                    )));
                }
                dylinker = Some(parse_fixed_cstr(&bytes[cursor + name_off..cursor + cmdsize]));
            }
            LC_LOAD_DYLIB => {
                let name_off = read_u32_le(bytes, cursor + 8, "dylib.name.offset")? as usize;
                if name_off < 24 || name_off >= cmdsize {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_LOAD_DYLIB name offset {name_off} out of bounds"
                    )));
                }
                dylibs.push(parse_fixed_cstr(&bytes[cursor + name_off..cursor + cmdsize]));
            }
            _ => {}
        }

        cursor += cmdsize;
    }

    if cursor != cmds_end {
        return Err(MachoError::InvalidLoadCommand(format!(
            "load commands ended at {cursor:#x}, expected {cmds_end:#x}"
        )));
    }

    if !segments.iter().any(|s| s == "__PAGEZERO") {
        return Err(MachoError::MissingRequiredCommand("__PAGEZERO"));
    }
    if !segments.iter().any(|s| s == "__LINKEDIT") {
        return Err(MachoError::MissingRequiredCommand("__LINKEDIT"));
    }
    let text_vmaddr = text_vmaddr.ok_or(MachoError::MissingRequiredCommand("__TEXT"))?;
    let text_fileoff = text_fileoff.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let text_size = text_size.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let entryoff = entryoff.ok_or(MachoError::MissingRequiredCommand("LC_MAIN"))?;
    let dylinker = dylinker.ok_or(MachoError::MissingRequiredCommand("LC_LOAD_DYLINKER"))?;
    if dylibs.is_empty() {
        return Err(MachoError::MissingRequiredCommand("LC_LOAD_DYLIB"));
    }

    Ok(MachoHeaderInfo {
        magic,
        cputype,
        cpusubtype,
        filetype,
        ncmds,
        sizeofcmds,
        flags,
        entryoff,
        text_vmaddr,
        text_fileoff,
        text_size,
        dylinker,
        dylibs,
        segments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag};

    fn sample_module() -> UpqModule {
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

        let arena = cfg.finish(1, 1);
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
        module.functions.push(arena);
        module.entry_fn_id = Some(1);
        module
    }

    #[test]
    fn macho64_emits_valid_apple_silicon_executable_and_passes_validator() {
        let module = sample_module();
        let macho = emit_macho64_aarch64(&module).expect("Mach-O 64 emission must succeed");

        // Total file size must be a multiple of the 16 KiB Apple Silicon page size.
        assert!((macho.len() as u64).is_multiple_of(MACHO_PAGE_SIZE));
        assert!(macho.len() >= (MACHO_PAGE_SIZE * 2) as usize);

        let info = validate_macho64(&macho).expect("Mach-O 64 structural validation must pass");
        assert_eq!(info.magic, MH_MAGIC_64);
        assert_eq!(info.cputype, CPU_TYPE_ARM64);
        assert_eq!(info.cpusubtype, CPU_SUBTYPE_ARM64_ALL);
        assert_eq!(info.filetype, MH_EXECUTE);
        assert_eq!(info.ncmds, 6);
        assert_eq!(info.flags, MH_FLAGS_DEFAULT);
        assert_eq!(info.text_vmaddr, MACHO_TEXT_VMADDR);
        assert_eq!(info.text_fileoff, MACHO_TEXT_FILE_OFFSET);
        assert_eq!(info.entryoff, MACHO_TEXT_FILE_OFFSET);
        assert!(info.text_size > 0);
        assert!(info.text_size.is_multiple_of(4));
        assert_eq!(info.dylinker, "/usr/lib/dyld");
        assert_eq!(info.dylibs, vec![String::from("/usr/lib/libSystem.B.dylib")]);
        assert_eq!(
            info.segments,
            vec![
                String::from("__PAGEZERO"),
                String::from("__TEXT"),
                String::from("__LINKEDIT"),
            ]
        );

        // Verify entry instruction at `entryoff` is `BL main`, followed by `MOVZ X16, #1`, `SVC #0x80`.
        let off = info.entryoff as usize;
        let w0 = u32::from_le_bytes([macho[off], macho[off + 1], macho[off + 2], macho[off + 3]]);
        let w1 = u32::from_le_bytes([
            macho[off + 4],
            macho[off + 5],
            macho[off + 6],
            macho[off + 7],
        ]);
        let w2 = u32::from_le_bytes([
            macho[off + 8],
            macho[off + 9],
            macho[off + 10],
            macho[off + 11],
        ]);
        assert_eq!(w0 >> 26, 0b100101); // BL
        assert_eq!(w1, 0xD280_0030); // MOVZ X16, #1 (macOS SYS_exit)
        assert_eq!(w2, 0xD400_1001); // SVC #0x80
    }

    #[test]
    fn validate_macho64_rejects_corrupted_magic_and_cpu_type() {
        let module = sample_module();
        let mut macho = emit_macho64_aarch64(&module).expect("Mach-O emission");

        macho[0] = 0x00;
        assert!(matches!(validate_macho64(&macho), Err(MachoError::InvalidMagic(_))));

        let mut bad_cpu = emit_macho64_aarch64(&module).expect("Mach-O emission");
        bad_cpu[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes()); // x86_64 instead of ARM64
        assert!(matches!(
            validate_macho64(&bad_cpu),
            Err(MachoError::InvalidCpuType(0x0100_0007))
        ));
    }
}
