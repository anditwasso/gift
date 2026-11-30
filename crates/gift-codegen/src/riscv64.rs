//! Real 0-`rustc` RISC-V 64-bit (`RV64IM`) machine-code encoder, `UpqModule`
//! compiler, Linux RV64 ELF64 executable emitter, and structural ELF64 validator.
//!
//! Emits fixed-width 32-bit little-endian `RV64IM` instructions targeting Linux
//! RISC-V 64-bit (`ECALL`, `a7 = 64` for `SYS_write`, `a7 = 93` for `SYS_exit`),
//! including `_start`, `__gift_trap`, `__gift_print_i64`, and full GPQ-SSA
//! function lowering from [`gift_ir::module::UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena};

use crate::regalloc::ALLOCATABLE_REGS;
use crate::ssa_graph_color::allocate_registers_irc;

/// ELF64 file header size (`64` bytes).
pub const ELF64_RV64_EHDR_SIZE: u16 = 64;
/// ELF64 program header entry size (`56` bytes).
pub const ELF64_RV64_PHDR_SIZE: u16 = 56;
/// Virtual load address of the executable `.text` segment (`0x0040_1000`).
pub const ELF64_RV64_TEXT_VADDR: u64 = 0x0040_1000;
/// File offset of the executable `.text` segment (page-aligned at `0x1000`).
pub const ELF64_RV64_TEXT_FILE_OFFSET: u64 = 0x1000;
/// Standard Linux RISC-V page alignment (`4096` bytes).
pub const ELF64_RV64_PAGE_ALIGN: u64 = 0x1000;
/// ELF `e_machine` constant for RISC-V (`EM_RISCV = 243`).
pub const EM_RISCV: u16 = 243;
/// ELF `e_flags` constant for RISC-V double-precision float ABI (`EF_RISCV_FLOAT_ABI_DOUBLE`).
pub const EF_RISCV_FLOAT_ABI_DOUBLE: u32 = 0x0000_0004;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EV_CURRENT: u32 = 1;

/// Linux RISC-V 64-bit `SYS_write` syscall number (`a7 = 64`).
pub const LINUX_RV64_SYS_WRITE: i16 = 64;
/// Linux RISC-V 64-bit `SYS_exit` syscall number (`a7 = 93`).
pub const LINUX_RV64_SYS_EXIT: i16 = 93;

// RV64I / RV64M base 7-bit opcodes.
const OPCODE_LOAD: u8 = 0b000_0011; // 0x03
const OPCODE_OP_IMM: u8 = 0b001_0011; // 0x13
const OPCODE_AUIPC: u8 = 0b001_0111; // 0x17
const OPCODE_STORE: u8 = 0b010_0011; // 0x23
const OPCODE_OP: u8 = 0b011_0011; // 0x33
const OPCODE_LUI: u8 = 0b011_0111; // 0x37
const OPCODE_BRANCH: u8 = 0b110_0011; // 0x63
const OPCODE_JALR: u8 = 0b110_0111; // 0x67
const OPCODE_JAL: u8 = 0b110_1111; // 0x6F
const OPCODE_SYSTEM: u8 = 0b111_0011; // 0x73

/// Errors returned during RISC-V 64-bit encoding, lowering, ELF64 emission, or validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum Rv64Error {
    /// No entry function (`entry_fn_id` or `main`) could be resolved.
    MissingEntryFunction,
    /// Referenced function ID was absent from `UpqModule::functions`.
    MissingFunction(u64),
    /// A [`UpqFunctionArena`] failed structural validation.
    InvalidArena(u64),
    /// An invalid or unsupported UPQ opcode was encountered.
    UnsupportedOpcode {
        /// Node index within the function arena.
        node_idx: usize,
        /// Raw opcode byte.
        opcode: u8,
        /// Canonical opcode name or `<invalid>`.
        name: &'static str,
    },
    /// Invalid `ICmp` predicate value.
    InvalidCmpPredicate {
        /// Node index within the function arena.
        node_idx: usize,
        /// Raw predicate value.
        pred: u32,
    },
    /// Operand, block, or slot index was out of bounds.
    OutOfBounds(String),
    /// Unresolved external callee.
    UnresolvedCallee(String),
    /// Stack frame size exceeded encodable limits.
    FrameTooLarge(usize),
    /// Branch target label was never bound.
    UnboundLabel(u32),
    /// Branch or jump displacement exceeded the instruction's signed immediate range.
    BranchOutOfRange {
        /// Byte offset of the branch/jump instruction.
        at_offset: usize,
        /// Signed byte displacement.
        delta_bytes: isize,
    },
    /// ELF64 structural validation error.
    InvalidElf(String),
}

impl fmt::Display for Rv64Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntryFunction => {
                write!(f, "UpqModule has no entry_fn_id and no `main` function")
            }
            Self::MissingFunction(id) => {
                write!(f, "entry function fn_def_id={id} not found in module")
            }
            Self::InvalidArena(id) => {
                write!(
                    f,
                    "UpqFunctionArena fn_def_id={id} failed structural validation"
                )
            }
            Self::UnsupportedOpcode {
                node_idx,
                opcode,
                name,
            } => write!(
                f,
                "unsupported UPQ opcode {name} ({opcode:#04x}) in RV64 lowering at node {node_idx}"
            ),
            Self::InvalidCmpPredicate { node_idx, pred } => {
                write!(f, "invalid ICmp predicate {pred} at node {node_idx}")
            }
            Self::OutOfBounds(msg) | Self::UnresolvedCallee(msg) | Self::InvalidElf(msg) => {
                f.write_str(msg)
            }
            Self::FrameTooLarge(bytes) => {
                write!(
                    f,
                    "RV64 stack frame size {bytes} bytes exceeds encodable limit"
                )
            }
            Self::UnboundLabel(id) => write!(f, "unbound RV64 label {id}"),
            Self::BranchOutOfRange {
                at_offset,
                delta_bytes,
            } => write!(
                f,
                "RV64 branch at offset {at_offset:#x} out of range (delta={delta_bytes} bytes)"
            ),
        }
    }
}

impl std::error::Error for Rv64Error {}

/// 64-bit RISC-V integer general-purpose register (`x0..=x31`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Rv64Reg(u8);

impl Rv64Reg {
    /// Hard-wired zero register `x0` (`zero`).
    pub const ZERO: Self = Self(0);
    /// Return address register `x1` (`ra`).
    pub const RA: Self = Self(1);
    /// Stack pointer register `x2` (`sp`).
    pub const SP: Self = Self(2);
    /// Global pointer register `x3` (`gp`).
    pub const GP: Self = Self(3);
    /// Thread pointer register `x4` (`tp`).
    pub const TP: Self = Self(4);
    /// Temporary register `x5` (`t0`).
    pub const T0: Self = Self(5);
    /// Temporary register `x6` (`t1`).
    pub const T1: Self = Self(6);
    /// Temporary register `x7` (`t2`).
    pub const T2: Self = Self(7);
    /// Saved register / frame pointer `x8` (`s0` / `fp`).
    pub const S0: Self = Self(8);
    /// Alias for frame pointer `x8` (`fp`).
    pub const FP: Self = Self(8);
    /// Saved register `x9` (`s1`).
    pub const S1: Self = Self(9);
    /// Argument / return register `x10` (`a0`).
    pub const A0: Self = Self(10);
    /// Argument / return register `x11` (`a1`).
    pub const A1: Self = Self(11);
    /// Argument register `x12` (`a2`).
    pub const A2: Self = Self(12);
    /// Argument register `x13` (`a3`).
    pub const A3: Self = Self(13);
    /// Argument register `x14` (`a4`).
    pub const A4: Self = Self(14);
    /// Argument register `x15` (`a5`).
    pub const A5: Self = Self(15);
    /// Argument register `x16` (`a6`).
    pub const A6: Self = Self(16);
    /// Argument / Linux syscall number register `x17` (`a7`).
    pub const A7: Self = Self(17);
    /// Temporary register `x28` (`t3`).
    pub const T3: Self = Self(28);
    /// Temporary register `x29` (`t4`).
    pub const T4: Self = Self(29);
    /// Temporary register `x30` (`t5`).
    pub const T5: Self = Self(30);
    /// Temporary register `x31` (`t6`).
    pub const T6: Self = Self(31);

    /// RISC-V LP64 integer argument registers (`a0..=a7`).
    pub const ARG_REGS: [Self; 8] = [
        Self::A0,
        Self::A1,
        Self::A2,
        Self::A3,
        Self::A4,
        Self::A5,
        Self::A6,
        Self::A7,
    ];

    /// Creates a register from its 5-bit architectural index (`0..=31`).
    #[must_use]
    pub const fn from_index(idx: u8) -> Self {
        Self(idx & 0x1F)
    }

    /// Returns the 5-bit hardware register encoding (`0..=31`).
    #[must_use]
    pub const fn enc(self) -> u32 {
        (self.0 & 0x1F) as u32
    }
}

/// Label handle for PC-relative `RV64IM` branch and jump fixups.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Rv64Label(u32);

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum Rv64FixupKind {
    /// B-type conditional branch (`±4 KiB`, 13-bit signed even byte offset).
    BranchB,
    /// J-type unconditional jump/call (`±1 MiB`, 21-bit signed even byte offset).
    JumpJ,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct Rv64Fixup {
    inst_offset: usize,
    target: Rv64Label,
    kind: Rv64FixupKind,
}

/// Compiled `RV64IM` machine-code image ready for ELF64 packaging.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CompiledRv64 {
    /// Little-endian 32-bit `RV64IM` machine-code bytes.
    pub code: Vec<u8>,
    /// Byte offset of `_start` within `code` (normally `0`).
    pub entry_offset: usize,
}

/// Verified structural metadata extracted from a Linux RISC-V 64-bit ELF64 image.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Rv64ElfInfo {
    /// ELF machine architecture (`EM_RISCV = 243`).
    pub e_machine: u16,
    /// ELF RISC-V ABI flags (`e_flags`).
    pub e_flags: u32,
    /// Virtual entry point address (`e_entry`).
    pub entry_vaddr: u64,
    /// Number of program headers (`e_phnum`).
    pub phnum: u16,
    /// File offset of the executable `PT_LOAD` segment.
    pub text_file_offset: u64,
    /// Virtual address of the executable `PT_LOAD` segment.
    pub text_vaddr: u64,
    /// Size in bytes of the executable `PT_LOAD` segment in the file.
    pub text_size: u64,
}

/// Exact 32-bit little-endian `RV64IM` instruction encoder with PC-relative label fixups.
#[derive(Debug, Default, Clone)]
pub struct Rv64Asm {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Rv64Fixup>,
}

impl Rv64Asm {
    /// Creates an empty `RV64IM` assembler buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current byte offset into the emitted code stream.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    /// Returns the raw emitted machine-code bytes before fixup resolution.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.code
    }

    /// Allocates a fresh unbound [`Rv64Label`].
    pub fn new_label(&mut self) -> Rv64Label {
        let id = self.labels.len() as u32;
        self.labels.push(None);
        Rv64Label(id)
    }

    /// Binds `label` to the current byte offset.
    pub fn bind_label(&mut self, label: Rv64Label) {
        self.labels[label.0 as usize] = Some(self.code.len());
    }

    #[inline]
    fn emit_u32(&mut self, word: u32) {
        self.code.extend_from_slice(&word.to_le_bytes());
    }

    #[inline]
    fn encode_r(
        opcode: u8,
        rd: Rv64Reg,
        funct3: u8,
        rs1: Rv64Reg,
        rs2: Rv64Reg,
        funct7: u8,
    ) -> u32 {
        ((u32::from(funct7) & 0x7F) << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(funct3) & 0x7) << 12)
            | (rd.enc() << 7)
            | (u32::from(opcode) & 0x7F)
    }

    #[inline]
    fn encode_i(opcode: u8, rd: Rv64Reg, funct3: u8, rs1: Rv64Reg, imm12: i16) -> u32 {
        let imm = u32::from(imm12 as u16) & 0xFFF;
        (imm << 20)
            | (rs1.enc() << 15)
            | ((u32::from(funct3) & 0x7) << 12)
            | (rd.enc() << 7)
            | (u32::from(opcode) & 0x7F)
    }

    #[inline]
    fn encode_s(opcode: u8, funct3: u8, rs1: Rv64Reg, rs2: Rv64Reg, imm12: i16) -> u32 {
        let imm = u32::from(imm12 as u16) & 0xFFF;
        ((imm >> 5) << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(funct3) & 0x7) << 12)
            | ((imm & 0x1F) << 7)
            | (u32::from(opcode) & 0x7F)
    }

    #[inline]
    fn encode_u(opcode: u8, rd: Rv64Reg, imm20: u32) -> u32 {
        ((imm20 & 0xF_FFFF) << 12) | (rd.enc() << 7) | (u32::from(opcode) & 0x7F)
    }

    #[inline]
    fn encode_b(funct3: u8, rs1: Rv64Reg, rs2: Rv64Reg, byte_offset: i32) -> u32 {
        let imm = byte_offset as u32;
        let b12 = (imm >> 12) & 0x1;
        let b10_5 = (imm >> 5) & 0x3F;
        let b4_1 = (imm >> 1) & 0xF;
        let b11 = (imm >> 11) & 0x1;
        (b12 << 31)
            | (b10_5 << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(funct3) & 0x7) << 12)
            | (b4_1 << 8)
            | (b11 << 7)
            | u32::from(OPCODE_BRANCH)
    }

    #[inline]
    fn encode_j(rd: Rv64Reg, byte_offset: i32) -> u32 {
        let imm = byte_offset as u32;
        let b20 = (imm >> 20) & 0x1;
        let b10_1 = (imm >> 1) & 0x3FF;
        let b11 = (imm >> 11) & 0x1;
        let b19_12 = (imm >> 12) & 0xFF;
        (b20 << 31)
            | (b10_1 << 21)
            | (b11 << 20)
            | (b19_12 << 12)
            | (rd.enc() << 7)
            | u32::from(OPCODE_JAL)
    }

    // --- U-type instructions ---

    /// `LUI rd, imm20` (loads 20-bit upper immediate into bits `[31:12]`, sign-extended to 64 bits).
    pub fn lui(&mut self, rd: Rv64Reg, imm20: u32) {
        self.emit_u32(Self::encode_u(OPCODE_LUI, rd, imm20));
    }

    /// `AUIPC rd, imm20` (adds sign-extended `imm20 << 12` to `PC`).
    pub fn auipc(&mut self, rd: Rv64Reg, imm20: u32) {
        self.emit_u32(Self::encode_u(OPCODE_AUIPC, rd, imm20));
    }

    // --- I-type ALU instructions ---

    /// `ADDI rd, rs1, imm12` (`imm12` is signed 12-bit, `-2048..=2047`).
    pub fn addi(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b000, rs1, imm12));
    }

    /// `SLTIU rd, rs1, imm12` (unsigned less-than immediate; `sltiu rd, rs1, 1` is `seqz`).
    pub fn sltiu(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b011, rs1, imm12));
    }

    /// `XORI rd, rs1, imm12` (`xori rd, rs1, -1` is bitwise `not`).
    pub fn xori(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b100, rs1, imm12));
    }

    /// `SLLI rd, rs1, shamt` (RV64I 6-bit shift left logical immediate, `0..=63`).
    pub fn slli(&mut self, rd: Rv64Reg, rs1: Rv64Reg, shamt: u8) {
        let imm12 = i16::from(shamt & 0x3F);
        self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b001, rs1, imm12));
    }

    // --- R-type RV64I ALU instructions ---

    /// `ADD rd, rs1, rs2`.
    pub fn add(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b000, rs1, rs2, 0x00));
    }

    /// `SUB rd, rs1, rs2`.
    pub fn sub(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b000, rs1, rs2, 0x20));
    }

    /// `SLL rd, rs1, rs2` (shift left logical by low 6 bits of `rs2`).
    pub fn sll(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b001, rs1, rs2, 0x00));
    }

    /// `SLT rd, rs1, rs2` (signed less-than).
    pub fn slt(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b010, rs1, rs2, 0x00));
    }

    /// `SLTU rd, rs1, rs2` (unsigned less-than).
    pub fn sltu(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b011, rs1, rs2, 0x00));
    }

    /// `XOR rd, rs1, rs2`.
    pub fn xor(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b100, rs1, rs2, 0x00));
    }

    /// `SRL rd, rs1, rs2` (shift right logical by low 6 bits of `rs2`).
    pub fn srl(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b101, rs1, rs2, 0x00));
    }

    /// `SRA rd, rs1, rs2` (shift right arithmetic by low 6 bits of `rs2`).
    pub fn sra(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b101, rs1, rs2, 0x20));
    }

    /// `OR rd, rs1, rs2`.
    pub fn or(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b110, rs1, rs2, 0x00));
    }

    /// `AND rd, rs1, rs2`.
    pub fn and(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b111, rs1, rs2, 0x00));
    }

    // --- R-type RV64M multiply/divide instructions ---

    /// `MUL rd, rs1, rs2` (low 64 bits of 64x64 product).
    pub fn mul(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b000, rs1, rs2, 0x01));
    }

    /// `DIV rd, rs1, rs2` (signed 64-bit division).
    pub fn div(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b100, rs1, rs2, 0x01));
    }

    /// `DIVU rd, rs1, rs2` (unsigned 64-bit division).
    pub fn divu(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b101, rs1, rs2, 0x01));
    }

    /// `REM rd, rs1, rs2` (signed 64-bit remainder).
    pub fn rem(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b110, rs1, rs2, 0x01));
    }

    /// `REMU rd, rs1, rs2` (unsigned 64-bit remainder).
    pub fn remu(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
        self.emit_u32(Self::encode_r(OPCODE_OP, rd, 0b111, rs1, rs2, 0x01));
    }

    // --- Load / Store instructions ---

    /// `LD rd, imm12(rs1)` (load 64-bit doubleword).
    pub fn ld(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_i(OPCODE_LOAD, rd, 0b011, rs1, imm12));
    }

    /// `SD rs2, imm12(rs1)` (store 64-bit doubleword `rs2` into `[rs1 + imm12]`).
    pub fn sd(&mut self, rs2: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_s(OPCODE_STORE, 0b011, rs1, rs2, imm12));
    }

    /// `SB rs2, imm12(rs1)` (store low byte of `rs2` into `[rs1 + imm12]`).
    pub fn sb(&mut self, rs2: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_s(OPCODE_STORE, 0b000, rs1, rs2, imm12));
    }

    // --- Control-flow instructions ---

    /// `JAL rd, target` (PC-relative jump-and-link with label fixup, `±1 MiB`).
    pub fn jal(&mut self, rd: Rv64Reg, target: Rv64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(Self::encode_j(rd, 0));
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind: Rv64FixupKind::JumpJ,
        });
    }

    /// `JALR rd, rs1, imm12` (indirect jump-and-link; `jalr(ZERO, RA, 0)` is `ret`).
    pub fn jalr(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        self.emit_u32(Self::encode_i(OPCODE_JALR, rd, 0b000, rs1, imm12));
    }

    /// `BEQ rs1, rs2, target` (branch if equal, `±4 KiB`).
    pub fn beq(&mut self, rs1: Rv64Reg, rs2: Rv64Reg, target: Rv64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(Self::encode_b(0b000, rs1, rs2, 0));
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind: Rv64FixupKind::BranchB,
        });
    }

    /// `BNE rs1, rs2, target` (branch if not equal, `±4 KiB`).
    pub fn bne(&mut self, rs1: Rv64Reg, rs2: Rv64Reg, target: Rv64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(Self::encode_b(0b001, rs1, rs2, 0));
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind: Rv64FixupKind::BranchB,
        });
    }

    /// `BLT rs1, rs2, target` (branch if signed less-than, `±4 KiB`).
    pub fn blt(&mut self, rs1: Rv64Reg, rs2: Rv64Reg, target: Rv64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(Self::encode_b(0b100, rs1, rs2, 0));
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind: Rv64FixupKind::BranchB,
        });
    }

    /// `BGE rs1, rs2, target` (branch if signed greater-or-equal, `±4 KiB`).
    pub fn bge(&mut self, rs1: Rv64Reg, rs2: Rv64Reg, target: Rv64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(Self::encode_b(0b101, rs1, rs2, 0));
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind: Rv64FixupKind::BranchB,
        });
    }

    // --- System / Trap instructions ---

    /// `ECALL` (`0x0000_0073`) — Linux RISC-V system call.
    pub fn ecall(&mut self) {
        self.emit_u32(Self::encode_i(
            OPCODE_SYSTEM,
            Rv64Reg::ZERO,
            0b000,
            Rv64Reg::ZERO,
            0,
        ));
    }

    /// `EBREAK` (`0x0010_0073`) — deterministic hardware breakpoint / trap.
    pub fn ebreak(&mut self) {
        self.emit_u32(Self::encode_i(
            OPCODE_SYSTEM,
            Rv64Reg::ZERO,
            0b000,
            Rv64Reg::ZERO,
            1,
        ));
    }

    // --- Convenience & 64-bit immediate helpers ---

    /// Emits `RET` (`jalr zero, ra, 0`).
    pub fn ret(&mut self) {
        self.jalr(Rv64Reg::ZERO, Rv64Reg::RA, 0);
    }

    /// Emits `MV rd, rs` (`addi rd, rs, 0`).
    pub fn mv(&mut self, rd: Rv64Reg, rs: Rv64Reg) {
        self.addi(rd, rs, 0);
    }

    /// Materializes an exact 64-bit integer immediate `val` into `rd` using `RV64I` instructions.
    ///
    /// Uses 1 instruction (`ADDI`) for signed 12-bit values, 1–2 instructions (`LUI` + `ADDI`)
    /// for signed 32-bit values without sign-extension overflow (`-2^31..=2^31 - 2049`), and
    /// an exact `LUI`/`ADDI`/`SLLI` decomposition for all remaining 64-bit patterns.
    pub fn li64(&mut self, rd: Rv64Reg, val: u64) {
        let signed = val as i64;
        if (-2048..=2047).contains(&signed) {
            self.addi(rd, Rv64Reg::ZERO, signed as i16);
            return;
        }

        // Direct `LUI` + `ADDI` is exact on RV64I when `(signed - lo12)` does not overflow i32.
        if (-(1i64 << 31)..=((1i64 << 31) - 2049)).contains(&signed) {
            let lo = ((signed << 52) >> 52) as i16;
            let hi = ((signed - i64::from(lo)) >> 12) as u32 & 0xF_FFFF;
            self.lui(rd, hi);
            if lo != 0 {
                self.addi(rd, rd, lo);
            }
            return;
        }

        // Exact general 64-bit decomposition:
        // val == (((((r3 << 12) + c2) << 12) + c1) << 12) + c0 (mod 2^64),
        // where r3 is signed 28-bit (always exact via LUI + ADDI).
        let c0 = ((signed << 52) >> 52) as i16;
        let rem1 = val.wrapping_sub(c0 as i64 as u64) >> 12;
        let c1 = (((rem1 as i64) << 52) >> 52) as i16;
        let rem2 = rem1.wrapping_sub(c1 as i64 as u64) >> 12;
        let c2 = (((rem2 as i64) << 52) >> 52) as i16;
        let rem3 = rem2.wrapping_sub(c2 as i64 as u64) >> 12;
        let r3 = ((rem3 as i64) << 36) >> 36;

        self.li64(rd, r3 as u64);
        self.slli(rd, rd, 12);
        if c2 != 0 {
            self.addi(rd, rd, c2);
        }
        self.slli(rd, rd, 12);
        if c1 != 0 {
            self.addi(rd, rd, c1);
        }
        self.slli(rd, rd, 12);
        if c0 != 0 {
            self.addi(rd, rd, c0);
        }
    }

    /// Loads `rd` from a frame-relative stack slot at `[s0 + disp]`, using `t6` as scratch if needed.
    pub fn ld_fp_slot(&mut self, rd: Rv64Reg, disp: i32) {
        if (-2048..=2047).contains(&disp) {
            self.ld(rd, Rv64Reg::S0, disp as i16);
        } else {
            self.li64(Rv64Reg::T6, disp as i64 as u64);
            self.add(Rv64Reg::T6, Rv64Reg::S0, Rv64Reg::T6);
            self.ld(rd, Rv64Reg::T6, 0);
        }
    }

    /// Stores `rs` into a frame-relative stack slot at `[s0 + disp]`, using `t6` as scratch if needed.
    pub fn sd_fp_slot(&mut self, rs: Rv64Reg, disp: i32) {
        if (-2048..=2047).contains(&disp) {
            self.sd(rs, Rv64Reg::S0, disp as i16);
        } else {
            self.li64(Rv64Reg::T6, disp as i64 as u64);
            self.add(Rv64Reg::T6, Rv64Reg::S0, Rv64Reg::T6);
            self.sd(rs, Rv64Reg::T6, 0);
        }
    }

    /// Stores `rs` into `[sp + disp]`, using `t6` as scratch if `disp` exceeds signed 12-bit range.
    pub fn sd_sp_slot(&mut self, rs: Rv64Reg, disp: i32) {
        if (-2048..=2047).contains(&disp) {
            self.sd(rs, Rv64Reg::SP, disp as i16);
        } else {
            self.li64(Rv64Reg::T6, disp as i64 as u64);
            self.add(Rv64Reg::T6, Rv64Reg::SP, Rv64Reg::T6);
            self.sd(rs, Rv64Reg::T6, 0);
        }
    }

    /// Adjusts `sp` downward by `bytes` (16-byte aligned), using `t6` for large frames.
    pub fn sub_sp(&mut self, bytes: u32) {
        if bytes == 0 {
            return;
        }
        if bytes <= 2048 {
            self.addi(Rv64Reg::SP, Rv64Reg::SP, -(bytes as i16));
        } else {
            self.li64(Rv64Reg::T6, u64::from(bytes));
            self.sub(Rv64Reg::SP, Rv64Reg::SP, Rv64Reg::T6);
        }
    }

    /// Resolves all PC-relative branch and jump fixups and returns a [`CompiledRv64`] image.
    pub fn finish(mut self, entry_offset: usize) -> Result<CompiledRv64, Rv64Error> {
        for fixup in &self.fixups {
            let target_off = self
                .labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .ok_or(Rv64Error::UnboundLabel(fixup.target.0))?;
            let delta_bytes = (target_off as isize) - (fixup.inst_offset as isize);
            let idx = fixup.inst_offset;
            let orig = u32::from_le_bytes([
                self.code[idx],
                self.code[idx + 1],
                self.code[idx + 2],
                self.code[idx + 3],
            ]);

            let patched = match fixup.kind {
                Rv64FixupKind::BranchB => {
                    if !(-4096..=4094).contains(&delta_bytes) || (delta_bytes & 1) != 0 {
                        return Err(Rv64Error::BranchOutOfRange {
                            at_offset: idx,
                            delta_bytes,
                        });
                    }
                    let funct3 = ((orig >> 12) & 0x7) as u8;
                    let rs1 = Rv64Reg::from_index(((orig >> 15) & 0x1F) as u8);
                    let rs2 = Rv64Reg::from_index(((orig >> 20) & 0x1F) as u8);
                    Self::encode_b(funct3, rs1, rs2, delta_bytes as i32)
                }
                Rv64FixupKind::JumpJ => {
                    if !(-1_048_576..=1_048_574).contains(&delta_bytes) || (delta_bytes & 1) != 0 {
                        return Err(Rv64Error::BranchOutOfRange {
                            at_offset: idx,
                            delta_bytes,
                        });
                    }
                    let rd = Rv64Reg::from_index(((orig >> 7) & 0x1F) as u8);
                    Self::encode_j(rd, delta_bytes as i32)
                }
            };

            self.code[idx..idx + 4].copy_from_slice(&patched.to_le_bytes());
        }

        Ok(CompiledRv64 {
            code: self.code,
            entry_offset,
        })
    }
}

/// Compiles a complete [`UpqModule`] into executable Linux `RV64IM` machine code.
///
/// Emits:
/// 1. `_start` entry stub (`entry_offset = 0`) calling `main`, printing its signed 64-bit
///    decimal return value via Linux RV64 `SYS_write` (`a7 = 64`), and exiting cleanly via
///    Linux RV64 `SYS_exit` (`a7 = 93`, `a0 = exit_code`).
/// 2. `__gift_trap` deterministic hardware trap (`EBREAK`).
/// 3. `__gift_print_i64` signed 64-bit decimal stdout printer (`SYS_write`, `a7 = 64`).
/// 4. Every [`UpqFunctionArena`] in `module.functions`.
pub fn compile_module_riscv64(module: &UpqModule) -> Result<CompiledRv64, Rv64Error> {
    let entry_fn_id = resolve_entry_fn_id(module)?;

    let mut asm = Rv64Asm::new();
    let trap_label = asm.new_label();
    let print_i64_label = asm.new_label();

    let mut fn_labels: BTreeMap<u64, Rv64Label> = BTreeMap::new();
    for arena in &module.functions {
        let lbl = asm.new_label();
        fn_labels.insert(arena.fn_def_id, lbl);
    }

    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or(Rv64Error::MissingFunction(entry_fn_id))?;

    // 1. `_start` at byte offset 0.
    let entry_offset = asm.offset();
    emit_start_stub(&mut asm, main_label, print_i64_label);

    // 2. `__gift_trap` deterministic hardware trap.
    asm.bind_label(trap_label);
    asm.ebreak();

    // 3. `__gift_print_i64` runtime helper.
    emit_print_i64(&mut asm, print_i64_label);

    // 4. Lower every function arena in `module.functions`.
    for arena in &module.functions {
        let fn_label = fn_labels[&arena.fn_def_id];
        let mut ctx = LowerCtx {
            asm: &mut asm,
            module,
            arena,
            fn_labels: &fn_labels,
            print_i64_label,
            trap_label,
            block_labels: Vec::new(),
        };
        ctx.lower_function(fn_label)?;
    }

    asm.finish(entry_offset)
}

/// Emits a complete Linux RISC-V 64-bit ELF64 executable (`EM_RISCV = 243`) from `image`.
#[must_use]
pub fn emit_elf64_riscv64_from_image(image: &CompiledRv64) -> Vec<u8> {
    let code_len = image.code.len() as u64;
    let entry_vaddr = ELF64_RV64_TEXT_VADDR + (image.entry_offset as u64);
    let total_size = (ELF64_RV64_TEXT_FILE_OFFSET as usize) + image.code.len();
    let mut out = Vec::with_capacity(total_size);

    // --- ELF64 Header (64 bytes) ---
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    out.extend_from_slice(&[0u8; 8]);
    out.extend_from_slice(&ET_EXEC.to_le_bytes());
    out.extend_from_slice(&EM_RISCV.to_le_bytes());
    out.extend_from_slice(&EV_CURRENT.to_le_bytes());
    out.extend_from_slice(&entry_vaddr.to_le_bytes());
    out.extend_from_slice(&u64::from(ELF64_RV64_EHDR_SIZE).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&EF_RISCV_FLOAT_ABI_DOUBLE.to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_EHDR_SIZE.to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_PHDR_SIZE.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    // --- Program Header 0: PT_LOAD (PF_R | PF_X at 0x0040_1000) ---
    out.extend_from_slice(&PT_LOAD.to_le_bytes());
    out.extend_from_slice(&(PF_R | PF_X).to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_TEXT_FILE_OFFSET.to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_TEXT_VADDR.to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_TEXT_VADDR.to_le_bytes());
    out.extend_from_slice(&code_len.to_le_bytes());
    out.extend_from_slice(&code_len.to_le_bytes());
    out.extend_from_slice(&ELF64_RV64_PAGE_ALIGN.to_le_bytes());

    // --- Program Header 1: PT_GNU_STACK (PF_R | PF_W) ---
    out.extend_from_slice(&PT_GNU_STACK.to_le_bytes());
    out.extend_from_slice(&(PF_R | PF_W).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&16u64.to_le_bytes());

    out.resize(ELF64_RV64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&image.code);

    out
}

/// Compiles `module` for Linux RISC-V 64-bit and emits a complete ELF64 (`EM_RISCV`) binary.
pub fn emit_elf64_riscv64(module: &UpqModule) -> Result<Vec<u8>, Rv64Error> {
    let image = compile_module_riscv64(module)?;
    Ok(emit_elf64_riscv64_from_image(&image))
}

/// Structurally validates a Linux RISC-V 64-bit ELF64 executable image.
pub fn validate_elf64_riscv64(bytes: &[u8]) -> Result<Rv64ElfInfo, Rv64Error> {
    if bytes.len() < usize::from(ELF64_RV64_EHDR_SIZE) {
        return Err(Rv64Error::InvalidElf(format!(
            "ELF64 image too short: {} bytes (minimum 64)",
            bytes.len()
        )));
    }
    if &bytes[0..4] != b"\x7FELF" {
        return Err(Rv64Error::InvalidElf(String::from(
            "invalid ELF magic header",
        )));
    }
    if bytes[4] != 2 {
        return Err(Rv64Error::InvalidElf(format!(
            "expected ELFCLASS64 (2), found {}",
            bytes[4]
        )));
    }
    if bytes[5] != 1 {
        return Err(Rv64Error::InvalidElf(format!(
            "expected ELFDATA2LSB (1), found {}",
            bytes[5]
        )));
    }
    if bytes[6] != 1 {
        return Err(Rv64Error::InvalidElf(format!(
            "expected EI_VERSION=1, found {}",
            bytes[6]
        )));
    }

    let e_type = read_u16_le(bytes, 16);
    if e_type != ET_EXEC {
        return Err(Rv64Error::InvalidElf(format!(
            "expected ET_EXEC ({ET_EXEC}), found {e_type}"
        )));
    }
    let e_machine = read_u16_le(bytes, 18);
    if e_machine != EM_RISCV {
        return Err(Rv64Error::InvalidElf(format!(
            "expected EM_RISCV ({EM_RISCV}), found {e_machine}"
        )));
    }
    let e_version = read_u32_le(bytes, 20);
    if e_version != EV_CURRENT {
        return Err(Rv64Error::InvalidElf(format!(
            "expected EV_CURRENT ({EV_CURRENT}), found {e_version}"
        )));
    }

    let entry_vaddr = read_u64_le(bytes, 24);
    let e_phoff = read_u64_le(bytes, 32);
    let e_flags = read_u32_le(bytes, 48);
    let e_ehsize = read_u16_le(bytes, 52);
    let e_phentsize = read_u16_le(bytes, 54);
    let phnum = read_u16_le(bytes, 56);

    if e_ehsize != ELF64_RV64_EHDR_SIZE {
        return Err(Rv64Error::InvalidElf(format!(
            "expected e_ehsize={ELF64_RV64_EHDR_SIZE}, found {e_ehsize}"
        )));
    }
    if e_phentsize != ELF64_RV64_PHDR_SIZE {
        return Err(Rv64Error::InvalidElf(format!(
            "expected e_phentsize={ELF64_RV64_PHDR_SIZE}, found {e_phentsize}"
        )));
    }
    if phnum == 0 {
        return Err(Rv64Error::InvalidElf(String::from(
            "ELF64 executable has zero program headers",
        )));
    }

    let ph_table_bytes = u64::from(phnum)
        .checked_mul(u64::from(e_phentsize))
        .ok_or_else(|| Rv64Error::InvalidElf(String::from("program header table size overflow")))?;
    let ph_table_end = e_phoff
        .checked_add(ph_table_bytes)
        .ok_or_else(|| Rv64Error::InvalidElf(String::from("program header table end overflow")))?;
    if ph_table_end > (bytes.len() as u64) {
        return Err(Rv64Error::InvalidElf(format!(
            "program header table ends at {ph_table_end:#x}, past file length {:#x}",
            bytes.len()
        )));
    }

    let mut exec_seg: Option<(u64, u64, u64)> = None;
    for i in 0..usize::from(phnum) {
        let off = (e_phoff as usize) + i * usize::from(e_phentsize);
        let p_type = read_u32_le(bytes, off);
        let p_flags = read_u32_le(bytes, off + 4);
        let p_offset = read_u64_le(bytes, off + 8);
        let p_vaddr = read_u64_le(bytes, off + 16);
        let p_filesz = read_u64_le(bytes, off + 32);
        let p_memsz = read_u64_le(bytes, off + 40);

        if p_type == PT_LOAD {
            let seg_end = p_offset
                .checked_add(p_filesz)
                .ok_or_else(|| Rv64Error::InvalidElf(String::from("PT_LOAD offset overflow")))?;
            if seg_end > (bytes.len() as u64) {
                return Err(Rv64Error::InvalidElf(format!(
                    "PT_LOAD segment ends at {seg_end:#x}, past file length {:#x}",
                    bytes.len()
                )));
            }
            if p_memsz < p_filesz {
                return Err(Rv64Error::InvalidElf(format!(
                    "PT_LOAD p_memsz ({p_memsz}) < p_filesz ({p_filesz})"
                )));
            }
            if (p_flags & (PF_R | PF_X)) == (PF_R | PF_X) {
                if p_filesz == 0 || !p_filesz.is_multiple_of(4) {
                    return Err(Rv64Error::InvalidElf(format!(
                        "executable RV64 PT_LOAD size ({p_filesz}) must be non-zero and 4-byte aligned"
                    )));
                }
                exec_seg = Some((p_offset, p_vaddr, p_filesz));
            }
        }
    }

    let (text_file_offset, text_vaddr, text_size) = exec_seg.ok_or_else(|| {
        Rv64Error::InvalidElf(String::from(
            "no executable PF_R|PF_X PT_LOAD segment found",
        ))
    })?;

    let text_vaddr_end = text_vaddr
        .checked_add(text_size)
        .ok_or_else(|| Rv64Error::InvalidElf(String::from("executable segment vaddr overflow")))?;
    if entry_vaddr < text_vaddr
        || entry_vaddr >= text_vaddr_end
        || !(entry_vaddr - text_vaddr).is_multiple_of(4)
    {
        return Err(Rv64Error::InvalidElf(format!(
            "entry point {entry_vaddr:#x} is outside aligned executable range [{text_vaddr:#x}, {text_vaddr_end:#x})"
        )));
    }

    Ok(Rv64ElfInfo {
        e_machine,
        e_flags,
        entry_vaddr,
        phnum,
        text_file_offset,
        text_vaddr,
        text_size,
    })
}

#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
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

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, Rv64Error> {
    if let Some(id) = module.entry_fn_id {
        return Ok(id);
    }
    if let Some(sig) = module.find_sig_by_name("main") {
        return Ok(sig.fn_def_id);
    }
    if module.functions.len() == 1 {
        return Ok(module.functions[0].fn_def_id);
    }
    Err(Rv64Error::MissingEntryFunction)
}

/// Emits `_start`: calls `main`, preserves return value in `s1`, prints decimal result via
/// `__gift_print_i64` (Linux RV64 `SYS_write`, `a7 = 64`), and exits via `SYS_exit` (`a7 = 93`).
fn emit_start_stub(asm: &mut Rv64Asm, main_label: Rv64Label, print_i64_label: Rv64Label) {
    asm.jal(Rv64Reg::RA, main_label);
    asm.mv(Rv64Reg::S1, Rv64Reg::A0);
    asm.jal(Rv64Reg::RA, print_i64_label);
    asm.mv(Rv64Reg::A0, Rv64Reg::S1);
    asm.addi(Rv64Reg::A7, Rv64Reg::ZERO, LINUX_RV64_SYS_EXIT);
    asm.ecall();
    asm.ebreak();
}

/// Emits `__gift_print_i64(a0: i64)`: converts signed `i64` (including `i64::MIN`) into
/// ASCII decimal + `'\n'` inside a 48-byte stack buffer and writes to stdout (`fd = 1`)
/// using Linux RV64 `SYS_write` (`a7 = 64`). Preserves all callee-saved registers.
fn emit_print_i64(asm: &mut Rv64Asm, label: Rv64Label) {
    asm.bind_label(label);
    asm.addi(Rv64Reg::SP, Rv64Reg::SP, -64);
    asm.sd(Rv64Reg::RA, Rv64Reg::SP, 56);
    asm.sd(Rv64Reg::S0, Rv64Reg::SP, 48);
    asm.addi(Rv64Reg::S0, Rv64Reg::SP, 64);

    // t0 = sp + 47 (backward write cursor); store trailing '\n'.
    asm.addi(Rv64Reg::T0, Rv64Reg::SP, 47);
    asm.addi(Rv64Reg::T4, Rv64Reg::ZERO, i16::from(b'\n'));
    asm.sb(Rv64Reg::T4, Rv64Reg::T0, 0);

    // Track sign in t1 (0 = non-negative, 1 = negative); negate a0 if < 0.
    let non_neg = asm.new_label();
    asm.addi(Rv64Reg::T1, Rv64Reg::ZERO, 0);
    asm.bge(Rv64Reg::A0, Rv64Reg::ZERO, non_neg);
    asm.addi(Rv64Reg::T1, Rv64Reg::ZERO, 1);
    asm.sub(Rv64Reg::A0, Rv64Reg::ZERO, Rv64Reg::A0);
    asm.bind_label(non_neg);

    // Extract base-10 digits in reverse using unsigned division by 10.
    let digit_loop = asm.new_label();
    asm.addi(Rv64Reg::T2, Rv64Reg::ZERO, 10);
    asm.bind_label(digit_loop);
    asm.divu(Rv64Reg::T3, Rv64Reg::A0, Rv64Reg::T2);
    asm.remu(Rv64Reg::T4, Rv64Reg::A0, Rv64Reg::T2);
    asm.addi(Rv64Reg::T4, Rv64Reg::T4, i16::from(b'0'));
    asm.addi(Rv64Reg::T0, Rv64Reg::T0, -1);
    asm.sb(Rv64Reg::T4, Rv64Reg::T0, 0);
    asm.mv(Rv64Reg::A0, Rv64Reg::T3);
    asm.bne(Rv64Reg::A0, Rv64Reg::ZERO, digit_loop);

    // Prepend '-' if negative.
    let sign_done = asm.new_label();
    asm.beq(Rv64Reg::T1, Rv64Reg::ZERO, sign_done);
    asm.addi(Rv64Reg::T0, Rv64Reg::T0, -1);
    asm.addi(Rv64Reg::T4, Rv64Reg::ZERO, i16::from(b'-'));
    asm.sb(Rv64Reg::T4, Rv64Reg::T0, 0);
    asm.bind_label(sign_done);

    // Linux RV64 SYS_write(fd=1, buf=t0, len=(sp+48)-t0), a7=64.
    asm.addi(Rv64Reg::T3, Rv64Reg::SP, 48);
    asm.sub(Rv64Reg::A2, Rv64Reg::T3, Rv64Reg::T0);
    asm.mv(Rv64Reg::A1, Rv64Reg::T0);
    asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 1);
    asm.addi(Rv64Reg::A7, Rv64Reg::ZERO, LINUX_RV64_SYS_WRITE);
    asm.ecall();

    // Return 0 and restore saved frame.
    asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 0);
    asm.ld(Rv64Reg::RA, Rv64Reg::SP, 56);
    asm.ld(Rv64Reg::S0, Rv64Reg::SP, 48);
    asm.addi(Rv64Reg::SP, Rv64Reg::SP, 64);
    asm.ret();
}

#[inline]
const fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

/// Frame-pointer (`s0`) displacement for SSA node `node_idx`.
///
/// Saved `ra` lives at `[s0 - 8]` and saved `s0` lives at `[s0 - 16]`, so local
/// SSA node slots start at `[s0 - 24]` and grow downward by 8 bytes per node.
#[inline]
fn slot_disp(node_idx: usize) -> Result<i32, Rv64Error> {
    let offset = node_idx
        .checked_add(3)
        .and_then(|n| n.checked_mul(8))
        .ok_or(Rv64Error::FrameTooLarge(usize::MAX))?;
    let disp = i32::try_from(offset).map_err(|_| Rv64Error::FrameTooLarge(offset))?;
    Ok(-disp)
}

struct LowerCtx<'a> {
    asm: &'a mut Rv64Asm,
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    fn_labels: &'a BTreeMap<u64, Rv64Label>,
    print_i64_label: Rv64Label,
    trap_label: Rv64Label,
    block_labels: Vec<Rv64Label>,
}

impl LowerCtx<'_> {
    fn lower_function(&mut self, fn_label: Rv64Label) -> Result<(), Rv64Error> {
        if !self.arena.validate() {
            return Err(Rv64Error::InvalidArena(self.arena.fn_def_id));
        }

        // Deterministic Sea-of-Nodes Global Code Motion scheduling soundness check.
        let gcm_plan = run_gcm(self.arena);
        if !verify_gcm_dominance_soundness(self.arena, &gcm_plan) {
            return Err(Rv64Error::InvalidArena(self.arena.fn_def_id));
        }

        // Deterministic George & Appel IRC register-allocation sanity verification.
        let irc_plan = allocate_registers_irc(self.arena, ALLOCATABLE_REGS.len());
        if irc_plan.locations.len() != self.arena.nodes.len() {
            return Err(Rv64Error::InvalidArena(self.arena.fn_def_id));
        }

        let node_count = self.arena.nodes.len();
        let max_stack_call_args = self.compute_max_stack_call_args();
        let call_area = align_up_16(max_stack_call_args * 8);
        let locals_area = align_up_16(node_count * 8);
        let body_frame = align_up_16(locals_area + call_area);
        let body_frame_u32 =
            u32::try_from(body_frame).map_err(|_| Rv64Error::FrameTooLarge(body_frame))?;

        // RISC-V LP64 prologue: save (ra, s0), set s0 = caller's sp, allocate 16B-aligned locals.
        self.asm.bind_label(fn_label);
        self.asm.addi(Rv64Reg::SP, Rv64Reg::SP, -16);
        self.asm.sd(Rv64Reg::RA, Rv64Reg::SP, 8);
        self.asm.sd(Rv64Reg::S0, Rv64Reg::SP, 0);
        self.asm.addi(Rv64Reg::S0, Rv64Reg::SP, 16);
        self.asm.sub_sp(body_frame_u32);

        let block_count = self.arena.block_spans.len();
        self.block_labels.clear();
        self.block_labels.reserve(block_count);
        for _ in 0..block_count {
            self.block_labels.push(self.asm.new_label());
        }

        if block_count == 0 {
            for node_idx in 0..node_count {
                self.lower_node(node_idx, None, None)?;
            }
        } else {
            // Emit basic blocks in Pettis-Hansen hot-chain order (sinking cold trap blocks to tail)
            // and elide redundant fall-through jumps targeting the immediately following block.
            let layout = plan_pettis_hansen_layout(self.arena);
            for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
                let block_idx = block_raw as usize;
                let span = self.arena.block_spans[block_idx];
                let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
                self.asm.bind_label(self.block_labels[block_idx]);
                let start = span.node_start as usize;
                let end = start + (span.node_len as usize);
                for node_idx in start..end {
                    let fallthrough_block = if node_idx + 1 == end {
                        next_block
                    } else {
                        None
                    };
                    self.lower_node(node_idx, Some(block_raw), fallthrough_block)?;
                }
            }
        }

        // Defensive epilogue in case the last block had no explicit Return terminator.
        self.asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 0);
        self.emit_epilogue();
        Ok(())
    }

    fn emit_epilogue(&mut self) {
        self.asm.addi(Rv64Reg::SP, Rv64Reg::S0, -16);
        self.asm.ld(Rv64Reg::RA, Rv64Reg::SP, 8);
        self.asm.ld(Rv64Reg::S0, Rv64Reg::SP, 0);
        self.asm.addi(Rv64Reg::SP, Rv64Reg::SP, 16);
        self.asm.ret();
    }

    fn compute_max_stack_call_args(&self) -> usize {
        let reg_cap = Rv64Reg::ARG_REGS.len();
        let mut max_stack = 0usize;
        for node in &self.arena.nodes {
            if matches!(node.opcode(), Some(OpCode::Call | OpCode::TailCall)) {
                let arg_count = match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => node.c as usize,
                    _ => {
                        let callee_id = u64::from(node.a);
                        self.module
                            .find_sig_by_id(callee_id)
                            .map_or(2, |sig| sig.param_count as usize)
                    }
                };
                max_stack = max_stack.max(arg_count.saturating_sub(reg_cap));
            }
        }
        max_stack
    }

    fn load_operand(&mut self, operand: u32, reg: Rv64Reg) -> Result<(), Rv64Error> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(Rv64Error::OutOfBounds(format!(
                "operand NodeId({operand}) out of bounds (node_count={})",
                self.arena.nodes.len()
            )));
        }
        self.asm.ld_fp_slot(reg, slot_disp(idx)?);
        Ok(())
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        let Some(span) = self.arena.block_spans.get(block_idx) else {
            return false;
        };
        if span.node_len == 0 {
            return false;
        }
        self.arena
            .nodes
            .get(span.node_start as usize)
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
    }

    fn emit_phi_copies_for_edge(
        &mut self,
        from_block: Option<u32>,
        target_block: usize,
    ) -> Result<(), Rv64Error> {
        let Some(pred_raw) = from_block else {
            return Ok(());
        };
        let Some(span) = self.arena.block_spans.get(target_block) else {
            return Ok(());
        };
        let start = span.node_start as usize;
        let end = start + (span.node_len as usize);
        for node_idx in start..end {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = self.arena.ext_slice(node.a, node.b)
            {
                for chunk in pairs.as_chunks::<2>().0 {
                    if chunk[0] == pred_raw {
                        let src_idx = chunk[1] as usize;
                        if src_idx < self.arena.nodes.len() {
                            self.asm.ld_fp_slot(Rv64Reg::T0, slot_disp(src_idx)?);
                            self.asm.sd_fp_slot(Rv64Reg::T0, slot_disp(node_idx)?);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Emits a long-range (`±1 MiB`) conditional trap when `reg == 0`.
    fn emit_trap_if_zero(&mut self, reg: Rv64Reg) {
        let ok = self.asm.new_label();
        self.asm.bne(reg, Rv64Reg::ZERO, ok);
        self.asm.jal(Rv64Reg::ZERO, self.trap_label);
        self.asm.bind_label(ok);
    }

    fn lower_node(
        &mut self,
        node_idx: usize,
        cur_block: Option<u32>,
        fallthrough_block: Option<usize>,
    ) -> Result<(), Rv64Error> {
        let node = self.arena.nodes[node_idx];
        let op = node.opcode().ok_or(Rv64Error::UnsupportedOpcode {
            node_idx,
            opcode: node.op,
            name: "<invalid>",
        })?;
        let dst = slot_disp(node_idx)?;

        match op {
            OpCode::Nop
            | OpCode::Phi
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::Fence => {}

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                self.asm.sd_fp_slot(Rv64Reg::ZERO, dst);
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                if param_idx < Rv64Reg::ARG_REGS.len() {
                    self.asm.sd_fp_slot(Rv64Reg::ARG_REGS[param_idx], dst);
                } else {
                    let stack_idx = param_idx - Rv64Reg::ARG_REGS.len();
                    let caller_disp = (stack_idx as i32) * 8;
                    self.asm.ld_fp_slot(Rv64Reg::T0, caller_disp);
                    self.asm.sd_fp_slot(Rv64Reg::T0, dst);
                }
            }

            OpCode::ConstInt => {
                let val = node.imm64().unwrap_or_else(|| u64::from(node.a));
                self.asm.li64(Rv64Reg::T0, val);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::ConstBool => {
                let val = i16::from(node.a != 0);
                self.asm.addi(Rv64Reg::T0, Rv64Reg::ZERO, val);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::IAdd => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.add(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::ISub => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.sub(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::IMul => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.mul(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::IDivS | OpCode::IRemS => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                // Mandatory div-by-zero trap check.
                self.emit_trap_if_zero(Rv64Reg::T1);
                // Guard against i64::MIN / -1 overflow.
                let safe_div = self.asm.new_label();
                self.asm.addi(Rv64Reg::T2, Rv64Reg::ZERO, -1);
                self.asm.bne(Rv64Reg::T1, Rv64Reg::T2, safe_div);
                self.asm.li64(Rv64Reg::T2, i64::MIN as u64);
                self.asm.bne(Rv64Reg::T0, Rv64Reg::T2, safe_div);
                self.asm.jal(Rv64Reg::ZERO, self.trap_label);
                self.asm.bind_label(safe_div);

                if op == OpCode::IDivS {
                    self.asm.div(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                } else {
                    self.asm.rem(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                }
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::IDivU | OpCode::IRemU => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.emit_trap_if_zero(Rv64Reg::T1);
                if op == OpCode::IDivU {
                    self.asm.divu(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                } else {
                    self.asm.remu(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                }
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::INeg => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.asm.sub(Rv64Reg::T0, Rv64Reg::ZERO, Rv64Reg::T0);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::BitAnd => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.and(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::BitOr => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.or(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::BitXor => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.asm.xor(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::BitNot => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.asm.xori(Rv64Reg::T0, Rv64Reg::T0, -1);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                match op {
                    OpCode::Shl => self.asm.sll(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1),
                    OpCode::ShrU => self.asm.srl(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1),
                    OpCode::ShrS => self.asm.sra(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1),
                    _ => {}
                }
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or(Rv64Error::InvalidCmpPredicate {
                    node_idx,
                    pred: node.c,
                })?;
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                match pred {
                    CmpPred::Eq => {
                        self.asm.xor(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                        self.asm.sltiu(Rv64Reg::T0, Rv64Reg::T0, 1);
                    }
                    CmpPred::Ne => {
                        self.asm.xor(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                        self.asm.sltu(Rv64Reg::T0, Rv64Reg::ZERO, Rv64Reg::T0);
                    }
                    CmpPred::LtS => {
                        self.asm.slt(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                    }
                    CmpPred::LeS => {
                        self.asm.slt(Rv64Reg::T0, Rv64Reg::T1, Rv64Reg::T0);
                        self.asm.xori(Rv64Reg::T0, Rv64Reg::T0, 1);
                    }
                    CmpPred::GtS => {
                        self.asm.slt(Rv64Reg::T0, Rv64Reg::T1, Rv64Reg::T0);
                    }
                    CmpPred::GeS => {
                        self.asm.slt(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                        self.asm.xori(Rv64Reg::T0, Rv64Reg::T0, 1);
                    }
                    CmpPred::LtU => {
                        self.asm.sltu(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                    }
                    CmpPred::LeU => {
                        self.asm.sltu(Rv64Reg::T0, Rv64Reg::T1, Rv64Reg::T0);
                        self.asm.xori(Rv64Reg::T0, Rv64Reg::T0, 1);
                    }
                    CmpPred::GtU => {
                        self.asm.sltu(Rv64Reg::T0, Rv64Reg::T1, Rv64Reg::T0);
                    }
                    CmpPred::GeU => {
                        self.asm.sltu(Rv64Reg::T0, Rv64Reg::T0, Rv64Reg::T1);
                        self.asm.xori(Rv64Reg::T0, Rv64Reg::T0, 1);
                    }
                }
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::Select | OpCode::CtSelect => {
                // Branchless constant-time select: false_val ^ (mask & (true_val ^ false_val)).
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.load_operand(node.b, Rv64Reg::T1)?;
                self.load_operand(node.c, Rv64Reg::T2)?;
                self.asm.sltu(Rv64Reg::T0, Rv64Reg::ZERO, Rv64Reg::T0);
                self.asm.sub(Rv64Reg::T0, Rv64Reg::ZERO, Rv64Reg::T0);
                self.asm.xor(Rv64Reg::T3, Rv64Reg::T1, Rv64Reg::T2);
                self.asm.and(Rv64Reg::T3, Rv64Reg::T3, Rv64Reg::T0);
                self.asm.xor(Rv64Reg::T0, Rv64Reg::T2, Rv64Reg::T3);
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::Load
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::Dup => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.asm.sd_fp_slot(Rv64Reg::T0, dst);
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(Rv64Error::OutOfBounds(format!(
                        "Store target slot {target_slot} out of bounds"
                    )));
                }
                self.load_operand(node.b, Rv64Reg::T0)?;
                self.asm.sd_fp_slot(Rv64Reg::T0, slot_disp(target_slot)?);
            }

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = *self.block_labels.get(target_idx).ok_or_else(|| {
                    Rv64Error::OutOfBounds(format!("Jump target block {target_idx} out of bounds"))
                })?;
                self.emit_phi_copies_for_edge(cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    self.asm.jal(Rv64Reg::ZERO, target_lbl);
                }
            }

            OpCode::Branch => {
                let then_idx = node.b as usize;
                let else_idx = node.c as usize;
                let then_lbl = *self.block_labels.get(then_idx).ok_or_else(|| {
                    Rv64Error::OutOfBounds(format!(
                        "Branch then-block {then_idx} out of bounds"
                    ))
                })?;
                let else_lbl = *self.block_labels.get(else_idx).ok_or_else(|| {
                    Rv64Error::OutOfBounds(format!(
                        "Branch else-block {else_idx} out of bounds"
                    ))
                })?;
                self.load_operand(node.a, Rv64Reg::T0)?;
                let then_has_phi = self.block_has_phi(then_idx);
                let else_has_phi = self.block_has_phi(else_idx);
                if !then_has_phi && !else_has_phi {
                    if fallthrough_block == Some(else_idx) {
                        let fallthrough = self.asm.new_label();
                        self.asm.beq(Rv64Reg::T0, Rv64Reg::ZERO, fallthrough);
                        self.asm.jal(Rv64Reg::ZERO, then_lbl);
                        self.asm.bind_label(fallthrough);
                    } else if fallthrough_block == Some(then_idx) {
                        let fallthrough = self.asm.new_label();
                        self.asm.bne(Rv64Reg::T0, Rv64Reg::ZERO, fallthrough);
                        self.asm.jal(Rv64Reg::ZERO, else_lbl);
                        self.asm.bind_label(fallthrough);
                    } else {
                        let else_trampoline = self.asm.new_label();
                        self.asm.beq(Rv64Reg::T0, Rv64Reg::ZERO, else_trampoline);
                        self.asm.jal(Rv64Reg::ZERO, then_lbl);
                        self.asm.bind_label(else_trampoline);
                        self.asm.jal(Rv64Reg::ZERO, else_lbl);
                    }
                } else if fallthrough_block == Some(else_idx) {
                    let else_edge = self.asm.new_label();
                    self.asm.beq(Rv64Reg::T0, Rv64Reg::ZERO, else_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    self.asm.jal(Rv64Reg::ZERO, then_lbl);
                    self.asm.bind_label(else_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                } else {
                    let then_edge = self.asm.new_label();
                    self.asm.bne(Rv64Reg::T0, Rv64Reg::ZERO, then_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                    self.asm.jal(Rv64Reg::ZERO, else_lbl);
                    self.asm.bind_label(then_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    if fallthrough_block != Some(then_idx) {
                        self.asm.jal(Rv64Reg::ZERO, then_lbl);
                    }
                }
            }

            OpCode::Call | OpCode::TailCall => {
                self.lower_call(node_idx, dst, op == OpCode::TailCall)?;
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    self.asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 0);
                } else {
                    self.load_operand(node.a, Rv64Reg::A0)?;
                }
                self.emit_epilogue();
            }

            OpCode::Trap | OpCode::Unreachable => {
                self.asm.ebreak();
            }

            OpCode::Assert => {
                self.load_operand(node.a, Rv64Reg::T0)?;
                self.emit_trap_if_zero(Rv64Reg::T0);
            }

            other => {
                return Err(Rv64Error::UnsupportedOpcode {
                    node_idx,
                    opcode: other.as_u8(),
                    name: other.name(),
                });
            }
        }

        Ok(())
    }

    fn lower_call(&mut self, node_idx: usize, dst: i32, is_tail: bool) -> Result<(), Rv64Error> {
        let node = self.arena.nodes[node_idx];
        let callee_id = u64::from(node.a);

        let target_label = if let Some(&lbl) = self.fn_labels.get(&callee_id) {
            lbl
        } else if let Some(sig) = self.module.find_sig_by_id(callee_id) {
            match BuiltinIntrinsic::from_name(&sig.name) {
                Some(BuiltinIntrinsic::PrintI64) => self.print_i64_label,
                Some(BuiltinIntrinsic::Trap) => self.trap_label,
                _ => {
                    return Err(Rv64Error::UnresolvedCallee(format!(
                        "unresolved external callee `{}` (fn_def_id={callee_id})",
                        sig.name
                    )));
                }
            }
        } else {
            return Err(Rv64Error::UnresolvedCallee(format!(
                "unresolved callee fn_def_id={callee_id} at node {node_idx}"
            )));
        };

        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self
                .arena
                .ext_slice(node.b, node.c)
                .ok_or_else(|| {
                    Rv64Error::OutOfBounds(format!(
                        "Call ext_operands slice ({}, {}) out of bounds",
                        node.b, node.c
                    ))
                })?
                .to_vec(),
            _ => {
                let expected = self
                    .module
                    .find_sig_by_id(callee_id)
                    .map_or(0, |sig| sig.param_count as usize);
                let mut inline = Vec::with_capacity(expected.min(2));
                if expected >= 1 && node.b != NodeId::NONE.raw() {
                    inline.push(node.b);
                }
                if expected >= 2 && node.c != NodeId::NONE.raw() {
                    inline.push(node.c);
                }
                inline
            }
        };

        let reg_cap = Rv64Reg::ARG_REGS.len();

        // Store overflow stack arguments at [sp + (i - 8) * 8] first.
        for (i, &arg_id) in args.iter().enumerate().skip(reg_cap) {
            let stack_off = ((i - reg_cap) * 8) as i32;
            self.load_operand(arg_id, Rv64Reg::T0)?;
            self.asm.sd_sp_slot(Rv64Reg::T0, stack_off);
        }

        // Load register arguments into a0..=a7.
        for (i, &arg_id) in args.iter().enumerate().take(reg_cap) {
            self.load_operand(arg_id, Rv64Reg::ARG_REGS[i])?;
        }

        self.asm.jal(Rv64Reg::RA, target_label);
        self.asm.sd_fp_slot(Rv64Reg::A0, dst);

        if is_tail {
            self.emit_epilogue();
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn decode_words(code: &[u8]) -> Vec<u32> {
        code.as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    }

    /// Minimal RV64I interpreter for `ADDI`, `LUI`, and `SLLI` to verify `li64` across edge cases.
    fn eval_li64_sequence(code: &[u8], expected_rd: u32) -> u64 {
        let mut regs = [0u64; 32];
        for word in decode_words(code) {
            let opcode = (word & 0x7F) as u8;
            let rd = ((word >> 7) & 0x1F) as usize;
            let funct3 = (word >> 12) & 0x7;
            let rs1 = ((word >> 15) & 0x1F) as usize;
            match opcode {
                OPCODE_LUI => {
                    let imm = (word & 0xFFFF_F000) as i32 as i64 as u64;
                    if rd != 0 {
                        regs[rd] = imm;
                    }
                }
                OPCODE_OP_IMM => {
                    if funct3 == 0b000 {
                        // ADDI
                        let imm = ((word as i32) >> 20) as i64 as u64;
                        if rd != 0 {
                            regs[rd] = regs[rs1].wrapping_add(imm);
                        }
                    } else if funct3 == 0b001 {
                        // SLLI
                        let shamt = (word >> 20) & 0x3F;
                        if rd != 0 {
                            regs[rd] = regs[rs1].wrapping_shl(shamt);
                        }
                    } else {
                        panic!("unexpected OP-IMM funct3={funct3}");
                    }
                }
                other => panic!("unexpected opcode {other:#x} in li64 sequence"),
            }
        }
        regs[expected_rd as usize]
    }

    fn sample_const_module(val: u64) -> UpqModule {
        let mut module = UpqModule::new("rv64_const_test");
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
                val,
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
    fn rv64_asm_exact_instruction_word_encodings() {
        let mut asm = Rv64Asm::new();
        let fwd_jal = asm.new_label();
        let fwd_beq = asm.new_label();

        // 0..1: ADDI
        asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 42); // 0x02A0_0513
        asm.addi(Rv64Reg::SP, Rv64Reg::SP, -16); // 0xFF01_0113

        // 2..3: LUI / AUIPC
        asm.lui(Rv64Reg::A0, 0x12345); // 0x1234_5537
        asm.auipc(Rv64Reg::A0, 1); // 0x0000_1517

        // 4..17: R-type RV64I & RV64M + SLTIU
        asm.add(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_8533
        asm.sub(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x40C5_8533
        asm.mul(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x02C5_8533
        asm.div(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x02C5_C533
        asm.rem(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x02C5_E533
        asm.and(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_F533
        asm.or(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_E533
        asm.xor(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_C533
        asm.sll(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_9533
        asm.srl(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_D533
        asm.sra(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x40C5_D533
        asm.slt(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_A533
        asm.sltu(Rv64Reg::A0, Rv64Reg::A1, Rv64Reg::A2); // 0x00C5_B533
        asm.sltiu(Rv64Reg::A0, Rv64Reg::A1, 1); // 0x0015_B513

        // 18..19: LD / SD
        asm.ld(Rv64Reg::RA, Rv64Reg::SP, 8); // 0x0081_3083
        asm.sd(Rv64Reg::RA, Rv64Reg::SP, 8); // 0x0011_3423

        // 20: JAL ra, +16 bytes (target at word 24)
        asm.jal(Rv64Reg::RA, fwd_jal); // 0x0100_00EF
        // 21: BEQ a0, a1, +12 bytes (target at word 24)
        asm.beq(Rv64Reg::A0, Rv64Reg::A1, fwd_beq); // 0x00B5_0663
        // 22..23: ECALL / EBREAK
        asm.ecall(); // 0x0000_0073
        asm.ebreak(); // 0x0010_0073

        // 24: target of fwd_jal & fwd_beq -> JALR zero, ra, 0 (ret)
        asm.bind_label(fwd_jal);
        asm.bind_label(fwd_beq);
        asm.jalr(Rv64Reg::ZERO, Rv64Reg::RA, 0); // 0x0000_8067

        let img = asm.finish(0).expect("RV64 fixups must resolve");
        let words = decode_words(&img.code);

        assert_eq!(words[0], 0x02A0_0513); // addi a0, zero, 42
        assert_eq!(words[1], 0xFF01_0113); // addi sp, sp, -16
        assert_eq!(words[2], 0x1234_5537); // lui a0, 0x12345
        assert_eq!(words[3], 0x0000_1517); // auipc a0, 1
        assert_eq!(words[4], 0x00C5_8533); // add a0, a1, a2
        assert_eq!(words[5], 0x40C5_8533); // sub a0, a1, a2
        assert_eq!(words[6], 0x02C5_8533); // mul a0, a1, a2
        assert_eq!(words[7], 0x02C5_C533); // div a0, a1, a2
        assert_eq!(words[8], 0x02C5_E533); // rem a0, a1, a2
        assert_eq!(words[9], 0x00C5_F533); // and a0, a1, a2
        assert_eq!(words[10], 0x00C5_E533); // or a0, a1, a2
        assert_eq!(words[11], 0x00C5_C533); // xor a0, a1, a2
        assert_eq!(words[12], 0x00C5_9533); // sll a0, a1, a2
        assert_eq!(words[13], 0x00C5_D533); // srl a0, a1, a2
        assert_eq!(words[14], 0x40C5_D533); // sra a0, a1, a2
        assert_eq!(words[15], 0x00C5_A533); // slt a0, a1, a2
        assert_eq!(words[16], 0x00C5_B533); // sltu a0, a1, a2
        assert_eq!(words[17], 0x0015_B513); // sltiu a0, a1, 1
        assert_eq!(words[18], 0x0081_3083); // ld ra, 8(sp)
        assert_eq!(words[19], 0x0011_3423); // sd ra, 8(sp)
        assert_eq!(words[20], 0x0100_00EF); // jal ra, +16
        assert_eq!(words[21], 0x00B5_0663); // beq a0, a1, +12
        assert_eq!(words[22], 0x0000_0073); // ecall
        assert_eq!(words[23], 0x0010_0073); // ebreak
        assert_eq!(words[24], 0x0000_8067); // jalr zero, ra, 0 (ret)
    }

    #[test]
    fn rv64_li64_materializes_all_64bit_edge_cases() {
        let cases: [u64; 15] = [
            0,
            1,
            u64::MAX,
            2047,
            2048,
            (-2048i64) as u64,
            (-2049i64) as u64,
            0x0000_0000_7FFF_F7FF,
            0x0000_0000_7FFF_F800,
            0x0000_0000_7FFF_FFFF,
            0x0000_0000_8000_0000,
            i64::MIN as u64,
            i64::MAX as u64,
            0x0123_4567_89AB_CDEF,
            0xDEAD_BEEF_CAFE_BABE,
        ];

        for &val in &cases {
            let mut asm = Rv64Asm::new();
            asm.li64(Rv64Reg::T0, val);
            let img = asm.finish(0).expect("li64 has no unresolved fixups");
            let got = eval_li64_sequence(&img.code, Rv64Reg::T0.enc());
            assert_eq!(
                got, val,
                "li64 mismatch for {val:#018x}: got {got:#018x}"
            );
        }
    }

    #[test]
    fn rv64_elf64_emission_and_structural_validation() {
        let module = sample_const_module(42);
        let elf = emit_elf64_riscv64(&module).expect("RV64 ELF64 emission must succeed");
        let info = validate_elf64_riscv64(&elf).expect("RV64 ELF64 must pass structural validation");

        assert_eq!(info.e_machine, EM_RISCV);
        assert_eq!(info.e_flags, EF_RISCV_FLOAT_ABI_DOUBLE);
        assert_eq!(info.entry_vaddr, ELF64_RV64_TEXT_VADDR);
        assert_eq!(info.phnum, 2);
        assert_eq!(info.text_file_offset, ELF64_RV64_TEXT_FILE_OFFSET);
        assert_eq!(info.text_vaddr, ELF64_RV64_TEXT_VADDR);
        assert_eq!(
            info.text_size,
            (elf.len() as u64) - ELF64_RV64_TEXT_FILE_OFFSET
        );

        // Verify `_start` sequence at 0x1000:
        // 0: jal ra, main (opcode 0x6F, rd=1)
        // 1: mv s1, a0
        // 2: jal ra, __gift_print_i64 (opcode 0x6F, rd=1)
        // 3: mv a0, s1
        // 4: addi a7, zero, 93 (SYS_exit)
        // 5: ecall
        // 6: ebreak
        let text = &elf[ELF64_RV64_TEXT_FILE_OFFSET as usize..];
        let words = decode_words(text);
        assert_eq!(words[0] & 0x7F, u32::from(OPCODE_JAL));
        assert_eq!((words[0] >> 7) & 0x1F, Rv64Reg::RA.enc());
        assert_eq!(words[2] & 0x7F, u32::from(OPCODE_JAL));
        assert_eq!((words[2] >> 7) & 0x1F, Rv64Reg::RA.enc());
        assert_eq!(words[4], 0x05D0_0893); // addi a7, zero, 93
        assert_eq!(words[5], 0x0000_0073); // ecall
        assert_eq!(words[6], 0x0010_0073); // ebreak

        // Corrupted e_machine must be rejected by validator.
        let mut bad = elf.clone();
        bad[18] = 62; // EM_X86_64
        bad[19] = 0;
        assert!(matches!(
            validate_elf64_riscv64(&bad),
            Err(Rv64Error::InvalidElf(_))
        ));
    }

    #[test]
    fn rv64_compiles_multi_function_branch_loop_and_phi() {
        let mut module = UpqModule::new("rv64_loop_call_test");
        module.intern_default_types();

        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let ext_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Function 2: `sum_to(n: i64) -> i64` using loop + Phi + Branch + Jump.
        let mut cfg_sum = CfgBuilder::new();
        let b_entry = cfg_sum.new_block();
        let b_loop = cfg_sum.new_block();
        let b_body = cfg_sum.new_block();
        let b_exit = cfg_sum.new_block();

        cfg_sum.switch_to_block(b_entry);
        let n_param = cfg_sum.emit(
            UpqNode::new(OpCode::Param, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = cfg_sum.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let one = cfg_sum.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg_sum.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, b_loop.0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // Reserve Phi nodes in b_loop (indices 4 and 5; backedge values are nodes 8 and 9).
        cfg_sum.switch_to_block(b_loop);
        let (phi_i_off, phi_i_len) = cfg_sum.push_ext_operands(&[b_entry.0, zero.raw(), b_body.0, 8]);
        let phi_i = cfg_sum.emit(
            UpqNode::new(
                OpCode::Phi,
                ext_meta,
                NodeFlags::EMPTY,
                phi_i_off,
                phi_i_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (phi_acc_off, phi_acc_len) =
            cfg_sum.push_ext_operands(&[b_entry.0, zero.raw(), b_body.0, 9]);
        let phi_acc = cfg_sum.emit(
            UpqNode::new(
                OpCode::Phi,
                ext_meta,
                NodeFlags::EMPTY,
                phi_acc_off,
                phi_acc_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = cfg_sum.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                NodeFlags::EMPTY,
                phi_i.raw(),
                n_param.raw(),
                CmpPred::LtS as u32,
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg_sum.emit(
            UpqNode::new(
                OpCode::Branch,
                inline_meta,
                term_flags,
                cond.raw(),
                b_body.0,
                b_exit.0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg_sum.switch_to_block(b_body);
        let next_i = cfg_sum.emit(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta,
                NodeFlags::EMPTY,
                phi_i.raw(),
                one.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let next_acc = cfg_sum.emit(
            UpqNode::new(
                OpCode::IAdd,
                inline_meta,
                NodeFlags::EMPTY,
                phi_acc.raw(),
                next_i.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(next_i.raw(), 8);
        assert_eq!(next_acc.raw(), 9);
        cfg_sum.emit(
            UpqNode::new(OpCode::Jump, inline_meta, term_flags, b_loop.0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg_sum.switch_to_block(b_exit);
        cfg_sum.emit(
            UpqNode::new(OpCode::Return, inline_meta, term_flags, phi_acc.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let sum_arena = cfg_sum.finish(2, 1);
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("sum_to"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(sum_arena);

        // Function 1: `main() -> i64` calls `sum_to(10)` and returns the result.
        let mut cfg_main = CfgBuilder::new();
        let m_entry = cfg_main.new_block();
        cfg_main.switch_to_block(m_entry);
        let ten = cfg_main.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                10,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let res = cfg_main.emit(
            UpqNode::new(
                OpCode::Call,
                inline_meta,
                NodeFlags::EMPTY,
                2,
                ten.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg_main.emit(
            UpqNode::new(OpCode::Return, inline_meta, term_flags, res.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let main_arena = cfg_main.finish(1, 1);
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
        module.functions.push(main_arena);
        module.entry_fn_id = Some(1);

        let compiled = compile_module_riscv64(&module).expect("RV64 multi-fn compilation");
        assert_eq!(compiled.entry_offset, 0);
        assert!(compiled.code.len().is_multiple_of(4));

        let elf = emit_elf64_riscv64(&module).expect("RV64 multi-fn ELF64 emission");
        let info = validate_elf64_riscv64(&elf).expect("RV64 multi-fn ELF64 validation");
        assert_eq!(info.e_machine, EM_RISCV);
        assert_eq!(info.e_flags, EF_RISCV_FLOAT_ABI_DOUBLE);
        assert!(info.text_size >= compiled.code.len() as u64);
    }

    #[test]
    fn rv64_pettis_hansen_cold_block_sinking_and_fallthrough_elision() {
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Cold trap block (b1_cold) sits between b0 and hot chain (b2_hot -> b3_exit).
        // Pettis-Hansen must sink b1_cold to the tail and elide redundant fall-through `JAL`s.
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        let b1_cold = cfg.new_block();
        let b2_hot = cfg.new_block();
        let b3_exit = cfg.new_block();

        cfg.switch_to_block(b0);
        let cond = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                term_meta,
                term_flags,
                cond.raw(),
                b2_hot.raw(),
                b1_cold.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.add_edge(b0, b1_cold);
        cfg.add_edge(b0, b2_hot);

        cfg.switch_to_block(b1_cold);
        cfg.emit(
            UpqNode::new(OpCode::Trap, term_meta, term_flags, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b2_hot);
        let val = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                42,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Jump, term_meta, term_flags, b3_exit.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.add_edge(b2_hot, b3_exit);

        cfg.switch_to_block(b3_exit);
        cfg.emit(
            UpqNode::new(OpCode::Return, term_meta, term_flags, val.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let ph_arena = cfg.finish(2, 1);
        let layout = plan_pettis_hansen_layout(&ph_arena);
        assert_eq!(layout.cold_blocks, vec![b1_cold.raw()]);
        assert_eq!(
            layout.ordered_blocks,
            vec![b0.raw(), b2_hot.raw(), b3_exit.raw(), b1_cold.raw()]
        );
        assert!(layout.fallthrough_edges >= 2);

        let mut ph_mod = UpqModule::new("rv64_pettis_hansen_demo");
        ph_mod.intern_default_types();
        ph_mod.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        ph_mod.functions.push(ph_arena.clone());
        ph_mod.entry_fn_id = Some(2);

        let mut ph_asm = Rv64Asm::new();
        let ph_fn_lbl = ph_asm.new_label();
        let ph_print_lbl = ph_asm.new_label();
        let ph_trap_lbl = ph_asm.new_label();
        let mut ph_fn_labels = BTreeMap::new();
        ph_fn_labels.insert(2, ph_fn_lbl);
        {
            let mut ctx = LowerCtx {
                asm: &mut ph_asm,
                module: &ph_mod,
                arena: &ph_arena,
                fn_labels: &ph_fn_labels,
                print_i64_label: ph_print_lbl,
                trap_label: ph_trap_lbl,
                block_labels: Vec::new(),
            };
            ctx.lower_function(ph_fn_lbl)
                .expect("RV64 Pettis-Hansen lowering must succeed");
        }

        // Only a single `JAL` (the cold jump to `b1_cold`) remains; both fall-through jumps
        // (b0->b2_hot and b2_hot->b3_exit) were elided.
        let jal_count = ph_asm
            .fixups
            .iter()
            .filter(|f| f.kind == Rv64FixupKind::JumpJ)
            .count();
        assert_eq!(jal_count, 1);
        assert_eq!(ph_asm.fixups.len(), 2);

        ph_asm.bind_label(ph_print_lbl);
        ph_asm.bind_label(ph_trap_lbl);
        let ph_img = ph_asm.finish(0).expect("RV64 fixups must resolve");
        let words = decode_words(&ph_img.code);

        // Cold `EBREAK` (0x0010_0073) must be emitted AFTER the hot `RET` (0x0000_8067) of `b3_exit`.
        let hot_ret_pos = words
            .iter()
            .position(|&w| w == 0x0000_8067)
            .expect("hot RET must be emitted");
        let cold_ebreak_pos = words
            .iter()
            .position(|&w| w == 0x0010_0073)
            .expect("cold EBREAK must be emitted");
        assert!(
            cold_ebreak_pos > hot_ret_pos,
            "cold trap EBREAK at word {cold_ebreak_pos} must appear after hot RET at word {hot_ret_pos}"
        );
    }
}
