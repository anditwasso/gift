//! macOS ARM64 (Apple Silicon) Mach-O 64-bit executable emitter and structural validator.
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::fmt;

use gift_ir::module::UpqModule;

use crate::aarch64::{A64Error, A64TargetOs, CompiledA64, compile_module_aarch64, patch_adrp_bss};

pub const MH_MAGIC_64: u32 = 0xFEED_FACF;
pub const CPU_TYPE_ARM64: u32 = 0x0100_000C;
pub const CPU_SUBTYPE_ARM64_ALL: u32 = 0;
pub const MH_EXECUTE: u32 = 2;
pub const MH_FLAGS_DEFAULT: u32 = 0x0020_0085;

pub const MACHO_HEADER64_SIZE: usize = 32;
pub const MACHO_SEGMENT64_SIZE: usize = 72;
pub const MACHO_SECTION64_SIZE: usize = 80;
pub const MACHO_MAIN_CMD_SIZE: usize = 24;

pub const MACHO_PAGE_SIZE: u64 = 0x4000;
pub const MACHO_TEXT_VMADDR: u64 = 0x0000_0001_0000_0000;
pub const MACHO_TEXT_FILE_OFFSET: u64 = MACHO_PAGE_SIZE;

pub const LC_SEGMENT_64: u32 = 0x19;
pub const LC_LOAD_DYLIB: u32 = 0x0C;
pub const LC_LOAD_DYLINKER: u32 = 0x0E;
pub const LC_MAIN: u32 = 0x8000_0028;

const VM_PROT_NONE: u32 = 0;
const VM_PROT_READ: u32 = 1;
const VM_PROT_WRITE: u32 = 2;
const VM_PROT_EXECUTE: u32 = 4;
const MACHO_BSS_ARENA_SIZE: u64 = 0x1_0000;
const SECT_TEXT_FLAGS: u32 = 0x8000_0400;
const DYLD_PATH: &str = "/usr/lib/dyld";
const LIBSYSTEM_PATH: &str = "/usr/lib/libSystem.B.dylib";

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum MachoError {
    Codegen(A64Error),
    Truncated { context: &'static str, needed: usize, actual: usize },
    InvalidMagic(u32),
    InvalidCpuType(u32),
    InvalidFileType(u32),
    InvalidLoadCommand(String),
    AlignmentViolation(String),
    MissingRequiredCommand(&'static str),
}

impl fmt::Display for MachoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codegen(err) => write!(f, "AArch64 codegen error: {err}"),
            Self::Truncated { context, needed, actual } => {
                write!(f, "Mach-O buffer truncated while reading {context}: needed {needed} bytes, got {actual}")
            }
            Self::InvalidMagic(m) => write!(f, "invalid Mach-O magic {m:#010x} (expected {MH_MAGIC_64:#010x})"),
            Self::InvalidCpuType(cpu) => write!(f, "invalid Mach-O cputype {cpu:#010x} (expected {CPU_TYPE_ARM64:#010x})"),
            Self::InvalidFileType(ft) => write!(f, "invalid Mach-O filetype {ft} (expected {MH_EXECUTE})"),
            Self::InvalidLoadCommand(msg) | Self::AlignmentViolation(msg) => f.write_str(msg),
            Self::MissingRequiredCommand(name) => write!(f, "missing required Mach-O load command or segment: {name}"),
        }
    }
}

impl std::error::Error for MachoError {}
impl From<A64Error> for MachoError {
    fn from(value: A64Error) -> Self { Self::Codegen(value) }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MachoHeaderInfo {
    pub magic: u32,
    pub cputype: u32,
    pub cpusubtype: u32,
    pub filetype: u32,
    pub ncmds: u32,
    pub sizeofcmds: u32,
    pub flags: u32,
    pub entryoff: u64,
    pub text_vmaddr: u64,
    pub text_fileoff: u64,
    pub text_size: u64,
    pub dylinker: String,
    pub dylibs: Vec<String>,
    pub segments: Vec<String>,
}

const fn align_up_u64(val: u64, align: u64) -> u64 { (val + align - 1) & !(align - 1) }
const fn align_up_8(val: usize) -> usize { (val + 7) & !7 }

fn fixed_name_16(name: &str) -> [u8; 16] {
    let mut buf = [0u8; 16];
    let b = name.as_bytes();
    let len = b.len().min(16);
    buf[..len].copy_from_slice(&b[..len]);
    buf
}

fn parse_fixed_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn push_u32(out: &mut Vec<u8>, vals: &[u32]) {
    for &v in vals { out.extend_from_slice(&v.to_le_bytes()); }
}

fn push_u64(out: &mut Vec<u8>, vals: &[u64]) {
    for &v in vals { out.extend_from_slice(&v.to_le_bytes()); }
}

fn push_segment64(out: &mut Vec<u8>, cmdsize: u32, name: &str, bounds: [u64; 4], prot: u32, nsects: u32) {
    push_u32(out, &[LC_SEGMENT_64, cmdsize]);
    out.extend_from_slice(&fixed_name_16(name));
    push_u64(out, &bounds);
    push_u32(out, &[prot, prot, nsects, 0]);
}

fn read_bytes<const N: usize>(buf: &[u8], off: usize, context: &'static str) -> Result<[u8; N], MachoError> {
    let end = off.checked_add(N).ok_or(MachoError::Truncated { context, needed: usize::MAX, actual: buf.len() })?;
    let slice = buf.get(off..end).ok_or(MachoError::Truncated { context, needed: end, actual: buf.len() })?;
    let mut arr = [0u8; N];
    arr.copy_from_slice(slice);
    Ok(arr)
}

fn read_u32_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u32, MachoError> {
    Ok(u32::from_le_bytes(read_bytes(buf, off, ctx)?))
}

fn read_u64_le(buf: &[u8], off: usize, ctx: &'static str) -> Result<u64, MachoError> {
    Ok(u64::from_le_bytes(read_bytes(buf, off, ctx)?))
}

/// Emits a complete macOS ARM64 Mach-O 64-bit executable from a compiled [`CompiledA64`] image.
#[must_use]
pub fn emit_macho64_from_image(image: &CompiledA64) -> Vec<u8> {
    let mut code = image.code.clone();
    let has_bss = !image.bss_fixups.is_empty();
    let dylinker_cmd_size = align_up_8(12 + DYLD_PATH.len() + 1);
    let dylib_cmd_size = align_up_8(24 + LIBSYSTEM_PATH.len() + 1);
    let text_cmd_size = MACHO_SEGMENT64_SIZE + MACHO_SECTION64_SIZE;
    let extra_segs = if has_bss { 1 } else { 0 };
    let ncmds: u32 = 6 + extra_segs as u32;
    let sizeofcmds = (MACHO_SEGMENT64_SIZE * (2 + extra_segs) + text_cmd_size + dylinker_cmd_size + dylib_cmd_size + MACHO_MAIN_CMD_SIZE) as u32;

    let code_len = code.len() as u64;
    let text_seg_size = align_up_u64(MACHO_TEXT_FILE_OFFSET + code_len, MACHO_PAGE_SIZE);
    let bss_vmaddr = MACHO_TEXT_VMADDR + text_seg_size;
    if has_bss {
        for &inst_offset in &image.bss_fixups {
            let pc_vaddr = MACHO_TEXT_VMADDR + MACHO_TEXT_FILE_OFFSET + (inst_offset as u64);
            patch_adrp_bss(&mut code, inst_offset, pc_vaddr, bss_vmaddr);
        }
    }
    let linkedit_vmaddr = if has_bss { bss_vmaddr + MACHO_BSS_ARENA_SIZE } else { bss_vmaddr };
    let total_file_size = (text_seg_size + MACHO_PAGE_SIZE) as usize;
    let entryoff = MACHO_TEXT_FILE_OFFSET + (image.entry_offset as u64);
    let mut out = Vec::with_capacity(total_file_size);

    push_u32(&mut out, &[MH_MAGIC_64, CPU_TYPE_ARM64, CPU_SUBTYPE_ARM64_ALL, MH_EXECUTE, ncmds, sizeofcmds, MH_FLAGS_DEFAULT, 0]);
    push_segment64(&mut out, MACHO_SEGMENT64_SIZE as u32, "__PAGEZERO", [0, MACHO_TEXT_VMADDR, 0, 0], VM_PROT_NONE, 0);
    push_segment64(&mut out, text_cmd_size as u32, "__TEXT", [MACHO_TEXT_VMADDR, text_seg_size, 0, text_seg_size], VM_PROT_READ | VM_PROT_EXECUTE, 1);
    out.extend_from_slice(&fixed_name_16("__text"));
    out.extend_from_slice(&fixed_name_16("__TEXT"));
    push_u64(&mut out, &[MACHO_TEXT_VMADDR + MACHO_TEXT_FILE_OFFSET, code_len]);
    push_u32(&mut out, &[MACHO_TEXT_FILE_OFFSET as u32, 2, 0, 0, SECT_TEXT_FLAGS, 0, 0, 0]);
    if has_bss {
        push_segment64(&mut out, MACHO_SEGMENT64_SIZE as u32, "__DATA", [bss_vmaddr, MACHO_BSS_ARENA_SIZE, 0, 0], VM_PROT_READ | VM_PROT_WRITE, 0);
    }
    push_segment64(&mut out, MACHO_SEGMENT64_SIZE as u32, "__LINKEDIT", [linkedit_vmaddr, MACHO_PAGE_SIZE, text_seg_size, MACHO_PAGE_SIZE], VM_PROT_READ, 0);

    let dylinker_start = out.len();
    push_u32(&mut out, &[LC_LOAD_DYLINKER, dylinker_cmd_size as u32, 12]);
    out.extend_from_slice(DYLD_PATH.as_bytes());
    out.push(0);
    out.resize(dylinker_start + dylinker_cmd_size, 0);

    let dylib_start = out.len();
    push_u32(&mut out, &[LC_LOAD_DYLIB, dylib_cmd_size as u32, 24, 2, 0x0527_0000, 0x0001_0000]);
    out.extend_from_slice(LIBSYSTEM_PATH.as_bytes());
    out.push(0);
    out.resize(dylib_start + dylib_cmd_size, 0);

    push_u32(&mut out, &[LC_MAIN, MACHO_MAIN_CMD_SIZE as u32]);
    push_u64(&mut out, &[entryoff, 0]);

    out.resize(MACHO_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&code);
    out.resize(total_file_size, 0);
    out
}

/// Compiles `module` for macOS ARM64 and emits a complete Mach-O 64-bit executable.
pub fn emit_macho64_aarch64(module: &UpqModule) -> Result<Vec<u8>, MachoError> {
    Ok(emit_macho64_from_image(&compile_module_aarch64(module, A64TargetOs::MacOs)?))
}

/// Structurally validates a macOS ARM64 Mach-O 64-bit executable and returns its parsed metadata.
pub fn validate_macho64(bytes: &[u8]) -> Result<MachoHeaderInfo, MachoError> {
    if bytes.len() < MACHO_HEADER64_SIZE {
        return Err(MachoError::Truncated { context: "mach_header_64", needed: MACHO_HEADER64_SIZE, actual: bytes.len() });
    }
    let magic = read_u32_le(bytes, 0, "magic")?;
    if magic != MH_MAGIC_64 { return Err(MachoError::InvalidMagic(magic)); }
    let cputype = read_u32_le(bytes, 4, "cputype")?;
    if cputype != CPU_TYPE_ARM64 { return Err(MachoError::InvalidCpuType(cputype)); }
    let cpusubtype = read_u32_le(bytes, 8, "cpusubtype")?;
    let filetype = read_u32_le(bytes, 12, "filetype")?;
    if filetype != MH_EXECUTE { return Err(MachoError::InvalidFileType(filetype)); }
    let (ncmds, sizeofcmds, flags) = (
        read_u32_le(bytes, 16, "ncmds")?,
        read_u32_le(bytes, 20, "sizeofcmds")?,
        read_u32_le(bytes, 24, "flags")?,
    );
    let cmds_end = MACHO_HEADER64_SIZE
        .checked_add(sizeofcmds as usize)
        .ok_or_else(|| MachoError::InvalidLoadCommand(String::from("sizeofcmds overflow")))?;
    if cmds_end > bytes.len() {
        return Err(MachoError::Truncated { context: "load commands", needed: cmds_end, actual: bytes.len() });
    }

    let (mut cursor, mut entryoff, mut text_vmaddr, mut text_fileoff, mut text_size) =
        (MACHO_HEADER64_SIZE, None, None, None, None);
    let (mut dylinker, mut dylibs, mut segments) = (None, Vec::new(), Vec::new());

    for cmd_idx in 0..ncmds {
        if cursor + 8 > cmds_end {
            return Err(MachoError::InvalidLoadCommand(format!("load command {cmd_idx} header exceeds sizeofcmds")));
        }
        let cmd = read_u32_le(bytes, cursor, "load_command.cmd")?;
        let cmdsize = read_u32_le(bytes, cursor + 4, "load_command.cmdsize")? as usize;
        if cmdsize < 8 || !cmdsize.is_multiple_of(8) || cursor + cmdsize > cmds_end {
            return Err(MachoError::InvalidLoadCommand(format!("load command {cmd_idx} ({cmd:#x}) has invalid cmdsize {cmdsize}")));
        }
        match cmd {
            LC_SEGMENT_64 => {
                if cmdsize < MACHO_SEGMENT64_SIZE {
                    return Err(MachoError::InvalidLoadCommand(format!("LC_SEGMENT_64 cmdsize {cmdsize} < {MACHO_SEGMENT64_SIZE}")));
                }
                let segname = parse_fixed_cstr(&bytes[cursor + 8..cursor + 24]);
                let vmaddr = read_u64_le(bytes, cursor + 24, "segment.vmaddr")?;
                let vmsize = read_u64_le(bytes, cursor + 32, "segment.vmsize")?;
                let fileoff = read_u64_le(bytes, cursor + 40, "segment.fileoff")?;
                let filesize = read_u64_le(bytes, cursor + 48, "segment.filesize")?;
                let nsects = read_u32_le(bytes, cursor + 64, "segment.nsects")? as usize;
                if !vmsize.is_multiple_of(MACHO_PAGE_SIZE) || !fileoff.is_multiple_of(MACHO_PAGE_SIZE) {
                    return Err(MachoError::AlignmentViolation(format!("segment `{segname}` not aligned to {MACHO_PAGE_SIZE:#x}")));
                }
                let seg_end = fileoff.checked_add(filesize).ok_or_else(|| {
                    MachoError::AlignmentViolation(format!("segment `{segname}` file range overflow"))
                })?;
                if seg_end > bytes.len() as u64 {
                    return Err(MachoError::AlignmentViolation(format!(
                        "segment `{segname}` file range {fileoff:#x}..{seg_end:#x} exceeds file size {:#x}", bytes.len()
                    )));
                }
                let expected = MACHO_SEGMENT64_SIZE + nsects * MACHO_SECTION64_SIZE;
                if cmdsize != expected {
                    return Err(MachoError::InvalidLoadCommand(format!("LC_SEGMENT_64 `{segname}` cmdsize {cmdsize} != expected {expected}")));
                }
                if segname == "__TEXT" { text_vmaddr = Some(vmaddr); }
                for s in 0..nsects {
                    let s_off = cursor + MACHO_SEGMENT64_SIZE + s * MACHO_SECTION64_SIZE;
                    let sectname = parse_fixed_cstr(&bytes[s_off..s_off + 16]);
                    let sect_size = read_u64_le(bytes, s_off + 40, "section.size")?;
                    let sect_fileoff = u64::from(read_u32_le(bytes, s_off + 48, "section.offset")?);
                    if sect_fileoff + sect_size > bytes.len() as u64 {
                        return Err(MachoError::AlignmentViolation(format!("section `{sectname}` exceeds file bounds")));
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
                    return Err(MachoError::InvalidLoadCommand(format!("LC_MAIN cmdsize {cmdsize} != {MACHO_MAIN_CMD_SIZE}")));
                }
                let off = read_u64_le(bytes, cursor + 8, "LC_MAIN.entryoff")?;
                if off >= bytes.len() as u64 || !off.is_multiple_of(4) {
                    return Err(MachoError::AlignmentViolation(format!("LC_MAIN entryoff {off:#x} out of bounds or not 4-byte aligned")));
                }
                entryoff = Some(off);
            }
            LC_LOAD_DYLINKER | LC_LOAD_DYLIB => {
                let (min_off, label) = if cmd == LC_LOAD_DYLINKER { (12, "LC_LOAD_DYLINKER") } else { (24, "LC_LOAD_DYLIB") };
                let name_off = read_u32_le(bytes, cursor + 8, "load_cmd.name.offset")? as usize;
                if name_off < min_off || name_off >= cmdsize {
                    return Err(MachoError::InvalidLoadCommand(format!("{label} name offset {name_off} out of bounds")));
                }
                let path = parse_fixed_cstr(&bytes[cursor + name_off..cursor + cmdsize]);
                if cmd == LC_LOAD_DYLINKER { dylinker = Some(path); } else { dylibs.push(path); }
            }
            _ => {}
        }
        cursor += cmdsize;
    }

    if cursor != cmds_end {
        return Err(MachoError::InvalidLoadCommand(format!("load commands ended at {cursor:#x}, expected {cmds_end:#x}")));
    }
    for req in ["__PAGEZERO", "__LINKEDIT"] {
        if !segments.iter().any(|s| s == req) {
            return Err(MachoError::MissingRequiredCommand(req));
        }
    }
    let text_vmaddr = text_vmaddr.ok_or(MachoError::MissingRequiredCommand("__TEXT"))?;
    let text_fileoff = text_fileoff.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let text_size = text_size.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let entryoff = entryoff.ok_or(MachoError::MissingRequiredCommand("LC_MAIN"))?;
    let dylinker = dylinker.ok_or(MachoError::MissingRequiredCommand("LC_LOAD_DYLINKER"))?;
    if dylibs.is_empty() { return Err(MachoError::MissingRequiredCommand("LC_LOAD_DYLIB")); }

    Ok(MachoHeaderInfo {
        magic, cputype, cpusubtype, filetype, ncmds, sizeofcmds, flags,
        entryoff, text_vmaddr, text_fileoff, text_size, dylinker, dylibs, segments,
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
            UpqNode::with_imm64(OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), 7, 0),
            TY_I64, DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Return, NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3), NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED), c.raw(), 0, 0),
            TY_UNIT, DebugSpan::DUMMY,
        );
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1, name: String::from("main"), param_count: 0, param_types: Vec::new(),
            ret_type: TY_I64, zone: ZoneTag::ZoneA, forbid_cow_clone: true,
            declared_effects: Vec::new(), unwind_tier: UnwindTier::NoUnwind,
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
        assert_eq!((info.magic, info.cputype, info.cpusubtype, info.filetype, info.ncmds, info.flags), (MH_MAGIC_64, CPU_TYPE_ARM64, CPU_SUBTYPE_ARM64_ALL, MH_EXECUTE, 6, MH_FLAGS_DEFAULT));
        assert_eq!((info.text_vmaddr, info.text_fileoff, info.entryoff), (MACHO_TEXT_VMADDR, MACHO_TEXT_FILE_OFFSET, MACHO_TEXT_FILE_OFFSET));
        assert!(info.text_size > 0 && info.text_size.is_multiple_of(4));
        assert_eq!(info.dylinker, "/usr/lib/dyld");
        assert_eq!(info.dylibs, vec![String::from("/usr/lib/libSystem.B.dylib")]);
        assert_eq!(info.segments, vec!["__PAGEZERO", "__TEXT", "__LINKEDIT"]);

        let off = info.entryoff as usize;
        let w: Vec<u32> = macho[off..off + 12].as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)).collect();
        assert_eq!(w[0] >> 26, 0b100101);
        assert_eq!(w[1], 0xD280_0030);
        assert_eq!(w[2], 0xD400_1001);
    }

    #[test]
    fn validate_macho64_rejects_corrupted_magic_and_cpu_type() {
        let module = sample_module();
        let mut macho = emit_macho64_aarch64(&module).expect("Mach-O emission");
        macho[0] = 0x00;
        assert!(matches!(validate_macho64(&macho), Err(MachoError::InvalidMagic(_))));

        let mut bad_cpu = emit_macho64_aarch64(&module).expect("Mach-O emission");
        bad_cpu[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes());
        assert!(matches!(validate_macho64(&bad_cpu), Err(MachoError::InvalidCpuType(0x0100_0007))));
    }
}
