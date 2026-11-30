//! Real 0-`rustc` AArch64 (ARM64) machine-code emitter, `UpqModule` compiler,
//! and Linux AArch64 ELF64 binary emitter.
//!
//! Emits fixed-width 32-bit little-endian ARMv8-A instructions for both Linux
//! AArch64 (`SVC #0`, `x8` syscall number) and macOS ARM64 (`SVC #0x80`, `x16`
//! syscall number), including `_start`, `__gift_trap`, `__gift_print_i64`, and
//! full GPQ-SSA function lowering from [`gift_ir::module::UpqModule`].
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
pub const ELF64_A64_EHDR_SIZE: u16 = 64;
/// ELF64 program header entry size (`56` bytes).
pub const ELF64_A64_PHDR_SIZE: u16 = 56;
/// Virtual load address of the executable `.text` segment (`0x0040_1000`).
pub const ELF64_A64_TEXT_VADDR: u64 = 0x0040_1000;
/// File offset of the executable `.text` segment (page-aligned at `0x1000`).
pub const ELF64_A64_TEXT_FILE_OFFSET: u64 = 0x1000;
/// Standard Linux AArch64 page alignment (`4096` bytes).
pub const ELF64_A64_PAGE_ALIGN: u64 = 0x1000;
/// ELF `e_machine` constant for AArch64 (`EM_AARCH64 = 183`).
pub const EM_AARCH64: u16 = 183;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EV_CURRENT: u32 = 1;

/// Linux AArch64 `SYS_write` syscall number (`x8 = 64`).
pub const LINUX_A64_SYS_WRITE: u16 = 64;
/// Linux AArch64 `SYS_exit` syscall number (`x8 = 93`).
pub const LINUX_A64_SYS_EXIT: u16 = 93;
/// macOS ARM64 `SYS_exit` syscall number (`x16 = 1`).
pub const MACOS_A64_SYS_EXIT: u16 = 1;
/// macOS ARM64 `SYS_write` syscall number (`x16 = 4`).
pub const MACOS_A64_SYS_WRITE: u16 = 4;

/// Errors returned during AArch64 encoding, lowering, or ELF64 emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum A64Error {
    /// No entry function (`entry_fn_id` or `main`) could be resolved.
    MissingEntryFunction,
    /// Referenced function ID was absent from `UpqModule::functions`.
    MissingFunction(u64),
    /// A `UpqFunctionArena` failed structural validation.
    InvalidArena(u64),
    /// An invalid or unsupported UPQ opcode was encountered.
    UnsupportedOpcode {
        /// Node index within the function arena.
        node_idx: usize,
        /// Raw opcode byte.
        opcode: u8,
        /// Optional opcode name.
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
    /// Branch displacement exceeded the instruction's signed immediate range.
    BranchOutOfRange {
        /// Byte offset of the branch instruction.
        at_offset: usize,
        /// Signed instruction-word delta.
        delta_words: isize,
    },
}

impl fmt::Display for A64Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntryFunction => {
                write!(f, "UpqModule has no entry_fn_id and no `main` function")
            }
            Self::MissingFunction(id) => {
                write!(f, "entry function fn_def_id={id} not found in module")
            }
            Self::InvalidArena(id) => {
                write!(f, "UpqFunctionArena fn_def_id={id} failed structural validation")
            }
            Self::UnsupportedOpcode {
                node_idx,
                opcode,
                name,
            } => write!(
                f,
                "unsupported UPQ opcode {name} ({opcode:#04x}) in AArch64 lowering at node {node_idx}"
            ),
            Self::InvalidCmpPredicate { node_idx, pred } => {
                write!(f, "invalid ICmp predicate {pred} at node {node_idx}")
            }
            Self::OutOfBounds(msg) | Self::UnresolvedCallee(msg) => f.write_str(msg),
            Self::FrameTooLarge(bytes) => {
                write!(f, "AArch64 stack frame size {bytes} bytes exceeds encodable limit")
            }
            Self::UnboundLabel(id) => write!(f, "unbound AArch64 label {id}"),
            Self::BranchOutOfRange {
                at_offset,
                delta_words,
            } => write!(
                f,
                "AArch64 branch at offset {at_offset:#x} out of range (delta={delta_words} words)"
            ),
        }
    }
}

impl std::error::Error for A64Error {}

/// Target operating system syscall ABI for AArch64 code generation.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum A64TargetOs {
    /// Linux AArch64 (`SVC #0`, syscall number in `x8`).
    Linux,
    /// macOS ARM64 / Apple Silicon (`SVC #0x80`, syscall number in `x16`).
    MacOs,
}

/// 64-bit AArch64 general-purpose register identifier (`X0..=X30`, `SP`/`XZR = 31`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct A64Reg(u8);

impl A64Reg {
    /// Argument/result register `x0`.
    pub const X0: Self = Self(0);
    /// Argument/result register `x1`.
    pub const X1: Self = Self(1);
    /// Argument/result register `x2`.
    pub const X2: Self = Self(2);
    /// Argument/result register `x3`.
    pub const X3: Self = Self(3);
    /// Argument/result register `x4`.
    pub const X4: Self = Self(4);
    /// Argument/result register `x5`.
    pub const X5: Self = Self(5);
    /// Argument/result register `x6`.
    pub const X6: Self = Self(6);
    /// Argument/result register `x7`.
    pub const X7: Self = Self(7);
    /// Indirect result / Linux syscall number register `x8`.
    pub const X8: Self = Self(8);
    /// Caller-saved temporary register `x9`.
    pub const X9: Self = Self(9);
    /// Caller-saved temporary register `x10`.
    pub const X10: Self = Self(10);
    /// Caller-saved temporary register `x11`.
    pub const X11: Self = Self(11);
    /// Caller-saved temporary register `x12`.
    pub const X12: Self = Self(12);
    /// Caller-saved temporary register `x13`.
    pub const X13: Self = Self(13);
    /// Caller-saved temporary register `x14`.
    pub const X14: Self = Self(14);
    /// Caller-saved temporary register `x15`.
    pub const X15: Self = Self(15);
    /// Intra-procedure-call scratch / macOS syscall number register `x16`.
    pub const X16: Self = Self(16);
    /// Intra-procedure-call scratch register `x17`.
    pub const X17: Self = Self(17);
    /// Platform register `x18`.
    pub const X18: Self = Self(18);
    /// Callee-saved register `x19`.
    pub const X19: Self = Self(19);
    /// Frame pointer register `x29` (`fp`).
    pub const X29: Self = Self(29);
    /// Link register `x30` (`lr`).
    pub const X30: Self = Self(30);
    /// Alias for frame pointer `x29`.
    pub const FP: Self = Self(29);
    /// Alias for link register `x30`.
    pub const LR: Self = Self(30);
    /// Stack pointer `sp` (encoding `31` in load/store and add/sub-imm base/dest).
    pub const SP: Self = Self(31);
    /// Zero register `xzr` (encoding `31` in data-processing instructions).
    pub const XZR: Self = Self(31);

    /// AAPCS64 integer argument registers (`x0..=x7`).
    pub const ARG_REGS: [Self; 8] = [
        Self::X0,
        Self::X1,
        Self::X2,
        Self::X3,
        Self::X4,
        Self::X5,
        Self::X6,
        Self::X7,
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

/// ARMv8-A 4-bit condition code encodings for `B.<cond>`, `CSET`, and `CSEL`.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum A64Cond {
    /// Equal (`Z == 1`).
    Eq = 0x0,
    /// Not equal (`Z == 0`).
    Ne = 0x1,
    /// Unsigned higher or same (`C == 1`).
    Cs = 0x2,
    /// Unsigned lower (`C == 0`).
    Cc = 0x3,
    /// Unsigned higher (`C == 1 && Z == 0`).
    Hi = 0x8,
    /// Unsigned lower or same (`C == 0 || Z == 1`).
    Ls = 0x9,
    /// Signed greater than or equal (`N == V`).
    Ge = 0xA,
    /// Signed less than (`N != V`).
    Lt = 0xB,
    /// Signed greater than (`Z == 0 && N == V`).
    Gt = 0xC,
    /// Signed less than or equal (`Z == 1 || N != V`).
    Le = 0xD,
}

impl A64Cond {
    /// Converts a GPQ-SSA [`CmpPred`] to its AArch64 [`A64Cond`].
    #[must_use]
    pub const fn from_cmp_pred(pred: CmpPred) -> Self {
        match pred {
            CmpPred::Eq => Self::Eq,
            CmpPred::Ne => Self::Ne,
            CmpPred::LtS => Self::Lt,
            CmpPred::LeS => Self::Le,
            CmpPred::GtS => Self::Gt,
            CmpPred::GeS => Self::Ge,
            CmpPred::LtU => Self::Cc,
            CmpPred::LeU => Self::Ls,
            CmpPred::GtU => Self::Hi,
            CmpPred::GeU => Self::Cs,
        }
    }

    /// Returns the 4-bit architectural encoding.
    #[must_use]
    pub const fn enc(self) -> u32 {
        self as u32
    }

    /// Returns the inverted 4-bit condition code (`cond ^ 1`).
    #[must_use]
    pub const fn invert_enc(self) -> u32 {
        (self as u32) ^ 1
    }
}

/// Opaque code label identifier managed by [`A64Emitter`].
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct A64Label(pub u32);

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BranchFixupKind {
    /// 26-bit signed instruction offset in bits `[25:0]` (`B`, `BL`).
    Imm26,
    /// 19-bit signed instruction offset in bits `[23:5]` (`B.cond`, `CBZ`, `CBNZ`).
    Imm19,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct BranchFixup {
    /// Byte offset of the 4-byte instruction word in `code`.
    inst_offset: usize,
    /// Target label to resolve.
    target: A64Label,
    /// Bitfield width/layout of the branch immediate.
    kind: BranchFixupKind,
}

/// Finalized AArch64 machine-code image ready for ELF64 or Mach-O 64 packaging.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CompiledA64 {
    /// Little-endian 32-bit AArch64 machine code stream.
    pub code: Vec<u8>,
    /// Byte offset of `_start` within `code`.
    pub entry_offset: usize,
    /// Target OS syscall ABI used during compilation.
    pub os: A64TargetOs,
}

/// Fixed-width 32-bit little-endian AArch64 (ARM64) instruction encoder.
#[derive(Debug, Default, Clone)]
pub struct A64Emitter {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<BranchFixup>,
}

impl A64Emitter {
    /// Creates an empty AArch64 instruction emitter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current byte offset in the emitted instruction stream.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    /// Allocates a fresh unbound [`A64Label`].
    pub fn new_label(&mut self) -> A64Label {
        let id = A64Label(self.labels.len() as u32);
        self.labels.push(None);
        id
    }

    /// Binds `label` to the current instruction offset.
    pub fn bind_label(&mut self, label: A64Label) {
        self.labels[label.0 as usize] = Some(self.code.len());
    }

    /// Emits a single 32-bit AArch64 instruction word in little-endian byte order.
    pub fn emit_u32(&mut self, word: u32) {
        self.code.extend_from_slice(&word.to_le_bytes());
    }

    // --- Immediate materialization (MOVZ / MOVK / MOVN) ---

    /// `MOVZ Xd, #imm16, LSL #(hw * 16)` (`hw` in `0..=3`).
    pub fn movz(&mut self, rd: A64Reg, imm16: u16, hw: u8) {
        let word = 0xD280_0000
            | ((u32::from(hw) & 0x3) << 21)
            | (u32::from(imm16) << 5)
            | rd.enc();
        self.emit_u32(word);
    }

    /// `MOVK Xd, #imm16, LSL #(hw * 16)` (`hw` in `0..=3`).
    pub fn movk(&mut self, rd: A64Reg, imm16: u16, hw: u8) {
        let word = 0xF280_0000
            | ((u32::from(hw) & 0x3) << 21)
            | (u32::from(imm16) << 5)
            | rd.enc();
        self.emit_u32(word);
    }

    /// `MOVN Xd, #imm16, LSL #(hw * 16)` (`hw` in `0..=3`).
    pub fn movn(&mut self, rd: A64Reg, imm16: u16, hw: u8) {
        let word = 0x9280_0000
            | ((u32::from(hw) & 0x3) << 21)
            | (u32::from(imm16) << 5)
            | rd.enc();
        self.emit_u32(word);
    }

    /// Materializes an arbitrary 64-bit immediate into `rd` using `MOVZ` + `MOVK`.
    pub fn mov_imm64(&mut self, rd: A64Reg, val: u64) {
        let low = (val & 0xFFFF) as u16;
        self.movz(rd, low, 0);
        for hw in 1u8..4u8 {
            let chunk = ((val >> (u32::from(hw) * 16)) & 0xFFFF) as u16;
            if chunk != 0 {
                self.movk(rd, chunk, hw);
            }
        }
    }

    /// `MOV Xd, Xm` (`ORR Xd, XZR, Xm`) for general-purpose registers (not `SP`).
    pub fn mov_rr(&mut self, rd: A64Reg, rm: A64Reg) {
        self.orr(rd, A64Reg::XZR, rm);
    }

    /// `MOV Xd, SP` or `MOV SP, Xn` (`ADD Xd, Xn, #0`).
    pub fn mov_sp(&mut self, rd: A64Reg, rn: A64Reg) {
        self.add_imm(rd, rn, 0);
    }

    // --- Arithmetic (ADD / SUB / MUL / SDIV / UDIV / MSUB / NEG) ---

    /// `ADD Xd, Xn, Xm` (64-bit shifted register, LSL #0).
    pub fn add(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x8B00_0000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `ADD Xd, Xn, #imm12` (64-bit unsigned 12-bit immediate, supports `SP`).
    pub fn add_imm(&mut self, rd: A64Reg, rn: A64Reg, imm12: u16) {
        let word = 0x9100_0000
            | ((u32::from(imm12) & 0xFFF) << 10)
            | (rn.enc() << 5)
            | rd.enc();
        self.emit_u32(word);
    }

    /// `ADD Xd, Xn, Xm, UXTX` (64-bit extended register, supports `SP` as `rd`/`rn`).
    pub fn add_ext(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x8B20_6000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `SUB Xd, Xn, Xm` (64-bit shifted register, LSL #0).
    pub fn sub(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0xCB00_0000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `SUB Xd, Xn, #imm12` (64-bit unsigned 12-bit immediate, supports `SP`).
    pub fn sub_imm(&mut self, rd: A64Reg, rn: A64Reg, imm12: u16) {
        let word = 0xD100_0000
            | ((u32::from(imm12) & 0xFFF) << 10)
            | (rn.enc() << 5)
            | rd.enc();
        self.emit_u32(word);
    }

    /// `SUB Xd, Xn, Xm, UXTX` (64-bit extended register, supports `SP` as `rd`/`rn`).
    pub fn sub_ext(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0xCB20_6000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `NEG Xd, Xm` (`SUB Xd, XZR, Xm`).
    pub fn neg(&mut self, rd: A64Reg, rm: A64Reg) {
        self.sub(rd, A64Reg::XZR, rm);
    }

    /// `MUL Xd, Xn, Xm` (`MADD Xd, Xn, Xm, XZR`).
    pub fn mul(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9B00_7C00 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `SDIV Xd, Xn, Xm` (64-bit signed integer division).
    pub fn sdiv(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9AC0_0C00 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `UDIV Xd, Xn, Xm` (64-bit unsigned integer division).
    pub fn udiv(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9AC0_0800 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `MSUB Xd, Xn, Xm, Xa` (`Xd = Xa - Xn * Xm`, used for integer remainder).
    pub fn msub(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, ra: A64Reg) {
        let word =
            0x9B00_8000 | (rm.enc() << 16) | (ra.enc() << 10) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    // --- Bitwise & variable shifts (AND / ORR / EOR / MVN / LSLV / ASRV / LSRV) ---

    /// `AND Xd, Xn, Xm`.
    pub fn and(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x8A00_0000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `ORR Xd, Xn, Xm`.
    pub fn orr(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0xAA00_0000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `EOR Xd, Xn, Xm`.
    pub fn eor(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0xCA00_0000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `MVN Xd, Xm` (`ORN Xd, XZR, Xm`).
    pub fn mvn(&mut self, rd: A64Reg, rm: A64Reg) {
        let word = 0xAA20_03E0 | (rm.enc() << 16) | rd.enc();
        self.emit_u32(word);
    }

    /// `LSLV Xd, Xn, Xm` (logical shift left variable).
    pub fn lslv(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9AC0_2000 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `LSRV Xd, Xn, Xm` (logical shift right variable).
    pub fn lsrv(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9AC0_2400 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    /// `ASRV Xd, Xn, Xm` (arithmetic shift right variable).
    pub fn asrv(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        let word = 0x9AC0_2800 | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    // --- Comparisons & conditional select (CMP / CSET / CSEL) ---

    /// `CMP Xn, Xm` (`SUBS XZR, Xn, Xm`).
    pub fn cmp(&mut self, rn: A64Reg, rm: A64Reg) {
        let word = 0xEB00_001F | (rm.enc() << 16) | (rn.enc() << 5);
        self.emit_u32(word);
    }

    /// `CMP Xn, #imm12` (`SUBS XZR, Xn, #imm12`).
    pub fn cmp_imm(&mut self, rn: A64Reg, imm12: u16) {
        let word = 0xF100_001F | ((u32::from(imm12) & 0xFFF) << 10) | (rn.enc() << 5);
        self.emit_u32(word);
    }

    /// `CSET Xd, cond` (`CSINC Xd, XZR, XZR, invert(cond)`).
    pub fn cset(&mut self, rd: A64Reg, cond: A64Cond) {
        let word = 0x9A9F_07E0 | (cond.invert_enc() << 12) | rd.enc();
        self.emit_u32(word);
    }

    /// `CSEL Xd, Xn, Xm, cond`.
    pub fn csel(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, cond: A64Cond) {
        let word =
            0x9A80_0000 | (rm.enc() << 16) | (cond.enc() << 12) | (rn.enc() << 5) | rd.enc();
        self.emit_u32(word);
    }

    // --- Branches, calls, and returns (B / B.cond / CBZ / CBNZ / BL / RET) ---

    /// `B <target>` (unconditional PC-relative branch).
    pub fn b(&mut self, target: A64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(0x1400_0000);
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind: BranchFixupKind::Imm26,
        });
    }

    /// `BL <target>` (branch with link / function call).
    pub fn bl(&mut self, target: A64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(0x9400_0000);
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind: BranchFixupKind::Imm26,
        });
    }

    /// `B.<cond> <target>` (conditional PC-relative branch).
    pub fn b_cond(&mut self, cond: A64Cond, target: A64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(0x5400_0000 | cond.enc());
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind: BranchFixupKind::Imm19,
        });
    }

    /// `CBZ Xt, <target>` (compare and branch if zero).
    pub fn cbz(&mut self, rt: A64Reg, target: A64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(0xB400_0000 | rt.enc());
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind: BranchFixupKind::Imm19,
        });
    }

    /// `CBNZ Xt, <target>` (compare and branch if non-zero).
    pub fn cbnz(&mut self, rt: A64Reg, target: A64Label) {
        let inst_offset = self.code.len();
        self.emit_u32(0xB500_0000 | rt.enc());
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind: BranchFixupKind::Imm19,
        });
    }

    /// `RET` (returns via link register `x30`).
    pub fn ret(&mut self) {
        self.emit_u32(0xD65F_03C0);
    }

    // --- Stack & memory loads/stores (STP / LDP / LDR / STR / LDUR / STUR / STRB) ---

    /// `STP Xt1, Xt2, [Xn, #imm7*8]!` (pre-index pair store, e.g., `STP X29, X30, [SP, #-16]!`).
    pub fn stp_pre(&mut self, rt1: A64Reg, rt2: A64Reg, rn: A64Reg, imm7: i8) {
        let word = 0xA980_0000
            | ((u32::from(imm7 as u8) & 0x7F) << 15)
            | (rt2.enc() << 10)
            | (rn.enc() << 5)
            | rt1.enc();
        self.emit_u32(word);
    }

    /// `LDP Xt1, Xt2, [Xn], #imm7*8` (post-index pair load, e.g., `LDP X29, X30, [SP], #16`).
    pub fn ldp_post(&mut self, rt1: A64Reg, rt2: A64Reg, rn: A64Reg, imm7: i8) {
        let word = 0xA8C0_0000
            | ((u32::from(imm7 as u8) & 0x7F) << 15)
            | (rt2.enc() << 10)
            | (rn.enc() << 5)
            | rt1.enc();
        self.emit_u32(word);
    }

    /// `STR Xt, [Xn, #uimm12*8]` (unsigned scaled 64-bit store).
    pub fn str_uoff(&mut self, rt: A64Reg, rn: A64Reg, byte_offset: u32) {
        let scaled = (byte_offset / 8) & 0xFFF;
        let word = 0xF900_0000 | (scaled << 10) | (rn.enc() << 5) | rt.enc();
        self.emit_u32(word);
    }

    /// `LDR Xt, [Xn, #uimm12*8]` (unsigned scaled 64-bit load).
    pub fn ldr_uoff(&mut self, rt: A64Reg, rn: A64Reg, byte_offset: u32) {
        let scaled = (byte_offset / 8) & 0xFFF;
        let word = 0xF940_0000 | (scaled << 10) | (rn.enc() << 5) | rt.enc();
        self.emit_u32(word);
    }

    /// `STUR Xt, [Xn, #simm9]` (signed unscaled 9-bit store, `-256..=255`).
    pub fn stur(&mut self, rt: A64Reg, rn: A64Reg, simm9: i16) {
        let word = 0xF800_0000
            | ((u32::from(simm9 as u16) & 0x1FF) << 12)
            | (rn.enc() << 5)
            | rt.enc();
        self.emit_u32(word);
    }

    /// `LDUR Xt, [Xn, #simm9]` (signed unscaled 9-bit load, `-256..=255`).
    pub fn ldur(&mut self, rt: A64Reg, rn: A64Reg, simm9: i16) {
        let word = 0xF840_0000
            | ((u32::from(simm9 as u16) & 0x1FF) << 12)
            | (rn.enc() << 5)
            | rt.enc();
        self.emit_u32(word);
    }

    /// `STRB Wt, [Xn, #uimm12]` (store low byte).
    pub fn strb_uoff(&mut self, rt: A64Reg, rn: A64Reg, byte_offset: u16) {
        let word = 0x3900_0000
            | ((u32::from(byte_offset) & 0xFFF) << 10)
            | (rn.enc() << 5)
            | rt.enc();
        self.emit_u32(word);
    }

    /// Stores `rt` into a frame-relative stack slot at `[x29, #disp]` using `x15` as scratch if needed.
    pub fn str_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        if (-256..=255).contains(&disp) {
            self.stur(rt, A64Reg::FP, disp as i16);
        } else if disp >= 0 && disp % 8 == 0 && disp <= 32_760 {
            self.str_uoff(rt, A64Reg::FP, disp as u32);
        } else if disp < 0 {
            let abs = disp.unsigned_abs();
            self.mov_imm64(A64Reg::X15, u64::from(abs));
            self.sub(A64Reg::X15, A64Reg::FP, A64Reg::X15);
            self.str_uoff(rt, A64Reg::X15, 0);
        } else {
            self.mov_imm64(A64Reg::X15, disp as u64);
            self.add(A64Reg::X15, A64Reg::FP, A64Reg::X15);
            self.str_uoff(rt, A64Reg::X15, 0);
        }
    }

    /// Loads `rt` from a frame-relative stack slot at `[x29, #disp]` using `x15` as scratch if needed.
    pub fn ldr_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        if (-256..=255).contains(&disp) {
            self.ldur(rt, A64Reg::FP, disp as i16);
        } else if disp >= 0 && disp % 8 == 0 && disp <= 32_760 {
            self.ldr_uoff(rt, A64Reg::FP, disp as u32);
        } else if disp < 0 {
            let abs = disp.unsigned_abs();
            self.mov_imm64(A64Reg::X15, u64::from(abs));
            self.sub(A64Reg::X15, A64Reg::FP, A64Reg::X15);
            self.ldr_uoff(rt, A64Reg::X15, 0);
        } else {
            self.mov_imm64(A64Reg::X15, disp as u64);
            self.add(A64Reg::X15, A64Reg::FP, A64Reg::X15);
            self.ldr_uoff(rt, A64Reg::X15, 0);
        }
    }

    /// Adjusts `SP` downward by `bytes` (16-byte aligned), using `x15` for frames > 4095 bytes.
    pub fn sub_sp(&mut self, bytes: u32) {
        if bytes == 0 {
            return;
        }
        if bytes <= 0xFFF {
            self.sub_imm(A64Reg::SP, A64Reg::SP, bytes as u16);
        } else {
            self.mov_imm64(A64Reg::X15, u64::from(bytes));
            self.sub_ext(A64Reg::SP, A64Reg::SP, A64Reg::X15);
        }
    }

    // --- System & trap instructions (SVC / BRK) ---

    /// `SVC #imm16` (`SVC #0` for Linux AArch64, `SVC #0x80` for macOS ARM64).
    pub fn svc(&mut self, imm16: u16) {
        let word = 0xD400_0001 | (u32::from(imm16) << 5);
        self.emit_u32(word);
    }

    /// `BRK #imm16` — deterministic hardware trap.
    pub fn brk(&mut self, imm16: u16) {
        let word = 0xD420_0000 | (u32::from(imm16) << 5);
        self.emit_u32(word);
    }

    /// Emits an OS-appropriate syscall sequence with syscall number `linux_num` or `macos_num`.
    pub fn emit_syscall(&mut self, os: A64TargetOs, linux_num: u16, macos_num: u16) {
        match os {
            A64TargetOs::Linux => {
                self.movz(A64Reg::X8, linux_num, 0);
                self.svc(0);
            }
            A64TargetOs::MacOs => {
                self.movz(A64Reg::X16, macos_num, 0);
                self.svc(0x80);
            }
        }
    }

    /// Resolves all PC-relative branch fixups and returns a [`CompiledA64`] image.
    pub fn finish(mut self, entry_offset: usize, os: A64TargetOs) -> Result<CompiledA64, A64Error> {
        for fixup in &self.fixups {
            let target_off = self
                .labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .ok_or(A64Error::UnboundLabel(fixup.target.0))?;
            let delta_bytes = (target_off as isize) - (fixup.inst_offset as isize);
            let delta_words = delta_bytes / 4;

            let idx = fixup.inst_offset;
            let orig = u32::from_le_bytes([
                self.code[idx],
                self.code[idx + 1],
                self.code[idx + 2],
                self.code[idx + 3],
            ]);

            let patched = match fixup.kind {
                BranchFixupKind::Imm26 => {
                    if !(-(1 << 25)..(1 << 25)).contains(&delta_words) {
                        return Err(A64Error::BranchOutOfRange {
                            at_offset: idx,
                            delta_words,
                        });
                    }
                    let imm26 = (delta_words as i32 as u32) & 0x03FF_FFFF;
                    (orig & !0x03FF_FFFF) | imm26
                }
                BranchFixupKind::Imm19 => {
                    if !(-(1 << 18)..(1 << 18)).contains(&delta_words) {
                        return Err(A64Error::BranchOutOfRange {
                            at_offset: idx,
                            delta_words,
                        });
                    }
                    let imm19 = (delta_words as i32 as u32) & 0x0007_FFFF;
                    (orig & !(0x0007_FFFF << 5)) | (imm19 << 5)
                }
            };

            self.code[idx..idx + 4].copy_from_slice(&patched.to_le_bytes());
        }

        Ok(CompiledA64 {
            code: self.code,
            entry_offset,
            os,
        })
    }
}

/// Compiles a complete [`UpqModule`] into executable AArch64 machine code for `os`.
///
/// Emits:
/// 1. `_start` entry stub (`entry_offset = 0`) calling `main` and exiting cleanly via
///    Linux `SYS_exit(93)` (`SVC #0`) or macOS `SYS_exit(1)` (`SVC #0x80`).
/// 2. `__gift_trap` deterministic hardware trap (`BRK #1`).
/// 3. `__gift_print_i64` signed 64-bit decimal stdout printer (`SYS_write` on Linux/macOS).
/// 4. Every [`UpqFunctionArena`] in `module.functions`.
pub fn compile_module_aarch64(
    module: &UpqModule,
    os: A64TargetOs,
) -> Result<CompiledA64, A64Error> {
    let entry_fn_id = resolve_entry_fn_id(module)?;

    let mut asm = A64Emitter::new();
    let trap_label = asm.new_label();
    let print_i64_label = asm.new_label();

    let mut fn_labels: BTreeMap<u64, A64Label> = BTreeMap::new();
    for arena in &module.functions {
        let lbl = asm.new_label();
        fn_labels.insert(arena.fn_def_id, lbl);
    }

    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or(A64Error::MissingFunction(entry_fn_id))?;

    // 1. `_start` at byte offset 0.
    let entry_offset = asm.offset();
    emit_start_stub(&mut asm, os, main_label);

    // 2. `__gift_trap` deterministic hardware trap.
    asm.bind_label(trap_label);
    asm.brk(1);

    // 3. `__gift_print_i64` runtime helper.
    emit_print_i64(&mut asm, os, print_i64_label);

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

    asm.finish(entry_offset, os)
}

/// Emits a complete, runnable Linux AArch64 ELF64 binary (`EM_AARCH64 = 183`) from `image`.
#[must_use]
pub fn emit_elf64_aarch64_from_image(image: &CompiledA64) -> Vec<u8> {
    let code_len = image.code.len() as u64;
    let entry_vaddr = ELF64_A64_TEXT_VADDR + (image.entry_offset as u64);
    let total_size = (ELF64_A64_TEXT_FILE_OFFSET as usize) + image.code.len();
    let mut out = Vec::with_capacity(total_size);

    // --- ELF64 Header (64 bytes) ---
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    out.extend_from_slice(&[0u8; 8]);
    out.extend_from_slice(&ET_EXEC.to_le_bytes());
    out.extend_from_slice(&EM_AARCH64.to_le_bytes());
    out.extend_from_slice(&EV_CURRENT.to_le_bytes());
    out.extend_from_slice(&entry_vaddr.to_le_bytes());
    out.extend_from_slice(&u64::from(ELF64_A64_EHDR_SIZE).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&ELF64_A64_EHDR_SIZE.to_le_bytes());
    out.extend_from_slice(&ELF64_A64_PHDR_SIZE.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    // --- Program Header 0: PT_LOAD (PF_R | PF_X at 0x401000) ---
    out.extend_from_slice(&PT_LOAD.to_le_bytes());
    out.extend_from_slice(&(PF_R | PF_X).to_le_bytes());
    out.extend_from_slice(&ELF64_A64_TEXT_FILE_OFFSET.to_le_bytes());
    out.extend_from_slice(&ELF64_A64_TEXT_VADDR.to_le_bytes());
    out.extend_from_slice(&ELF64_A64_TEXT_VADDR.to_le_bytes());
    out.extend_from_slice(&code_len.to_le_bytes());
    out.extend_from_slice(&code_len.to_le_bytes());
    out.extend_from_slice(&ELF64_A64_PAGE_ALIGN.to_le_bytes());

    // --- Program Header 1: PT_GNU_STACK (PF_R | PF_W) ---
    out.extend_from_slice(&PT_GNU_STACK.to_le_bytes());
    out.extend_from_slice(&(PF_R | PF_W).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&16u64.to_le_bytes());

    out.resize(ELF64_A64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&image.code);

    out
}

/// Compiles `module` for Linux AArch64 and emits a complete ELF64 (`EM_AARCH64`) binary.
pub fn emit_elf64_aarch64(module: &UpqModule) -> Result<Vec<u8>, A64Error> {
    let image = compile_module_aarch64(module, A64TargetOs::Linux)?;
    Ok(emit_elf64_aarch64_from_image(&image))
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, A64Error> {
    if let Some(id) = module.entry_fn_id {
        return Ok(id);
    }
    if let Some(sig) = module.find_sig_by_name("main") {
        return Ok(sig.fn_def_id);
    }
    if module.functions.len() == 1 {
        return Ok(module.functions[0].fn_def_id);
    }
    Err(A64Error::MissingEntryFunction)
}

fn emit_start_stub(asm: &mut A64Emitter, os: A64TargetOs, main_label: A64Label) {
    asm.bl(main_label);
    // `x0` holds `main`'s return code; invoke OS exit syscall directly.
    asm.emit_syscall(os, LINUX_A64_SYS_EXIT, MACOS_A64_SYS_EXIT);
    asm.brk(1);
}

/// Emits `__gift_print_i64(x0: i64)`: converts signed `i64` (including `i64::MIN`)
/// into ASCII decimal + `'\n'` inside a stack buffer and writes to stdout (`fd = 1`).
fn emit_print_i64(asm: &mut A64Emitter, os: A64TargetOs, label: A64Label) {
    asm.bind_label(label);
    asm.stp_pre(A64Reg::FP, A64Reg::LR, A64Reg::SP, -2);
    asm.mov_sp(A64Reg::FP, A64Reg::SP);
    // 48-byte 16-byte-aligned stack buffer (max "-9223372036854775808\n" = 21 bytes).
    asm.sub_imm(A64Reg::SP, A64Reg::SP, 48);

    // X9 = SP + 47 (backward write cursor); store trailing '\n'.
    asm.add_imm(A64Reg::X9, A64Reg::SP, 47);
    asm.movz(A64Reg::X10, u16::from(b'\n'), 0);
    asm.strb_uoff(A64Reg::X10, A64Reg::X9, 0);

    // Track sign in X11 (0 = non-negative, 1 = negative); negate if < 0.
    let non_neg = asm.new_label();
    asm.movz(A64Reg::X11, 0, 0);
    asm.cmp_imm(A64Reg::X0, 0);
    asm.b_cond(A64Cond::Ge, non_neg);
    asm.movz(A64Reg::X11, 1, 0);
    asm.neg(A64Reg::X0, A64Reg::X0);
    asm.bind_label(non_neg);

    // Extract base-10 digits in reverse using unsigned division by 10.
    let digit_loop = asm.new_label();
    asm.movz(A64Reg::X12, 10, 0);
    asm.bind_label(digit_loop);
    asm.udiv(A64Reg::X13, A64Reg::X0, A64Reg::X12);
    asm.msub(A64Reg::X14, A64Reg::X13, A64Reg::X12, A64Reg::X0);
    asm.add_imm(A64Reg::X14, A64Reg::X14, u16::from(b'0'));
    asm.sub_imm(A64Reg::X9, A64Reg::X9, 1);
    asm.strb_uoff(A64Reg::X14, A64Reg::X9, 0);
    asm.mov_rr(A64Reg::X0, A64Reg::X13);
    asm.cbnz(A64Reg::X0, digit_loop);

    // Prepend '-' if negative.
    let sign_done = asm.new_label();
    asm.cbz(A64Reg::X11, sign_done);
    asm.sub_imm(A64Reg::X9, A64Reg::X9, 1);
    asm.movz(A64Reg::X10, u16::from(b'-'), 0);
    asm.strb_uoff(A64Reg::X10, A64Reg::X9, 0);
    asm.bind_label(sign_done);

    // X2 = (SP + 48) - X9 = total byte length; X1 = X9 (buf); X0 = 1 (stdout).
    asm.add_imm(A64Reg::X10, A64Reg::SP, 48);
    asm.sub(A64Reg::X2, A64Reg::X10, A64Reg::X9);
    asm.mov_rr(A64Reg::X1, A64Reg::X9);
    asm.movz(A64Reg::X0, 1, 0);
    asm.emit_syscall(os, LINUX_A64_SYS_WRITE, MACOS_A64_SYS_WRITE);

    asm.movz(A64Reg::X0, 0, 0);
    asm.mov_sp(A64Reg::SP, A64Reg::FP);
    asm.ldp_post(A64Reg::FP, A64Reg::LR, A64Reg::SP, 2);
    asm.ret();
}

#[inline]
const fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

#[inline]
fn slot_disp(node_idx: usize) -> Result<i32, A64Error> {
    let offset = (node_idx + 1)
        .checked_mul(8)
        .ok_or(A64Error::FrameTooLarge(usize::MAX))?;
    let disp = i32::try_from(offset).map_err(|_| A64Error::FrameTooLarge(offset))?;
    Ok(-disp)
}

struct LowerCtx<'a> {
    asm: &'a mut A64Emitter,
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    fn_labels: &'a BTreeMap<u64, A64Label>,
    print_i64_label: A64Label,
    trap_label: A64Label,
    block_labels: Vec<A64Label>,
}

impl LowerCtx<'_> {
    fn lower_function(&mut self, fn_label: A64Label) -> Result<(), A64Error> {
        if !self.arena.validate() {
            return Err(A64Error::InvalidArena(self.arena.fn_def_id));
        }

        // Deterministic Sea-of-Nodes Global Code Motion scheduling soundness check.
        let gcm_plan = run_gcm(self.arena);
        if !verify_gcm_dominance_soundness(self.arena, &gcm_plan) {
            return Err(A64Error::InvalidArena(self.arena.fn_def_id));
        }

        // Deterministic George & Appel IRC register-allocation sanity verification.
        let irc_plan = allocate_registers_irc(self.arena, ALLOCATABLE_REGS.len());
        if irc_plan.locations.len() != self.arena.nodes.len() {
            return Err(A64Error::InvalidArena(self.arena.fn_def_id));
        }

        let node_count = self.arena.nodes.len();
        let max_stack_call_args = self.compute_max_stack_call_args();
        let call_area = align_up_16(max_stack_call_args * 8);
        let locals_area = align_up_16(node_count * 8);
        let frame_size = align_up_16(locals_area + call_area);
        let frame_u32 =
            u32::try_from(frame_size).map_err(|_| A64Error::FrameTooLarge(frame_size))?;

        // AAPCS64 prologue: save (x29, x30), establish frame pointer, allocate aligned locals.
        self.asm.bind_label(fn_label);
        self.asm.stp_pre(A64Reg::FP, A64Reg::LR, A64Reg::SP, -2);
        self.asm.mov_sp(A64Reg::FP, A64Reg::SP);
        self.asm.sub_sp(frame_u32);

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
        self.asm.movz(A64Reg::X0, 0, 0);
        self.emit_epilogue();
        Ok(())
    }

    fn emit_epilogue(&mut self) {
        self.asm.mov_sp(A64Reg::SP, A64Reg::FP);
        self.asm.ldp_post(A64Reg::FP, A64Reg::LR, A64Reg::SP, 2);
        self.asm.ret();
    }

    fn compute_max_stack_call_args(&self) -> usize {
        let reg_cap = A64Reg::ARG_REGS.len();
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

    fn load_operand(&mut self, operand: u32, reg: A64Reg) -> Result<(), A64Error> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(A64Error::OutOfBounds(format!(
                "operand NodeId({operand}) out of bounds (node_count={})",
                self.arena.nodes.len()
            )));
        }
        self.asm.ldr_fp_slot(reg, slot_disp(idx)?);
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
    ) -> Result<(), A64Error> {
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
                            self.asm.ldr_fp_slot(A64Reg::X9, slot_disp(src_idx)?);
                            self.asm.str_fp_slot(A64Reg::X9, slot_disp(node_idx)?);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn lower_node(
        &mut self,
        node_idx: usize,
        cur_block: Option<u32>,
        fallthrough_block: Option<usize>,
    ) -> Result<(), A64Error> {
        let node = self.arena.nodes[node_idx];
        let op = node.opcode().ok_or(A64Error::UnsupportedOpcode {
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
                self.asm.movz(A64Reg::X9, 0, 0);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                if param_idx < A64Reg::ARG_REGS.len() {
                    self.asm.str_fp_slot(A64Reg::ARG_REGS[param_idx], dst);
                } else {
                    let stack_idx = param_idx - A64Reg::ARG_REGS.len();
                    let caller_disp = 16 + (stack_idx as i32) * 8;
                    self.asm.ldr_fp_slot(A64Reg::X9, caller_disp);
                    self.asm.str_fp_slot(A64Reg::X9, dst);
                }
            }

            OpCode::ConstInt => {
                let val = node.imm64().unwrap_or_else(|| u64::from(node.a));
                self.asm.mov_imm64(A64Reg::X9, val);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::ConstBool => {
                let val = u16::from(node.a != 0);
                self.asm.movz(A64Reg::X9, val, 0);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::IAdd => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.add(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::ISub => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.sub(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::IMul => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.mul(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::IDivS | OpCode::IRemS => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                // Mandatory div-by-zero trap check.
                self.asm.cbz(A64Reg::X10, self.trap_label);
                // Guard against i64::MIN / -1 overflow.
                let safe_div = self.asm.new_label();
                self.asm.mov_imm64(A64Reg::X11, (-1i64) as u64);
                self.asm.cmp(A64Reg::X10, A64Reg::X11);
                self.asm.b_cond(A64Cond::Ne, safe_div);
                self.asm.mov_imm64(A64Reg::X11, i64::MIN as u64);
                self.asm.cmp(A64Reg::X9, A64Reg::X11);
                self.asm.b_cond(A64Cond::Eq, self.trap_label);
                self.asm.bind_label(safe_div);

                self.asm.sdiv(A64Reg::X11, A64Reg::X9, A64Reg::X10);
                if op == OpCode::IDivS {
                    self.asm.str_fp_slot(A64Reg::X11, dst);
                } else {
                    self.asm
                        .msub(A64Reg::X12, A64Reg::X11, A64Reg::X10, A64Reg::X9);
                    self.asm.str_fp_slot(A64Reg::X12, dst);
                }
            }

            OpCode::IDivU | OpCode::IRemU => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.cbz(A64Reg::X10, self.trap_label);
                self.asm.udiv(A64Reg::X11, A64Reg::X9, A64Reg::X10);
                if op == OpCode::IDivU {
                    self.asm.str_fp_slot(A64Reg::X11, dst);
                } else {
                    self.asm
                        .msub(A64Reg::X12, A64Reg::X11, A64Reg::X10, A64Reg::X9);
                    self.asm.str_fp_slot(A64Reg::X12, dst);
                }
            }

            OpCode::INeg => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.asm.neg(A64Reg::X9, A64Reg::X9);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::BitAnd => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.and(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::BitOr => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.orr(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::BitXor => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.eor(A64Reg::X9, A64Reg::X9, A64Reg::X10);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::BitNot => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.asm.mvn(A64Reg::X9, A64Reg::X9);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                match op {
                    OpCode::Shl => self.asm.lslv(A64Reg::X9, A64Reg::X9, A64Reg::X10),
                    OpCode::ShrU => self.asm.lsrv(A64Reg::X9, A64Reg::X9, A64Reg::X10),
                    OpCode::ShrS => self.asm.asrv(A64Reg::X9, A64Reg::X9, A64Reg::X10),
                    _ => {}
                }
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or(A64Error::InvalidCmpPredicate {
                    node_idx,
                    pred: node.c,
                })?;
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.asm.cmp(A64Reg::X9, A64Reg::X10);
                self.asm.cset(A64Reg::X9, A64Cond::from_cmp_pred(pred));
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::Select | OpCode::CtSelect => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.load_operand(node.b, A64Reg::X10)?;
                self.load_operand(node.c, A64Reg::X11)?;
                self.asm.cmp_imm(A64Reg::X9, 0);
                self.asm
                    .csel(A64Reg::X9, A64Reg::X10, A64Reg::X11, A64Cond::Ne);
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::Load
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::Dup => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.asm.str_fp_slot(A64Reg::X9, dst);
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(A64Error::OutOfBounds(format!(
                        "Store target slot {target_slot} out of bounds"
                    )));
                }
                self.load_operand(node.b, A64Reg::X9)?;
                self.asm.str_fp_slot(A64Reg::X9, slot_disp(target_slot)?);
            }

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = *self.block_labels.get(target_idx).ok_or_else(|| {
                    A64Error::OutOfBounds(format!("Jump target block {target_idx} out of bounds"))
                })?;
                self.emit_phi_copies_for_edge(cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    self.asm.b(target_lbl);
                }
            }

            OpCode::Branch => {
                let then_idx = node.b as usize;
                let else_idx = node.c as usize;
                let then_lbl = *self.block_labels.get(then_idx).ok_or_else(|| {
                    A64Error::OutOfBounds(format!(
                        "Branch then-block {then_idx} out of bounds"
                    ))
                })?;
                let else_lbl = *self.block_labels.get(else_idx).ok_or_else(|| {
                    A64Error::OutOfBounds(format!(
                        "Branch else-block {else_idx} out of bounds"
                    ))
                })?;
                self.load_operand(node.a, A64Reg::X9)?;
                let then_has_phi = self.block_has_phi(then_idx);
                let else_has_phi = self.block_has_phi(else_idx);
                if !then_has_phi && !else_has_phi {
                    if fallthrough_block == Some(else_idx) {
                        self.asm.cbnz(A64Reg::X9, then_lbl);
                    } else if fallthrough_block == Some(then_idx) {
                        self.asm.cbz(A64Reg::X9, else_lbl);
                    } else {
                        self.asm.cbnz(A64Reg::X9, then_lbl);
                        self.asm.b(else_lbl);
                    }
                } else if fallthrough_block == Some(else_idx) {
                    let else_edge = self.asm.new_label();
                    self.asm.cbz(A64Reg::X9, else_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    self.asm.b(then_lbl);
                    self.asm.bind_label(else_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                } else {
                    let then_edge = self.asm.new_label();
                    self.asm.cbnz(A64Reg::X9, then_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                    self.asm.b(else_lbl);
                    self.asm.bind_label(then_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    if fallthrough_block != Some(then_idx) {
                        self.asm.b(then_lbl);
                    }
                }
            }

            OpCode::Call | OpCode::TailCall => {
                self.lower_call(node_idx, dst, op == OpCode::TailCall)?;
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    self.asm.movz(A64Reg::X0, 0, 0);
                } else {
                    self.load_operand(node.a, A64Reg::X0)?;
                }
                self.emit_epilogue();
            }

            OpCode::Trap | OpCode::Unreachable => {
                self.asm.brk(1);
            }

            OpCode::Assert => {
                self.load_operand(node.a, A64Reg::X9)?;
                self.asm.cbz(A64Reg::X9, self.trap_label);
            }

            other => {
                return Err(A64Error::UnsupportedOpcode {
                    node_idx,
                    opcode: other.as_u8(),
                    name: other.name(),
                });
            }
        }

        Ok(())
    }

    fn lower_call(&mut self, node_idx: usize, dst: i32, is_tail: bool) -> Result<(), A64Error> {
        let node = self.arena.nodes[node_idx];
        let callee_id = u64::from(node.a);

        let target_label = if let Some(&lbl) = self.fn_labels.get(&callee_id) {
            lbl
        } else if let Some(sig) = self.module.find_sig_by_id(callee_id) {
            match BuiltinIntrinsic::from_name(&sig.name) {
                Some(BuiltinIntrinsic::PrintI64) => self.print_i64_label,
                Some(BuiltinIntrinsic::Trap) => self.trap_label,
                _ => {
                    return Err(A64Error::UnresolvedCallee(format!(
                        "unresolved external callee `{}` (fn_def_id={callee_id})",
                        sig.name
                    )));
                }
            }
        } else {
            return Err(A64Error::UnresolvedCallee(format!(
                "unresolved callee fn_def_id={callee_id} at node {node_idx}"
            )));
        };

        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self
                .arena
                .ext_slice(node.b, node.c)
                .ok_or_else(|| {
                    A64Error::OutOfBounds(format!(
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

        let reg_cap = A64Reg::ARG_REGS.len();

        // Store overflow stack arguments at [sp + (i - 8) * 8] first.
        for (i, &arg_id) in args.iter().enumerate().skip(reg_cap) {
            let stack_off = ((i - reg_cap) * 8) as u32;
            self.load_operand(arg_id, A64Reg::X9)?;
            self.asm.str_uoff(A64Reg::X9, A64Reg::SP, stack_off);
        }

        // Load register arguments into x0..=x7.
        for (i, &arg_id) in args.iter().enumerate().take(reg_cap) {
            self.load_operand(arg_id, A64Reg::ARG_REGS[i])?;
        }

        self.asm.bl(target_label);
        self.asm.str_fp_slot(A64Reg::X0, dst);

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

    fn sample_const_module(val: u64) -> UpqModule {
        let mut module = UpqModule::new("a64_const_test");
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
    fn a64_emitter_exact_instruction_word_encodings() {
        let mut asm = A64Emitter::new();
        let lbl = asm.new_label();

        // Prologue / epilogue frame pair & SP move
        asm.stp_pre(A64Reg::FP, A64Reg::LR, A64Reg::SP, -2); // 0xA9BF7BFD
        asm.mov_sp(A64Reg::FP, A64Reg::SP); // 0x910003FD

        // MOVZ / MOVK
        asm.movz(A64Reg::X8, 93, 0); // 0xD2800BA8
        asm.movk(A64Reg::X0, 0x1234, 1); // 0xF2A24680

        // Arithmetic: ADD, SUB, MUL, SDIV, MSUB
        asm.add(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x8B020020
        asm.sub(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0xCB020020
        asm.mul(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x9B027C20
        asm.sdiv(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x9AC20C20
        asm.msub(A64Reg::X3, A64Reg::X0, A64Reg::X2, A64Reg::X1); // 0x9B028403

        // Bitwise & variable shifts: AND, ORR, EOR, LSLV, ASRV, LSRV
        asm.and(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x8A020020
        asm.orr(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0xAA020020
        asm.eor(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0xCA020020
        asm.lslv(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x9AC22020
        asm.lsrv(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x9AC22420
        asm.asrv(A64Reg::X0, A64Reg::X1, A64Reg::X2); // 0x9AC22820

        // CMP + CSET
        asm.cmp(A64Reg::X1, A64Reg::X2); // 0xEB02003F
        asm.cset(A64Reg::X0, A64Cond::Eq); // 0x9A9F17E0
        asm.cset(A64Reg::X0, A64Cond::Lt); // 0x9A9FA7E0

        // Branches & syscalls
        asm.cbz(A64Reg::X0, lbl); // forward +4 instructions
        asm.svc(0); // 0xD4000001 (Linux)
        asm.svc(0x80); // 0xD4001001 (macOS)
        asm.ldp_post(A64Reg::FP, A64Reg::LR, A64Reg::SP, 2); // 0xA8C17BFD
        asm.bind_label(lbl);
        asm.ret(); // 0xD65F03C0

        let img = asm
            .finish(0, A64TargetOs::Linux)
            .expect("branch fixups must resolve");
        let words: Vec<u32> = img
            .code
            .as_chunks::<4>().0.iter()
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        assert_eq!(words[0], 0xA9BF_7BFD); // stp x29, x30, [sp, #-16]!
        assert_eq!(words[1], 0x9100_03FD); // mov x29, sp
        assert_eq!(words[2], 0xD280_0BA8); // movz x8, #93
        assert_eq!(words[3], 0xF2A2_4680); // movk x0, #0x1234, lsl #16
        assert_eq!(words[4], 0x8B02_0020); // add x0, x1, x2
        assert_eq!(words[5], 0xCB02_0020); // sub x0, x1, x2
        assert_eq!(words[6], 0x9B02_7C20); // mul x0, x1, x2
        assert_eq!(words[7], 0x9AC2_0C20); // sdiv x0, x1, x2
        assert_eq!(words[8], 0x9B02_8403); // msub x3, x0, x2, x1
        assert_eq!(words[9], 0x8A02_0020); // and x0, x1, x2
        assert_eq!(words[10], 0xAA02_0020); // orr x0, x1, x2
        assert_eq!(words[11], 0xCA02_0020); // eor x0, x1, x2
        assert_eq!(words[12], 0x9AC2_2020); // lslv x0, x1, x2
        assert_eq!(words[13], 0x9AC2_2420); // lsrv x0, x1, x2
        assert_eq!(words[14], 0x9AC2_2820); // asrv x0, x1, x2
        assert_eq!(words[15], 0xEB02_003F); // cmp x1, x2
        assert_eq!(words[16], 0x9A9F_17E0); // cset x0, eq
        assert_eq!(words[17], 0x9A9F_A7E0); // cset x0, lt
        assert_eq!(words[18], 0xB400_0080); // cbz x0, +4 words (+16 bytes)
        assert_eq!(words[19], 0xD400_0001); // svc #0
        assert_eq!(words[20], 0xD400_1001); // svc #0x80
        assert_eq!(words[21], 0xA8C1_7BFD); // ldp x29, x30, [sp], #16
        assert_eq!(words[22], 0xD65F_03C0); // ret
    }

    #[test]
    fn elf64_aarch64_header_and_segments_are_valid() {
        let module = sample_const_module(42);
        let elf = emit_elf64_aarch64(&module).expect("AArch64 ELF64 emission must succeed");
        assert!(elf.len() > ELF64_A64_TEXT_FILE_OFFSET as usize);
        assert!(
            (elf.len() - ELF64_A64_TEXT_FILE_OFFSET as usize).is_multiple_of(4),
            "AArch64 code section must be 4-byte instruction-aligned"
        );

        assert_eq!(&elf[0..4], &[0x7F, b'E', b'L', b'F']);
        assert_eq!(elf[4], 2); // ELFCLASS64
        assert_eq!(elf[5], 1); // ELFDATA2LSB
        assert_eq!(read_u16_le(&elf, 16), ET_EXEC);
        assert_eq!(read_u16_le(&elf, 18), EM_AARCH64); // 183
        assert_eq!(read_u64_le(&elf, 24), ELF64_A64_TEXT_VADDR);
        assert_eq!(read_u64_le(&elf, 32), 64);
        assert_eq!(read_u16_le(&elf, 52), ELF64_A64_EHDR_SIZE);
        assert_eq!(read_u16_le(&elf, 54), ELF64_A64_PHDR_SIZE);
        assert_eq!(read_u16_le(&elf, 56), 2);

        // PT_LOAD (PF_R | PF_X)
        assert_eq!(read_u32_le(&elf, 64), PT_LOAD);
        assert_eq!(read_u32_le(&elf, 68), PF_R | PF_X);
        assert_eq!(read_u64_le(&elf, 72), ELF64_A64_TEXT_FILE_OFFSET);
        assert_eq!(read_u64_le(&elf, 80), ELF64_A64_TEXT_VADDR);
        let code_len = (elf.len() as u64) - ELF64_A64_TEXT_FILE_OFFSET;
        assert_eq!(read_u64_le(&elf, 96), code_len);
        assert_eq!(read_u64_le(&elf, 104), code_len);

        // Entry instruction at 0x1000 is `BL main` (top 6 bits == 0b100101 -> 0x94..0x97)
        let first_word = read_u32_le(&elf, ELF64_A64_TEXT_FILE_OFFSET as usize);
        assert_eq!(first_word >> 26, 0b100101);
        // Followed by `MOVZ X8, #93` and `SVC #0`
        let second_word = read_u32_le(&elf, (ELF64_A64_TEXT_FILE_OFFSET as usize) + 4);
        let third_word = read_u32_le(&elf, (ELF64_A64_TEXT_FILE_OFFSET as usize) + 8);
        assert_eq!(second_word, 0xD280_0BA8);
        assert_eq!(third_word, 0xD400_0001);
    }

    #[test]
    fn compile_module_aarch64_handles_macos_syscalls_arith_cmp_branch_and_print() {
        let mut module = UpqModule::new("a64_full_test");
        module.intern_default_types();

        let inline_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Intrinsic declaration for print_i64 (fn_def_id = 100)
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 100,
            name: String::from("print_i64"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        let b_then = cfg.new_block();
        let b_else = cfg.new_block();

        cfg.switch_to_block(b0);
        let a = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                100,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let b = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                7,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rem = cfg.emit(
            UpqNode::new(OpCode::IRemS, inline_meta, NodeFlags::EMPTY, a.raw(), b.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cmp = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                inline_meta,
                NodeFlags::EMPTY,
                rem.raw(),
                b.raw(),
                CmpPred::LtS as u32,
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Branch, inline_meta, term_flags, cmp.raw(), b_then.0, b_else.0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_then);
        cfg.emit(
            UpqNode::new(
                OpCode::Call,
                inline_meta,
                NodeFlags::EMPTY,
                100,
                rem.raw(),
                NodeId::NONE.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Return, inline_meta, term_flags, rem.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_else);
        cfg.emit(
            UpqNode::new(OpCode::Return, inline_meta, term_flags, b.raw(), 0, 0),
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

        let compiled =
            compile_module_aarch64(&module, A64TargetOs::MacOs).expect("macOS ARM64 compilation");
        assert_eq!(compiled.entry_offset, 0);
        assert_eq!(compiled.os, A64TargetOs::MacOs);
        assert!(compiled.code.len().is_multiple_of(4));

        // Verify `_start` emits `BL main`, `MOVZ X16, #1`, `SVC #0x80`.
        let w0 = read_u32_le(&compiled.code, 0);
        let w1 = read_u32_le(&compiled.code, 4);
        let w2 = read_u32_le(&compiled.code, 8);
        assert_eq!(w0 >> 26, 0b100101); // BL
        assert_eq!(w1, 0xD280_0030); // MOVZ X16, #1
        assert_eq!(w2, 0xD400_1001); // SVC #0x80
    }

    #[test]
    fn a64_pettis_hansen_cold_block_sinking_and_fallthrough_elision() {
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Cold trap block (b1_cold) sits between b0 and hot chain (b2_hot -> b3_exit).
        // Pettis-Hansen must sink b1_cold to the tail and elide both fall-through `B` jumps.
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

        let mut ph_mod = UpqModule::new("a64_pettis_hansen_demo");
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

        let mut ph_asm = A64Emitter::new();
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
                .expect("AArch64 Pettis-Hansen lowering must succeed");
        }

        // Only the single conditional `CBZ` to `b1_cold` remains;
        // both fall-through unconditional `B` jumps (b0->b2_hot and b2_hot->b3_exit) were elided.
        assert_eq!(ph_asm.fixups.len(), 1);
        assert_eq!(ph_asm.fixups[0].kind, BranchFixupKind::Imm19);
        ph_asm.bind_label(ph_print_lbl);
        ph_asm.bind_label(ph_trap_lbl);
        let ph_img = ph_asm
            .finish(0, A64TargetOs::Linux)
            .expect("AArch64 fixups must resolve");
        let words: Vec<u32> = ph_img
            .code
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();

        // No unconditional `B` instruction (top 6 bits == 0b000101) should remain.
        assert!(
            words.iter().all(|&w| (w >> 26) != 0b000101),
            "redundant unconditional B jumps must be elided"
        );

        // Cold `BRK #1` (0xD420_0020) must be emitted AFTER the hot `RET` (0xD65F_03C0) of `b3_exit`.
        let hot_ret_pos = words
            .iter()
            .position(|&w| w == 0xD65F_03C0)
            .expect("hot RET must be emitted");
        let cold_brk_pos = words
            .iter()
            .position(|&w| w == 0xD420_0020)
            .expect("cold BRK #1 must be emitted");
        assert!(
            cold_brk_pos > hot_ret_pos,
            "cold trap BRK at word {cold_brk_pos} must appear after hot RET at word {hot_ret_pos}"
        );
    }
}
