// SPDX-License-Identifier: MPL-2.0
//! Direct AArch64 (ARM64) machine-code emitter, `UpqModule` compiler,
//! and Linux AArch64 ELF64 binary emitter.
//!
//! Emits fixed-width 32-bit little-endian ARMv8-A instructions for Linux AArch64
//! (`SVC #0`, `x8`) and macOS ARM64 (`SVC #0x80`, `x16`), including `_start`,
//! `__gift_trap`, `__gift_print_i64`, and GPQ-SSA lowering from [`gift_ir::module::UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root (`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`).

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, IrTypeInfo, TY_BOOL, TY_I64, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, Location};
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
const ELF64_A64_BSS_ARENA_SIZE: u64 = 0x1_0000;
const ELF64_A64_BSS_ARENA_LIMIT: u64 = ELF64_A64_BSS_ARENA_SIZE - 8;
const A64_UOFF8_MAX_BYTES: u32 = 4095 * 8;

/// Linux AArch64 `SYS_write` syscall number (`x8 = 64`).
pub const LINUX_A64_SYS_WRITE: u16 = 64;
/// Linux AArch64 `SYS_exit` syscall number (`x8 = 93`).
pub const LINUX_A64_SYS_EXIT: u16 = 93;
/// Linux AArch64 `SYS_exit_group` syscall number (`x8 = 94`).
pub const LINUX_A64_SYS_EXIT_GROUP: u16 = 94;
/// macOS ARM64 `SYS_exit` syscall number (`x16 = 1`).
pub const MACOS_A64_SYS_EXIT: u16 = 1;
/// macOS ARM64 `SYS_write` syscall number (`x16 = 4`).
pub const MACOS_A64_SYS_WRITE: u16 = 4;

const OP_RET: u32 = 0xD65F_03C0;

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Errors returned during AArch64 encoding, lowering, or ELF64 emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum A64Error {
    MissingEntryFunction,
    MissingFunction(u64),
    InvalidArena(u64),
    UnsupportedOpcode {
        node_idx: usize,
        opcode: u8,
        name: &'static str,
    },
    InvalidCmpPredicate {
        node_idx: usize,
        pred: u32,
    },
    OutOfBounds(String),
    UnresolvedCallee(String),
    FrameTooLarge(usize),
    UnboundLabel(u32),
    BranchOutOfRange {
        at_offset: usize,
        delta_words: isize,
    },
}

impl fmt::Display for A64Error {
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
            } => {
                write!(
                    f,
                    "unsupported UPQ opcode {name} ({opcode:#04x}) in AArch64 lowering at node {node_idx}"
                )
            }
            Self::InvalidCmpPredicate { node_idx, pred } => {
                write!(f, "invalid ICmp predicate {pred} at node {node_idx}")
            }
            Self::OutOfBounds(msg) | Self::UnresolvedCallee(msg) => f.write_str(msg),
            Self::FrameTooLarge(bytes) => write!(
                f,
                "AArch64 stack frame size {bytes} bytes exceeds encodable limit"
            ),
            Self::UnboundLabel(id) => write!(f, "unbound AArch64 label {id}"),
            Self::BranchOutOfRange {
                at_offset,
                delta_words,
            } => {
                write!(
                    f,
                    "AArch64 branch at offset {at_offset:#x} out of range (delta={delta_words} words)"
                )
            }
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

macro_rules! def_a64_regs {
    ($($name:ident = $idx:expr),* $(,)?) => { $(pub const $name: Self = Self($idx);)* };
}

impl A64Reg {
    def_a64_regs!(
        X0 = 0,
        X1 = 1,
        X2 = 2,
        X3 = 3,
        X4 = 4,
        X5 = 5,
        X6 = 6,
        X7 = 7,
        X8 = 8,
        X9 = 9,
        X10 = 10,
        X11 = 11,
        X12 = 12,
        X13 = 13,
        X14 = 14,
        X15 = 15,
        X16 = 16,
        X17 = 17,
        X18 = 18,
        X19 = 19,
        X29 = 29,
        X30 = 30,
        FP = 29,
        LR = 30,
        SP = 31,
        XZR = 31,
    );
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
    /// Constructs an AArch64 register from its low 5-bit architectural index.
    #[must_use]
    pub const fn from_index(idx: u8) -> Self {
        Self(idx & 0x1F)
    }
    /// Returns the 5-bit architectural register encoding.
    #[must_use]
    pub const fn enc(self) -> u32 {
        (self.0 & 0x1F) as u32
    }
}

/// ARMv8-A 4-bit condition code encodings for `B.<cond>`, `CSET`, and `CSEL`.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum A64Cond {
    Eq = 0x0,
    Ne = 0x1,
    Cs = 0x2,
    Cc = 0x3,
    Hi = 0x8,
    Ls = 0x9,
    Ge = 0xA,
    Lt = 0xB,
    Gt = 0xC,
    Le = 0xD,
}

impl A64Cond {
    /// Converts a GPQ-SSA [`CmpPred`] into the corresponding AArch64 condition code.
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
    /// Returns the 4-bit architectural condition encoding.
    #[must_use]
    pub const fn enc(self) -> u32 {
        self as u32
    }
    /// Returns the inverted 4-bit condition encoding (toggles bit 0).
    #[must_use]
    pub const fn invert_enc(self) -> u32 {
        (self as u32) ^ 1
    }
    /// Returns the logical negation of this condition code.
    #[must_use]
    pub const fn invert(self) -> Self {
        match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Cs => Self::Cc,
            Self::Cc => Self::Cs,
            Self::Hi => Self::Ls,
            Self::Ls => Self::Hi,
            Self::Ge => Self::Lt,
            Self::Lt => Self::Ge,
            Self::Gt => Self::Le,
            Self::Le => Self::Gt,
        }
    }
    /// Returns the equivalent condition code when comparison operands are swapped.
    #[must_use]
    pub const fn swap_operands(self) -> Self {
        match self {
            Self::Eq => Self::Eq,
            Self::Ne => Self::Ne,
            Self::Cs => Self::Ls,
            Self::Cc => Self::Hi,
            Self::Hi => Self::Cc,
            Self::Ls => Self::Cs,
            Self::Ge => Self::Le,
            Self::Lt => Self::Gt,
            Self::Gt => Self::Lt,
            Self::Le => Self::Ge,
        }
    }
}

/// Opaque code label identifier managed by [`A64Emitter`].
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct A64Label(pub u32);

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BranchFixupKind {
    Imm26,
    Imm19,
}

impl BranchFixupKind {
    const fn layout(self) -> (u32, u32, u32) {
        match self {
            Self::Imm26 => (25, 0x03FF_FFFF, 0),
            Self::Imm19 => (18, 0x0007_FFFF, 5),
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct BranchFixup {
    inst_offset: usize,
    target: A64Label,
    kind: BranchFixupKind,
}

/// Finalized AArch64 machine-code image ready for ELF64 or Mach-O 64 packaging.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CompiledA64 {
    pub code: Vec<u8>,
    pub entry_offset: usize,
    pub os: A64TargetOs,
    /// Instruction byte offsets of `ADRP` placeholders targeting the 64 KiB BSS aggregate arena.
    pub bss_fixups: Vec<usize>,
}

/// Fixed-width 32-bit little-endian AArch64 (ARM64) instruction encoder.
#[derive(Debug, Default, Clone)]
pub struct A64Emitter {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<BranchFixup>,
    bss_fixups: Vec<usize>,
}

macro_rules! a64_emit_table {
    (mov_wide: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rd: A64Reg, imm16: u16, hw: u8) { self.emit_mov_wide($op, rd, imm16, hw); })*
    };
    (dp_reg: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) { self.emit_dp_reg($op, rd, rn, rm); })*
    };
    (imm12: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rd: A64Reg, rn: A64Reg, imm12: u16) { self.emit_imm12($op, rd, rn, imm12); })*
    };
    (uoff8: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rt: A64Reg, rn: A64Reg, byte_offset: u32) {
            debug_assert!(
                (byte_offset & 7) == 0 && byte_offset <= A64_UOFF8_MAX_BYTES,
                "AArch64 uoff8 byte_offset {byte_offset} out of 0..=32760 8-byte-aligned range"
            );
            self.emit_imm12($op, rt, rn, ((byte_offset / 8) & 0xFFF) as u16);
        })*
    };
    (unscaled: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rt: A64Reg, rn: A64Reg, simm9: i16) { self.emit_unscaled($op, rt, rn, simm9); })*
    };
    (pair: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rt1: A64Reg, rt2: A64Reg, rn: A64Reg, imm7: i8) { self.emit_pair($op, rt1, rt2, rn, imm7); })*
    };
    (br26: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, target: A64Label) { self.emit_branch($op, target, BranchFixupKind::Imm26); })*
    };
    (br19_reg: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, rt: A64Reg, target: A64Label) { self.emit_branch($op | rt.enc(), target, BranchFixupKind::Imm19); })*
    };
    (sys: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits AArch64 `", stringify!($name), "`.")] pub fn $name(&mut self, imm16: u16) { self.emit_u32($op | (u32::from(imm16) << 5)); })*
    };
}

impl A64Emitter {
    #[must_use]
    /// Creates an empty AArch64 instruction buffer.
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    /// Returns the current emitted byte offset.
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    /// Allocates a new unbound branch target label.
    pub fn new_label(&mut self) -> A64Label {
        let id = A64Label(self.labels.len() as u32);
        self.labels.push(None);
        id
    }

    /// Binds `label` to the current instruction byte offset.
    pub fn bind_label(&mut self, label: A64Label) {
        self.labels[label.0 as usize] = Some(self.code.len());
    }
    /// Appends a single little-endian 32-bit ARMv8-A instruction word.
    pub fn emit_u32(&mut self, word: u32) {
        self.code.extend_from_slice(&word.to_le_bytes());
    }

    // --- Compact 32-bit fixed-width instruction format encoders ---

    fn emit_mov_wide(&mut self, op: u32, rd: A64Reg, imm16: u16, hw: u8) {
        self.emit_u32(op | ((u32::from(hw) & 0x3) << 21) | (u32::from(imm16) << 5) | rd.enc());
    }
    fn emit_dp_reg(&mut self, op: u32, rd: A64Reg, rn: A64Reg, rm: A64Reg) {
        self.emit_u32(op | (rm.enc() << 16) | (rn.enc() << 5) | rd.enc());
    }
    fn emit_imm12(&mut self, op: u32, rd: A64Reg, rn: A64Reg, imm12: u16) {
        self.emit_u32(op | ((u32::from(imm12) & 0xFFF) << 10) | (rn.enc() << 5) | rd.enc());
    }
    fn emit_pair(&mut self, op: u32, rt1: A64Reg, rt2: A64Reg, rn: A64Reg, imm7: i8) {
        self.emit_u32(
            op | ((u32::from(imm7 as u8) & 0x7F) << 15)
                | (rt2.enc() << 10)
                | (rn.enc() << 5)
                | rt1.enc(),
        );
    }
    fn emit_unscaled(&mut self, op: u32, rt: A64Reg, rn: A64Reg, simm9: i16) {
        self.emit_u32(op | ((u32::from(simm9 as u16) & 0x1FF) << 12) | (rn.enc() << 5) | rt.enc());
    }
    fn emit_branch(&mut self, word: u32, target: A64Label, kind: BranchFixupKind) {
        let inst_offset = self.code.len();
        self.emit_u32(word);
        self.fixups.push(BranchFixup {
            inst_offset,
            target,
            kind,
        });
    }

    fn emit_fp_slot(&mut self, is_load: bool, rt: A64Reg, disp: i32) {
        let (unscaled_op, uoff_op) = if is_load {
            (0xF840_0000, 0xF940_0000)
        } else {
            (0xF800_0000, 0xF900_0000)
        };
        if (-256..=255).contains(&disp) {
            self.emit_unscaled(unscaled_op, rt, A64Reg::FP, disp as i16);
        } else if let Ok(u) = u32::try_from(disp)
            && u.is_multiple_of(8)
            && u <= 32_760
        {
            self.emit_imm12(uoff_op, rt, A64Reg::FP, ((u / 8) & 0xFFF) as u16);
        } else {
            self.mov_imm64(A64Reg::X15, u64::from(disp.unsigned_abs()));
            self.emit_dp_reg(
                if disp < 0 { 0xCB00_0000 } else { 0x8B00_0000 },
                A64Reg::X15,
                A64Reg::FP,
                A64Reg::X15,
            );
            self.emit_imm12(uoff_op, rt, A64Reg::X15, 0);
        }
    }

    // --- Table-driven ARMv8-A instruction emitters ---

    a64_emit_table!(mov_wide: movz => 0xD280_0000, movk => 0xF280_0000, movn => 0x9280_0000);
    a64_emit_table!(dp_reg:
        add => 0x8B00_0000, add_ext => 0x8B20_6000,
        sub => 0xCB00_0000, sub_ext => 0xCB20_6000,
        mul => 0x9B00_7C00, sdiv => 0x9AC0_0C00, udiv => 0x9AC0_0800,
        and => 0x8A00_0000, orr => 0xAA00_0000, eor => 0xCA00_0000,
        lslv => 0x9AC0_2000, lsrv => 0x9AC0_2400, asrv => 0x9AC0_2800,
    );
    a64_emit_table!(imm12: add_imm => 0x9100_0000, sub_imm => 0xD100_0000, strb_uoff => 0x3900_0000);
    a64_emit_table!(uoff8: str_uoff => 0xF900_0000, ldr_uoff => 0xF940_0000);

    /// Loads `rt` from `[base + byte_offset]`, falling back to `scratch` address calculation
    /// when `byte_offset` exceeds AArch64's 32,760-byte `imm12 * 8` unsigned-offset limit.
    pub fn ldr_mem_at(&mut self, rt: A64Reg, base: A64Reg, byte_offset: u64, scratch: A64Reg) {
        if byte_offset <= u64::from(A64_UOFF8_MAX_BYTES) && (byte_offset & 7) == 0 {
            self.ldr_uoff(rt, base, byte_offset as u32);
        } else {
            self.mov_imm64(scratch, byte_offset);
            self.add(scratch, base, scratch);
            self.ldr_uoff(rt, scratch, 0);
        }
    }

    /// Stores `rt` to `[base + byte_offset]`, falling back to `scratch` address calculation
    /// when `byte_offset` exceeds AArch64's 32,760-byte `imm12 * 8` unsigned-offset limit.
    pub fn str_mem_at(&mut self, rt: A64Reg, base: A64Reg, byte_offset: u64, scratch: A64Reg) {
        if byte_offset <= u64::from(A64_UOFF8_MAX_BYTES) && (byte_offset & 7) == 0 {
            self.str_uoff(rt, base, byte_offset as u32);
        } else {
            self.mov_imm64(scratch, byte_offset);
            self.add(scratch, base, scratch);
            self.str_uoff(rt, scratch, 0);
        }
    }
    a64_emit_table!(unscaled: stur => 0xF800_0000, ldur => 0xF840_0000);
    a64_emit_table!(pair: stp_pre => 0xA980_0000, ldp_post => 0xA8C0_0000);
    a64_emit_table!(br26: b => 0x1400_0000, bl => 0x9400_0000);
    a64_emit_table!(br19_reg: cbz => 0xB400_0000, cbnz => 0xB500_0000);
    a64_emit_table!(sys: svc => 0xD400_0001, brk => 0xD420_0000);

    /// Emits AArch64 `DMB ISH` (Inner Shareable full memory barrier, `0xD503_3BBF`).
    pub fn dmb_ish(&mut self) {
        self.emit_u32(0xD503_3BBF);
    }

    /// Emits a compact `MOVZ`/`MOVK` sequence loading 64-bit immediate `val` into `rd`.
    pub fn mov_imm64(&mut self, rd: A64Reg, val: u64) {
        self.movz(rd, (val & 0xFFFF) as u16, 0);
        for hw in 1u8..4 {
            let chunk = ((val >> (u32::from(hw) * 16)) & 0xFFFF) as u16;
            if chunk != 0 {
                self.movk(rd, chunk, hw);
            }
        }
    }

    /// Emits a 64-bit register-to-register move (`ORR rd, XZR, rm`), eliding self-moves.
    pub fn mov_rr(&mut self, rd: A64Reg, rm: A64Reg) {
        if rd != rm {
            self.orr(rd, A64Reg::XZR, rm);
        }
    }
    /// Emits `ADD rd, rn, #0` to transfer between general-purpose registers and `SP`.
    pub fn mov_sp(&mut self, rd: A64Reg, rn: A64Reg) {
        if rd != rn {
            self.add_imm(rd, rn, 0);
        }
    }
    /// Emits `NEG rd, rm` (`SUB rd, XZR, rm`).
    pub fn neg(&mut self, rd: A64Reg, rm: A64Reg) {
        self.sub(rd, A64Reg::XZR, rm);
    }
    /// Emits bitwise NOT (`MVN rd, rm` / `ORN rd, XZR, rm`).
    pub fn mvn(&mut self, rd: A64Reg, rm: A64Reg) {
        self.emit_dp_reg(0xAA20_0000, rd, A64Reg::XZR, rm);
    }
    /// Emits `CMP rn, rm` (`SUBS XZR, rn, rm`) updating NZCV flags.
    pub fn cmp(&mut self, rn: A64Reg, rm: A64Reg) {
        self.emit_dp_reg(0xEB00_0000, A64Reg::XZR, rn, rm);
    }
    /// Emits `CMP rn, #imm12` (`SUBS XZR, rn, #imm12`) updating NZCV flags.
    pub fn cmp_imm(&mut self, rn: A64Reg, imm12: u16) {
        self.emit_imm12(0xF100_0000, A64Reg::XZR, rn, imm12);
    }
    /// Emits `CSET rd, cond` setting `rd` to `1` if `cond` holds and `0` otherwise.
    pub fn cset(&mut self, rd: A64Reg, cond: A64Cond) {
        self.emit_u32(0x9A9F_07E0 | (cond.invert_enc() << 12) | rd.enc());
    }
    /// Emits a PC-relative conditional branch `B.<cond> target` with label fixup.
    pub fn b_cond(&mut self, cond: A64Cond, target: A64Label) {
        self.emit_branch(0x5400_0000 | cond.enc(), target, BranchFixupKind::Imm19);
    }
    /// Emits `RET` returning to the address in link register `X30`.
    pub fn ret(&mut self) {
        self.emit_u32(OP_RET);
    }
    /// Emits a 64-bit store from `rt` to the frame-pointer slot `[FP + disp]`.
    pub fn str_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        self.emit_fp_slot(false, rt, disp);
    }
    /// Emits a 64-bit load into `rt` from the frame-pointer slot `[FP + disp]`.
    pub fn ldr_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        self.emit_fp_slot(true, rt, disp);
    }

    /// Emits `MSUB rd, rn, rm, ra` computing `ra - (rn * rm)`.
    pub fn msub(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, ra: A64Reg) {
        self.emit_u32(
            0x9B00_8000 | (rm.enc() << 16) | (ra.enc() << 10) | (rn.enc() << 5) | rd.enc(),
        );
    }

    /// Emits `SBFX rd, rn, #0, #width` (`SBFM rd, rn, #0, #(width - 1)`) sign-extending
    /// the low `width` bits (`1..=64`) of `rn` into 64-bit `rd` (`SXTB`/`SXTH`/`SXTW`).
    pub fn sbfx_low(&mut self, rd: A64Reg, rn: A64Reg, width: u8) {
        if width == 0 || width >= 64 {
            self.mov_rr(rd, rn);
            return;
        }
        let imms = u32::from(width - 1) & 0x3F;
        self.emit_u32(0x9340_0000 | (imms << 10) | (rn.enc() << 5) | rd.enc());
    }

    /// Emits `UBFX rd, rn, #0, #width` (`UBFM rd, rn, #0, #(width - 1)`) zero-extending
    /// and masking the low `width` bits (`1..=64`) of `rn` into 64-bit `rd` (`UXTB`/`UXTH`/`UXTW`).
    pub fn ubfx_low(&mut self, rd: A64Reg, rn: A64Reg, width: u8) {
        if width == 0 || width >= 64 {
            self.mov_rr(rd, rn);
            return;
        }
        let imms = u32::from(width - 1) & 0x3F;
        self.emit_u32(0xD340_0000 | (imms << 10) | (rn.enc() << 5) | rd.enc());
    }

    /// Emits branchless conditional select `CSEL rd, rn, rm, cond`.
    pub fn csel(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, cond: A64Cond) {
        self.emit_u32(
            0x9A80_0000 | (rm.enc() << 16) | (cond.enc() << 12) | (rn.enc() << 5) | rd.enc(),
        );
    }

    /// Emits stack-pointer subtraction `SUB SP, SP, #bytes` for frame allocation.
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

    /// Emits a placeholder `ADRP rd, #0` recorded for static BSS aggregate-arena relocation.
    pub fn adrp_bss(&mut self, rd: A64Reg) {
        self.bss_fixups.push(self.code.len());
        self.emit_u32(0x9000_0000 | rd.enc());
    }

    /// Emits an OS-specific supervisor call (`SVC #0` on Linux, `SVC #0x80` on macOS).
    pub fn emit_syscall(&mut self, os: A64TargetOs, linux_num: u16, macos_num: u16) {
        let (reg, num, svc_imm) = match os {
            A64TargetOs::Linux => (A64Reg::X8, linux_num, 0),
            A64TargetOs::MacOs => (A64Reg::X16, macos_num, 0x80),
        };
        self.movz(reg, num, 0);
        self.svc(svc_imm);
    }

    /// Strips fall-through unconditional branches (`B +4`) while remapping labels,
    /// fixups, and `entry_offset`.
    fn strip_fallthrough_branches(&mut self, entry_offset: &mut usize) {
        loop {
            let mut removed: Vec<usize> = self
                .fixups
                .iter()
                .filter_map(|f| {
                    let ok = f.kind == BranchFixupKind::Imm26
                        && (read_u32_le(&self.code, f.inst_offset) >> 26) == 0b000101
                        && self.labels.get(f.target.0 as usize).copied().flatten()
                            == Some(f.inst_offset + 4);
                    ok.then_some(f.inst_offset)
                })
                .collect();
            if removed.is_empty() {
                break;
            }
            removed.sort_unstable();
            removed.dedup();
            let remap = |off: usize| off - 4 * removed.partition_point(|&r| r < off);

            let mut compacted = Vec::with_capacity(self.code.len() - 4 * removed.len());
            for (i, chunk) in self.code.as_chunks::<4>().0.iter().enumerate() {
                if removed.binary_search(&(i * 4)).is_err() {
                    compacted.extend_from_slice(chunk);
                }
            }
            self.code = compacted;
            *entry_offset = remap(*entry_offset);
            self.labels
                .iter_mut()
                .flatten()
                .for_each(|o| *o = remap(*o));
            self.fixups
                .retain(|f| removed.binary_search(&f.inst_offset).is_err());
            self.fixups
                .iter_mut()
                .for_each(|f| f.inst_offset = remap(f.inst_offset));
            self.bss_fixups.iter_mut().for_each(|b| *b = remap(*b));
        }
    }

    /// Resolves all PC-relative branch fixups and returns a [`CompiledA64`] image.
    ///
    /// # Errors
    ///
    /// Returns [`A64Error::UnboundLabel`] if a branch targets an unbound label, or
    /// [`A64Error::BranchOutOfRange`] if a branch displacement exceeds its instruction encoding.
    pub fn finish(
        mut self,
        mut entry_offset: usize,
        os: A64TargetOs,
    ) -> Result<CompiledA64, A64Error> {
        self.strip_fallthrough_branches(&mut entry_offset);
        for fixup in &self.fixups {
            let target_off = self
                .labels
                .get(fixup.target.0 as usize)
                .copied()
                .flatten()
                .ok_or(A64Error::UnboundLabel(fixup.target.0))?;
            let idx = fixup.inst_offset;
            let delta_words = ((target_off as isize) - (idx as isize)) / 4;
            let (limit_shift, mask, bit_shift) = fixup.kind.layout();
            let limit = 1isize << limit_shift;
            if !(-limit..limit).contains(&delta_words) {
                return Err(A64Error::BranchOutOfRange {
                    at_offset: idx,
                    delta_words,
                });
            }
            let patched = (read_u32_le(&self.code, idx) & !(mask << bit_shift))
                | (((delta_words as i32 as u32) & mask) << bit_shift);
            self.code[idx..idx + 4].copy_from_slice(&patched.to_le_bytes());
        }
        Ok(CompiledA64 {
            code: self.code,
            entry_offset,
            os,
            bss_fixups: self.bss_fixups,
        })
    }
}

/// Compiles a complete [`gift_ir::module::UpqModule`] into executable AArch64 machine code for `os`.
///
/// # Errors
///
/// Returns [`A64Error`] if entry-point resolution fails, an arena fails validation, an
/// opcode or predicate is unsupported, a frame overflows, or branch fixup resolution fails.
pub fn compile_module_aarch64(
    module: &UpqModule,
    os: A64TargetOs,
) -> Result<CompiledA64, A64Error> {
    let entry_fn_id = resolve_entry_fn_id(module)?;
    let mut asm = A64Emitter::new();
    let (trap_label, print_i64_label) = (asm.new_label(), asm.new_label());
    let fn_labels: BTreeMap<u64, A64Label> = module
        .functions
        .iter()
        .map(|arena| (arena.fn_def_id, asm.new_label()))
        .collect();
    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or(A64Error::MissingFunction(entry_fn_id))?;

    let entry_offset = asm.offset();
    asm.bl(main_label);
    asm.emit_syscall(os, LINUX_A64_SYS_EXIT_GROUP, MACOS_A64_SYS_EXIT);
    asm.brk(1);

    asm.bind_label(trap_label);
    asm.brk(1);
    emit_print_i64(&mut asm, os, print_i64_label);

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
    asm.finish(entry_offset, os)
}

const fn align_up_u64(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

/// Patches an AArch64 `ADRP` placeholder at `inst_offset` to target page-aligned `bss_vaddr`.
pub(crate) fn patch_adrp_bss(code: &mut [u8], inst_offset: usize, pc_vaddr: u64, bss_vaddr: u64) {
    if let Some(slot) = code.get_mut(inst_offset..inst_offset + 4) {
        let rd = read_u32_le(slot, 0) & 0x1F;
        let page_delta = ((bss_vaddr >> 12) as i64) - ((pc_vaddr >> 12) as i64);
        let immlo = (page_delta & 0x3) as u32;
        let immhi = ((page_delta >> 2) & 0x7_FFFF) as u32;
        slot.copy_from_slice(&(0x9000_0000 | (immlo << 29) | (immhi << 5) | rd).to_le_bytes());
    }
}

fn push_elf_phdr(
    out: &mut Vec<u8>,
    p_type: u32,
    p_flags: u32,
    off: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
) {
    for w in [p_type, p_flags] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    for q in [off, vaddr, vaddr, filesz, memsz, align] {
        out.extend_from_slice(&q.to_le_bytes());
    }
}

/// Emits a complete, runnable Linux AArch64 ELF64 binary (`EM_AARCH64 = 183`) from `image`.
#[must_use]
pub fn emit_elf64_aarch64_from_image(image: &CompiledA64) -> Vec<u8> {
    let mut code = image.code.clone();
    let code_len = code.len() as u64;
    let has_bss = !image.bss_fixups.is_empty();
    let bss_vaddr = align_up_u64(ELF64_A64_TEXT_VADDR + code_len.max(1), ELF64_A64_PAGE_ALIGN);
    for &inst_offset in &image.bss_fixups {
        patch_adrp_bss(
            &mut code,
            inst_offset,
            ELF64_A64_TEXT_VADDR + (inst_offset as u64),
            bss_vaddr,
        );
    }
    let entry_vaddr = ELF64_A64_TEXT_VADDR + (image.entry_offset as u64);
    let mut out = Vec::with_capacity((ELF64_A64_TEXT_FILE_OFFSET as usize) + code.len());

    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for h in [ET_EXEC, EM_AARCH64] {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out.extend_from_slice(&EV_CURRENT.to_le_bytes());
    for q in [entry_vaddr, u64::from(ELF64_A64_EHDR_SIZE), 0] {
        out.extend_from_slice(&q.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    let phnum: u16 = if has_bss { 3 } else { 2 };
    for h in [ELF64_A64_EHDR_SIZE, ELF64_A64_PHDR_SIZE, phnum, 0, 0, 0] {
        out.extend_from_slice(&h.to_le_bytes());
    }

    push_elf_phdr(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        ELF64_A64_TEXT_FILE_OFFSET,
        ELF64_A64_TEXT_VADDR,
        code_len,
        code_len,
        ELF64_A64_PAGE_ALIGN,
    );
    if has_bss {
        push_elf_phdr(
            &mut out,
            PT_LOAD,
            PF_R | PF_W,
            0,
            bss_vaddr,
            0,
            ELF64_A64_BSS_ARENA_SIZE,
            ELF64_A64_PAGE_ALIGN,
        );
    }
    push_elf_phdr(&mut out, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 0, 16);

    out.resize(ELF64_A64_TEXT_FILE_OFFSET as usize, 0);
    out.extend_from_slice(&code);
    out
}

/// Compiles `module` for Linux AArch64 and emits a complete ELF64 (`EM_AARCH64`) binary.
///
/// # Errors
///
/// Propagates any [`A64Error`] returned by [`compile_module_aarch64`].
pub fn emit_elf64_aarch64(module: &UpqModule) -> Result<Vec<u8>, A64Error> {
    Ok(emit_elf64_aarch64_from_image(&compile_module_aarch64(
        module,
        A64TargetOs::Linux,
    )?))
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, A64Error> {
    module
        .entry_fn_id
        .or_else(|| module.find_sig_by_name("main").map(|s| s.fn_def_id))
        .or_else(|| (module.functions.len() == 1).then(|| module.functions[0].fn_def_id))
        .ok_or(A64Error::MissingEntryFunction)
}

/// Emits `__gift_print_i64(x0: i64)`: signed `i64` decimal + `'\n'` to stdout (`fd = 1`).
fn emit_print_i64(asm: &mut A64Emitter, os: A64TargetOs, label: A64Label) {
    use A64Reg as R;
    asm.bind_label(label);
    asm.stp_pre(R::FP, R::LR, R::SP, -2);
    asm.mov_sp(R::FP, R::SP);
    asm.sub_imm(R::SP, R::SP, 48);

    asm.add_imm(R::X9, R::SP, 47);
    asm.movz(R::X10, u16::from(b'\n'), 0);
    asm.strb_uoff(R::X10, R::X9, 0);

    let (non_neg, digit_loop, sign_done) = (asm.new_label(), asm.new_label(), asm.new_label());
    asm.movz(R::X11, 0, 0);
    asm.cmp_imm(R::X0, 0);
    asm.b_cond(A64Cond::Ge, non_neg);
    asm.movz(R::X11, 1, 0);
    asm.neg(R::X0, R::X0);
    asm.bind_label(non_neg);

    asm.movz(R::X12, 10, 0);
    asm.bind_label(digit_loop);
    asm.udiv(R::X13, R::X0, R::X12);
    asm.msub(R::X14, R::X13, R::X12, R::X0);
    asm.add_imm(R::X14, R::X14, u16::from(b'0'));
    asm.sub_imm(R::X9, R::X9, 1);
    asm.strb_uoff(R::X14, R::X9, 0);
    asm.mov_rr(R::X0, R::X13);
    asm.cbnz(R::X0, digit_loop);

    asm.cbz(R::X11, sign_done);
    asm.sub_imm(R::X9, R::X9, 1);
    asm.movz(R::X10, u16::from(b'-'), 0);
    asm.strb_uoff(R::X10, R::X9, 0);
    asm.bind_label(sign_done);

    asm.add_imm(R::X10, R::SP, 48);
    asm.sub(R::X2, R::X10, R::X9);
    asm.mov_rr(R::X1, R::X9);
    asm.movz(R::X0, 1, 0);
    asm.emit_syscall(os, LINUX_A64_SYS_WRITE, MACOS_A64_SYS_WRITE);

    asm.movz(R::X0, 0, 0);
    asm.mov_sp(R::SP, R::FP);
    asm.ldp_post(R::FP, R::LR, R::SP, 2);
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
    Ok(-i32::try_from(offset).map_err(|_| A64Error::FrameTooLarge(offset))?)
}

/// Declarative AArch64 64-bit register-register ALU / shift opcode table.
const BINOP_DP_OPS: [(OpCode, u32); 9] = [
    (OpCode::IAdd, 0x8B00_0000),
    (OpCode::ISub, 0xCB00_0000),
    (OpCode::IMul, 0x9B00_7C00),
    (OpCode::BitAnd, 0x8A00_0000),
    (OpCode::BitOr, 0xAA00_0000),
    (OpCode::BitXor, 0xCA00_0000),
    (OpCode::Shl, 0x9AC0_2000),
    (OpCode::ShrU, 0x9AC0_2400),
    (OpCode::ShrS, 0x9AC0_2800),
];

#[inline]
fn binop_dp_opcode(op: OpCode) -> Option<u32> {
    BINOP_DP_OPS
        .iter()
        .find_map(|&(k, enc)| (k == op).then_some(enc))
}

#[inline]
fn const_imm12_in(arena: &UpqFunctionArena, operand: u32) -> Option<u16> {
    let node = arena.nodes.get(operand as usize)?;
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    let val = node.imm64().unwrap_or_else(|| u64::from(node.a));
    (val <= 0xFFF).then_some(val as u16)
}

fn phi_pairs(arena: &UpqFunctionArena, node: UpqNode) -> &[[u32; 2]] {
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
        && let Some(pairs) = arena.ext_slice(node.a, node.b)
    {
        pairs.as_chunks::<2>().0
    } else {
        &[]
    }
}

fn call_args(
    arena: &UpqFunctionArena,
    module: &UpqModule,
    node: UpqNode,
) -> Result<Vec<u32>, A64Error> {
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        return arena
            .ext_slice(node.b, node.c)
            .map(|s| s.to_vec())
            .ok_or_else(|| {
                A64Error::OutOfBounds(format!(
                    "Call ext_operands slice ({}, {}) out of bounds",
                    node.b, node.c
                ))
            });
    }
    let expected = module
        .find_sig_by_id(u64::from(node.a))
        .map_or(0, |s| s.param_count as usize);
    Ok([node.b, node.c]
        .into_iter()
        .take(expected)
        .filter(|&id| id != NodeId::NONE.raw())
        .collect())
}

#[derive(Debug, Default)]
struct FusionPlan {
    needs_slot: Vec<bool>,
    imm_used: Vec<bool>,
    fused_icmp: Vec<bool>,
    branch_icmp: Vec<Option<usize>>,
}

impl FusionPlan {
    fn analyze(arena: &UpqFunctionArena, module: &UpqModule) -> Self {
        let n = arena.nodes.len();
        let (mut needs_slot, mut imm_used, mut fused_icmp) =
            (vec![false; n], vec![false; n], vec![false; n]);
        let (mut branch_icmp, mut node_block) = (vec![None; n], vec![None; n]);

        for (b_idx, span) in arena.block_spans.iter().enumerate() {
            let start = span.node_start as usize;
            node_block[start..(start + span.node_len as usize).min(n)].fill(Some(b_idx));
        }

        let mark = |flags: &mut [bool], ids: &[u32]| {
            for &id in ids {
                if let Some(slot) = flags.get_mut(id as usize) {
                    *slot = true;
                }
            }
        };

        for (idx, &node) in arena.nodes.iter().enumerate() {
            let Some(op) = node.opcode() else { continue };
            match op {
                OpCode::Phi => {
                    for chunk in phi_pairs(arena, node) {
                        mark(&mut needs_slot, &[chunk[1]]);
                    }
                }
                OpCode::IAdd | OpCode::ICmp | OpCode::ISub => {
                    if const_imm12_in(arena, node.b).is_some() {
                        mark(&mut needs_slot, &[node.a]);
                        mark(&mut imm_used, &[node.b]);
                    } else if op != OpCode::ISub && const_imm12_in(arena, node.a).is_some() {
                        mark(&mut needs_slot, &[node.b]);
                        mark(&mut imm_used, &[node.a]);
                    } else {
                        mark(&mut needs_slot, &[node.a, node.b]);
                    }
                }
                OpCode::IMul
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
                | OpCode::Store => mark(&mut needs_slot, &[node.a, node.b]),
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
                | OpCode::Assert => mark(&mut needs_slot, &[node.a]),
                OpCode::IndexAddr | OpCode::SliceNew | OpCode::SliceGet | OpCode::MemCopy => {
                    mark(&mut needs_slot, &[node.a, node.b]);
                }
                OpCode::StructNew | OpCode::TupleNew | OpCode::ArrayNew | OpCode::EnumNew => {
                    if let Ok(fields) =
                        crate::backend_common::decode_agg_or_enum_operands(arena, node, op)
                    {
                        mark(&mut needs_slot, &fields);
                    }
                }
                OpCode::Select | OpCode::CtSelect | OpCode::SliceSet => {
                    mark(&mut needs_slot, &[node.a, node.b, node.c])
                }
                OpCode::Branch => {
                    let cond_idx = node.a as usize;
                    let can_fuse = cond_idx < idx
                        && node_block[idx].is_some()
                        && node_block[cond_idx] == node_block[idx]
                        && arena
                            .nodes
                            .get(cond_idx)
                            .is_some_and(|c| c.opcode() == Some(OpCode::ICmp))
                        && {
                            let icmp = arena.nodes[cond_idx];
                            !arena.nodes[cond_idx + 1..idx].iter().any(|mid| {
                                mid.opcode() == Some(OpCode::Store)
                                    && (mid.a == icmp.a || mid.a == icmp.b)
                            })
                        };
                    if can_fuse {
                        branch_icmp[idx] = Some(cond_idx);
                        fused_icmp[cond_idx] = true;
                    } else {
                        mark(&mut needs_slot, &[node.a]);
                    }
                }
                OpCode::Call | OpCode::TailCall => {
                    if let Ok(args) = call_args(arena, module, node) {
                        mark(&mut needs_slot, &args);
                    }
                }
                OpCode::Return if node.a != NodeId::NONE.raw() => mark(&mut needs_slot, &[node.a]),
                _ => {}
            }
        }

        Self {
            needs_slot,
            imm_used,
            fused_icmp,
            branch_icmp,
        }
    }
}

const LEAF_BASE_REGS: [A64Reg; 6] = [
    A64Reg::X13,
    A64Reg::X14,
    A64Reg::X15,
    A64Reg::X16,
    A64Reg::X17,
    A64Reg::X8,
];
const LEAF_EXTRA_ARG_REGS: [A64Reg; 7] = [
    A64Reg::X7,
    A64Reg::X6,
    A64Reg::X5,
    A64Reg::X4,
    A64Reg::X3,
    A64Reg::X2,
    A64Reg::X1,
];

fn try_plan_leaf_elision(
    arena: &UpqFunctionArena,
    fusion: &FusionPlan,
    full_irc_plan: &crate::ssa_graph_color::IrcAllocPlan,
) -> Option<Vec<Option<A64Reg>>> {
    let mut max_param_idx: Option<usize> = None;
    for node in &arena.nodes {
        match node.opcode()? {
            OpCode::Call
            | OpCode::TailCall
            | OpCode::CallIndirect
            | OpCode::StackSlot
            | OpCode::Load
            | OpCode::Store => {
                return None;
            }
            OpCode::Param => {
                let idx = node.a as usize;
                if idx >= A64Reg::ARG_REGS.len() {
                    return None;
                }
                max_param_idx = Some(max_param_idx.map_or(idx, |m| m.max(idx)));
            }
            _ => {}
        }
    }

    let has_multi_phi = arena.block_spans.iter().any(|span| {
        let start = span.node_start as usize;
        let end = (start + span.node_len as usize).min(arena.nodes.len());
        arena.nodes[start..end]
            .iter()
            .filter(|n| n.opcode() == Some(OpCode::Phi))
            .count()
            > 1
    });
    if has_multi_phi {
        return None;
    }

    let mut pool: Vec<A64Reg> = LEAF_BASE_REGS.to_vec();
    for reg in LEAF_EXTRA_ARG_REGS {
        if pool.len() >= ALLOCATABLE_REGS.len() {
            break;
        }
        if max_param_idx.is_none_or(|m| (reg.enc() as usize) > m) {
            pool.push(reg);
        }
    }

    let owned_plan;
    let irc_plan = if pool.len() == ALLOCATABLE_REGS.len() {
        full_irc_plan
    } else {
        owned_plan = allocate_registers_irc(arena, pool.len());
        &owned_plan
    };

    if irc_plan.locations.len() != arena.nodes.len()
        || irc_plan.spill_slots != 0
        || irc_plan.actual_spills != 0
    {
        return None;
    }

    let mut reg_map = vec![None; arena.nodes.len()];
    for (idx, loc) in irc_plan.locations.iter().enumerate() {
        if let Some(Location::Reg(r)) = *loc {
            let color_idx = ALLOCATABLE_REGS.iter().position(|&x| x == r)?;
            reg_map[idx] = Some(*pool.get(color_idx)?);
        }
    }

    fusion
        .needs_slot
        .iter()
        .enumerate()
        .all(|(idx, &needs)| !needs || reg_map[idx].is_some())
        .then_some(reg_map)
}

#[derive(Copy, Clone)]
enum BranchCond {
    Cond(A64Cond),
    NonZero(A64Reg),
}

fn scalar_type_bit_width(types: &[IrTypeInfo], ty: TypeId) -> Option<u8> {
    if ty == TY_BOOL {
        return Some(1);
    }
    let info = types.iter().find(|t| t.id == ty)?;
    match info.name.as_str() {
        "Bool" | "bool" => Some(1),
        "I8" | "U8" | "i8" | "u8" => Some(8),
        "I16" | "U16" | "i16" | "u16" => Some(16),
        "I32" | "U32" | "i32" | "u32" => Some(32),
        _ if info.field_count == 0 && info.size_bytes == 1 => Some(8),
        _ if info.field_count == 0 && info.size_bytes == 2 => Some(16),
        _ if info.field_count == 0 && info.size_bytes == 4 => Some(32),
        _ => None,
    }
}

fn resolve_cast_width_bits(
    types: &[IrTypeInfo],
    primary_ty: TypeId,
    secondary_ty: Option<TypeId>,
    hint_b: u32,
) -> u8 {
    if let Some(w) = scalar_type_bit_width(types, primary_ty) {
        return w;
    }
    if let Some(sec) = secondary_ty
        && let Some(w) = scalar_type_bit_width(types, sec)
    {
        return w;
    }
    match hint_b {
        1 | 8 | 16 | 32 => hint_b as u8,
        _ => 64,
    }
}

struct LowerCtx<'a> {
    asm: &'a mut A64Emitter,
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    fn_labels: &'a BTreeMap<u64, A64Label>,
    print_i64_label: A64Label,
    trap_label: A64Label,
    block_labels: Vec<A64Label>,
    fusion: FusionPlan,
    leaf_regs: Option<Vec<Option<A64Reg>>>,
}

impl<'a> LowerCtx<'a> {
    fn new(
        asm: &'a mut A64Emitter,
        module: &'a UpqModule,
        arena: &'a UpqFunctionArena,
        fn_labels: &'a BTreeMap<u64, A64Label>,
        print_i64_label: A64Label,
        trap_label: A64Label,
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
            leaf_regs: None,
        }
    }

    fn emit_branch_cond(&mut self, bc: BranchCond, invert: bool, target: A64Label) {
        match (bc, invert) {
            (BranchCond::Cond(c), false) => self.asm.b_cond(c, target),
            (BranchCond::Cond(c), true) => self.asm.b_cond(c.invert(), target),
            (BranchCond::NonZero(r), false) => self.asm.cbnz(r, target),
            (BranchCond::NonZero(r), true) => self.asm.cbz(r, target),
        }
    }

    fn emit_icmp_cmp(&mut self, icmp_idx: usize) -> Result<A64Cond, A64Error> {
        use A64Reg as R;
        let icmp = self.arena.nodes[icmp_idx];
        let pred = CmpPred::from_u32(icmp.c).ok_or(A64Error::InvalidCmpPredicate {
            node_idx: icmp_idx,
            pred: icmp.c,
        })?;
        let cond = A64Cond::from_cmp_pred(pred);
        if let Some(imm12) = const_imm12_in(self.arena, icmp.b) {
            self.load_operand(icmp.a, R::X9)?;
            self.asm.cmp_imm(R::X9, imm12);
            Ok(cond)
        } else if let Some(imm12) = const_imm12_in(self.arena, icmp.a) {
            self.load_operand(icmp.b, R::X9)?;
            self.asm.cmp_imm(R::X9, imm12);
            Ok(cond.swap_operands())
        } else {
            self.load_pair(icmp.a, icmp.b)?;
            self.asm.cmp(R::X9, R::X10);
            Ok(cond)
        }
    }

    fn lower_function(&mut self, fn_label: A64Label) -> Result<(), A64Error> {
        if !self.arena.validate() {
            return Err(A64Error::InvalidArena(self.arena.fn_def_id));
        }
        let gcm_plan = run_gcm(self.arena);
        let irc_plan = allocate_registers_irc(self.arena, ALLOCATABLE_REGS.len());
        if !verify_gcm_dominance_soundness(self.arena, &gcm_plan)
            || irc_plan.locations.len() != self.arena.nodes.len()
        {
            return Err(A64Error::InvalidArena(self.arena.fn_def_id));
        }

        self.fusion = FusionPlan::analyze(self.arena, self.module);
        self.leaf_regs = try_plan_leaf_elision(self.arena, &self.fusion, &irc_plan);
        let node_count = self.arena.nodes.len();

        self.asm.bind_label(fn_label);
        if self.leaf_regs.is_none() {
            let max_phi = self.compute_max_phis_per_block();
            let phi_scratch = if max_phi > 1 { max_phi } else { 0 };
            let frame_size = align_up_16(
                align_up_16((node_count + phi_scratch) * 8)
                    + align_up_16(self.compute_max_stack_call_args() * 8),
            );
            let frame_u32 =
                u32::try_from(frame_size).map_err(|_| A64Error::FrameTooLarge(frame_size))?;
            self.asm.stp_pre(A64Reg::FP, A64Reg::LR, A64Reg::SP, -2);
            self.asm.mov_sp(A64Reg::FP, A64Reg::SP);
            self.asm.sub_sp(frame_u32);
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
            let layout = plan_pettis_hansen_layout(self.arena);
            for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
                let block_idx = block_raw as usize;
                let span = self.arena.block_spans[block_idx];
                let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
                self.asm.bind_label(self.block_labels[block_idx]);
                let (start, end) = (
                    span.node_start as usize,
                    span.node_start as usize + span.node_len as usize,
                );
                for node_idx in start..end {
                    self.lower_node(
                        node_idx,
                        Some(block_raw),
                        (node_idx + 1 == end).then_some(next_block).flatten(),
                    )?;
                }
            }
        }

        self.asm.movz(A64Reg::X0, 0, 0);
        self.emit_epilogue();
        Ok(())
    }

    fn emit_epilogue_restore(&mut self) {
        if self.leaf_regs.is_none() {
            self.asm.mov_sp(A64Reg::SP, A64Reg::FP);
            self.asm.ldp_post(A64Reg::FP, A64Reg::LR, A64Reg::SP, 2);
        }
    }

    fn emit_epilogue(&mut self) {
        self.emit_epilogue_restore();
        self.asm.ret();
    }

    fn compute_max_stack_call_args(&self) -> usize {
        let reg_cap = A64Reg::ARG_REGS.len();
        self.arena
            .nodes
            .iter()
            .filter(|n| matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall)))
            .map(|node| {
                let args = match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => node.c as usize,
                    _ => self
                        .module
                        .find_sig_by_id(u64::from(node.a))
                        .map_or(2, |s| s.param_count as usize),
                };
                args.saturating_sub(reg_cap)
            })
            .max()
            .unwrap_or(0)
    }

    fn load_operand(&mut self, operand: u32, reg: A64Reg) -> Result<(), A64Error> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(A64Error::OutOfBounds(format!(
                "operand NodeId({operand}) out of bounds (node_count={})",
                self.arena.nodes.len()
            )));
        }
        if let Some(leaf_regs) = &self.leaf_regs {
            let src = leaf_regs[idx].ok_or_else(|| {
                A64Error::OutOfBounds(format!("missing leaf register for NodeId({operand})"))
            })?;
            self.asm.mov_rr(reg, src);
        } else {
            self.asm.ldr_fp_slot(reg, slot_disp(idx)?);
        }
        Ok(())
    }

    fn store_result(&mut self, node_idx: usize, reg: A64Reg) -> Result<(), A64Error> {
        if let Some(leaf_regs) = &self.leaf_regs {
            if let Some(dst_reg) = leaf_regs[node_idx] {
                self.asm.mov_rr(dst_reg, reg);
            }
        } else {
            self.asm.str_fp_slot(reg, slot_disp(node_idx)?);
        }
        Ok(())
    }

    /// Allocates `alloc_bytes` from the 64 KiB static `.bss` bump arena into `A64Reg::X11`,
    /// trapping to `self.trap_label` on overflow (clobbers `X9`, `X10`, `X11`, `X12`).
    fn emit_bss_bump_alloc(&mut self, alloc_bytes: u64) {
        self.asm.adrp_bss(A64Reg::X11);
        if alloc_bytes > ELF64_A64_BSS_ARENA_LIMIT {
            self.asm.b(self.trap_label);
            return;
        }
        self.asm.ldr_uoff(A64Reg::X12, A64Reg::X11, 0);
        self.asm.mov_imm64(A64Reg::X10, alloc_bytes);
        self.asm.add(A64Reg::X10, A64Reg::X12, A64Reg::X10);
        self.asm.mov_imm64(A64Reg::X9, ELF64_A64_BSS_ARENA_LIMIT);
        self.asm.cmp(A64Reg::X10, A64Reg::X9);
        self.asm.b_cond(A64Cond::Hi, self.trap_label);
        self.asm.str_uoff(A64Reg::X10, A64Reg::X11, 0);
        self.asm.add_imm(A64Reg::X11, A64Reg::X11, 8);
        self.asm.add(A64Reg::X11, A64Reg::X11, A64Reg::X12);
    }

    fn load_pair(&mut self, a: u32, b: u32) -> Result<(), A64Error> {
        self.load_operand(a, A64Reg::X9)?;
        self.load_operand(b, A64Reg::X10)
    }

    fn block_label(&self, block_idx: usize, kind: &str) -> Result<A64Label, A64Error> {
        self.block_labels
            .get(block_idx)
            .copied()
            .ok_or_else(|| A64Error::OutOfBounds(format!("{kind} {block_idx} out of bounds")))
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        self.arena
            .block_spans
            .get(block_idx)
            .filter(|span| span.node_len > 0)
            .and_then(|span| self.arena.nodes.get(span.node_start as usize))
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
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

    fn emit_phi_copies_for_edge(
        &mut self,
        from_block: Option<u32>,
        target_block: usize,
    ) -> Result<(), A64Error> {
        let (Some(pred_raw), Some(span)) = (from_block, self.arena.block_spans.get(target_block))
        else {
            return Ok(());
        };
        let start = span.node_start as usize;
        let mut copies: Vec<(usize, u32)> = Vec::new();
        for node_idx in start..start + span.node_len as usize {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            for &[pred, src] in phi_pairs(self.arena, node) {
                let src_idx = src as usize;
                if pred == pred_raw && src_idx < self.arena.nodes.len() && src_idx != node_idx {
                    copies.push((node_idx, src));
                }
            }
        }
        match copies.as_slice() {
            [] => {}
            &[(dst_idx, src_raw)] => {
                self.load_operand(src_raw, A64Reg::X9)?;
                self.store_result(dst_idx, A64Reg::X9)?;
            }
            _ => {
                // Stage all source values into dedicated frame scratch slots first so
                // swapped/dependent parallel loop phis (`a, b = b, a`) never clobber.
                let scratch_base = self.arena.nodes.len();
                for (i, &(_, src_raw)) in copies.iter().enumerate() {
                    self.load_operand(src_raw, A64Reg::X9)?;
                    self.asm
                        .str_fp_slot(A64Reg::X9, slot_disp(scratch_base + i)?);
                }
                for (i, &(dst_idx, _)) in copies.iter().enumerate() {
                    self.asm
                        .ldr_fp_slot(A64Reg::X9, slot_disp(scratch_base + i)?);
                    self.store_result(dst_idx, A64Reg::X9)?;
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
        use A64Reg as R;
        let node = self.arena.nodes[node_idx];
        let op = node.opcode().ok_or(A64Error::UnsupportedOpcode {
            node_idx,
            opcode: node.op,
            name: "<invalid>",
        })?;

        let imm_alu = match op {
            OpCode::IAdd => const_imm12_in(self.arena, node.b)
                .map(|imm| (0x9100_0000, node.a, imm))
                .or_else(|| {
                    const_imm12_in(self.arena, node.a).map(|imm| (0x9100_0000, node.b, imm))
                }),
            OpCode::ISub => {
                const_imm12_in(self.arena, node.b).map(|imm| (0xD100_0000, node.a, imm))
            }
            _ => None,
        };
        if let Some((enc, lhs, imm12)) = imm_alu {
            self.load_operand(lhs, R::X9)?;
            self.asm.emit_imm12(enc, R::X9, R::X9, imm12);
            return self.store_result(node_idx, R::X9);
        }

        if let Some(dp_op) = binop_dp_opcode(op) {
            self.load_pair(node.a, node.b)?;
            self.asm.emit_dp_reg(dp_op, R::X9, R::X9, R::X10);
            return self.store_result(node_idx, R::X9);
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

            OpCode::Fence => self.asm.dmb_ish(),

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot | OpCode::ZoneBridge => {
                self.asm.movz(R::X9, 0, 0);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                let src = if let Some(&arg_reg) = R::ARG_REGS.get(param_idx) {
                    arg_reg
                } else {
                    self.asm
                        .ldr_fp_slot(R::X9, 16 + ((param_idx - R::ARG_REGS.len()) as i32) * 8);
                    R::X9
                };
                self.store_result(node_idx, src)?;
            }

            OpCode::ConstInt => {
                if self.fusion.imm_used.get(node_idx).copied().unwrap_or(false)
                    && !self
                        .fusion
                        .needs_slot
                        .get(node_idx)
                        .copied()
                        .unwrap_or(true)
                {
                    return Ok(());
                }
                self.asm
                    .mov_imm64(R::X9, node.imm64().unwrap_or_else(|| u64::from(node.a)));
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::ConstBool => {
                self.asm.movz(R::X9, u16::from(node.a != 0), 0);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::IDivS | OpCode::IRemS | OpCode::IDivU | OpCode::IRemU => {
                self.load_pair(node.a, node.b)?;
                self.asm.cbz(R::X10, self.trap_label);
                if matches!(op, OpCode::IDivS | OpCode::IRemS) {
                    let safe_div = self.asm.new_label();
                    self.asm.mov_imm64(R::X11, (-1i64) as u64);
                    self.asm.cmp(R::X10, R::X11);
                    self.asm.b_cond(A64Cond::Ne, safe_div);
                    self.asm.mov_imm64(R::X11, i64::MIN as u64);
                    self.asm.cmp(R::X9, R::X11);
                    self.asm.b_cond(A64Cond::Eq, self.trap_label);
                    self.asm.bind_label(safe_div);
                    self.asm.sdiv(R::X11, R::X9, R::X10);
                } else {
                    self.asm.udiv(R::X11, R::X9, R::X10);
                }
                let res = if matches!(op, OpCode::IRemS | OpCode::IRemU) {
                    self.asm.msub(R::X12, R::X11, R::X10, R::X9);
                    R::X12
                } else {
                    R::X11
                };
                self.store_result(node_idx, res)?;
            }

            OpCode::INeg | OpCode::BitNot => {
                self.load_operand(node.a, R::X9)?;
                if op == OpCode::INeg {
                    self.asm.neg(R::X9, R::X9);
                } else {
                    self.asm.mvn(R::X9, R::X9);
                }
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::ICmp => {
                if self
                    .fusion
                    .fused_icmp
                    .get(node_idx)
                    .copied()
                    .unwrap_or(false)
                    && !self
                        .fusion
                        .needs_slot
                        .get(node_idx)
                        .copied()
                        .unwrap_or(true)
                {
                    return Ok(());
                }
                let cond = self.emit_icmp_cmp(node_idx)?;
                self.asm.cset(R::X9, cond);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Select | OpCode::CtSelect => {
                // Branchless conditional select: CMP cond, #0; CSEL Xd, Xtrue, Xfalse, NE.
                self.load_pair(node.a, node.b)?;
                self.load_operand(node.c, R::X11)?;
                self.asm.cmp_imm(R::X9, 0);
                self.asm.csel(R::X9, R::X10, R::X11, A64Cond::Ne);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Load | OpCode::BitCast | OpCode::Dup => {
                let is_slot = op != OpCode::Load
                    || self
                        .arena
                        .nodes
                        .get(node.a as usize)
                        .and_then(|n| n.opcode())
                        == Some(OpCode::StackSlot);
                self.load_operand(node.a, R::X9)?;
                if !is_slot {
                    self.asm.ldr_uoff(R::X9, R::X9, 0);
                }
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::SExt => {
                self.load_operand(node.a, R::X9)?;
                let src_ty = self
                    .arena
                    .types
                    .get(node.a as usize)
                    .copied()
                    .unwrap_or(TY_I64);
                let width = resolve_cast_width_bits(&self.module.types, src_ty, None, node.b);
                if width < 64 {
                    self.asm.sbfx_low(R::X9, R::X9, width);
                }
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::ZExt => {
                self.load_operand(node.a, R::X9)?;
                let src_ty = self
                    .arena
                    .types
                    .get(node.a as usize)
                    .copied()
                    .unwrap_or(TY_I64);
                let dst_ty = self.arena.types.get(node_idx).copied();
                let width = resolve_cast_width_bits(&self.module.types, src_ty, dst_ty, node.b);
                if width < 64 {
                    self.asm.ubfx_low(R::X9, R::X9, width);
                }
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Trunc => {
                self.load_operand(node.a, R::X9)?;
                let dst_ty = self.arena.types.get(node_idx).copied().unwrap_or(TY_I64);
                let width = resolve_cast_width_bits(&self.module.types, dst_ty, None, node.b);
                if width < 64 {
                    self.asm.ubfx_low(R::X9, R::X9, width);
                }
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(A64Error::OutOfBounds(format!(
                        "Store target slot {target_slot} out of bounds"
                    )));
                }
                let is_stack_slot = self.arena.nodes.get(target_slot).and_then(|n| n.opcode())
                    == Some(OpCode::StackSlot);
                if is_stack_slot {
                    self.load_operand(node.b, R::X9)?;
                    self.asm.str_fp_slot(R::X9, slot_disp(target_slot)?);
                } else {
                    self.load_operand(node.a, R::X10)?;
                    self.load_operand(node.b, R::X9)?;
                    self.asm.str_uoff(R::X9, R::X10, 0);
                }
            }

            OpCode::StructNew | OpCode::TupleNew => {
                let field_ids =
                    crate::backend_common::decode_agg_or_enum_operands(self.arena, node, op)
                        .map_err(A64Error::OutOfBounds)?;
                let alloc_bytes = (field_ids.len().max(1) as u64).saturating_mul(8);
                self.emit_bss_bump_alloc(alloc_bytes);
                for (i, field_id) in field_ids.into_iter().enumerate() {
                    self.load_operand(field_id, R::X9)?;
                    let byte_off = (i as u64)
                        .checked_mul(8)
                        .ok_or_else(|| A64Error::FrameTooLarge(i.saturating_mul(8)))?;
                    self.asm.str_mem_at(R::X9, R::X11, byte_off, R::X10);
                }
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::StructProj | OpCode::TupleProj => {
                let byte_off = u64::from(node.b)
                    .checked_mul(8)
                    .ok_or_else(|| A64Error::FrameTooLarge((node.b as usize).saturating_mul(8)))?;
                self.load_operand(node.a, R::X9)?;
                self.asm.ldr_mem_at(R::X9, R::X9, byte_off, R::X10);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::FieldAddr => {
                let byte_off = u64::from(node.b).saturating_mul(8);
                self.load_operand(node.a, R::X9)?;
                self.asm.mov_imm64(R::X10, byte_off);
                self.asm.add(R::X9, R::X9, R::X10);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Alloc => {
                let alloc_bytes = u64::from(node.a.max(1)).saturating_mul(8);
                self.emit_bss_bump_alloc(alloc_bytes);
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::EnumNew => {
                let payload = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::EnumNew,
                )
                .map_err(A64Error::OutOfBounds)?;
                let alloc_bytes = (payload.len().saturating_add(1) as u64).saturating_mul(8);
                self.emit_bss_bump_alloc(alloc_bytes);
                self.asm.mov_imm64(R::X9, u64::from(node.a));
                self.asm.str_uoff(R::X9, R::X11, 0);
                for (i, field_id) in payload.into_iter().enumerate() {
                    self.load_operand(field_id, R::X9)?;
                    let byte_off = (i as u64)
                        .checked_add(1)
                        .and_then(|v| v.checked_mul(8))
                        .ok_or_else(|| A64Error::FrameTooLarge((i + 1).saturating_mul(8)))?;
                    self.asm.str_mem_at(R::X9, R::X11, byte_off, R::X10);
                }
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::EnumTag => {
                self.load_operand(node.a, R::X9)?;
                self.asm.ldr_uoff(R::X9, R::X9, 0);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::EnumPayload => {
                let byte_off = u64::from(node.b)
                    .checked_add(1)
                    .and_then(|v| v.checked_mul(8))
                    .ok_or_else(|| {
                        A64Error::FrameTooLarge(
                            (node.b as usize).saturating_add(1).saturating_mul(8),
                        )
                    })?;
                self.load_operand(node.a, R::X9)?;
                self.asm.ldr_mem_at(R::X9, R::X9, byte_off, R::X10);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::ArrayNew => {
                let elems = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::ArrayNew,
                )
                .map_err(A64Error::OutOfBounds)?;
                let alloc_bytes = ((2 + elems.len()) as u64).saturating_mul(8);
                self.emit_bss_bump_alloc(alloc_bytes);
                self.asm.add_imm(R::X9, R::X11, 16);
                self.asm.str_uoff(R::X9, R::X11, 0);
                self.asm.mov_imm64(R::X9, elems.len() as u64);
                self.asm.str_uoff(R::X9, R::X11, 8);
                for (i, elem_id) in elems.into_iter().enumerate() {
                    self.load_operand(elem_id, R::X9)?;
                    let byte_off = (i as u64)
                        .checked_add(2)
                        .and_then(|v| v.checked_mul(8))
                        .ok_or_else(|| A64Error::FrameTooLarge((i + 2).saturating_mul(8)))?;
                    self.asm.str_mem_at(R::X9, R::X11, byte_off, R::X10);
                }
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::IndexAddr => {
                self.load_operand(node.a, R::X9)?;
                self.load_operand(node.b, R::X10)?;
                self.asm.ldr_uoff(R::X11, R::X9, 8);
                self.asm.cmp(R::X10, R::X11);
                self.asm.b_cond(A64Cond::Cs, self.trap_label);
                self.asm.ldr_uoff(R::X9, R::X9, 0);
                self.asm.mov_imm64(R::X12, 3);
                self.asm.lslv(R::X10, R::X10, R::X12);
                self.asm.add(R::X9, R::X9, R::X10);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::SliceNew => {
                self.emit_bss_bump_alloc(16);
                self.load_operand(node.a, R::X9)?;
                self.asm.str_uoff(R::X9, R::X11, 0);
                self.load_operand(node.b, R::X9)?;
                self.asm.str_uoff(R::X9, R::X11, 8);
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::SliceLen => {
                self.load_operand(node.a, R::X9)?;
                self.asm.ldr_uoff(R::X9, R::X9, 8);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::SliceGet => {
                self.load_operand(node.a, R::X9)?;
                self.load_operand(node.b, R::X10)?;
                self.asm.ldr_uoff(R::X11, R::X9, 8);
                self.asm.cmp(R::X10, R::X11);
                self.asm.b_cond(A64Cond::Cs, self.trap_label);
                self.asm.ldr_uoff(R::X9, R::X9, 0);
                self.asm.mov_imm64(R::X12, 3);
                self.asm.lslv(R::X10, R::X10, R::X12);
                self.asm.add(R::X9, R::X9, R::X10);
                self.asm.ldr_uoff(R::X9, R::X9, 0);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::SliceSet => {
                self.load_operand(node.a, R::X9)?;
                self.load_operand(node.b, R::X10)?;
                self.asm.ldr_uoff(R::X11, R::X9, 8);
                self.asm.cmp(R::X10, R::X11);
                self.asm.b_cond(A64Cond::Cs, self.trap_label);
                self.asm.ldr_uoff(R::X9, R::X9, 0);
                self.asm.mov_imm64(R::X12, 3);
                self.asm.lslv(R::X10, R::X10, R::X12);
                self.asm.add(R::X10, R::X9, R::X10);
                self.load_operand(node.c, R::X9)?;
                self.asm.str_uoff(R::X9, R::X10, 0);
                self.asm.movz(R::X9, 0, 0);
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::ConstSym => {
                if let Some(s) = (node.b == 0)
                    .then(|| self.module.resolve_str_lit(node.a))
                    .flatten()
                {
                    let bytes = s.as_bytes();
                    let alloc_bytes = ((2 + bytes.len()) as u64).saturating_mul(8);
                    self.emit_bss_bump_alloc(alloc_bytes);
                    self.asm.add_imm(R::X9, R::X11, 16);
                    self.asm.str_uoff(R::X9, R::X11, 0);
                    self.asm.mov_imm64(R::X9, bytes.len() as u64);
                    self.asm.str_uoff(R::X9, R::X11, 8);
                    for (i, &b) in bytes.iter().enumerate() {
                        self.asm.mov_imm64(R::X9, u64::from(b));
                        let byte_off = (i as u64)
                            .checked_add(2)
                            .and_then(|v| v.checked_mul(8))
                            .ok_or_else(|| A64Error::FrameTooLarge((i + 2).saturating_mul(8)))?;
                        self.asm.str_mem_at(R::X9, R::X11, byte_off, R::X10);
                    }
                    self.store_result(node_idx, R::X11)?;
                } else {
                    let val = if node.b == 0 {
                        u64::from(node.a)
                    } else {
                        (u64::from(node.b) << 32) | u64::from(node.a)
                    };
                    self.asm.mov_imm64(R::X9, val);
                    self.store_result(node_idx, R::X9)?;
                }
            }

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = self.block_label(target_idx, "Jump target block")?;
                self.emit_phi_copies_for_edge(cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    self.asm.b(target_lbl);
                }
            }

            OpCode::Branch => {
                let (then_idx, else_idx) = (node.b as usize, node.c as usize);
                let then_lbl = self.block_label(then_idx, "Branch then-block")?;
                let else_lbl = self.block_label(else_idx, "Branch else-block")?;
                let bc = if let Some(icmp_idx) =
                    self.fusion.branch_icmp.get(node_idx).copied().flatten()
                {
                    BranchCond::Cond(self.emit_icmp_cmp(icmp_idx)?)
                } else {
                    self.load_operand(node.a, R::X9)?;
                    BranchCond::NonZero(R::X9)
                };
                if !self.block_has_phi(then_idx) && !self.block_has_phi(else_idx) {
                    if fallthrough_block == Some(else_idx) {
                        self.emit_branch_cond(bc, false, then_lbl);
                    } else if fallthrough_block == Some(then_idx) {
                        self.emit_branch_cond(bc, true, else_lbl);
                    } else {
                        self.emit_branch_cond(bc, false, then_lbl);
                        self.asm.b(else_lbl);
                    }
                } else if fallthrough_block == Some(else_idx) {
                    let else_edge = self.asm.new_label();
                    self.emit_branch_cond(bc, true, else_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    self.asm.b(then_lbl);
                    self.asm.bind_label(else_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                } else {
                    let then_edge = self.asm.new_label();
                    self.emit_branch_cond(bc, false, then_edge);
                    self.emit_phi_copies_for_edge(cur_block, else_idx)?;
                    self.asm.b(else_lbl);
                    self.asm.bind_label(then_edge);
                    self.emit_phi_copies_for_edge(cur_block, then_idx)?;
                    if fallthrough_block != Some(then_idx) {
                        self.asm.b(then_lbl);
                    }
                }
            }

            OpCode::Call | OpCode::TailCall => self.lower_call(node_idx, op == OpCode::TailCall)?,

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    self.asm.movz(R::X0, 0, 0);
                } else {
                    self.load_operand(node.a, R::X0)?;
                }
                self.emit_epilogue();
            }

            OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => self.asm.brk(1),

            OpCode::Assert => {
                self.load_operand(node.a, R::X9)?;
                self.asm.cbz(R::X9, self.trap_label);
            }

            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS => unreachable!("handled by binop_dp_opcode"),

            // Explicitly enumerated fail-closed unsupported opcodes (101/101 exhaustive match, zero `_ =>`).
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
            | OpCode::VecSplat
            | OpCode::VecLoad
            | OpCode::VecStore
            | OpCode::VecBinOp
            | OpCode::VecReduce
            | OpCode::VecShuffle => {
                return Err(A64Error::UnsupportedOpcode {
                    node_idx,
                    opcode: op.as_u8(),
                    name: op.name(),
                });
            }
        }
        Ok(())
    }

    fn lower_call(&mut self, node_idx: usize, is_tail: bool) -> Result<(), A64Error> {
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

        let args = call_args(self.arena, self.module, node)?;
        let reg_cap = A64Reg::ARG_REGS.len();
        if is_tail && args.len() <= reg_cap {
            for (i, &arg_id) in args.iter().enumerate() {
                self.load_operand(arg_id, A64Reg::ARG_REGS[i])?;
            }
            self.emit_epilogue_restore();
            self.asm.b(target_label);
            return Ok(());
        }

        for (i, &arg_id) in args.iter().enumerate().skip(reg_cap) {
            self.load_operand(arg_id, A64Reg::X9)?;
            self.asm
                .str_uoff(A64Reg::X9, A64Reg::SP, ((i - reg_cap) * 8) as u32);
        }
        for (i, &arg_id) in args.iter().enumerate().take(reg_cap) {
            self.load_operand(arg_id, A64Reg::ARG_REGS[i])?;
        }

        self.asm.bl(target_label);
        self.store_result(node_idx, A64Reg::X0)?;
        if is_tail {
            self.emit_epilogue();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "aarch64_tests.rs"]
mod tests;
