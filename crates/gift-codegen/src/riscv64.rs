// SPDX-License-Identifier: MPL-2.0
//! Direct RISC-V 64-bit (`RV64IM`) machine-code encoder, `UpqModule`
//! compiler, Linux RV64 ELF64 executable emitter, and structural ELF64 validator.
//!
//! Emits fixed-width 32-bit little-endian `RV64IM` instructions targeting Linux
//! RISC-V 64-bit (`ECALL`, `a7 = 64` for `SYS_write`, `a7 = 93` for `SYS_exit`),
//! including `_start`, `__gift_trap`, `__gift_print_i64`, and full GPQ-SSA
//! function lowering from [`gift_ir::module::UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root (`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`).

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, Location};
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
/// ELF `e_flags` constant for RISC-V soft-float ABI (`EF_RISCV_FLOAT_ABI_SOFT`, integer-only).
pub const EF_RISCV_FLOAT_ABI_SOFT: u32 = 0x0000_0000;
/// ELF `e_flags` constant for RISC-V double-precision float ABI (`EF_RISCV_FLOAT_ABI_DOUBLE`).
pub const EF_RISCV_FLOAT_ABI_DOUBLE: u32 = 0x0000_0004;
/// Linux RISC-V 64-bit `SYS_write` syscall number (`a7 = 64`).
pub const LINUX_RV64_SYS_WRITE: i16 = 64;
/// Linux RISC-V 64-bit `SYS_exit` syscall number (`a7 = 93`).
pub const LINUX_RV64_SYS_EXIT: i16 = 93;
/// Linux RISC-V 64-bit `SYS_exit_group` syscall number (`a7 = 94`).
pub const LINUX_RV64_SYS_EXIT_GROUP: i16 = 94;

const ELF64_RV64_BSS_ARENA_SIZE: u64 = 0x1_0000;
const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EV_CURRENT: u32 = 1;

// RV64I / RV64M base 7-bit opcodes.
const OPCODE_LOAD: u8 = 0x03;
const OPCODE_OP_IMM: u8 = 0x13;
const OPCODE_AUIPC: u8 = 0x17;
const OPCODE_STORE: u8 = 0x23;
const OPCODE_OP: u8 = 0x33;
const OPCODE_LUI: u8 = 0x37;
const OPCODE_BRANCH: u8 = 0x63;
const OPCODE_JALR: u8 = 0x67;
const OPCODE_JAL: u8 = 0x6F;
const OPCODE_SYSTEM: u8 = 0x73;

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
                f.write_str("UpqModule has no entry_fn_id and no `main` function")
            }
            Self::MissingFunction(id) => {
                write!(f, "entry function fn_def_id={id} not found in module")
            }
            Self::InvalidArena(id) => write!(
                f,
                "UpqFunctionArena fn_def_id={id} failed structural validation"
            ),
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
            Self::OutOfBounds(m) | Self::UnresolvedCallee(m) | Self::InvalidElf(m) => {
                f.write_str(m)
            }
            Self::FrameTooLarge(bytes) => write!(
                f,
                "RV64 stack frame size {bytes} bytes exceeds encodable limit"
            ),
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

macro_rules! def_rv64_regs {
    ($($name:ident = $idx:expr, $doc:literal;)*) => {
        $(#[doc = $doc] pub const $name: Self = Self($idx);)*
    };
}

impl Rv64Reg {
    def_rv64_regs! {
        ZERO = 0,  "Hard-wired zero register `x0` (`zero`).";
        RA   = 1,  "Return address register `x1` (`ra`).";
        SP   = 2,  "Stack pointer register `x2` (`sp`).";
        GP   = 3,  "Global pointer register `x3` (`gp`).";
        TP   = 4,  "Thread pointer register `x4` (`tp`).";
        T0   = 5,  "Temporary register `x5` (`t0`).";
        T1   = 6,  "Temporary register `x6` (`t1`).";
        T2   = 7,  "Temporary register `x7` (`t2`).";
        S0   = 8,  "Saved register / frame pointer `x8` (`s0` / `fp`).";
        FP   = 8,  "Alias for frame pointer `x8` (`fp`).";
        S1   = 9,  "Saved register `x9` (`s1`).";
        A0   = 10, "Argument / return register `x10` (`a0`).";
        A1   = 11, "Argument / return register `x11` (`a1`).";
        A2   = 12, "Argument register `x12` (`a2`).";
        A3   = 13, "Argument register `x13` (`a3`).";
        A4   = 14, "Argument register `x14` (`a4`).";
        A5   = 15, "Argument register `x15` (`a5`).";
        A6   = 16, "Argument register `x16` (`a6`).";
        A7   = 17, "Argument / Linux syscall number register `x17` (`a7`).";
        T3   = 28, "Temporary register `x28` (`t3`).";
        T4   = 29, "Temporary register `x29` (`t4`).";
        T5   = 30, "Temporary register `x30` (`t5`).";
        T6   = 31, "Temporary register `x31` (`t6`).";
    }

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
    BranchB,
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
    /// Instruction byte offsets of `AUIPC + ADDI` pairs targeting the 64 KiB BSS aggregate arena.
    pub bss_fixups: Vec<usize>,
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
    bss_fixups: Vec<usize>,
}

macro_rules! rv64_emitters {
    (u: $($name:ident => $op:expr, $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self, rd: Rv64Reg, imm20: u32) {
            self.emit_u32(Self::encode_u($op, rd, imm20));
        })*
    };
    (i: $($name:ident => ($op:expr, $f3:expr), $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
            self.emit_u32(Self::encode_i($op, rd, $f3, rs1, imm12));
        })*
    };
    (r: $($name:ident => ($f3:expr, $f7:expr), $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self, rd: Rv64Reg, rs1: Rv64Reg, rs2: Rv64Reg) {
            self.emit_u32(Self::encode_r(OPCODE_OP, rd, $f3, rs1, rs2, $f7));
        })*
    };
    (s: $($name:ident => $f3:expr, $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self, rs2: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
            self.emit_u32(Self::encode_s(OPCODE_STORE, $f3, rs1, rs2, imm12));
        })*
    };
    (b: $($name:ident => $f3:expr, $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self, rs1: Rv64Reg, rs2: Rv64Reg, target: Rv64Label) {
            self.emit_fixup(Self::encode_b($f3, rs1, rs2, 0), target, Rv64FixupKind::BranchB);
        })*
    };
    (sys: $($name:ident => $imm:expr, $doc:literal;)*) => {
        $(#[doc = $doc] pub fn $name(&mut self) {
            self.emit_u32(Self::encode_i(OPCODE_SYSTEM, Rv64Reg::ZERO, 0, Rv64Reg::ZERO, $imm));
        })*
    };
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
    fn emit_fixup(&mut self, word: u32, target: Rv64Label, kind: Rv64FixupKind) {
        let inst_offset = self.code.len();
        self.emit_u32(word);
        self.fixups.push(Rv64Fixup {
            inst_offset,
            target,
            kind,
        });
    }

    #[inline]
    fn encode_r(op: u8, rd: Rv64Reg, f3: u8, rs1: Rv64Reg, rs2: Rv64Reg, f7: u8) -> u32 {
        ((u32::from(f7) & 0x7F) << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(f3) & 0x7) << 12)
            | (rd.enc() << 7)
            | (u32::from(op) & 0x7F)
    }

    #[inline]
    fn encode_i(op: u8, rd: Rv64Reg, f3: u8, rs1: Rv64Reg, imm12: i16) -> u32 {
        ((u32::from(imm12 as u16) & 0xFFF) << 20)
            | (rs1.enc() << 15)
            | ((u32::from(f3) & 0x7) << 12)
            | (rd.enc() << 7)
            | (u32::from(op) & 0x7F)
    }

    #[inline]
    fn encode_s(op: u8, f3: u8, rs1: Rv64Reg, rs2: Rv64Reg, imm12: i16) -> u32 {
        let imm = u32::from(imm12 as u16) & 0xFFF;
        ((imm >> 5) << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(f3) & 0x7) << 12)
            | ((imm & 0x1F) << 7)
            | (u32::from(op) & 0x7F)
    }

    #[inline]
    fn encode_u(op: u8, rd: Rv64Reg, imm20: u32) -> u32 {
        ((imm20 & 0xF_FFFF) << 12) | (rd.enc() << 7) | (u32::from(op) & 0x7F)
    }

    #[inline]
    fn encode_b(f3: u8, rs1: Rv64Reg, rs2: Rv64Reg, byte_offset: i32) -> u32 {
        let i = byte_offset as u32;
        (((i >> 12) & 1) << 31)
            | (((i >> 5) & 0x3F) << 25)
            | (rs2.enc() << 20)
            | (rs1.enc() << 15)
            | ((u32::from(f3) & 0x7) << 12)
            | (((i >> 1) & 0xF) << 8)
            | (((i >> 11) & 1) << 7)
            | u32::from(OPCODE_BRANCH)
    }

    #[inline]
    fn encode_j(rd: Rv64Reg, byte_offset: i32) -> u32 {
        let i = byte_offset as u32;
        (((i >> 20) & 1) << 31)
            | (((i >> 1) & 0x3FF) << 21)
            | (((i >> 11) & 1) << 20)
            | (((i >> 12) & 0xFF) << 12)
            | (rd.enc() << 7)
            | u32::from(OPCODE_JAL)
    }

    rv64_emitters! { u:
        lui   => OPCODE_LUI,   "`LUI rd, imm20` (20-bit upper immediate into `[31:12]`, sign-extended).";
        auipc => OPCODE_AUIPC, "`AUIPC rd, imm20` (adds sign-extended `imm20 << 12` to `PC`).";
    }
    rv64_emitters! { i:
        sltiu => (OPCODE_OP_IMM, 0b011), "`SLTIU rd, rs1, imm12` (`sltiu rd, rs1, 1` is `seqz`).";
        xori  => (OPCODE_OP_IMM, 0b100), "`XORI rd, rs1, imm12` (`xori rd, rs1, -1` is `not`).";
        ld    => (OPCODE_LOAD,   0b011), "`LD rd, imm12(rs1)` (load 64-bit doubleword).";
        jalr  => (OPCODE_JALR,   0b000), "`JALR rd, rs1, imm12` (`jalr(ZERO, RA, 0)` is `ret`).";
    }
    rv64_emitters! { r:
        add  => (0b000, 0x00), "`ADD rd, rs1, rs2`.";
        sub  => (0b000, 0x20), "`SUB rd, rs1, rs2`.";
        sll  => (0b001, 0x00), "`SLL rd, rs1, rs2` (shift left logical by low 6 bits of `rs2`).";
        slt  => (0b010, 0x00), "`SLT rd, rs1, rs2` (signed less-than).";
        sltu => (0b011, 0x00), "`SLTU rd, rs1, rs2` (unsigned less-than).";
        xor  => (0b100, 0x00), "`XOR rd, rs1, rs2`.";
        srl  => (0b101, 0x00), "`SRL rd, rs1, rs2` (shift right logical by low 6 bits of `rs2`).";
        sra  => (0b101, 0x20), "`SRA rd, rs1, rs2` (shift right arithmetic by low 6 bits of `rs2`).";
        or   => (0b110, 0x00), "`OR rd, rs1, rs2`.";
        and  => (0b111, 0x00), "`AND rd, rs1, rs2`.";
        mul  => (0b000, 0x01), "`MUL rd, rs1, rs2` (low 64 bits of 64x64 product).";
        div  => (0b100, 0x01), "`DIV rd, rs1, rs2` (signed 64-bit division).";
        divu => (0b101, 0x01), "`DIVU rd, rs1, rs2` (unsigned 64-bit division).";
        rem  => (0b110, 0x01), "`REM rd, rs1, rs2` (signed 64-bit remainder).";
        remu => (0b111, 0x01), "`REMU rd, rs1, rs2` (unsigned 64-bit remainder).";
    }
    rv64_emitters! { s:
        sd => 0b011, "`SD rs2, imm12(rs1)` (store 64-bit doubleword `rs2` into `[rs1 + imm12]`).";
        sb => 0b000, "`SB rs2, imm12(rs1)` (store low byte of `rs2` into `[rs1 + imm12]`).";
    }
    rv64_emitters! { b:
        beq  => 0b000, "`BEQ rs1, rs2, target` (branch if equal, `±4 KiB`).";
        bne  => 0b001, "`BNE rs1, rs2, target` (branch if not equal, `±4 KiB`).";
        blt  => 0b100, "`BLT rs1, rs2, target` (branch if signed less-than, `±4 KiB`).";
        bge  => 0b101, "`BGE rs1, rs2, target` (branch if signed greater-or-equal, `±4 KiB`).";
        bltu => 0b110, "`BLTU rs1, rs2, target` (branch if unsigned less-than, `±4 KiB`).";
        bgeu => 0b111, "`BGEU rs1, rs2, target` (branch if unsigned greater-or-equal, `±4 KiB`).";
    }
    rv64_emitters! { sys:
        ecall  => 0, "`ECALL` (`0x0000_0073`) — Linux RISC-V system call.";
        ebreak => 1, "`EBREAK` (`0x0010_0073`) — deterministic hardware breakpoint / trap.";
    }

    /// Emits `SLLI rd, rs1, shamt` (RV64I 6-bit shift left logical immediate, `0..=63`).
    pub fn slli(&mut self, rd: Rv64Reg, rs1: Rv64Reg, shamt: u8) {
        self.emit_u32(Self::encode_i(
            OPCODE_OP_IMM,
            rd,
            0b001,
            rs1,
            i16::from(shamt & 0x3F),
        ));
    }

    /// Emits `SRLI rd, rs1, shamt` (RV64I 6-bit shift right logical immediate, `0..=63`).
    pub fn srli(&mut self, rd: Rv64Reg, rs1: Rv64Reg, shamt: u8) {
        self.emit_u32(Self::encode_i(
            OPCODE_OP_IMM,
            rd,
            0b101,
            rs1,
            i16::from(shamt & 0x3F),
        ));
    }

    /// Emits `SRAI rd, rs1, shamt` (RV64I 6-bit shift right arithmetic immediate, `0..=63`).
    pub fn srai(&mut self, rd: Rv64Reg, rs1: Rv64Reg, shamt: u8) {
        self.emit_u32(Self::encode_i(
            OPCODE_OP_IMM,
            rd,
            0b101,
            rs1,
            0x0400 | i16::from(shamt & 0x3F),
        ));
    }

    /// Emits `JAL rd, target` (PC-relative jump-and-link with label fixup, `±1 MiB`).
    pub fn jal(&mut self, rd: Rv64Reg, target: Rv64Label) {
        self.emit_fixup(Self::encode_j(rd, 0), target, Rv64FixupKind::JumpJ);
    }

    /// Emits `RET` (`jalr zero, ra, 0`).
    pub fn ret(&mut self) {
        self.jalr(Rv64Reg::ZERO, Rv64Reg::RA, 0);
    }

    /// Emits `ADDI rd, rs1, imm12` (signed 12-bit `-2048..=2047`), eliding redundant `ADDI rd, rd, 0` self-moves.
    pub fn addi(&mut self, rd: Rv64Reg, rs1: Rv64Reg, imm12: i16) {
        if !(rd == rs1 && imm12 == 0) {
            self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b000, rs1, imm12));
        }
    }

    /// Emits `MV rd, rs` (`addi rd, rs, 0`), eliding redundant `MV rd, rd` self-moves.
    pub fn mv(&mut self, rd: Rv64Reg, rs: Rv64Reg) {
        if rd != rs {
            self.addi(rd, rs, 0);
        }
    }

    /// Materializes an exact 64-bit integer immediate `val` into `rd` using `RV64I` instructions.
    pub fn li64(&mut self, rd: Rv64Reg, val: u64) {
        let signed = val as i64;
        if (-2048..=2047).contains(&signed) {
            self.addi(rd, Rv64Reg::ZERO, signed as i16);
            return;
        }
        if (-(1i64 << 31)..=((1i64 << 31) - 2049)).contains(&signed) {
            let lo = ((signed << 52) >> 52) as i16;
            self.lui(rd, ((signed - i64::from(lo)) >> 12) as u32 & 0xF_FFFF);
            if lo != 0 {
                self.addi(rd, rd, lo);
            }
            return;
        }
        // val == (((((r3 << 12) + c2) << 12) + c1) << 12) + c0 (mod 2^64).
        let (mut chunks, mut rem) = ([0i16; 3], val);
        for c in &mut chunks {
            let lo = (((rem as i64) << 52) >> 52) as i16;
            *c = lo;
            rem = rem.wrapping_sub(lo as i64 as u64) >> 12;
        }
        self.li64(rd, (((rem as i64) << 36) >> 36) as u64);
        for &c in chunks.iter().rev() {
            self.slli(rd, rd, 12);
            if c != 0 {
                self.addi(rd, rd, c);
            }
        }
    }

    fn mem_at(&mut self, reg: Rv64Reg, base: Rv64Reg, disp: i64, scratch: Rv64Reg, is_load: bool) {
        let (b, off) = if (-2048..=2047).contains(&disp) {
            (base, disp as i16)
        } else {
            self.li64(scratch, disp as u64);
            self.add(scratch, base, scratch);
            (scratch, 0)
        };
        if is_load {
            self.ld(reg, b, off);
        } else {
            self.sd(reg, b, off);
        }
    }

    /// Loads `rd` from a frame-relative stack slot at `[s0 + disp]`, using `t6` as scratch if needed.
    pub fn ld_fp_slot(&mut self, rd: Rv64Reg, disp: i32) {
        self.mem_at(rd, Rv64Reg::S0, i64::from(disp), Rv64Reg::T6, true);
    }

    /// Stores `rs` into a frame-relative stack slot at `[s0 + disp]`, using `t6` as scratch if needed.
    pub fn sd_fp_slot(&mut self, rs: Rv64Reg, disp: i32) {
        self.mem_at(rs, Rv64Reg::S0, i64::from(disp), Rv64Reg::T6, false);
    }

    /// Stores `rs` into `[sp + disp]`, using `t6` as scratch if `disp` exceeds signed 12-bit range.
    pub fn sd_sp_slot(&mut self, rs: Rv64Reg, disp: i32) {
        self.mem_at(rs, Rv64Reg::SP, i64::from(disp), Rv64Reg::T6, false);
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

    fn emit_frame_prologue(&mut self, base_frame: i16, extra_body: u32) {
        use Rv64Reg as R;
        self.addi(R::SP, R::SP, -base_frame);
        self.sd(R::RA, R::SP, base_frame - 8);
        self.sd(R::S0, R::SP, base_frame - 16);
        self.addi(R::S0, R::SP, base_frame);
        self.sub_sp(extra_body);
    }

    fn emit_frame_restore(&mut self, base_frame: i16, reset_sp_from_s0: bool) {
        use Rv64Reg as R;
        if reset_sp_from_s0 {
            self.addi(R::SP, R::S0, -base_frame);
        }
        self.ld(R::RA, R::SP, base_frame - 8);
        self.ld(R::S0, R::SP, base_frame - 16);
        self.addi(R::SP, R::SP, base_frame);
    }

    /// Emits a placeholder `AUIPC rd, 0; ADDI rd, rd, 0` pair for BSS aggregate-arena relocation.
    /// Encodes the `ADDI` placeholder directly so `addi`'s self-move elision cannot drop the 4-byte slot.
    pub fn load_bss_addr(&mut self, rd: Rv64Reg) {
        self.bss_fixups.push(self.code.len());
        self.auipc(rd, 0);
        self.emit_u32(Self::encode_i(OPCODE_OP_IMM, rd, 0b000, rd, 0));
    }

    fn emit_frame_epilogue(&mut self, base_frame: i16, reset_sp_from_s0: bool) {
        self.emit_frame_restore(base_frame, reset_sp_from_s0);
        self.ret();
    }

    /// Resolves all PC-relative branch and jump fixups (eliding fall-through `JAL x0, +4`)
    /// and returns a [`CompiledRv64`] image.
    ///
    /// # Errors
    ///
    /// Returns [`Rv64Error::UnboundLabel`] if a branch or jump targets an unbound label, or
    /// [`Rv64Error::BranchOutOfRange`] if a displacement exceeds the `B`- or `J`-type range.
    pub fn finish(mut self, mut entry_offset: usize) -> Result<CompiledRv64, Rv64Error> {
        for fixup in &self.fixups {
            if self
                .labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .is_none()
            {
                return Err(Rv64Error::UnboundLabel(fixup.target.0));
            }
        }

        // Peephole cleanup: elide redundant fall-through `JAL x0, +4` unconditional jumps.
        loop {
            let mut drops: Vec<usize> = self
                .fixups
                .iter()
                .filter(|f| {
                    f.kind == Rv64FixupKind::JumpJ
                        && ((read_u32_le(&self.code, f.inst_offset) >> 7) & 0x1F)
                            == Rv64Reg::ZERO.enc()
                        && self.labels[f.target.0 as usize] == Some(f.inst_offset + 4)
                })
                .map(|f| f.inst_offset)
                .collect();
            if drops.is_empty() {
                break;
            }
            drops.sort_unstable();
            drops.dedup();

            let mut new_code = Vec::with_capacity(self.code.len() - drops.len() * 4);
            for (i, chunk) in self.code.as_chunks::<4>().0.iter().enumerate() {
                if drops.binary_search(&(i * 4)).is_err() {
                    new_code.extend_from_slice(chunk);
                }
            }
            self.code = new_code;

            let shift = |pos: usize| pos - drops.partition_point(|&d| d < pos) * 4;
            entry_offset = shift(entry_offset);
            for pos in self.labels.iter_mut().flatten() {
                *pos = shift(*pos);
            }
            self.fixups
                .retain(|f| drops.binary_search(&f.inst_offset).is_err());
            for f in &mut self.fixups {
                f.inst_offset = shift(f.inst_offset);
            }
            for b in &mut self.bss_fixups {
                *b = shift(*b);
            }
        }

        for fixup in &self.fixups {
            let target_off = self
                .labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .ok_or(Rv64Error::UnboundLabel(fixup.target.0))?;
            let idx = fixup.inst_offset;
            let delta_bytes = (target_off as isize) - (idx as isize);
            let (lo, hi) = match fixup.kind {
                Rv64FixupKind::BranchB => (-4096, 4094),
                Rv64FixupKind::JumpJ => (-1_048_576, 1_048_574),
            };
            if !(lo..=hi).contains(&delta_bytes) || (delta_bytes & 1) != 0 {
                return Err(Rv64Error::BranchOutOfRange {
                    at_offset: idx,
                    delta_bytes,
                });
            }
            let orig = read_u32_le(&self.code, idx);
            let patched = match fixup.kind {
                Rv64FixupKind::BranchB => Self::encode_b(
                    ((orig >> 12) & 0x7) as u8,
                    Rv64Reg::from_index(((orig >> 15) & 0x1F) as u8),
                    Rv64Reg::from_index(((orig >> 20) & 0x1F) as u8),
                    delta_bytes as i32,
                ),
                Rv64FixupKind::JumpJ => Self::encode_j(
                    Rv64Reg::from_index(((orig >> 7) & 0x1F) as u8),
                    delta_bytes as i32,
                ),
            };
            self.code[idx..idx + 4].copy_from_slice(&patched.to_le_bytes());
        }
        Ok(CompiledRv64 {
            code: self.code,
            entry_offset,
            bss_fixups: self.bss_fixups,
        })
    }
}

/// Compiles a complete [`UpqModule`] into executable Linux `RV64IM` machine code.
///
/// # Errors
///
/// Returns [`Rv64Error`] if entry resolution, arena validation, instruction lowering, or
/// branch/jump fixup resolution fails.
pub fn compile_module_riscv64(module: &UpqModule) -> Result<CompiledRv64, Rv64Error> {
    let entry_fn_id = resolve_entry_fn_id(module)?;
    let mut asm = Rv64Asm::new();
    let (trap_label, print_i64_label) = (asm.new_label(), asm.new_label());
    let fn_labels: BTreeMap<u64, Rv64Label> = module
        .functions
        .iter()
        .map(|a| (a.fn_def_id, asm.new_label()))
        .collect();
    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or(Rv64Error::MissingFunction(entry_fn_id))?;

    let entry_offset = asm.offset();
    emit_start_stub(&mut asm, main_label, print_i64_label);
    asm.bind_label(trap_label);
    asm.ebreak();
    emit_print_i64(&mut asm, print_i64_label);

    for arena in &module.functions {
        LowerCtx::new(
            &mut asm,
            module,
            arena,
            &fn_labels,
            print_i64_label,
            trap_label,
        )
        .lower_function(fn_labels[&arena.fn_def_id])?;
    }
    asm.finish(entry_offset)
}

const fn align_up_u64(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

#[allow(clippy::too_many_arguments)]
fn push_phdr(
    out: &mut Vec<u8>,
    ty: u32,
    flags: u32,
    off: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
) {
    for v in [ty, flags] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [off, vaddr, vaddr, filesz, memsz, align] {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Emits a complete Linux RISC-V 64-bit ELF64 executable (`EM_RISCV = 243`) from `image`.
#[must_use]
pub fn emit_elf64_riscv64_from_image(image: &CompiledRv64) -> Vec<u8> {
    let mut code = image.code.clone();
    let code_len = code.len() as u64;
    let has_bss = !image.bss_fixups.is_empty();
    let phnum: u16 = if has_bss { 3 } else { 2 };
    let bss_vaddr = align_up_u64(
        ELF64_RV64_TEXT_VADDR + code_len.max(1),
        ELF64_RV64_PAGE_ALIGN,
    );
    for &inst_offset in &image.bss_fixups {
        if inst_offset + 8 <= code.len() {
            let rd = Rv64Reg::from_index(((read_u32_le(&code, inst_offset) >> 7) & 0x1F) as u8);
            let delta = (bss_vaddr as i64) - ((ELF64_RV64_TEXT_VADDR + inst_offset as u64) as i64);
            let lo12 = ((delta << 52) >> 52) as i16;
            let hi20 = (((delta - i64::from(lo12)) >> 12) as u32) & 0xF_FFFF;
            code[inst_offset..inst_offset + 4]
                .copy_from_slice(&Rv64Asm::encode_u(OPCODE_AUIPC, rd, hi20).to_le_bytes());
            code[inst_offset + 4..inst_offset + 8].copy_from_slice(
                &Rv64Asm::encode_i(OPCODE_OP_IMM, rd, 0b000, rd, lo12).to_le_bytes(),
            );
        }
    }
    let entry_vaddr = ELF64_RV64_TEXT_VADDR + (image.entry_offset as u64);
    let mut out = Vec::with_capacity((ELF64_RV64_TEXT_FILE_OFFSET as usize) + code.len());

    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for v in [ET_EXEC, EM_RISCV] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&EV_CURRENT.to_le_bytes());
    for v in [entry_vaddr, u64::from(ELF64_RV64_EHDR_SIZE), 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&EF_RISCV_FLOAT_ABI_SOFT.to_le_bytes());
    for v in [ELF64_RV64_EHDR_SIZE, ELF64_RV64_PHDR_SIZE, phnum, 0, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }

    push_phdr(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        ELF64_RV64_TEXT_FILE_OFFSET,
        ELF64_RV64_TEXT_VADDR,
        code_len,
        code_len,
        ELF64_RV64_PAGE_ALIGN,
    );
    if has_bss {
        push_phdr(
            &mut out,
            PT_LOAD,
            PF_R | PF_W,
            0,
            bss_vaddr,
            0,
            ELF64_RV64_BSS_ARENA_SIZE,
            ELF64_RV64_PAGE_ALIGN,
        );
    }
    push_phdr(&mut out, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 0, 16);

    out.resize(ELF64_RV64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&code);
    out
}

/// Compiles `module` for Linux RISC-V 64-bit and emits a complete ELF64 (`EM_RISCV`) binary.
///
/// # Errors
///
/// Propagates any [`Rv64Error`] returned by [`compile_module_riscv64`].
pub fn emit_elf64_riscv64(module: &UpqModule) -> Result<Vec<u8>, Rv64Error> {
    Ok(emit_elf64_riscv64_from_image(&compile_module_riscv64(
        module,
    )?))
}

#[inline]
fn elf_err(msg: impl Into<String>) -> Rv64Error {
    Rv64Error::InvalidElf(msg.into())
}

/// Validates a Linux RISC-V 64-bit ELF64 executable image structurally.
///
/// # Errors
///
/// Returns [`Rv64Error::InvalidElf`] if the buffer is truncated or violates ELF64 `EM_RISCV`
/// header, program-header, segment-alignment, or entry-point invariants.
pub fn validate_elf64_riscv64(bytes: &[u8]) -> Result<Rv64ElfInfo, Rv64Error> {
    if bytes.len() < usize::from(ELF64_RV64_EHDR_SIZE) {
        return Err(elf_err(format!(
            "ELF64 image too short: {} bytes (minimum 64)",
            bytes.len()
        )));
    }
    if &bytes[0..4] != b"\x7FELF" {
        return Err(elf_err("invalid ELF magic header"));
    }
    for &(idx, exp, name) in &[
        (4, 2, "ELFCLASS64"),
        (5, 1, "ELFDATA2LSB"),
        (6, 1, "EI_VERSION"),
    ] {
        if bytes[idx] != exp {
            return Err(elf_err(format!(
                "expected {name} ({exp}), found {}",
                bytes[idx]
            )));
        }
    }

    let (e_type, e_machine, e_version) = (
        read_u16_le(bytes, 16),
        read_u16_le(bytes, 18),
        read_u32_le(bytes, 20),
    );
    let (entry_vaddr, e_phoff, e_flags) = (
        read_u64_le(bytes, 24),
        read_u64_le(bytes, 32),
        read_u32_le(bytes, 48),
    );
    let (e_ehsize, e_phentsize, phnum) = (
        read_u16_le(bytes, 52),
        read_u16_le(bytes, 54),
        read_u16_le(bytes, 56),
    );
    for &(got, exp, name) in &[
        (u32::from(e_type), u32::from(ET_EXEC), "ET_EXEC"),
        (u32::from(e_machine), u32::from(EM_RISCV), "EM_RISCV"),
        (e_version, EV_CURRENT, "EV_CURRENT"),
        (
            u32::from(e_ehsize),
            u32::from(ELF64_RV64_EHDR_SIZE),
            "e_ehsize",
        ),
        (
            u32::from(e_phentsize),
            u32::from(ELF64_RV64_PHDR_SIZE),
            "e_phentsize",
        ),
    ] {
        if got != exp {
            return Err(elf_err(format!("expected {name} ({exp}), found {got}")));
        }
    }
    if phnum == 0 {
        return Err(elf_err("ELF64 executable has zero program headers"));
    }

    let ph_table_end = u64::from(phnum)
        .checked_mul(u64::from(e_phentsize))
        .and_then(|sz| e_phoff.checked_add(sz))
        .ok_or_else(|| elf_err("program header table overflow"))?;
    if ph_table_end > (bytes.len() as u64) {
        return Err(elf_err(format!(
            "program header table ends at {ph_table_end:#x}, past file length {:#x}",
            bytes.len()
        )));
    }

    let mut exec_seg = None;
    for i in 0..usize::from(phnum) {
        let off = (e_phoff as usize) + i * usize::from(e_phentsize);
        let (p_type, p_flags) = (read_u32_le(bytes, off), read_u32_le(bytes, off + 4));
        if p_type != PT_LOAD {
            continue;
        }
        let (p_offset, p_vaddr) = (read_u64_le(bytes, off + 8), read_u64_le(bytes, off + 16));
        let (p_filesz, p_memsz) = (read_u64_le(bytes, off + 32), read_u64_le(bytes, off + 40));
        let seg_end = p_offset
            .checked_add(p_filesz)
            .ok_or_else(|| elf_err("PT_LOAD offset overflow"))?;
        if seg_end > (bytes.len() as u64) {
            return Err(elf_err(format!(
                "PT_LOAD segment ends at {seg_end:#x}, past file length {:#x}",
                bytes.len()
            )));
        }
        if p_memsz < p_filesz {
            return Err(elf_err(format!(
                "PT_LOAD p_memsz ({p_memsz}) < p_filesz ({p_filesz})"
            )));
        }
        if (p_flags & (PF_R | PF_X)) == (PF_R | PF_X) {
            if p_filesz == 0 || !p_filesz.is_multiple_of(4) {
                return Err(elf_err(format!(
                    "executable RV64 PT_LOAD size ({p_filesz}) must be non-zero and 4-byte aligned"
                )));
            }
            exec_seg = Some((p_offset, p_vaddr, p_filesz));
        }
    }

    let (text_file_offset, text_vaddr, text_size) =
        exec_seg.ok_or_else(|| elf_err("no executable PF_R|PF_X PT_LOAD segment found"))?;
    let text_vaddr_end = text_vaddr
        .checked_add(text_size)
        .ok_or_else(|| elf_err("executable segment vaddr overflow"))?;
    if !(text_vaddr..text_vaddr_end).contains(&entry_vaddr)
        || !(entry_vaddr - text_vaddr).is_multiple_of(4)
    {
        return Err(elf_err(format!(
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
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap_or([0; 8]))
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

/// Emits `_start`: calls `main`, prints decimal result via `__gift_print_i64`, and exits via `SYS_exit_group`.
fn emit_start_stub(asm: &mut Rv64Asm, main_label: Rv64Label, print_i64_label: Rv64Label) {
    use Rv64Reg as R;
    asm.jal(R::RA, main_label);
    asm.mv(R::S1, R::A0);
    asm.jal(R::RA, print_i64_label);
    asm.mv(R::A0, R::S1);
    asm.addi(R::A7, R::ZERO, LINUX_RV64_SYS_EXIT_GROUP);
    asm.ecall();
    asm.ebreak();
}

/// Emits `__gift_print_i64(a0: i64)`: prints signed 64-bit decimal + `'\n'` via `SYS_write`.
fn emit_print_i64(asm: &mut Rv64Asm, label: Rv64Label) {
    use Rv64Reg as R;
    asm.bind_label(label);
    asm.emit_frame_prologue(64, 0);

    // t0 = sp + 47 (backward write cursor); store trailing '\n'.
    asm.addi(R::T0, R::SP, 47);
    asm.addi(R::T4, R::ZERO, i16::from(b'\n'));
    asm.sb(R::T4, R::T0, 0);

    // Track sign in t1 (0 = non-negative, 1 = negative); negate a0 if < 0.
    let non_neg = asm.new_label();
    asm.addi(R::T1, R::ZERO, 0);
    asm.bge(R::A0, R::ZERO, non_neg);
    asm.addi(R::T1, R::ZERO, 1);
    asm.sub(R::A0, R::ZERO, R::A0);
    asm.bind_label(non_neg);

    // Extract base-10 digits in reverse using unsigned division by 10.
    let digit_loop = asm.new_label();
    asm.addi(R::T2, R::ZERO, 10);
    asm.bind_label(digit_loop);
    asm.divu(R::T3, R::A0, R::T2);
    asm.remu(R::T4, R::A0, R::T2);
    asm.addi(R::T4, R::T4, i16::from(b'0'));
    asm.addi(R::T0, R::T0, -1);
    asm.sb(R::T4, R::T0, 0);
    asm.mv(R::A0, R::T3);
    asm.bne(R::A0, R::ZERO, digit_loop);

    // Prepend '-' if negative.
    let sign_done = asm.new_label();
    asm.beq(R::T1, R::ZERO, sign_done);
    asm.addi(R::T0, R::T0, -1);
    asm.addi(R::T4, R::ZERO, i16::from(b'-'));
    asm.sb(R::T4, R::T0, 0);
    asm.bind_label(sign_done);

    // Linux RV64 SYS_write(fd=1, buf=t0, len=(sp+48)-t0), a7=64.
    asm.addi(R::T3, R::SP, 48);
    asm.sub(R::A2, R::T3, R::T0);
    asm.mv(R::A1, R::T0);
    asm.addi(R::A0, R::ZERO, 1);
    asm.addi(R::A7, R::ZERO, LINUX_RV64_SYS_WRITE);
    asm.ecall();

    asm.addi(R::A0, R::ZERO, 0);
    asm.emit_frame_epilogue(64, false);
}

#[inline]
const fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

/// Frame-pointer (`s0`) displacement for SSA node `node_idx` (local slots start at `[s0 - 24]`).
#[inline]
fn slot_disp(node_idx: usize) -> Result<i32, Rv64Error> {
    let offset = node_idx
        .checked_add(3)
        .and_then(|n| n.checked_mul(8))
        .ok_or(Rv64Error::FrameTooLarge(usize::MAX))?;
    Ok(-i32::try_from(offset).map_err(|_| Rv64Error::FrameTooLarge(offset))?)
}

/// Declarative table mapping pure RV64IM binary UPQ opcodes to `(funct3, funct7)`.
const BINARY_R_TABLE: &[(OpCode, u8, u8)] = &[
    (OpCode::IAdd, 0b000, 0x00),
    (OpCode::ISub, 0b000, 0x20),
    (OpCode::IMul, 0b000, 0x01),
    (OpCode::BitAnd, 0b111, 0x00),
    (OpCode::BitOr, 0b110, 0x00),
    (OpCode::BitXor, 0b100, 0x00),
    (OpCode::Shl, 0b001, 0x00),
    (OpCode::ShrU, 0b101, 0x00),
    (OpCode::ShrS, 0b101, 0x20),
];

#[inline]
fn binary_r_encoding(op: OpCode) -> Option<(u8, u8)> {
    BINARY_R_TABLE
        .iter()
        .find(|&&(k, _, _)| k == op)
        .map(|&(_, f3, f7)| (f3, f7))
}

/// Declarative RV64M division/remainder `funct3` lookup table (fail-closed, zero catchall).
const DIV_REM_F3_TABLE: &[(OpCode, u8)] = &[
    (OpCode::IDivS, 0b100),
    (OpCode::IDivU, 0b101),
    (OpCode::IRemS, 0b110),
    (OpCode::IRemU, 0b111),
];

#[inline]
fn div_rem_f3(op: OpCode) -> Option<u8> {
    DIV_REM_F3_TABLE
        .iter()
        .find(|&&(k, _)| k == op)
        .map(|&(_, f3)| f3)
}

/// Declarative RV64 comparison predicate specification unifying inversion, B-type branch, and SLT/SLTU materialization.
#[derive(Copy, Clone)]
struct CmpSpec {
    inv: CmpPred,
    br_f3: u8,
    br_swap: bool,
    set_unsigned: bool,
    set_swap: bool,
    set_inv: bool,
}

#[inline]
const fn cmp_spec(pred: CmpPred) -> CmpSpec {
    use CmpPred as P;
    const fn s(
        inv: P,
        br_f3: u8,
        br_swap: bool,
        set_unsigned: bool,
        set_swap: bool,
        set_inv: bool,
    ) -> CmpSpec {
        CmpSpec {
            inv,
            br_f3,
            br_swap,
            set_unsigned,
            set_swap,
            set_inv,
        }
    }
    match pred {
        P::Eq => s(P::Ne, 0b000, false, false, false, false),
        P::Ne => s(P::Eq, 0b001, false, false, false, false),
        P::LtS => s(P::GeS, 0b100, false, false, false, false),
        P::GeS => s(P::LtS, 0b101, false, false, false, true),
        P::GtS => s(P::LeS, 0b100, true, false, true, false),
        P::LeS => s(P::GtS, 0b101, true, false, true, true),
        P::LtU => s(P::GeU, 0b110, false, true, false, false),
        P::GeU => s(P::LtU, 0b111, false, true, false, true),
        P::GtU => s(P::LeU, 0b110, true, true, true, false),
        P::LeU => s(P::GtU, 0b111, true, true, true, true),
    }
}

#[inline]
fn const_int_val(arena: &UpqFunctionArena, mutated_slots: &[bool], operand: u32) -> Option<i64> {
    let idx = operand as usize;
    let node = arena.nodes.get(idx)?;
    (!mutated_slots[idx] && node.opcode() == Some(OpCode::ConstInt))
        .then(|| node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64)
}

/// Returns `Some(k)` (`k` in `1..63`) when `val` is an exact positive power of two `2^k`.
#[inline]
fn pow2_shift_amount(val: i64) -> Option<u8> {
    if val > 1 && (val as u64).is_power_of_two() {
        let k = (val as u64).trailing_zeros() as u8;
        if (1..63).contains(&k) {
            return Some(k);
        }
    }
    None
}

#[inline]
fn phi_pairs(arena: &UpqFunctionArena, node: UpqNode) -> Option<&[[u32; 2]]> {
    matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        .then(|| arena.ext_slice(node.a, node.b))
        .flatten()
        .map(|s| s.as_chunks::<2>().0)
}

fn extract_call_args(
    arena: &UpqFunctionArena,
    module: &UpqModule,
    node: UpqNode,
) -> Result<Vec<u32>, Rv64Error> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena
            .ext_slice(node.b, node.c)
            .ok_or_else(|| {
                Rv64Error::OutOfBounds(format!(
                    "Call ext_operands slice ({}, {}) out of bounds",
                    node.b, node.c
                ))
            })
            .map(<[u32]>::to_vec),
        _ => {
            let expected = module
                .find_sig_by_id(u64::from(node.a))
                .map_or(0, |s| s.param_count as usize);
            Ok([node.b, node.c]
                .into_iter()
                .take(expected)
                .filter(|&id| id != NodeId::NONE.raw())
                .collect())
        }
    }
}

/// Visits every SSA operand referenced by `node`, returning `false` if an aggregate `ExtSlice` is out of bounds.
fn visit_node_operands(
    arena: &UpqFunctionArena,
    module: Option<&UpqModule>,
    node: UpqNode,
    mut f: impl FnMut(u32),
) -> bool {
    let Some(op) = node.opcode() else { return true };
    match op {
        OpCode::Phi => {
            if let Some(pairs) = phi_pairs(arena, node) {
                for c in pairs {
                    f(c[1]);
                }
            }
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::IDivU
        | OpCode::IRemU
        | OpCode::ICmp
        | OpCode::Store => {
            f(node.a);
            f(node.b);
        }
        OpCode::INeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::Dup
        | OpCode::StructProj
        | OpCode::TupleProj
        | OpCode::FieldAddr
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::Assert
        | OpCode::Branch => f(node.a),
        OpCode::IndexAddr | OpCode::SliceNew | OpCode::SliceGet | OpCode::MemCopy => {
            f(node.a);
            f(node.b);
        }
        OpCode::StructNew | OpCode::TupleNew | OpCode::ArrayNew | OpCode::EnumNew => {
            let Ok(fields) = crate::backend_common::decode_agg_or_enum_operands(arena, node, op)
            else {
                return false;
            };
            for id in fields {
                f(id);
            }
        }
        OpCode::Select | OpCode::CtSelect | OpCode::SliceSet => {
            f(node.a);
            f(node.b);
            f(node.c);
        }
        OpCode::Call | OpCode::TailCall => {
            if let Some(m) = module
                && let Ok(args) = extract_call_args(arena, m, node)
            {
                for id in args {
                    f(id);
                }
            }
        }
        OpCode::Return if node.a != NodeId::NONE.raw() => f(node.a),
        _ => {}
    }
    true
}

/// Per-function fusion plan for native B-type compare-branch fusion, `ADDI` immediate fusion,
/// power-of-two `IMul -> SLLI` strength reduction, and immediate-only constant elision.
#[derive(Debug, Default)]
struct FusionPlan {
    skip_node: Vec<bool>,
    fused_branch_cmp: Vec<Option<usize>>,
    fused_addi: Vec<Option<(u32, i16)>>,
    fused_slli: Vec<Option<(u32, u8)>>,
    mutated_slots: Vec<bool>,
}

impl FusionPlan {
    fn build(arena: &UpqFunctionArena, module: &UpqModule) -> Self {
        let node_count = arena.nodes.len();
        let mut mutated_slots = vec![false; node_count];
        let mut total_uses = vec![0u32; node_count];

        for &node in &arena.nodes {
            if node.opcode() == Some(OpCode::Store) && (node.a as usize) < node_count {
                mutated_slots[node.a as usize] = true;
            }
            visit_node_operands(arena, Some(module), node, |id| {
                if let Some(u) = total_uses.get_mut(id as usize) {
                    *u = u.saturating_add(1);
                }
            });
        }

        let mut node_block = vec![
            if arena.block_spans.is_empty() {
                Some(0)
            } else {
                None
            };
            node_count
        ];
        for (blk_idx, span) in arena.block_spans.iter().enumerate() {
            let start = span.node_start as usize;
            let end = start.saturating_add(span.node_len as usize).min(node_count);
            node_block[start..end].fill(Some(blk_idx));
        }

        let mut skip_node = vec![false; node_count];
        let mut fused_branch_cmp = vec![None; node_count];
        let mut fused_addi = vec![None; node_count];
        let mut fused_slli = vec![None; node_count];
        let mut fused_imm_uses = vec![0u32; node_count];
        let mut bump_imm = |id: u32| {
            let idx = id as usize;
            fused_imm_uses[idx] = fused_imm_uses[idx].saturating_add(1);
        };

        for (idx, &node) in arena.nodes.iter().enumerate() {
            match node.opcode() {
                Some(OpCode::Branch) => {
                    let cmp_idx = node.a as usize;
                    if cmp_idx < idx
                        && node_block[cmp_idx].is_some()
                        && node_block[cmp_idx] == node_block[idx]
                        && total_uses[cmp_idx] == 1
                        && !mutated_slots[cmp_idx]
                    {
                        let cmp_node = arena.nodes[cmp_idx];
                        let (a_idx, b_idx) = (cmp_node.a as usize, cmp_node.b as usize);
                        if cmp_node.opcode() == Some(OpCode::ICmp)
                            && CmpPred::from_u32(cmp_node.c).is_some()
                            && a_idx < node_count
                            && b_idx < node_count
                            && !mutated_slots[a_idx]
                            && !mutated_slots[b_idx]
                        {
                            fused_branch_cmp[idx] = Some(cmp_idx);
                            skip_node[cmp_idx] = true;
                            for op_id in [cmp_node.a, cmp_node.b] {
                                if const_int_val(arena, &mutated_slots, op_id) == Some(0) {
                                    bump_imm(op_id);
                                }
                            }
                        }
                    }
                }
                Some(OpCode::IAdd) => {
                    for (reg_op, imm_op) in [(node.a, node.b), (node.b, node.a)] {
                        if let Some(v) = const_int_val(arena, &mutated_slots, imm_op)
                            && (-2048..=2047).contains(&v)
                        {
                            fused_addi[idx] = Some((reg_op, v as i16));
                            bump_imm(imm_op);
                            break;
                        }
                    }
                }
                Some(OpCode::ISub) => {
                    if let Some(v) = const_int_val(arena, &mutated_slots, node.b)
                        && (-2047..=2048).contains(&v)
                    {
                        fused_addi[idx] = Some((node.a, (-v) as i16));
                        bump_imm(node.b);
                    }
                }
                Some(OpCode::IMul) => {
                    for (reg_op, imm_op) in [(node.a, node.b), (node.b, node.a)] {
                        if let Some(v) = const_int_val(arena, &mutated_slots, imm_op)
                            && let Some(k) = pow2_shift_amount(v)
                        {
                            fused_slli[idx] = Some((reg_op, k));
                            bump_imm(imm_op);
                            break;
                        }
                    }
                }
                _ => {}
            }
        }

        for (idx, node) in arena.nodes.iter().enumerate() {
            if !mutated_slots[idx]
                && node.opcode() == Some(OpCode::ConstInt)
                && fused_imm_uses[idx] > 0
                && fused_imm_uses[idx] == total_uses[idx]
            {
                skip_node[idx] = true;
            }
        }

        Self {
            skip_node,
            fused_branch_cmp,
            fused_addi,
            fused_slli,
            mutated_slots,
        }
    }
}

/// Attempts to allocate all SSA values of a call-free, stack-free leaf function
/// into caller-saved RV64 registers (`t4..=t6`, unused `a*`) with zero stack spills.
fn try_plan_leaf_regs(
    arena: &UpqFunctionArena,
    fusion: &FusionPlan,
) -> Option<Vec<Option<Rv64Reg>>> {
    use Rv64Reg as R;
    let mut max_param_reg = 0usize;
    for node in &arena.nodes {
        match node.opcode() {
            Some(
                OpCode::Call
                | OpCode::TailCall
                | OpCode::CallIndirect
                | OpCode::StackSlot
                | OpCode::Store
                | OpCode::Load,
            ) => return None,
            Some(OpCode::Param) => {
                let idx = node.a as usize;
                if idx >= R::ARG_REGS.len() {
                    return None;
                }
                max_param_reg = max_param_reg.max(idx + 1);
            }
            _ => {}
        }
    }

    let mut pool = Vec::with_capacity(ALLOCATABLE_REGS.len());
    pool.extend_from_slice(&[R::T4, R::T5, R::T6]);
    pool.extend(
        R::ARG_REGS[max_param_reg..]
            .iter()
            .copied()
            .take(ALLOCATABLE_REGS.len() - pool.len()),
    );

    let irc = allocate_registers_irc(arena, pool.len());
    if irc.locations.len() != arena.nodes.len() || irc.spill_slots != 0 {
        return None;
    }

    let mut leaf_regs = vec![None; arena.nodes.len()];
    for (idx, loc) in irc.locations.iter().enumerate() {
        if let Some(Location::Reg(r)) = loc {
            let color_idx = ALLOCATABLE_REGS.iter().position(|&reg| reg == *r)?;
            leaf_regs[idx] = Some(*pool.get(color_idx)?);
        }
    }

    let has_reg = |id: u32| leaf_regs.get(id as usize).is_some_and(Option::is_some);
    for (idx, &node) in arena.nodes.iter().enumerate() {
        if fusion.skip_node[idx] {
            continue;
        }
        if let Some((reg_op, _)) = fusion.fused_addi[idx] {
            if !has_reg(reg_op) {
                return None;
            }
            continue;
        }
        if let Some((reg_op, _)) = fusion.fused_slli[idx] {
            if !has_reg(reg_op) {
                return None;
            }
            continue;
        }
        if node.opcode() == Some(OpCode::Phi) && leaf_regs[idx].is_none() {
            continue;
        }
        if node.opcode() == Some(OpCode::Branch)
            && let Some(cmp_idx) = fusion.fused_branch_cmp[idx]
        {
            let cmp = arena.nodes[cmp_idx];
            if [cmp.a, cmp.b].iter().any(|&op| {
                const_int_val(arena, &fusion.mutated_slots, op) != Some(0) && !has_reg(op)
            }) {
                return None;
            }
            continue;
        }
        let mut all_ok = true;
        if !visit_node_operands(arena, None, node, |id| all_ok &= has_reg(id)) || !all_ok {
            return None;
        }
    }
    Some(leaf_regs)
}

struct LowerCtx<'a> {
    asm: &'a mut Rv64Asm,
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    fn_labels: &'a BTreeMap<u64, Rv64Label>,
    print_i64_label: Rv64Label,
    trap_label: Rv64Label,
    block_labels: Vec<Rv64Label>,
    fusion: FusionPlan,
    is_leaf_frameless: bool,
    leaf_regs: Vec<Option<Rv64Reg>>,
}

impl<'a> LowerCtx<'a> {
    fn new(
        asm: &'a mut Rv64Asm,
        module: &'a UpqModule,
        arena: &'a UpqFunctionArena,
        fn_labels: &'a BTreeMap<u64, Rv64Label>,
        print_i64_label: Rv64Label,
        trap_label: Rv64Label,
    ) -> Self {
        Self {
            asm,
            module,
            arena,
            fn_labels,
            print_i64_label,
            trap_label,
            block_labels: Vec::new(),
            fusion: FusionPlan::default(),
            is_leaf_frameless: false,
            leaf_regs: Vec::new(),
        }
    }

    fn emit_epilogue(&mut self) {
        if self.is_leaf_frameless {
            self.asm.ret();
        } else {
            self.asm.emit_frame_epilogue(16, true);
        }
    }

    fn type_width_bits(&self, idx: usize) -> Option<u8> {
        let ty = self.arena.types.get(idx).copied()?;
        let info = self.module.type_by_id(ty)?;
        match info.name.as_str() {
            "Bool" | "bool" => Some(1),
            "I8" | "U8" | "i8" | "u8" => Some(8),
            "I16" | "U16" | "i16" | "u16" => Some(16),
            "I32" | "U32" | "i32" | "u32" => Some(32),
            "I64" | "U64" | "i64" | "u64" => Some(64),
            _ => match info.size_bytes {
                1 => Some(8),
                2 => Some(16),
                4 => Some(32),
                _ => None,
            },
        }
    }

    fn resolve_cast_width_bits(
        &self,
        src_idx: usize,
        dst_idx: usize,
        hint_b: u32,
        prefer_src: bool,
    ) -> u8 {
        let primary = if prefer_src {
            self.type_width_bits(src_idx)
        } else {
            self.type_width_bits(dst_idx)
        };
        if let Some(w) = primary
            && w < 64
        {
            return w;
        }
        let secondary = if prefer_src {
            self.type_width_bits(dst_idx)
        } else {
            None
        };
        if let Some(w) = secondary
            && w < 64
        {
            return w;
        }
        match hint_b {
            1 => 1,
            8 => 8,
            16 => 16,
            32 => 32,
            _ => 64,
        }
    }

    fn lower_function(&mut self, fn_label: Rv64Label) -> Result<(), Rv64Error> {
        // Structural validation + Sea-of-Nodes GCM dominance + George & Appel IRC sanity.
        if !self.arena.validate()
            || !verify_gcm_dominance_soundness(self.arena, &run_gcm(self.arena))
            || allocate_registers_irc(self.arena, ALLOCATABLE_REGS.len())
                .locations
                .len()
                != self.arena.nodes.len()
        {
            return Err(Rv64Error::InvalidArena(self.arena.fn_def_id));
        }

        self.fusion = FusionPlan::build(self.arena, self.module);
        let node_count = self.arena.nodes.len();
        if let Some(regs) = try_plan_leaf_regs(self.arena, &self.fusion) {
            self.is_leaf_frameless = true;
            self.leaf_regs = regs;
        } else {
            self.is_leaf_frameless = false;
            self.leaf_regs.clear();
        }

        self.asm.bind_label(fn_label);
        if !self.is_leaf_frameless {
            let max_phi = self.compute_max_phis_per_block();
            let phi_scratch = if max_phi > 1 { max_phi } else { 0 };
            let body_frame = align_up_16(
                align_up_16((node_count + phi_scratch) * 8)
                    + align_up_16(self.compute_max_stack_call_args() * 8),
            );
            let body_frame_u32 =
                u32::try_from(body_frame).map_err(|_| Rv64Error::FrameTooLarge(body_frame))?;
            self.asm.emit_frame_prologue(16, body_frame_u32);
        }

        let block_count = self.arena.block_spans.len();
        self.block_labels.clear();
        self.block_labels
            .extend((0..block_count).map(|_| self.asm.new_label()));

        if block_count == 0 {
            for node_idx in 0..node_count {
                self.lower_node(node_idx, None, None)?;
            }
        } else {
            // Emit basic blocks in Pettis-Hansen hot-chain order (sinking cold trap blocks)
            // and elide redundant fall-through jumps targeting the immediately following block.
            let layout = plan_pettis_hansen_layout(self.arena);
            for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
                let block_idx = block_raw as usize;
                let span = self.arena.block_spans[block_idx];
                let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
                self.asm.bind_label(self.block_labels[block_idx]);
                let (start, end) = (
                    span.node_start as usize,
                    (span.node_start + span.node_len) as usize,
                );
                for node_idx in start..end {
                    let fallthrough = (node_idx + 1 == end).then_some(next_block).flatten();
                    self.lower_node(node_idx, Some(block_raw), fallthrough)?;
                }
            }
        }

        // Defensive epilogue in case the last block had no explicit Return terminator.
        self.asm.addi(Rv64Reg::A0, Rv64Reg::ZERO, 0);
        self.emit_epilogue();
        Ok(())
    }

    fn compute_max_stack_call_args(&self) -> usize {
        let reg_cap = Rv64Reg::ARG_REGS.len();
        self.arena
            .nodes
            .iter()
            .filter(|n| matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall)))
            .map(|node| {
                let argc = match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => node.c as usize,
                    _ => self
                        .module
                        .find_sig_by_id(u64::from(node.a))
                        .map_or(2, |s| s.param_count as usize),
                };
                argc.saturating_sub(reg_cap)
            })
            .max()
            .unwrap_or(0)
    }

    fn load_operand(&mut self, operand: u32, reg: Rv64Reg) -> Result<(), Rv64Error> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(Rv64Error::OutOfBounds(format!(
                "operand NodeId({operand}) out of bounds (node_count={})",
                self.arena.nodes.len()
            )));
        }
        if self.is_leaf_frameless {
            let src = self.leaf_regs[idx].ok_or_else(|| {
                Rv64Error::OutOfBounds(format!(
                    "leaf operand NodeId({operand}) has no register assignment"
                ))
            })?;
            self.asm.mv(reg, src);
        } else {
            self.asm.ld_fp_slot(reg, slot_disp(idx)?);
        }
        Ok(())
    }

    fn store_result(&mut self, node_idx: usize, reg: Rv64Reg, dst: i32) {
        if self.is_leaf_frameless {
            if let Some(dst_reg) = self.leaf_regs[node_idx] {
                self.asm.mv(dst_reg, reg);
            }
        } else {
            self.asm.sd_fp_slot(reg, dst);
        }
    }

    fn block_label(&self, idx: usize, ctx: &str) -> Result<Rv64Label, Rv64Error> {
        self.block_labels
            .get(idx)
            .copied()
            .ok_or_else(|| Rv64Error::OutOfBounds(format!("{ctx} {idx} out of bounds")))
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        self.arena
            .block_spans
            .get(block_idx)
            .filter(|span| span.node_len > 0)
            .and_then(|span| self.arena.nodes.get(span.node_start as usize))
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
    }

    fn emit_phi_copies_for_edge(
        &mut self,
        from_block: Option<u32>,
        target_block: usize,
    ) -> Result<(), Rv64Error> {
        let (Some(pred_raw), Some(span)) = (from_block, self.arena.block_spans.get(target_block))
        else {
            return Ok(());
        };
        let start = span.node_start as usize;
        let mut raw_copies: Vec<(usize, usize)> = Vec::new();
        for node_idx in start..start + (span.node_len as usize) {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if let Some(pairs) = phi_pairs(self.arena, node) {
                for chunk in pairs {
                    let src_idx = chunk[1] as usize;
                    if chunk[0] == pred_raw
                        && src_idx < self.arena.nodes.len()
                        && src_idx != node_idx
                    {
                        raw_copies.push((node_idx, src_idx));
                    }
                }
            }
        }

        if self.is_leaf_frameless {
            let mut copies: Vec<(Rv64Reg, Rv64Reg)> = raw_copies
                .into_iter()
                .filter_map(|(d, s)| match (self.leaf_regs[d], self.leaf_regs[s]) {
                    (Some(dr), Some(sr)) if dr != sr => Some((dr, sr)),
                    _ => None,
                })
                .collect();
            while !copies.is_empty() {
                if let Some(pos) = copies
                    .iter()
                    .position(|&(dst, _)| !copies.iter().any(|&(_, src)| src == dst))
                {
                    let (dst, src) = copies.swap_remove(pos);
                    self.asm.mv(dst, src);
                } else {
                    let cycle_dst = copies[0].0;
                    self.asm.mv(Rv64Reg::T0, cycle_dst);
                    for &mut (_, ref mut src) in &mut copies {
                        if *src == cycle_dst {
                            *src = Rv64Reg::T0;
                        }
                    }
                }
            }
            return Ok(());
        }

        match raw_copies.as_slice() {
            [] => {}
            &[(dst_idx, src_idx)] => {
                self.asm.ld_fp_slot(Rv64Reg::T0, slot_disp(src_idx)?);
                self.asm.sd_fp_slot(Rv64Reg::T0, slot_disp(dst_idx)?);
            }
            _ => {
                // Stage all source values into dedicated frame scratch slots first so
                // swapped/dependent parallel loop phis (`a, b = b, a`) never clobber.
                let scratch_base = self.arena.nodes.len();
                for (i, &(_, src_idx)) in raw_copies.iter().enumerate() {
                    self.asm.ld_fp_slot(Rv64Reg::T0, slot_disp(src_idx)?);
                    self.asm
                        .sd_fp_slot(Rv64Reg::T0, slot_disp(scratch_base + i)?);
                }
                for (i, &(dst_idx, _)) in raw_copies.iter().enumerate() {
                    self.asm
                        .ld_fp_slot(Rv64Reg::T0, slot_disp(scratch_base + i)?);
                    self.asm.sd_fp_slot(Rv64Reg::T0, slot_disp(dst_idx)?);
                }
            }
        }
        Ok(())
    }

    fn compute_max_phis_per_block(&self) -> usize {
        self.arena
            .block_spans
            .iter()
            .map(|span| {
                let start = span.node_start as usize;
                let end = (start + span.node_len as usize).min(self.arena.nodes.len());
                self.arena.nodes[start..end]
                    .iter()
                    .take_while(|n| n.opcode() == Some(OpCode::Phi))
                    .count()
            })
            .max()
            .unwrap_or(0)
    }

    /// Emits a long-range (`±1 MiB`) conditional trap when `reg == 0`.
    fn emit_trap_if_zero(&mut self, reg: Rv64Reg) {
        let ok = self.asm.new_label();
        self.asm.bne(reg, Rv64Reg::ZERO, ok);
        self.asm.jal(Rv64Reg::ZERO, self.trap_label);
        self.asm.bind_label(ok);
    }

    /// Emits a single native RV64 B-type branch instruction for `pred(lhs, rhs)`.
    fn emit_cmp_branch(&mut self, pred: CmpPred, lhs: Rv64Reg, rhs: Rv64Reg, target: Rv64Label) {
        let spec = cmp_spec(pred);
        let (r1, r2) = if spec.br_swap { (rhs, lhs) } else { (lhs, rhs) };
        self.asm.emit_fixup(
            Rv64Asm::encode_b(spec.br_f3, r1, r2, 0),
            target,
            Rv64FixupKind::BranchB,
        );
    }

    fn lower_node(
        &mut self,
        node_idx: usize,
        cur_block: Option<u32>,
        fallthrough_block: Option<usize>,
    ) -> Result<(), Rv64Error> {
        use Rv64Reg as R;
        if self.fusion.skip_node[node_idx] {
            return Ok(());
        }
        let node = self.arena.nodes[node_idx];
        let op = node.opcode().ok_or(Rv64Error::UnsupportedOpcode {
            node_idx,
            opcode: node.op,
            name: "<invalid>",
        })?;
        let dst = slot_disp(node_idx)?;

        if let Some((reg_op, imm12)) = self.fusion.fused_addi[node_idx] {
            self.load_operand(reg_op, R::T0)?;
            self.asm.addi(R::T0, R::T0, imm12);
            self.store_result(node_idx, R::T0, dst);
            return Ok(());
        }
        if let Some((reg_op, shamt)) = self.fusion.fused_slli[node_idx] {
            self.load_operand(reg_op, R::T0)?;
            self.asm.slli(R::T0, R::T0, shamt);
            self.store_result(node_idx, R::T0, dst);
            return Ok(());
        }
        if let Some((f3, f7)) = binary_r_encoding(op) {
            self.load_operand(node.a, R::T0)?;
            self.load_operand(node.b, R::T1)?;
            self.asm
                .emit_u32(Rv64Asm::encode_r(OPCODE_OP, R::T0, f3, R::T0, R::T1, f7));
            self.store_result(node_idx, R::T0, dst);
            return Ok(());
        }

        match op {
            OpCode::Nop
            | OpCode::Phi
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::EndLoan
            | OpCode::Drop => {}

            OpCode::Fence => {
                // RV64I `fence rw, rw` (pred=0011, succ=0011, funct3=000, opcode=0001111).
                self.asm.emit_u32(0x0330_000F);
            }

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                self.store_result(node_idx, R::ZERO, dst)
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                let src = if param_idx < R::ARG_REGS.len() {
                    R::ARG_REGS[param_idx]
                } else {
                    self.asm
                        .ld_fp_slot(R::T0, ((param_idx - R::ARG_REGS.len()) as i32) * 8);
                    R::T0
                };
                self.store_result(node_idx, src, dst);
            }

            OpCode::ConstInt => {
                self.asm
                    .li64(R::T0, node.imm64().unwrap_or_else(|| u64::from(node.a)));
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::ConstBool => {
                self.asm.addi(R::T0, R::ZERO, i16::from(node.a != 0));
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::IDivS | OpCode::IRemS | OpCode::IDivU | OpCode::IRemU => {
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                self.emit_trap_if_zero(R::T1);
                if matches!(op, OpCode::IDivS | OpCode::IRemS) {
                    let safe_div = self.asm.new_label();
                    self.asm.addi(R::T2, R::ZERO, -1);
                    self.asm.bne(R::T1, R::T2, safe_div);
                    self.asm.li64(R::T2, i64::MIN as u64);
                    self.asm.bne(R::T0, R::T2, safe_div);
                    self.asm.jal(R::ZERO, self.trap_label);
                    self.asm.bind_label(safe_div);
                }
                self.asm.emit_u32(Rv64Asm::encode_r(
                    OPCODE_OP,
                    R::T0,
                    div_rem_f3(op).ok_or(Rv64Error::UnsupportedOpcode {
                        node_idx,
                        opcode: op.as_u8(),
                        name: op.name(),
                    })?,
                    R::T0,
                    R::T1,
                    0x01,
                ));
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::INeg | OpCode::BitNot => {
                self.load_operand(node.a, R::T0)?;
                if op == OpCode::INeg {
                    self.asm.sub(R::T0, R::ZERO, R::T0);
                } else {
                    self.asm.xori(R::T0, R::T0, -1);
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or(Rv64Error::InvalidCmpPredicate {
                    node_idx,
                    pred: node.c,
                })?;
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                match pred {
                    CmpPred::Eq => {
                        self.asm.xor(R::T0, R::T0, R::T1);
                        self.asm.sltiu(R::T0, R::T0, 1);
                    }
                    CmpPred::Ne => {
                        self.asm.xor(R::T0, R::T0, R::T1);
                        self.asm.sltu(R::T0, R::ZERO, R::T0);
                    }
                    other => {
                        let s = cmp_spec(other);
                        let (lhs, rhs) = if s.set_swap {
                            (R::T1, R::T0)
                        } else {
                            (R::T0, R::T1)
                        };
                        if s.set_unsigned {
                            self.asm.sltu(R::T0, lhs, rhs);
                        } else {
                            self.asm.slt(R::T0, lhs, rhs);
                        }
                        if s.set_inv {
                            self.asm.xori(R::T0, R::T0, 1);
                        }
                    }
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::Select | OpCode::CtSelect => {
                // Branchless constant-time select: false_val ^ (mask & (true_val ^ false_val)).
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                self.load_operand(node.c, R::T2)?;
                self.asm.sltu(R::T0, R::ZERO, R::T0);
                self.asm.sub(R::T0, R::ZERO, R::T0);
                self.asm.xor(R::T3, R::T1, R::T2);
                self.asm.and(R::T3, R::T3, R::T0);
                self.asm.xor(R::T0, R::T2, R::T3);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::SExt => {
                self.load_operand(node.a, R::T0)?;
                let width = self.resolve_cast_width_bits(node.a as usize, node_idx, node.b, true);
                if width < 64 {
                    let shamt = 64 - width;
                    self.asm.slli(R::T0, R::T0, shamt);
                    self.asm.srai(R::T0, R::T0, shamt);
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::ZExt => {
                self.load_operand(node.a, R::T0)?;
                let width = self.resolve_cast_width_bits(node.a as usize, node_idx, node.b, true);
                if width < 64 {
                    let shamt = 64 - width;
                    self.asm.slli(R::T0, R::T0, shamt);
                    self.asm.srli(R::T0, R::T0, shamt);
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::Trunc => {
                self.load_operand(node.a, R::T0)?;
                let width = self.resolve_cast_width_bits(node.a as usize, node_idx, node.b, false);
                if width < 64 {
                    let shamt = 64 - width;
                    self.asm.slli(R::T0, R::T0, shamt);
                    self.asm.srli(R::T0, R::T0, shamt);
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::Load | OpCode::BitCast | OpCode::Dup => {
                let is_slot = op != OpCode::Load
                    || self
                        .arena
                        .nodes
                        .get(node.a as usize)
                        .and_then(|n| n.opcode())
                        == Some(OpCode::StackSlot);
                self.load_operand(node.a, R::T0)?;
                if !is_slot {
                    self.asm.ld(R::T0, R::T0, 0);
                }
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(Rv64Error::OutOfBounds(format!(
                        "Store target slot {target_slot} out of bounds"
                    )));
                }
                let is_stack_slot = self.arena.nodes.get(target_slot).and_then(|n| n.opcode())
                    == Some(OpCode::StackSlot);
                if is_stack_slot {
                    self.load_operand(node.b, R::T0)?;
                    self.asm.sd_fp_slot(R::T0, slot_disp(target_slot)?);
                } else {
                    self.load_operand(node.a, R::T1)?;
                    self.load_operand(node.b, R::T0)?;
                    self.asm.sd(R::T0, R::T1, 0);
                }
            }

            OpCode::StructNew | OpCode::TupleNew => {
                let field_ids =
                    crate::backend_common::decode_agg_or_enum_operands(self.arena, node, op)
                        .map_err(Rv64Error::OutOfBounds)?;
                let alloc_bytes = (field_ids.len().max(1) as u64).saturating_mul(8);
                self.asm.load_bss_addr(R::T1);
                self.asm.ld(R::T2, R::T1, 0);
                self.asm.li64(R::T3, alloc_bytes);
                self.asm.add(R::T3, R::T2, R::T3);
                self.asm.sd(R::T3, R::T1, 0);
                self.asm.addi(R::T1, R::T1, 8);
                self.asm.add(R::T1, R::T1, R::T2);
                for (i, field_id) in field_ids.into_iter().enumerate() {
                    self.load_operand(field_id, R::T0)?;
                    self.asm
                        .mem_at(R::T0, R::T1, (i.saturating_mul(8)) as i64, R::T2, false);
                }
                self.store_result(node_idx, R::T1, dst);
            }

            OpCode::StructProj | OpCode::TupleProj => {
                self.load_operand(node.a, R::T0)?;
                self.asm.mem_at(
                    R::T0,
                    R::T0,
                    ((node.b as usize).saturating_mul(8)) as i64,
                    R::T1,
                    true,
                );
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::FieldAddr => {
                let byte_off = u64::from(node.b).saturating_mul(8);
                self.load_operand(node.a, R::T0)?;
                self.asm.li64(R::T1, byte_off);
                self.asm.add(R::T0, R::T0, R::T1);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::Alloc => {
                let alloc_bytes = u64::from(node.a.max(1)).saturating_mul(8);
                self.asm.load_bss_addr(R::T1);
                self.asm.ld(R::T2, R::T1, 0);
                self.asm.li64(R::T3, alloc_bytes);
                self.asm.add(R::T3, R::T2, R::T3);
                self.asm.sd(R::T3, R::T1, 0);
                self.asm.addi(R::T1, R::T1, 8);
                self.asm.add(R::T1, R::T1, R::T2);
                self.store_result(node_idx, R::T1, dst);
            }

            OpCode::EnumNew => {
                let payload = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::EnumNew,
                )
                .map_err(Rv64Error::OutOfBounds)?;
                let alloc_bytes = (payload.len().saturating_add(1) as u64).saturating_mul(8);
                self.asm.load_bss_addr(R::T1);
                self.asm.ld(R::T2, R::T1, 0);
                self.asm.li64(R::T3, alloc_bytes);
                self.asm.add(R::T3, R::T2, R::T3);
                self.asm.sd(R::T3, R::T1, 0);
                self.asm.addi(R::T1, R::T1, 8);
                self.asm.add(R::T1, R::T1, R::T2);
                self.asm.li64(R::T0, u64::from(node.a));
                self.asm.sd(R::T0, R::T1, 0);
                for (i, field_id) in payload.into_iter().enumerate() {
                    self.load_operand(field_id, R::T0)?;
                    self.asm.mem_at(
                        R::T0,
                        R::T1,
                        ((i + 1).saturating_mul(8)) as i64,
                        R::T2,
                        false,
                    );
                }
                self.store_result(node_idx, R::T1, dst);
            }

            OpCode::EnumTag => {
                self.load_operand(node.a, R::T0)?;
                self.asm.ld(R::T0, R::T0, 0);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::EnumPayload => {
                self.load_operand(node.a, R::T0)?;
                self.asm.mem_at(
                    R::T0,
                    R::T0,
                    ((node.b as usize).saturating_add(1).saturating_mul(8)) as i64,
                    R::T1,
                    true,
                );
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::ArrayNew => {
                let elems = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::ArrayNew,
                )
                .map_err(Rv64Error::OutOfBounds)?;
                let alloc_bytes = ((2 + elems.len()) as u64).saturating_mul(8);
                self.asm.load_bss_addr(R::T1);
                self.asm.ld(R::T2, R::T1, 0);
                self.asm.li64(R::T3, alloc_bytes);
                self.asm.add(R::T3, R::T2, R::T3);
                self.asm.sd(R::T3, R::T1, 0);
                self.asm.addi(R::T1, R::T1, 8);
                self.asm.add(R::T1, R::T1, R::T2);
                self.asm.addi(R::T0, R::T1, 16);
                self.asm.sd(R::T0, R::T1, 0);
                self.asm.li64(R::T0, elems.len() as u64);
                self.asm.sd(R::T0, R::T1, 8);
                for (i, elem_id) in elems.into_iter().enumerate() {
                    self.load_operand(elem_id, R::T0)?;
                    self.asm.mem_at(
                        R::T0,
                        R::T1,
                        ((i + 2).saturating_mul(8)) as i64,
                        R::T2,
                        false,
                    );
                }
                self.store_result(node_idx, R::T1, dst);
            }

            OpCode::IndexAddr => {
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                self.asm.ld(R::T2, R::T0, 8);
                let ok_lbl = self.asm.new_label();
                self.asm.bgeu(R::T2, R::T1, ok_lbl);
                self.asm.jal(R::ZERO, self.trap_label);
                self.asm.bind_label(ok_lbl);
                self.asm.ld(R::T0, R::T0, 0);
                self.asm.slli(R::T1, R::T1, 3);
                self.asm.add(R::T0, R::T0, R::T1);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::SliceNew => {
                self.asm.load_bss_addr(R::T1);
                self.asm.ld(R::T2, R::T1, 0);
                self.asm.li64(R::T3, 16);
                self.asm.add(R::T3, R::T2, R::T3);
                self.asm.sd(R::T3, R::T1, 0);
                self.asm.addi(R::T1, R::T1, 8);
                self.asm.add(R::T1, R::T1, R::T2);
                self.load_operand(node.a, R::T0)?;
                self.asm.sd(R::T0, R::T1, 0);
                self.load_operand(node.b, R::T0)?;
                self.asm.sd(R::T0, R::T1, 8);
                self.store_result(node_idx, R::T1, dst);
            }

            OpCode::SliceLen => {
                self.load_operand(node.a, R::T0)?;
                self.asm.ld(R::T0, R::T0, 8);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::SliceGet => {
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                self.asm.ld(R::T2, R::T0, 8);
                let ok_lbl = self.asm.new_label();
                self.asm.bltu(R::T1, R::T2, ok_lbl);
                self.asm.jal(R::ZERO, self.trap_label);
                self.asm.bind_label(ok_lbl);
                self.asm.ld(R::T0, R::T0, 0);
                self.asm.slli(R::T1, R::T1, 3);
                self.asm.add(R::T0, R::T0, R::T1);
                self.asm.ld(R::T0, R::T0, 0);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::SliceSet => {
                self.load_operand(node.a, R::T0)?;
                self.load_operand(node.b, R::T1)?;
                self.asm.ld(R::T2, R::T0, 8);
                let ok_lbl = self.asm.new_label();
                self.asm.bltu(R::T1, R::T2, ok_lbl);
                self.asm.jal(R::ZERO, self.trap_label);
                self.asm.bind_label(ok_lbl);
                self.asm.ld(R::T0, R::T0, 0);
                self.asm.slli(R::T1, R::T1, 3);
                self.asm.add(R::T1, R::T0, R::T1);
                self.load_operand(node.c, R::T0)?;
                self.asm.sd(R::T0, R::T1, 0);
                self.asm.addi(R::T0, R::ZERO, 0);
                self.store_result(node_idx, R::T0, dst);
            }

            OpCode::ConstSym => {
                if let Some(s) = (node.b == 0)
                    .then(|| self.module.resolve_str_lit(node.a))
                    .flatten()
                {
                    let bytes = s.as_bytes();
                    let alloc_bytes = ((2 + bytes.len()) as u64).saturating_mul(8);
                    self.asm.load_bss_addr(R::T1);
                    self.asm.ld(R::T2, R::T1, 0);
                    self.asm.li64(R::T3, alloc_bytes);
                    self.asm.add(R::T3, R::T2, R::T3);
                    self.asm.sd(R::T3, R::T1, 0);
                    self.asm.addi(R::T1, R::T1, 8);
                    self.asm.add(R::T1, R::T1, R::T2);
                    self.asm.addi(R::T0, R::T1, 16);
                    self.asm.sd(R::T0, R::T1, 0);
                    self.asm.li64(R::T0, bytes.len() as u64);
                    self.asm.sd(R::T0, R::T1, 8);
                    for (i, &b) in bytes.iter().enumerate() {
                        self.asm.li64(R::T0, u64::from(b));
                        self.asm.mem_at(
                            R::T0,
                            R::T1,
                            ((i + 2).saturating_mul(8)) as i64,
                            R::T2,
                            false,
                        );
                    }
                    self.store_result(node_idx, R::T1, dst);
                } else {
                    let val = if node.b == 0 {
                        u64::from(node.a)
                    } else {
                        (u64::from(node.b) << 32) | u64::from(node.a)
                    };
                    self.asm.li64(R::T0, val);
                    self.store_result(node_idx, R::T0, dst);
                }
            }

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = self.block_label(target_idx, "Jump target block")?;
                self.emit_phi_copies_for_edge(cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    self.asm.jal(R::ZERO, target_lbl);
                }
            }

            OpCode::Branch => {
                let (then_idx, else_idx) = (node.b as usize, node.c as usize);
                let then_lbl = self.block_label(then_idx, "Branch then-block")?;
                let else_lbl = self.block_label(else_idx, "Branch else-block")?;
                let else_first = fallthrough_block == Some(then_idx)
                    || (fallthrough_block != Some(else_idx)
                        && (self.block_has_phi(then_idx) || self.block_has_phi(else_idx)));
                let edge = self.asm.new_label();
                let (first_idx, first_lbl, second_idx, second_lbl) = if else_first {
                    (else_idx, else_lbl, then_idx, then_lbl)
                } else {
                    (then_idx, then_lbl, else_idx, else_lbl)
                };
                if let Some(cmp_idx) = self.fusion.fused_branch_cmp[node_idx] {
                    let cmp_node = self.arena.nodes[cmp_idx];
                    let pred =
                        CmpPred::from_u32(cmp_node.c).ok_or(Rv64Error::InvalidCmpPredicate {
                            node_idx: cmp_idx,
                            pred: cmp_node.c,
                        })?;
                    let mut load_or_zero = |op_id: u32,
                                            reg: Rv64Reg|
                     -> Result<Rv64Reg, Rv64Error> {
                        if const_int_val(self.arena, &self.fusion.mutated_slots, op_id) == Some(0) {
                            Ok(R::ZERO)
                        } else {
                            self.load_operand(op_id, reg)?;
                            Ok(reg)
                        }
                    };
                    let (lhs, rhs) = (
                        load_or_zero(cmp_node.a, R::T0)?,
                        load_or_zero(cmp_node.b, R::T1)?,
                    );
                    self.emit_cmp_branch(
                        if else_first { pred } else { cmp_spec(pred).inv },
                        lhs,
                        rhs,
                        edge,
                    );
                } else {
                    self.load_operand(node.a, R::T0)?;
                    self.emit_cmp_branch(
                        if else_first { CmpPred::Ne } else { CmpPred::Eq },
                        R::T0,
                        R::ZERO,
                        edge,
                    );
                }
                self.emit_phi_copies_for_edge(cur_block, first_idx)?;
                self.asm.jal(R::ZERO, first_lbl);
                self.asm.bind_label(edge);
                self.emit_phi_copies_for_edge(cur_block, second_idx)?;
                if fallthrough_block != Some(second_idx) {
                    self.asm.jal(R::ZERO, second_lbl);
                }
            }

            OpCode::Call | OpCode::TailCall => {
                self.lower_call(node_idx, dst, op == OpCode::TailCall)?
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    self.asm.addi(R::A0, R::ZERO, 0);
                } else {
                    self.load_operand(node.a, R::A0)?;
                }
                self.emit_epilogue();
            }

            OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => self.asm.ebreak(),

            OpCode::Assert => {
                self.load_operand(node.a, R::T0)?;
                self.emit_trap_if_zero(R::T0);
            }

            // Pure RV64IM binary ALU opcodes already lowered above via `binary_r_encoding`.
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS => unreachable!("handled above by binary_r_encoding"),

            // Explicitly unsupported UPQ opcodes (fail-closed; 101/101 exhaustive, zero catchall).
            OpCode::Switch
            | OpCode::CallIndirect
            | OpCode::ConstFloat
            | OpCode::IntToFloat
            | OpCode::FloatToInt
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FNeg
            | OpCode::FRem
            | OpCode::FCmp
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::DropReuse
            | OpCode::ReuseConstruct
            | OpCode::CowCheck
            | OpCode::MemCopy
            | OpCode::EffPerform
            | OpCode::EffHandle
            | OpCode::EffResume
            | OpCode::EvidenceGet
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::ClosureNew
            | OpCode::ClosureEnv
            | OpCode::EpochBarrier
            | OpCode::CtDeclassify
            | OpCode::ZoneBridge
            | OpCode::VecSplat
            | OpCode::VecLoad
            | OpCode::VecStore
            | OpCode::VecBinOp
            | OpCode::VecReduce
            | OpCode::VecShuffle => {
                return Err(Rv64Error::UnsupportedOpcode {
                    node_idx,
                    opcode: op.as_u8(),
                    name: op.name(),
                });
            }
        }
        Ok(())
    }

    fn lower_call(&mut self, node_idx: usize, dst: i32, is_tail: bool) -> Result<(), Rv64Error> {
        use Rv64Reg as R;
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

        let args = extract_call_args(self.arena, self.module, node)?;
        let reg_cap = R::ARG_REGS.len();
        if is_tail && args.len() <= reg_cap {
            for (i, &arg_id) in args.iter().enumerate() {
                self.load_operand(arg_id, R::ARG_REGS[i])?;
            }
            if !self.is_leaf_frameless {
                self.asm.emit_frame_restore(16, true);
            }
            self.asm.jal(R::ZERO, target_label);
            return Ok(());
        }

        for (i, &arg_id) in args.iter().enumerate().skip(reg_cap) {
            self.load_operand(arg_id, R::T0)?;
            self.asm.sd_sp_slot(R::T0, ((i - reg_cap) * 8) as i32);
        }
        for (i, &arg_id) in args.iter().enumerate().take(reg_cap) {
            self.load_operand(arg_id, R::ARG_REGS[i])?;
        }
        self.asm.jal(R::RA, target_label);
        self.store_result(node_idx, R::A0, dst);
        if is_tail {
            self.emit_epilogue();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "riscv64_p1_tests.rs"]
mod p1_tests;
#[cfg(test)]
#[path = "riscv64_p2_tests.rs"]
mod p2_tests;
#[cfg(test)]
#[path = "riscv64_p3_tests.rs"]
mod p3_tests;
#[cfg(test)]
#[path = "riscv64_p4_tests.rs"]
mod p4_tests;
#[cfg(test)]
#[path = "riscv64_p5_tests.rs"]
mod p5_tests;
#[cfg(test)]
#[path = "riscv64_p6_tests.rs"]
mod p6_tests;
#[cfg(test)]
#[path = "riscv64_p7_tests.rs"]
mod p7_tests;
