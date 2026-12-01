//! macOS ARM64 (Apple Silicon) Mach-O 64-bit executable emitter, ad-hoc SHA-256
//! code signer (`LC_CODE_SIGNATURE`), and structural/cryptographic validator.
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::fmt;

use gift_ir::module::UpqModule;

use crate::aarch64::{A64Error, A64TargetOs, CompiledA64, compile_module_aarch64, patch_adrp_bss};
pub use crate::backend_common::sha256_digest as sha256;
use crate::backend_common::{align_up_u64, align_up_usize, sha256_digest};

pub const MH_MAGIC_64: u32 = 0xFEED_FACF;
pub const CPU_TYPE_ARM64: u32 = 0x0100_000C;
pub const CPU_SUBTYPE_ARM64_ALL: u32 = 0;
pub const MH_EXECUTE: u32 = 2;
pub const MH_FLAGS_DEFAULT: u32 = 0x0020_0085;

pub const MACHO_HEADER64_SIZE: usize = 32;
pub const MACHO_SEGMENT64_SIZE: usize = 72;
pub const MACHO_SECTION64_SIZE: usize = 80;
pub const MACHO_MAIN_CMD_SIZE: usize = 24;
pub const MACHO_LINKEDIT_DATA_CMD_SIZE: usize = 16;

pub const MACHO_PAGE_SIZE: u64 = 0x4000;
pub const MACHO_TEXT_VMADDR: u64 = 0x0000_0001_0000_0000;
pub const MACHO_TEXT_FILE_OFFSET: u64 = MACHO_PAGE_SIZE;

pub const LC_SEGMENT_64: u32 = 0x19;
pub const LC_LOAD_DYLIB: u32 = 0x0C;
pub const LC_LOAD_DYLINKER: u32 = 0x0E;
pub const LC_CODE_SIGNATURE: u32 = 0x0000_001D;
pub const LC_MAIN: u32 = 0x8000_0028;

pub const CS_MAGIC_EMBEDDED_SIGNATURE: u32 = 0xFADE_0CC0;
pub const CS_MAGIC_CODEDIRECTORY: u32 = 0xFADE_0C02;
pub const CS_SLOT_CODEDIRECTORY: u32 = 0;
pub const CS_CODEDIRECTORY_VERSION: u32 = 0x0002_0400;
pub const CS_ADHOC: u32 = 0x0000_0002;
pub const CS_LINKER_SIGNED: u32 = 0x0002_0000;
pub const CS_HASH_TYPE_SHA256: u8 = 2;
pub const CS_HASH_SIZE_SHA256: u8 = 32;
pub const CS_PAGE_SIZE_SHIFT: u8 = 12;
pub const CS_PAGE_SIZE: usize = 1 << CS_PAGE_SIZE_SHIFT;
pub const CS_EXECSEG_MAIN_BINARY: u64 = 0x1;
pub const CS_SUPERBLOB_HEADER_SIZE: usize = 20;
pub const CS_CODEDIRECTORY_HEADER_SIZE: usize = 88;

const VM_PROT_NONE: u32 = 0;
const VM_PROT_READ: u32 = 1;
const VM_PROT_WRITE: u32 = 2;
const VM_PROT_EXECUTE: u32 = 4;
const MACHO_BSS_ARENA_SIZE: u64 = 0x1_0000;
const SECT_TEXT_FLAGS: u32 = 0x8000_0400;
const DYLD_PATH: &str = "/usr/lib/dyld";
const LIBSYSTEM_PATH: &str = "/usr/lib/libSystem.B.dylib";
const CS_DEFAULT_IDENT: &str = "gift.out";

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum MachoError {
    Codegen(A64Error),
    Truncated {
        context: &'static str,
        needed: usize,
        actual: usize,
    },
    InvalidMagic(u32),
    InvalidCpuType(u32),
    InvalidFileType(u32),
    InvalidLoadCommand(String),
    AlignmentViolation(String),
    MissingRequiredCommand(&'static str),
    InvalidCodeSignature(String),
}

impl fmt::Display for MachoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codegen(err) => write!(f, "AArch64 codegen error: {err}"),
            Self::Truncated {
                context,
                needed,
                actual,
            } => {
                write!(
                    f,
                    "Mach-O buffer truncated while reading {context}: needed {needed} bytes, got {actual}"
                )
            }
            Self::InvalidMagic(m) => write!(
                f,
                "invalid Mach-O magic {m:#010x} (expected {MH_MAGIC_64:#010x})"
            ),
            Self::InvalidCpuType(cpu) => write!(
                f,
                "invalid Mach-O cputype {cpu:#010x} (expected {CPU_TYPE_ARM64:#010x})"
            ),
            Self::InvalidFileType(ft) => {
                write!(f, "invalid Mach-O filetype {ft} (expected {MH_EXECUTE})")
            }
            Self::InvalidLoadCommand(msg)
            | Self::AlignmentViolation(msg)
            | Self::InvalidCodeSignature(msg) => f.write_str(msg),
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
    pub code_signature_offset: u32,
    pub code_signature_size: u32,
}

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
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn push_u64(out: &mut Vec<u8>, vals: &[u64]) {
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn push_u32_be(out: &mut Vec<u8>, vals: &[u32]) {
    for &v in vals {
        out.extend_from_slice(&v.to_be_bytes());
    }
}

fn push_u64_be(out: &mut Vec<u8>, vals: &[u64]) {
    for &v in vals {
        out.extend_from_slice(&v.to_be_bytes());
    }
}

fn push_segment64(
    out: &mut Vec<u8>,
    cmdsize: u32,
    name: &str,
    bounds: [u64; 4],
    prot: u32,
    nsects: u32,
) {
    push_u32(out, &[LC_SEGMENT_64, cmdsize]);
    out.extend_from_slice(&fixed_name_16(name));
    push_u64(out, &bounds);
    push_u32(out, &[prot, prot, nsects, 0]);
}

fn read_bytes<const N: usize>(
    buf: &[u8],
    off: usize,
    context: &'static str,
) -> Result<[u8; N], MachoError> {
    let end = off.checked_add(N).ok_or(MachoError::Truncated {
        context,
        needed: usize::MAX,
        actual: buf.len(),
    })?;
    let slice = buf.get(off..end).ok_or(MachoError::Truncated {
        context,
        needed: end,
        actual: buf.len(),
    })?;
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

fn read_u32_be(buf: &[u8], off: usize, ctx: &'static str) -> Result<u32, MachoError> {
    Ok(u32::from_be_bytes(read_bytes(buf, off, ctx)?))
}

fn read_u64_be(buf: &[u8], off: usize, ctx: &'static str) -> Result<u64, MachoError> {
    Ok(u64::from_be_bytes(read_bytes(buf, off, ctx)?))
}

fn code_signature_blob_size(code_limit: u64, ident: &str) -> u64 {
    let n_code_slots = code_limit.div_ceil(CS_PAGE_SIZE as u64);
    let ident_len = (ident.len() + 1) as u64;
    let cd_len = (CS_CODEDIRECTORY_HEADER_SIZE as u64)
        + ident_len
        + n_code_slots * u64::from(CS_HASH_SIZE_SHA256);
    (CS_SUPERBLOB_HEADER_SIZE as u64) + cd_len
}

fn build_adhoc_code_signature(
    binary_prefix: &[u8],
    exec_seg_base: u64,
    exec_seg_limit: u64,
    ident: &str,
) -> Vec<u8> {
    let code_limit = binary_prefix.len() as u64;
    let n_code_slots = code_limit.div_ceil(CS_PAGE_SIZE as u64) as u32;
    let ident_bytes = ident.as_bytes();
    let ident_offset = CS_CODEDIRECTORY_HEADER_SIZE as u32;
    let hash_offset = ident_offset + (ident_bytes.len() as u32) + 1;
    let cd_length = hash_offset + n_code_slots * u32::from(CS_HASH_SIZE_SHA256);
    let superblob_length = (CS_SUPERBLOB_HEADER_SIZE as u32) + cd_length;

    let mut blob = Vec::with_capacity(superblob_length as usize);

    // CS_SuperBlob (12 bytes) + 1 CS_BlobIndex (8 bytes) = 20 bytes, big-endian.
    push_u32_be(
        &mut blob,
        &[
            CS_MAGIC_EMBEDDED_SIGNATURE,
            superblob_length,
            1,
            CS_SLOT_CODEDIRECTORY,
            CS_SUPERBLOB_HEADER_SIZE as u32,
        ],
    );

    // CS_CodeDirectory (version 0x20400, 88-byte header), big-endian.
    let (code_limit32, code_limit64) = match u32::try_from(code_limit) {
        Ok(v) => (v, 0),
        Err(_) => (0, code_limit),
    };
    push_u32_be(
        &mut blob,
        &[
            CS_MAGIC_CODEDIRECTORY,
            cd_length,
            CS_CODEDIRECTORY_VERSION,
            CS_ADHOC | CS_LINKER_SIGNED,
            hash_offset,
            ident_offset,
            0, // nSpecialSlots
            n_code_slots,
            code_limit32,
        ],
    );
    blob.extend_from_slice(&[
        CS_HASH_SIZE_SHA256,
        CS_HASH_TYPE_SHA256,
        0, // platform
        CS_PAGE_SIZE_SHIFT,
    ]);
    push_u32_be(
        &mut blob,
        &[
            0, // spare2
            0, // scatterOffset
            0, // teamOffset
            0, // spare3
        ],
    );
    push_u64_be(
        &mut blob,
        &[
            code_limit64,
            exec_seg_base,
            exec_seg_limit,
            CS_EXECSEG_MAIN_BINARY,
        ],
    );

    // NUL-terminated identifier string.
    blob.extend_from_slice(ident_bytes);
    blob.push(0);

    // Per-4096-byte page SHA-256 hashes covering [0..code_limit].
    for page in binary_prefix.chunks(CS_PAGE_SIZE) {
        blob.extend_from_slice(&sha256_digest(page));
    }

    blob
}

fn verify_code_signature(
    bytes: &[u8],
    dataoff: u32,
    datasize: u32,
    expected_exec_seg_limit: u64,
) -> Result<(), MachoError> {
    let sig_start = dataoff as usize;
    let sig_size = datasize as usize;
    let sig_end = sig_start.checked_add(sig_size).ok_or_else(|| {
        MachoError::InvalidCodeSignature(String::from("LC_CODE_SIGNATURE range overflow"))
    })?;
    let sig = bytes.get(sig_start..sig_end).ok_or(MachoError::Truncated {
        context: "LC_CODE_SIGNATURE blob",
        needed: sig_end,
        actual: bytes.len(),
    })?;

    if sig.len() < CS_SUPERBLOB_HEADER_SIZE {
        return Err(MachoError::InvalidCodeSignature(format!(
            "CS_SuperBlob too small: {} < {CS_SUPERBLOB_HEADER_SIZE}",
            sig.len()
        )));
    }
    let sb_magic = read_u32_be(sig, 0, "CS_SuperBlob.magic")?;
    if sb_magic != CS_MAGIC_EMBEDDED_SIGNATURE {
        return Err(MachoError::InvalidCodeSignature(format!(
            "invalid CS_SuperBlob magic {sb_magic:#010x}"
        )));
    }
    let sb_length = read_u32_be(sig, 4, "CS_SuperBlob.length")? as usize;
    let sb_count = read_u32_be(sig, 8, "CS_SuperBlob.count")? as usize;
    if sb_length > sig.len() || sb_count == 0 {
        return Err(MachoError::InvalidCodeSignature(format!(
            "invalid CS_SuperBlob length {sb_length} or count {sb_count}"
        )));
    }

    let mut cd_rel_offset = None;
    for idx in 0..sb_count {
        let entry_off = 12 + idx * 8;
        let slot_type = read_u32_be(sig, entry_off, "CS_BlobIndex.type")?;
        let slot_offset = read_u32_be(sig, entry_off + 4, "CS_BlobIndex.offset")? as usize;
        if slot_type == CS_SLOT_CODEDIRECTORY {
            cd_rel_offset = Some(slot_offset);
            break;
        }
    }
    let cd_off = cd_rel_offset.ok_or_else(|| {
        MachoError::InvalidCodeSignature(String::from(
            "missing CSSLOT_CODEDIRECTORY in CS_SuperBlob",
        ))
    })?;
    if cd_off + CS_CODEDIRECTORY_HEADER_SIZE > sb_length {
        return Err(MachoError::InvalidCodeSignature(String::from(
            "CS_CodeDirectory header exceeds CS_SuperBlob length",
        )));
    }

    let cd = &sig[cd_off..sb_length];
    let cd_magic = read_u32_be(cd, 0, "CS_CodeDirectory.magic")?;
    if cd_magic != CS_MAGIC_CODEDIRECTORY {
        return Err(MachoError::InvalidCodeSignature(format!(
            "invalid CS_CodeDirectory magic {cd_magic:#010x}"
        )));
    }
    let cd_length = read_u32_be(cd, 4, "CS_CodeDirectory.length")? as usize;
    if cd_length < CS_CODEDIRECTORY_HEADER_SIZE || cd_length > cd.len() {
        return Err(MachoError::InvalidCodeSignature(format!(
            "invalid CS_CodeDirectory length {cd_length}"
        )));
    }
    let version = read_u32_be(cd, 8, "CS_CodeDirectory.version")?;
    let flags = read_u32_be(cd, 12, "CS_CodeDirectory.flags")?;
    let hash_offset = read_u32_be(cd, 16, "CS_CodeDirectory.hashOffset")? as usize;
    let ident_offset = read_u32_be(cd, 20, "CS_CodeDirectory.identOffset")? as usize;
    let n_code_slots = read_u32_be(cd, 28, "CS_CodeDirectory.nCodeSlots")? as usize;
    let code_limit32 = read_u32_be(cd, 32, "CS_CodeDirectory.codeLimit")?;
    let hash_size = cd[36];
    let hash_type = cd[37];
    let page_size_shift = cd[39];
    let code_limit64 = read_u64_be(cd, 56, "CS_CodeDirectory.codeLimit64")?;
    let exec_seg_base = read_u64_be(cd, 64, "CS_CodeDirectory.execSegBase")?;
    let exec_seg_limit = read_u64_be(cd, 72, "CS_CodeDirectory.execSegLimit")?;
    let exec_seg_flags = read_u64_be(cd, 80, "CS_CodeDirectory.execSegFlags")?;

    let code_limit = if code_limit64 != 0 {
        code_limit64
    } else {
        u64::from(code_limit32)
    };

    if version < CS_CODEDIRECTORY_VERSION {
        return Err(MachoError::InvalidCodeSignature(format!(
            "unsupported CS_CodeDirectory version {version:#x}"
        )));
    }
    if (flags & CS_ADHOC) == 0 {
        return Err(MachoError::InvalidCodeSignature(format!(
            "CS_CodeDirectory flags {flags:#x} missing CS_ADHOC"
        )));
    }
    if hash_size != CS_HASH_SIZE_SHA256 || hash_type != CS_HASH_TYPE_SHA256 {
        return Err(MachoError::InvalidCodeSignature(format!(
            "unsupported hash spec: type={hash_type}, size={hash_size}"
        )));
    }
    if page_size_shift != CS_PAGE_SIZE_SHIFT {
        return Err(MachoError::InvalidCodeSignature(format!(
            "unsupported pageSize shift {page_size_shift} (expected {CS_PAGE_SIZE_SHIFT})"
        )));
    }
    if code_limit != u64::from(dataoff) {
        return Err(MachoError::InvalidCodeSignature(format!(
            "codeLimit {code_limit:#x} != LC_CODE_SIGNATURE dataoff {dataoff:#x}"
        )));
    }
    if exec_seg_base != 0
        || exec_seg_limit != expected_exec_seg_limit
        || (exec_seg_flags & CS_EXECSEG_MAIN_BINARY) == 0
    {
        return Err(MachoError::InvalidCodeSignature(format!(
            "invalid execSeg fields: base={exec_seg_base:#x}, limit={exec_seg_limit:#x}, flags={exec_seg_flags:#x}"
        )));
    }
    if ident_offset < CS_CODEDIRECTORY_HEADER_SIZE || ident_offset >= cd_length {
        return Err(MachoError::InvalidCodeSignature(format!(
            "identOffset {ident_offset} out of bounds"
        )));
    }

    let page_size = 1usize << page_size_shift;
    let expected_slots = (code_limit as usize).div_ceil(page_size);
    if n_code_slots != expected_slots {
        return Err(MachoError::InvalidCodeSignature(format!(
            "nCodeSlots {n_code_slots} != expected {expected_slots}"
        )));
    }

    let hashes_end = hash_offset
        .checked_add(n_code_slots * usize::from(hash_size))
        .ok_or_else(|| MachoError::InvalidCodeSignature(String::from("hash table overflow")))?;
    if hashes_end > cd_length {
        return Err(MachoError::InvalidCodeSignature(format!(
            "hash table end {hashes_end} exceeds CS_CodeDirectory length {cd_length}"
        )));
    }

    for (slot, page) in bytes[..code_limit as usize].chunks(page_size).enumerate() {
        let computed = sha256_digest(page);
        let slot_off = hash_offset + slot * usize::from(hash_size);
        let stored = &cd[slot_off..slot_off + usize::from(hash_size)];
        if computed.as_slice() != stored {
            return Err(MachoError::InvalidCodeSignature(format!(
                "SHA-256 page hash mismatch at page {slot}"
            )));
        }
    }

    Ok(())
}

/// Emits a complete, ad-hoc SHA-256 signed macOS ARM64 Mach-O 64-bit executable
/// from a compiled [`CompiledA64`] image.
#[must_use]
pub fn emit_macho64_from_image(image: &CompiledA64) -> Vec<u8> {
    let mut code = image.code.clone();
    let has_bss = !image.bss_fixups.is_empty();
    let dylinker_cmd_size = align_up_usize(12 + DYLD_PATH.len() + 1, 8);
    let dylib_cmd_size = align_up_usize(24 + LIBSYSTEM_PATH.len() + 1, 8);
    let text_cmd_size = MACHO_SEGMENT64_SIZE + MACHO_SECTION64_SIZE;
    let extra_segs = if has_bss { 1 } else { 0 };
    let ncmds: u32 = 7 + extra_segs as u32;
    let sizeofcmds = (MACHO_SEGMENT64_SIZE * (2 + extra_segs)
        + text_cmd_size
        + dylinker_cmd_size
        + dylib_cmd_size
        + MACHO_MAIN_CMD_SIZE
        + MACHO_LINKEDIT_DATA_CMD_SIZE) as u32;

    let code_len = code.len() as u64;
    let text_seg_size = align_up_u64(MACHO_TEXT_FILE_OFFSET + code_len, MACHO_PAGE_SIZE);
    let bss_vmaddr = MACHO_TEXT_VMADDR + text_seg_size;
    if has_bss {
        for &inst_offset in &image.bss_fixups {
            let pc_vaddr = MACHO_TEXT_VMADDR + MACHO_TEXT_FILE_OFFSET + (inst_offset as u64);
            patch_adrp_bss(&mut code, inst_offset, pc_vaddr, bss_vmaddr);
        }
    }
    let linkedit_vmaddr = if has_bss {
        bss_vmaddr + MACHO_BSS_ARENA_SIZE
    } else {
        bss_vmaddr
    };
    let linkedit_fileoff = text_seg_size;
    let signature_offset = align_up_u64(linkedit_fileoff, 16);
    let sig_size = code_signature_blob_size(signature_offset, CS_DEFAULT_IDENT);
    let linkedit_filesize = align_up_u64(
        (signature_offset - linkedit_fileoff) + sig_size,
        MACHO_PAGE_SIZE,
    );
    let linkedit_vmsize = align_up_u64(linkedit_filesize, MACHO_PAGE_SIZE);
    let total_file_size = (linkedit_fileoff + linkedit_filesize) as usize;
    let entryoff = MACHO_TEXT_FILE_OFFSET + (image.entry_offset as u64);
    let mut out = Vec::with_capacity(total_file_size);

    push_u32(
        &mut out,
        &[
            MH_MAGIC_64,
            CPU_TYPE_ARM64,
            CPU_SUBTYPE_ARM64_ALL,
            MH_EXECUTE,
            ncmds,
            sizeofcmds,
            MH_FLAGS_DEFAULT,
            0,
        ],
    );
    push_segment64(
        &mut out,
        MACHO_SEGMENT64_SIZE as u32,
        "__PAGEZERO",
        [0, MACHO_TEXT_VMADDR, 0, 0],
        VM_PROT_NONE,
        0,
    );
    push_segment64(
        &mut out,
        text_cmd_size as u32,
        "__TEXT",
        [MACHO_TEXT_VMADDR, text_seg_size, 0, text_seg_size],
        VM_PROT_READ | VM_PROT_EXECUTE,
        1,
    );
    out.extend_from_slice(&fixed_name_16("__text"));
    out.extend_from_slice(&fixed_name_16("__TEXT"));
    push_u64(
        &mut out,
        &[MACHO_TEXT_VMADDR + MACHO_TEXT_FILE_OFFSET, code_len],
    );
    push_u32(
        &mut out,
        &[
            MACHO_TEXT_FILE_OFFSET as u32,
            2,
            0,
            0,
            SECT_TEXT_FLAGS,
            0,
            0,
            0,
        ],
    );
    if has_bss {
        push_segment64(
            &mut out,
            MACHO_SEGMENT64_SIZE as u32,
            "__DATA",
            [bss_vmaddr, MACHO_BSS_ARENA_SIZE, 0, 0],
            VM_PROT_READ | VM_PROT_WRITE,
            0,
        );
    }
    push_segment64(
        &mut out,
        MACHO_SEGMENT64_SIZE as u32,
        "__LINKEDIT",
        [
            linkedit_vmaddr,
            linkedit_vmsize,
            linkedit_fileoff,
            linkedit_filesize,
        ],
        VM_PROT_READ,
        0,
    );

    let dylinker_start = out.len();
    push_u32(&mut out, &[LC_LOAD_DYLINKER, dylinker_cmd_size as u32, 12]);
    out.extend_from_slice(DYLD_PATH.as_bytes());
    out.push(0);
    out.resize(dylinker_start + dylinker_cmd_size, 0);

    let dylib_start = out.len();
    push_u32(
        &mut out,
        &[
            LC_LOAD_DYLIB,
            dylib_cmd_size as u32,
            24,
            2,
            0x0527_0000,
            0x0001_0000,
        ],
    );
    out.extend_from_slice(LIBSYSTEM_PATH.as_bytes());
    out.push(0);
    out.resize(dylib_start + dylib_cmd_size, 0);

    push_u32(&mut out, &[LC_MAIN, MACHO_MAIN_CMD_SIZE as u32]);
    push_u64(&mut out, &[entryoff, 0]);

    push_u32(
        &mut out,
        &[
            LC_CODE_SIGNATURE,
            MACHO_LINKEDIT_DATA_CMD_SIZE as u32,
            signature_offset as u32,
            sig_size as u32,
        ],
    );

    out.resize(MACHO_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&code);
    out.resize(signature_offset as usize, 0);

    let sig_blob = build_adhoc_code_signature(
        &out[..signature_offset as usize],
        0,
        text_seg_size,
        CS_DEFAULT_IDENT,
    );
    debug_assert_eq!(sig_blob.len(), sig_size as usize);
    out.extend_from_slice(&sig_blob);
    out.resize(total_file_size, 0);
    out
}

/// Compiles `module` for macOS ARM64 and emits a complete Mach-O 64-bit executable.
pub fn emit_macho64_aarch64(module: &UpqModule) -> Result<Vec<u8>, MachoError> {
    Ok(emit_macho64_from_image(&compile_module_aarch64(
        module,
        A64TargetOs::MacOs,
    )?))
}

/// Structurally and cryptographically validates a macOS ARM64 Mach-O 64-bit executable
/// (including its `LC_CODE_SIGNATURE` ad-hoc SHA-256 page hashes) and returns its parsed metadata.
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
    let (ncmds, sizeofcmds, flags) = (
        read_u32_le(bytes, 16, "ncmds")?,
        read_u32_le(bytes, 20, "sizeofcmds")?,
        read_u32_le(bytes, 24, "flags")?,
    );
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

    let (mut cursor, mut entryoff, mut text_vmaddr, mut text_fileoff, mut text_size) =
        (MACHO_HEADER64_SIZE, None, None, None, None);
    let (mut text_seg_filesize, mut linkedit_bounds, mut code_sig) = (None, None, None);
    let (mut dylinker, mut dylibs, mut segments) = (None, Vec::new(), Vec::new());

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
                if !vmsize.is_multiple_of(MACHO_PAGE_SIZE)
                    || !fileoff.is_multiple_of(MACHO_PAGE_SIZE)
                {
                    return Err(MachoError::AlignmentViolation(format!(
                        "segment `{segname}` not aligned to {MACHO_PAGE_SIZE:#x}"
                    )));
                }
                let seg_end = fileoff.checked_add(filesize).ok_or_else(|| {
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
                let expected = MACHO_SEGMENT64_SIZE + nsects * MACHO_SECTION64_SIZE;
                if cmdsize != expected {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_SEGMENT_64 `{segname}` cmdsize {cmdsize} != expected {expected}"
                    )));
                }
                if segname == "__TEXT" {
                    text_vmaddr = Some(vmaddr);
                    text_seg_filesize = Some(filesize);
                } else if segname == "__LINKEDIT" {
                    linkedit_bounds = Some((fileoff, filesize));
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
            LC_LOAD_DYLINKER | LC_LOAD_DYLIB => {
                let (min_off, label) = if cmd == LC_LOAD_DYLINKER {
                    (12, "LC_LOAD_DYLINKER")
                } else {
                    (24, "LC_LOAD_DYLIB")
                };
                let name_off = read_u32_le(bytes, cursor + 8, "load_cmd.name.offset")? as usize;
                if name_off < min_off || name_off >= cmdsize {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "{label} name offset {name_off} out of bounds"
                    )));
                }
                let path = parse_fixed_cstr(&bytes[cursor + name_off..cursor + cmdsize]);
                if cmd == LC_LOAD_DYLINKER {
                    dylinker = Some(path);
                } else {
                    dylibs.push(path);
                }
            }
            LC_CODE_SIGNATURE => {
                if cmdsize != MACHO_LINKEDIT_DATA_CMD_SIZE {
                    return Err(MachoError::InvalidLoadCommand(format!(
                        "LC_CODE_SIGNATURE cmdsize {cmdsize} != {MACHO_LINKEDIT_DATA_CMD_SIZE}"
                    )));
                }
                let dataoff = read_u32_le(bytes, cursor + 8, "LC_CODE_SIGNATURE.dataoff")?;
                let datasize = read_u32_le(bytes, cursor + 12, "LC_CODE_SIGNATURE.datasize")?;
                if !u64::from(dataoff).is_multiple_of(16) {
                    return Err(MachoError::AlignmentViolation(format!(
                        "LC_CODE_SIGNATURE dataoff {dataoff:#x} not 16-byte aligned"
                    )));
                }
                code_sig = Some((dataoff, datasize));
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
    for req in ["__PAGEZERO", "__LINKEDIT"] {
        if !segments.iter().any(|s| s == req) {
            return Err(MachoError::MissingRequiredCommand(req));
        }
    }
    let text_vmaddr = text_vmaddr.ok_or(MachoError::MissingRequiredCommand("__TEXT"))?;
    let text_seg_filesize =
        text_seg_filesize.ok_or(MachoError::MissingRequiredCommand("__TEXT"))?;
    let (linkedit_off, linkedit_size) =
        linkedit_bounds.ok_or(MachoError::MissingRequiredCommand("__LINKEDIT"))?;
    let text_fileoff = text_fileoff.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let text_size = text_size.ok_or(MachoError::MissingRequiredCommand("__text"))?;
    let entryoff = entryoff.ok_or(MachoError::MissingRequiredCommand("LC_MAIN"))?;
    let dylinker = dylinker.ok_or(MachoError::MissingRequiredCommand("LC_LOAD_DYLINKER"))?;
    if dylibs.is_empty() {
        return Err(MachoError::MissingRequiredCommand("LC_LOAD_DYLIB"));
    }
    let (code_signature_offset, code_signature_size) =
        code_sig.ok_or(MachoError::MissingRequiredCommand("LC_CODE_SIGNATURE"))?;

    let sig_start = u64::from(code_signature_offset);
    let sig_end = sig_start
        .checked_add(u64::from(code_signature_size))
        .ok_or_else(|| {
            MachoError::InvalidCodeSignature(String::from("LC_CODE_SIGNATURE bounds overflow"))
        })?;
    if sig_start < linkedit_off || sig_end > linkedit_off + linkedit_size {
        return Err(MachoError::InvalidCodeSignature(format!(
            "LC_CODE_SIGNATURE {sig_start:#x}..{sig_end:#x} lies outside __LINKEDIT {linkedit_off:#x}..{:#x}",
            linkedit_off + linkedit_size
        )));
    }
    verify_code_signature(
        bytes,
        code_signature_offset,
        code_signature_size,
        text_seg_filesize,
    )?;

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
        code_signature_offset,
        code_signature_size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
    };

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
        let macho =
            emit_macho64_aarch64(&sample_module()).expect("Mach-O 64 emission must succeed");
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

    #[test]
    fn verify_macho64_adhoc_code_signature() {
        // Verify FIPS 180-4 SHA-256 test vectors first.
        assert_eq!(
            sha256_digest(b""),
            [
                0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
                0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
                0x78, 0x52, 0xb8, 0x55,
            ]
        );
        assert_eq!(
            sha256_digest(b"abc"),
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad,
            ]
        );

        let macho =
            emit_macho64_aarch64(&sample_module()).expect("Mach-O 64 emission must succeed");

        // Parse Mach-O header and walk load commands directly to locate LC_CODE_SIGNATURE.
        let ncmds = u32::from_le_bytes(macho[16..20].try_into().unwrap());
        let sizeofcmds = u32::from_le_bytes(macho[20..24].try_into().unwrap()) as usize;
        let mut cursor = MACHO_HEADER64_SIZE;
        let cmds_end = MACHO_HEADER64_SIZE + sizeofcmds;
        let mut sig_cmd = None;
        let mut text_seg_filesize = None;
        let mut linkedit_seg = None;

        for _ in 0..ncmds {
            let cmd = u32::from_le_bytes(macho[cursor..cursor + 4].try_into().unwrap());
            let cmdsize =
                u32::from_le_bytes(macho[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
            if cmd == LC_SEGMENT_64 {
                let segname = parse_fixed_cstr(&macho[cursor + 8..cursor + 24]);
                let fileoff =
                    u64::from_le_bytes(macho[cursor + 40..cursor + 48].try_into().unwrap());
                let filesize =
                    u64::from_le_bytes(macho[cursor + 48..cursor + 56].try_into().unwrap());
                if segname == "__TEXT" {
                    text_seg_filesize = Some(filesize);
                } else if segname == "__LINKEDIT" {
                    linkedit_seg = Some((fileoff, filesize));
                }
            } else if cmd == LC_CODE_SIGNATURE {
                assert_eq!(cmdsize, MACHO_LINKEDIT_DATA_CMD_SIZE);
                let dataoff =
                    u32::from_le_bytes(macho[cursor + 8..cursor + 12].try_into().unwrap());
                let datasize =
                    u32::from_le_bytes(macho[cursor + 12..cursor + 16].try_into().unwrap());
                sig_cmd = Some((dataoff, datasize));
            }
            cursor += cmdsize;
        }
        assert_eq!(cursor, cmds_end);

        let (dataoff, datasize) = sig_cmd.expect("LC_CODE_SIGNATURE must be present");
        let text_seg_filesize = text_seg_filesize.expect("__TEXT segment must be present");
        let (linkedit_off, linkedit_size) =
            linkedit_seg.expect("__LINKEDIT segment must be present");
        assert_eq!(dataoff % 16, 0, "signature offset must be 16-byte aligned");
        assert!(u64::from(dataoff) >= linkedit_off);
        assert!(u64::from(dataoff) + u64::from(datasize) <= linkedit_off + linkedit_size);

        // Decode big-endian CS_SuperBlob.
        let sb = &macho[dataoff as usize..(dataoff + datasize) as usize];
        assert_eq!(
            u32::from_be_bytes(sb[0..4].try_into().unwrap()),
            0xFADE_0CC0
        );
        assert_eq!(u32::from_be_bytes(sb[4..8].try_into().unwrap()), datasize);
        assert_eq!(u32::from_be_bytes(sb[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_be_bytes(sb[12..16].try_into().unwrap()), 0); // CSSLOT_CODEDIRECTORY
        assert_eq!(u32::from_be_bytes(sb[16..20].try_into().unwrap()), 20);

        // Decode big-endian CS_CodeDirectory (version 0x20400).
        let cd = &sb[20..];
        assert_eq!(
            u32::from_be_bytes(cd[0..4].try_into().unwrap()),
            0xFADE_0C02
        );
        let cd_len = u32::from_be_bytes(cd[4..8].try_into().unwrap()) as usize;
        assert_eq!(cd_len, cd.len());
        assert_eq!(
            u32::from_be_bytes(cd[8..12].try_into().unwrap()),
            0x0002_0400
        );
        assert_eq!(
            u32::from_be_bytes(cd[12..16].try_into().unwrap()),
            0x0002_0002
        );
        let hash_offset = u32::from_be_bytes(cd[16..20].try_into().unwrap()) as usize;
        let ident_offset = u32::from_be_bytes(cd[20..24].try_into().unwrap()) as usize;
        let n_special_slots = u32::from_be_bytes(cd[24..28].try_into().unwrap());
        let n_code_slots = u32::from_be_bytes(cd[28..32].try_into().unwrap()) as usize;
        let code_limit = u32::from_be_bytes(cd[32..36].try_into().unwrap());
        assert_eq!(ident_offset, 88);
        assert_eq!(n_special_slots, 0);
        assert_eq!(code_limit, dataoff);
        assert_eq!(cd[36], 32); // hashSize = SHA-256
        assert_eq!(cd[37], 2); // hashType = SHA-256
        assert_eq!(cd[39], 12); // pageSize = log2(4096)
        assert_eq!(u64::from_be_bytes(cd[64..72].try_into().unwrap()), 0); // execSegBase
        assert_eq!(
            u64::from_be_bytes(cd[72..80].try_into().unwrap()),
            text_seg_filesize
        ); // execSegLimit
        assert_eq!(u64::from_be_bytes(cd[80..88].try_into().unwrap()), 0x1); // CS_EXECSEG_MAIN_BINARY
        assert_eq!(
            parse_fixed_cstr(&cd[ident_offset..hash_offset]),
            CS_DEFAULT_IDENT
        );

        // Recompute every 4KB page's SHA-256 from scratch over [0..codeLimit] and assert 100% match.
        let expected_pages = (code_limit as usize).div_ceil(4096);
        assert_eq!(n_code_slots, expected_pages);
        assert!(
            n_code_slots >= 8,
            "expected at least 8 4KB pages for a 32KB+ __TEXT"
        );
        for page_idx in 0..n_code_slots {
            let start = page_idx * 4096;
            let end = (start + 4096).min(code_limit as usize);
            let recomputed = sha256_digest(&macho[start..end]);
            let stored = &cd[hash_offset + page_idx * 32..hash_offset + (page_idx + 1) * 32];
            assert_eq!(
                recomputed.as_slice(),
                stored,
                "SHA-256 mismatch on 4KB page {page_idx}"
            );
        }

        // Flip 1 bit in __TEXT and verify that both the affected page hash and validate_macho64 reject it.
        let mut tampered = macho.clone();
        let tamper_offset = MACHO_TEXT_FILE_OFFSET as usize;
        tampered[tamper_offset] ^= 0x01;
        let affected_page = tamper_offset / 4096;
        let p_start = affected_page * 4096;
        let p_end = (p_start + 4096).min(code_limit as usize);
        let tampered_hash = sha256_digest(&tampered[p_start..p_end]);
        let stored_hash =
            &cd[hash_offset + affected_page * 32..hash_offset + (affected_page + 1) * 32];
        assert_ne!(
            tampered_hash.as_slice(),
            stored_hash,
            "flipping 1 bit in __TEXT must invalidate the 4KB page SHA-256 hash"
        );
        assert!(matches!(
            validate_macho64(&tampered),
            Err(MachoError::InvalidCodeSignature(_))
        ));
    }
}
