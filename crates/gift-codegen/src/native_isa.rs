// SPDX-License-Identifier: MPL-2.0
//! Direct native machine-code instruction encoders for RV64IMAC, AArch64 (BTI), and x86-64 (CET).

/// RV64IMAC 32-bit little-endian instruction encoder compatible with `gift-mk-mach-rv64`.
#[derive(Debug, Default, Clone)]
pub struct Rv64Encoder {
    buf: Vec<u8>,
}

impl Rv64Encoder {
    /// Creates an empty RV64IMAC instruction encoder buffer.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    #[inline]
    fn push_u32(&mut self, inst: u32) {
        self.buf.extend_from_slice(&inst.to_le_bytes());
    }

    /// Encodes `addi rd, rs1, imm12` (12-bit signed immediate addition).
    pub fn addi(&mut self, rd: u8, rs1: u8, imm12: i16) {
        let imm = ((imm12 as i32) & 0xFFF) as u32;
        let inst = (imm << 20) | (((rs1 & 0x1F) as u32) << 15) | (((rd & 0x1F) as u32) << 7) | 0x13;
        self.push_u32(inst);
    }

    /// R-type ALU helper (`opcode = 0x33`).
    fn r_type(&mut self, funct7: u8, funct3: u8, rd: u8, rs1: u8, rs2: u8) {
        let inst = ((funct7 as u32) << 25)
            | (((rs2 & 0x1F) as u32) << 20)
            | (((rs1 & 0x1F) as u32) << 15)
            | (((funct3 & 0x7) as u32) << 12)
            | (((rd & 0x1F) as u32) << 7)
            | 0x33;
        self.push_u32(inst);
    }

    /// Encodes `add rd, rs1, rs2` (64-bit register addition).
    pub fn add(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x00, 0x0, rd, rs1, rs2);
    }

    /// Encodes `sub rd, rs1, rs2` (64-bit register subtraction).
    pub fn sub(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x20, 0x0, rd, rs1, rs2);
    }

    /// Encodes `xor rd, rs1, rs2` (64-bit bitwise exclusive OR).
    pub fn xor(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x00, 0x4, rd, rs1, rs2);
    }

    /// Encodes `and rd, rs1, rs2` (64-bit bitwise AND).
    pub fn and(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x00, 0x7, rd, rs1, rs2);
    }

    /// Encodes `or rd, rs1, rs2` (64-bit bitwise OR).
    pub fn or(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x00, 0x6, rd, rs1, rs2);
    }

    /// Encodes `sltu rd, rs1, rs2` (unsigned set-less-than comparison).
    pub fn sltu(&mut self, rd: u8, rs1: u8, rs2: u8) {
        self.r_type(0x00, 0x3, rd, rs1, rs2);
    }

    /// Encodes `ret` (`jalr x0, x1, 0` = `0x0000_8067`).
    pub fn ret(&mut self) {
        self.push_u32(0x0000_8067);
    }

    /// Consumes the encoder and returns the emitted little-endian instruction bytes.
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// AArch64 32-bit little-endian instruction encoder with mandatory BTI landing pad.
#[derive(Debug, Default, Clone)]
pub struct A64Encoder {
    buf: Vec<u8>,
}

impl A64Encoder {
    /// AArch64 `bti c` call-target landing pad encoding.
    pub const BTI_C: u32 = 0xD503_245F;
    /// AArch64 `ret` (return via `x30`) instruction encoding.
    pub const RET_X30: u32 = 0xD65F_03C0;

    /// Creates an empty AArch64 instruction encoder buffer.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    #[inline]
    fn push_u32(&mut self, inst: u32) {
        self.buf.extend_from_slice(&inst.to_le_bytes());
    }

    /// Emits a `bti c` landing pad at function entry.
    pub fn bti_c(&mut self) {
        self.push_u32(Self::BTI_C);
    }

    /// Encodes `add Xd, Xn, Xm` (64-bit shifted-register addition, shift 0).
    pub fn add_x(&mut self, rd: u8, rn: u8, rm: u8) {
        let inst = 0x8B00_0000
            | (((rm & 0x1F) as u32) << 16)
            | (((rn & 0x1F) as u32) << 5)
            | ((rd & 0x1F) as u32);
        self.push_u32(inst);
    }

    /// Encodes `sub Xd, Xn, Xm` (64-bit shifted-register subtraction).
    pub fn sub_x(&mut self, rd: u8, rn: u8, rm: u8) {
        let inst = 0xCB00_0000
            | (((rm & 0x1F) as u32) << 16)
            | (((rn & 0x1F) as u32) << 5)
            | ((rd & 0x1F) as u32);
        self.push_u32(inst);
    }

    /// Encodes `eor Xd, Xn, Xm` (64-bit bitwise exclusive OR).
    pub fn eor_x(&mut self, rd: u8, rn: u8, rm: u8) {
        let inst = 0xCA00_0000
            | (((rm & 0x1F) as u32) << 16)
            | (((rn & 0x1F) as u32) << 5)
            | ((rd & 0x1F) as u32);
        self.push_u32(inst);
    }

    /// Encodes branchless constant-time `csel Xd, Xn, Xm, cond`.
    pub fn csel_x(&mut self, rd: u8, rn: u8, rm: u8, cond: u8) {
        let inst = 0x9A80_0000
            | (((rm & 0x1F) as u32) << 16)
            | (((cond & 0x0F) as u32) << 12)
            | (((rn & 0x1F) as u32) << 5)
            | ((rd & 0x1F) as u32);
        self.push_u32(inst);
    }

    /// Encodes `ret` (return via link register `x30`).
    pub fn ret(&mut self) {
        self.push_u32(Self::RET_X30);
    }

    /// Consumes the encoder and returns the emitted little-endian instruction bytes.
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// x86-64 instruction encoder with mandatory CET `endbr64` prologue.
#[derive(Debug, Default, Clone)]
pub struct X86Encoder {
    buf: Vec<u8>,
}

impl X86Encoder {
    /// x86-64 Intel CET `endbr64` indirect-branch landing pad bytes.
    pub const ENDBR64: [u8; 4] = [0xF3, 0x0F, 0x1E, 0xFA];

    /// Creates an empty x86-64 instruction encoder buffer.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Emits an Intel CET `endbr64` landing pad prologue.
    pub fn endbr64(&mut self) {
        self.buf.extend_from_slice(&Self::ENDBR64);
    }

    /// Emits `mov rax, rdi` (`48 89 F8`).
    pub fn mov_rax_rdi(&mut self) {
        self.buf.extend_from_slice(&[0x48, 0x89, 0xF8]);
    }

    /// Emits `add rax, rsi` (`48 01 F0`).
    pub fn add_rax_rsi(&mut self) {
        self.buf.extend_from_slice(&[0x48, 0x01, 0xF0]);
    }

    /// Emits `xor rax, rsi` (`48 31 F0`).
    pub fn xor_rax_rsi(&mut self) {
        self.buf.extend_from_slice(&[0x48, 0x31, 0xF0]);
    }

    /// Emits branchless constant-time `cmovne rax, rsi` (`48 0F 45 C6`).
    pub fn cmovne_rax_rsi(&mut self) {
        self.buf.extend_from_slice(&[0x48, 0x0F, 0x45, 0xC6]);
    }

    /// Emits `ret` (`C3`).
    pub fn ret(&mut self) {
        self.buf.push(0xC3);
    }

    /// Consumes the encoder and returns the emitted x86-64 machine-code bytes.
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// Emits a minimal, directly runnable Linux x86-64 ELF64 executable (0-`rustc`).
///
/// Contains CET `endbr64` + `mov edi, exit_code` + `mov eax, 60 (SYS_exit)` + `syscall`.
pub fn emit_linux_x86_64_elf64(exit_code: u8) -> Vec<u8> {
    const VADDR: u64 = 0x0040_0000;
    const EHDR_SIZE: u16 = 64;
    const PHDR_SIZE: u16 = 56;
    const CODE_OFFSET: u64 = (EHDR_SIZE + PHDR_SIZE) as u64;
    let code: [u8; 16] = [
        0xF3, 0x0F, 0x1E, 0xFA, // endbr64
        0xBF, exit_code, 0x00, 0x00, 0x00, // mov edi, exit_code
        0xB8, 0x3C, 0x00, 0x00, 0x00, // mov eax, 60 (SYS_exit)
        0x0F, 0x05, // syscall
    ];
    let file_size = CODE_OFFSET + code.len() as u64;
    let mut elf = Vec::with_capacity(file_size as usize);

    // ELF64 Header (64 bytes)
    elf.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    elf.extend_from_slice(&[0u8; 8]);
    elf.extend_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    elf.extend_from_slice(&62u16.to_le_bytes()); // EM_X86_64
    elf.extend_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
    elf.extend_from_slice(&(VADDR + CODE_OFFSET).to_le_bytes()); // e_entry
    elf.extend_from_slice(&(EHDR_SIZE as u64).to_le_bytes()); // e_phoff
    elf.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
    elf.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    elf.extend_from_slice(&EHDR_SIZE.to_le_bytes());
    elf.extend_from_slice(&PHDR_SIZE.to_le_bytes());
    elf.extend_from_slice(&1u16.to_le_bytes()); // e_phnum
    elf.extend_from_slice(&0u16.to_le_bytes()); // e_shentsize
    elf.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
    elf.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx

    // Program Header PT_LOAD (56 bytes)
    elf.extend_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    elf.extend_from_slice(&5u32.to_le_bytes()); // PF_R | PF_X
    elf.extend_from_slice(&0u64.to_le_bytes()); // p_offset
    elf.extend_from_slice(&VADDR.to_le_bytes()); // p_vaddr
    elf.extend_from_slice(&VADDR.to_le_bytes()); // p_paddr
    elf.extend_from_slice(&file_size.to_le_bytes()); // p_filesz
    elf.extend_from_slice(&file_size.to_le_bytes()); // p_memsz
    elf.extend_from_slice(&0x1000u64.to_le_bytes()); // p_align

    elf.extend_from_slice(&code);
    elf
}
