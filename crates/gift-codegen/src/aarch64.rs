//! Real 0-`rustc` AArch64 (ARM64) machine-code emitter, `UpqModule` compiler,
//! and Linux AArch64 ELF64 binary emitter.
//!
//! Emits fixed-width 32-bit little-endian ARMv8-A instructions for Linux AArch64
//! (`SVC #0`, `x8`) and macOS ARM64 (`SVC #0x80`, `x16`), including `_start`,
//! `__gift_trap`, `__gift_print_i64`, and GPQ-SSA lowering from [`UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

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
    #[must_use]
    pub const fn from_index(idx: u8) -> Self {
        Self(idx & 0x1F)
    }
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
    #[must_use]
    pub const fn enc(self) -> u32 {
        self as u32
    }
    #[must_use]
    pub const fn invert_enc(self) -> u32 {
        (self as u32) ^ 1
    }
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
        $(pub fn $name(&mut self, rd: A64Reg, imm16: u16, hw: u8) { self.emit_mov_wide($op, rd, imm16, hw); })*
    };
    (dp_reg: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg) { self.emit_dp_reg($op, rd, rn, rm); })*
    };
    (imm12: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rd: A64Reg, rn: A64Reg, imm12: u16) { self.emit_imm12($op, rd, rn, imm12); })*
    };
    (uoff8: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rt: A64Reg, rn: A64Reg, byte_offset: u32) {
            self.emit_imm12($op, rt, rn, ((byte_offset / 8) & 0xFFF) as u16);
        })*
    };
    (unscaled: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rt: A64Reg, rn: A64Reg, simm9: i16) { self.emit_unscaled($op, rt, rn, simm9); })*
    };
    (pair: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rt1: A64Reg, rt2: A64Reg, rn: A64Reg, imm7: i8) { self.emit_pair($op, rt1, rt2, rn, imm7); })*
    };
    (br26: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, target: A64Label) { self.emit_branch($op, target, BranchFixupKind::Imm26); })*
    };
    (br19_reg: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, rt: A64Reg, target: A64Label) { self.emit_branch($op | rt.enc(), target, BranchFixupKind::Imm19); })*
    };
    (sys: $($name:ident => $op:expr),* $(,)?) => {
        $(pub fn $name(&mut self, imm16: u16) { self.emit_u32($op | (u32::from(imm16) << 5)); })*
    };
}

impl A64Emitter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    pub fn new_label(&mut self) -> A64Label {
        let id = A64Label(self.labels.len() as u32);
        self.labels.push(None);
        id
    }

    pub fn bind_label(&mut self, label: A64Label) {
        self.labels[label.0 as usize] = Some(self.code.len());
    }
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
    a64_emit_table!(unscaled: stur => 0xF800_0000, ldur => 0xF840_0000);
    a64_emit_table!(pair: stp_pre => 0xA980_0000, ldp_post => 0xA8C0_0000);
    a64_emit_table!(br26: b => 0x1400_0000, bl => 0x9400_0000);
    a64_emit_table!(br19_reg: cbz => 0xB400_0000, cbnz => 0xB500_0000);
    a64_emit_table!(sys: svc => 0xD400_0001, brk => 0xD420_0000);

    pub fn mov_imm64(&mut self, rd: A64Reg, val: u64) {
        self.movz(rd, (val & 0xFFFF) as u16, 0);
        for hw in 1u8..4 {
            let chunk = ((val >> (u32::from(hw) * 16)) & 0xFFFF) as u16;
            if chunk != 0 {
                self.movk(rd, chunk, hw);
            }
        }
    }

    pub fn mov_rr(&mut self, rd: A64Reg, rm: A64Reg) {
        if rd != rm {
            self.orr(rd, A64Reg::XZR, rm);
        }
    }
    pub fn mov_sp(&mut self, rd: A64Reg, rn: A64Reg) {
        if rd != rn {
            self.add_imm(rd, rn, 0);
        }
    }
    pub fn neg(&mut self, rd: A64Reg, rm: A64Reg) {
        self.sub(rd, A64Reg::XZR, rm);
    }
    pub fn mvn(&mut self, rd: A64Reg, rm: A64Reg) {
        self.emit_dp_reg(0xAA20_0000, rd, A64Reg::XZR, rm);
    }
    pub fn cmp(&mut self, rn: A64Reg, rm: A64Reg) {
        self.emit_dp_reg(0xEB00_0000, A64Reg::XZR, rn, rm);
    }
    pub fn cmp_imm(&mut self, rn: A64Reg, imm12: u16) {
        self.emit_imm12(0xF100_0000, A64Reg::XZR, rn, imm12);
    }
    pub fn cset(&mut self, rd: A64Reg, cond: A64Cond) {
        self.emit_u32(0x9A9F_07E0 | (cond.invert_enc() << 12) | rd.enc());
    }
    pub fn b_cond(&mut self, cond: A64Cond, target: A64Label) {
        self.emit_branch(0x5400_0000 | cond.enc(), target, BranchFixupKind::Imm19);
    }
    pub fn ret(&mut self) {
        self.emit_u32(OP_RET);
    }
    pub fn str_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        self.emit_fp_slot(false, rt, disp);
    }
    pub fn ldr_fp_slot(&mut self, rt: A64Reg, disp: i32) {
        self.emit_fp_slot(true, rt, disp);
    }

    pub fn msub(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, ra: A64Reg) {
        self.emit_u32(
            0x9B00_8000 | (rm.enc() << 16) | (ra.enc() << 10) | (rn.enc() << 5) | rd.enc(),
        );
    }

    pub fn csel(&mut self, rd: A64Reg, rn: A64Reg, rm: A64Reg, cond: A64Cond) {
        self.emit_u32(
            0x9A80_0000 | (rm.enc() << 16) | (cond.enc() << 12) | (rn.enc() << 5) | rd.enc(),
        );
    }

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

/// Compiles a complete [`UpqModule`] into executable AArch64 machine code for `os`.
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

fn aggregate_fields(
    arena: &UpqFunctionArena,
    node: UpqNode,
    node_idx: usize,
) -> Result<Vec<u32>, A64Error> {
    if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
        return arena
            .ext_slice(node.a, node.b)
            .map(|s| s.to_vec())
            .ok_or_else(|| {
                A64Error::OutOfBounds(format!(
                    "aggregate ext_operands slice ({}, {}) out of bounds at node {node_idx}",
                    node.a, node.b
                ))
            });
    }
    let mut fields = Vec::new();
    if node.b != 0 || node.c != 0 {
        if node.b != NodeId::NONE.raw() {
            fields.push(node.b);
        }
        if node.c != 0 && node.c != NodeId::NONE.raw() {
            fields.push(node.c);
        }
    }
    Ok(fields)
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
                | OpCode::Assert => mark(&mut needs_slot, &[node.a]),
                OpCode::StructNew | OpCode::TupleNew => {
                    if let Ok(fields) = aggregate_fields(arena, node, idx) {
                        mark(&mut needs_slot, &fields);
                    }
                }
                OpCode::Select | OpCode::CtSelect => {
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
            | OpCode::Drop
            | OpCode::Fence => {}

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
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

            OpCode::Load
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::Dup => {
                self.load_operand(node.a, R::X9)?;
                self.store_result(node_idx, R::X9)?;
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(A64Error::OutOfBounds(format!(
                        "Store target slot {target_slot} out of bounds"
                    )));
                }
                self.load_operand(node.b, R::X9)?;
                self.asm.str_fp_slot(R::X9, slot_disp(target_slot)?);
            }

            OpCode::StructNew | OpCode::TupleNew => {
                let field_ids = aggregate_fields(self.arena, node, node_idx)?;
                let alloc_bytes = (field_ids.len().max(1) as u64).saturating_mul(8);
                self.asm.adrp_bss(R::X11);
                self.asm.ldr_uoff(R::X12, R::X11, 0);
                self.asm.mov_imm64(R::X10, alloc_bytes);
                self.asm.add(R::X10, R::X12, R::X10);
                self.asm.str_uoff(R::X10, R::X11, 0);
                self.asm.add_imm(R::X11, R::X11, 8);
                self.asm.add(R::X11, R::X11, R::X12);
                for (i, field_id) in field_ids.into_iter().enumerate() {
                    self.load_operand(field_id, R::X9)?;
                    let byte_off = u32::try_from(i.saturating_mul(8))
                        .map_err(|_| A64Error::FrameTooLarge(i.saturating_mul(8)))?;
                    self.asm.str_uoff(R::X9, R::X11, byte_off);
                }
                self.store_result(node_idx, R::X11)?;
            }

            OpCode::StructProj | OpCode::TupleProj => {
                let byte_off = u32::try_from((node.b as usize).saturating_mul(8))
                    .map_err(|_| A64Error::FrameTooLarge((node.b as usize).saturating_mul(8)))?;
                self.load_operand(node.a, R::X9)?;
                self.asm.ldr_uoff(R::X9, R::X9, byte_off);
                self.store_result(node_idx, R::X9)?;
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

            OpCode::Trap | OpCode::Unreachable => self.asm.brk(1),

            OpCode::Assert => {
                self.load_operand(node.a, R::X9)?;
                self.asm.cbz(R::X9, self.trap_label);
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
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, UpqNode, ZoneTag};

    fn read_u16_le(buf: &[u8], off: usize) -> u16 {
        u16::from_le_bytes([buf[off], buf[off + 1]])
    }
    fn read_u64_le(buf: &[u8], off: usize) -> u64 {
        u64::from_le_bytes(buf[off..off + 8].try_into().expect("8-byte slice"))
    }
    fn code_words(bytes: &[u8]) -> Vec<u32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    }

    fn mk_meta(grade: MultGrade) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            grade,
            OperandEnc::Inline3,
        )
    }
    fn meta_in() -> NodeMeta {
        mk_meta(MultGrade::Unrestricted)
    }
    fn meta_ext() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        )
    }
    fn pure_f() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    }
    fn term_f() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    }

    fn mk_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>, ret_type: TypeId) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: param_types.len() as u32,
            param_types,
            ret_type,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn emit_const(cfg: &mut CfgBuilder, val: u64, flags: NodeFlags) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            flags,
            val,
            0,
        );
        cfg.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_op(
        cfg: &mut CfgBuilder,
        op: OpCode,
        meta: NodeMeta,
        flags: NodeFlags,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        cfg.emit(UpqNode::new(op, meta, flags, a, b, c), ty, DebugSpan::DUMMY)
    }

    fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32, ty: TypeId) -> NodeId {
        emit_op(cfg, op, meta_in(), pure_f(), a, b, c, ty)
    }

    fn emit_struct_new(cfg: &mut CfgBuilder, fields: &[u32]) -> NodeId {
        let (off, len) = cfg.push_ext_operands(fields);
        emit_op(
            cfg,
            OpCode::StructNew,
            meta_ext(),
            pure_f(),
            off,
            len,
            0,
            TY_I64,
        )
    }

    fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) {
        emit_op(
            cfg,
            OpCode::Return,
            meta_in(),
            term_f(),
            val.raw(),
            0,
            0,
            TY_UNIT,
        );
    }

    fn push_fn(
        m: &mut UpqModule,
        id: u64,
        name: &str,
        params: Vec<TypeId>,
        ret: TypeId,
        cfg: CfgBuilder,
    ) {
        m.fn_sigs.push(mk_sig(id, name, params, ret));
        m.functions.push(cfg.finish(id, 1));
    }

    fn sample_const_module(val: u64) -> UpqModule {
        let mut module = UpqModule::new("a64_const_test");
        module.intern_default_types();
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let c = emit_const(&mut cfg, val, pure_f());
        emit_op(
            &mut cfg,
            OpCode::Return,
            mk_meta(MultGrade::Zero),
            term_f(),
            c.raw(),
            0,
            0,
            TY_UNIT,
        );
        push_fn(&mut module, 1, "main", Vec::new(), TY_I64, cfg);
        module.entry_fn_id = Some(1);
        module
    }

    #[test]
    fn a64_emitter_exact_instruction_word_encodings() {
        use A64Reg as R;
        let mut asm = A64Emitter::new();
        let lbl = asm.new_label();

        asm.stp_pre(R::FP, R::LR, R::SP, -2);
        asm.mov_sp(R::FP, R::SP);
        asm.movz(R::X8, 93, 0);
        asm.movk(R::X0, 0x1234, 1);
        for f in [
            A64Emitter::add,
            A64Emitter::sub,
            A64Emitter::mul,
            A64Emitter::sdiv,
        ] {
            f(&mut asm, R::X0, R::X1, R::X2);
        }
        asm.msub(R::X3, R::X0, R::X2, R::X1);
        for f in [
            A64Emitter::and,
            A64Emitter::orr,
            A64Emitter::eor,
            A64Emitter::lslv,
            A64Emitter::lsrv,
            A64Emitter::asrv,
        ] {
            f(&mut asm, R::X0, R::X1, R::X2);
        }
        asm.cmp(R::X1, R::X2);
        asm.cset(R::X0, A64Cond::Eq);
        asm.cset(R::X0, A64Cond::Lt);
        asm.cbz(R::X0, lbl);
        asm.svc(0);
        asm.svc(0x80);
        asm.ldp_post(R::FP, R::LR, R::SP, 2);
        asm.bind_label(lbl);
        asm.ret();

        let img = asm
            .finish(0, A64TargetOs::Linux)
            .expect("branch fixups must resolve");
        const EXPECTED: [u32; 23] = [
            0xA9BF_7BFD,
            0x9100_03FD,
            0xD280_0BA8,
            0xF2A2_4680,
            0x8B02_0020,
            0xCB02_0020,
            0x9B02_7C20,
            0x9AC2_0C20,
            0x9B02_8403,
            0x8A02_0020,
            0xAA02_0020,
            0xCA02_0020,
            0x9AC2_2020,
            0x9AC2_2420,
            0x9AC2_2820,
            0xEB02_003F,
            0x9A9F_17E0,
            0x9A9F_A7E0,
            0xB400_0080,
            0xD400_0001,
            0xD400_1001,
            0xA8C1_7BFD,
            0xD65F_03C0,
        ];
        assert_eq!(code_words(&img.code), EXPECTED);
    }

    #[test]
    fn elf64_aarch64_header_and_segments_are_valid() {
        let elf = emit_elf64_aarch64(&sample_const_module(42))
            .expect("AArch64 ELF64 emission must succeed");
        let text_off = ELF64_A64_TEXT_FILE_OFFSET as usize;
        assert!(elf.len() > text_off && (elf.len() - text_off).is_multiple_of(4));
        assert_eq!(&elf[0..6], &[0x7F, b'E', b'L', b'F', 2, 1]);

        for (off, exp) in [
            (16, ET_EXEC),
            (18, EM_AARCH64),
            (52, ELF64_A64_EHDR_SIZE),
            (54, ELF64_A64_PHDR_SIZE),
            (56, 2),
        ] {
            assert_eq!(read_u16_le(&elf, off), exp);
        }
        let code_len = (elf.len() as u64) - ELF64_A64_TEXT_FILE_OFFSET;
        for (off, exp) in [(64, PT_LOAD), (68, PF_R | PF_X)] {
            assert_eq!(read_u32_le(&elf, off), exp);
        }
        for (off, exp) in [
            (24, ELF64_A64_TEXT_VADDR),
            (32, 64),
            (72, ELF64_A64_TEXT_FILE_OFFSET),
            (80, ELF64_A64_TEXT_VADDR),
            (96, code_len),
            (104, code_len),
        ] {
            assert_eq!(read_u64_le(&elf, off), exp);
        }
        assert_eq!(read_u32_le(&elf, text_off) >> 26, 0b100101);
        assert_eq!(read_u32_le(&elf, text_off + 4), 0xD280_0BC8);
        assert_eq!(read_u32_le(&elf, text_off + 8), 0xD400_0001);
    }

    #[test]
    fn compile_module_aarch64_handles_macos_syscalls_arith_cmp_branch_and_print() {
        let mut module = UpqModule::new("a64_full_test");
        module.intern_default_types();
        module
            .fn_sigs
            .push(mk_sig(100, "print_i64", vec![TY_I64], TY_UNIT));

        let mut cfg = CfgBuilder::new();
        let (b0, b_then, b_else) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
        cfg.switch_to_block(b0);
        let (a, b) = (
            emit_const(&mut cfg, 100, NodeFlags::EMPTY),
            emit_const(&mut cfg, 7, NodeFlags::EMPTY),
        );
        let rem = emit_op(
            &mut cfg,
            OpCode::IRemS,
            meta_in(),
            NodeFlags::EMPTY,
            a.raw(),
            b.raw(),
            0,
            TY_I64,
        );
        let cmp = emit_op(
            &mut cfg,
            OpCode::ICmp,
            meta_in(),
            NodeFlags::EMPTY,
            rem.raw(),
            b.raw(),
            CmpPred::LtS as u32,
            TY_BOOL,
        );
        emit_op(
            &mut cfg,
            OpCode::Branch,
            meta_in(),
            term_f(),
            cmp.raw(),
            b_then.0,
            b_else.0,
            TY_UNIT,
        );

        cfg.switch_to_block(b_then);
        emit_op(
            &mut cfg,
            OpCode::Call,
            meta_in(),
            NodeFlags::EMPTY,
            100,
            rem.raw(),
            NodeId::NONE.raw(),
            TY_UNIT,
        );
        emit_ret(&mut cfg, rem);
        cfg.switch_to_block(b_else);
        emit_ret(&mut cfg, b);

        push_fn(&mut module, 1, "main", Vec::new(), TY_I64, cfg);
        module.entry_fn_id = Some(1);

        let compiled =
            compile_module_aarch64(&module, A64TargetOs::MacOs).expect("macOS ARM64 compilation");
        assert_eq!(compiled.entry_offset, 0);
        assert_eq!(compiled.os, A64TargetOs::MacOs);
        assert!(compiled.code.len().is_multiple_of(4));
        assert_eq!(read_u32_le(&compiled.code, 0) >> 26, 0b100101);
        assert_eq!(read_u32_le(&compiled.code, 4), 0xD280_0030);
        assert_eq!(read_u32_le(&compiled.code, 8), 0xD400_1001);
    }

    #[test]
    fn a64_pettis_hansen_cold_block_sinking_and_fallthrough_elision() {
        let term_meta = mk_meta(MultGrade::Zero);
        let mut cfg = CfgBuilder::new();
        let (b0, b1_cold, b2_hot, b3_exit) = (
            cfg.new_block(),
            cfg.new_block(),
            cfg.new_block(),
            cfg.new_block(),
        );

        cfg.switch_to_block(b0);
        let cond = emit_const(&mut cfg, 1, pure_f());
        emit_op(
            &mut cfg,
            OpCode::Branch,
            term_meta,
            term_f(),
            cond.raw(),
            b2_hot.raw(),
            b1_cold.raw(),
            TY_UNIT,
        );
        cfg.add_edge(b0, b1_cold);
        cfg.add_edge(b0, b2_hot);

        cfg.switch_to_block(b1_cold);
        emit_op(
            &mut cfg,
            OpCode::Trap,
            term_meta,
            term_f(),
            0,
            0,
            0,
            TY_UNIT,
        );

        cfg.switch_to_block(b2_hot);
        let val = emit_const(&mut cfg, 42, pure_f());
        emit_op(
            &mut cfg,
            OpCode::Jump,
            term_meta,
            term_f(),
            b3_exit.raw(),
            0,
            0,
            TY_UNIT,
        );
        cfg.add_edge(b2_hot, b3_exit);

        cfg.switch_to_block(b3_exit);
        emit_op(
            &mut cfg,
            OpCode::Return,
            term_meta,
            term_f(),
            val.raw(),
            0,
            0,
            TY_UNIT,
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
        ph_mod.fn_sigs.push(mk_sig(2, "main", Vec::new(), TY_I64));
        ph_mod.functions.push(ph_arena.clone());
        ph_mod.entry_fn_id = Some(2);

        let mut ph_asm = A64Emitter::new();
        let (ph_fn_lbl, ph_print_lbl, ph_trap_lbl) =
            (ph_asm.new_label(), ph_asm.new_label(), ph_asm.new_label());
        let ph_fn_labels = BTreeMap::from([(2, ph_fn_lbl)]);
        LowerCtx::new(
            &mut ph_asm,
            &ph_mod,
            &ph_arena,
            &ph_fn_labels,
            ph_print_lbl,
            ph_trap_lbl,
        )
        .lower_function(ph_fn_lbl)
        .expect("AArch64 Pettis-Hansen lowering must succeed");

        assert_eq!(ph_asm.fixups.len(), 1);
        assert_eq!(ph_asm.fixups[0].kind, BranchFixupKind::Imm19);
        ph_asm.bind_label(ph_print_lbl);
        ph_asm.bind_label(ph_trap_lbl);
        let ph_img = ph_asm
            .finish(0, A64TargetOs::Linux)
            .expect("AArch64 fixups must resolve");
        let words = code_words(&ph_img.code);

        assert!(
            words.iter().all(|&w| (w >> 26) != 0b000101),
            "redundant unconditional B jumps must be elided"
        );
        let hot_ret_pos = words
            .iter()
            .position(|&w| w == OP_RET)
            .expect("hot RET must be emitted");
        let cold_brk_pos = words
            .iter()
            .position(|&w| w == 0xD420_0020)
            .expect("cold BRK #1 must be emitted");
        assert!(cold_brk_pos > hot_ret_pos);
    }

    fn lower_single_fn_words(arena: UpqFunctionArena, param_types: Vec<TypeId>) -> Vec<u32> {
        let fn_id = arena.fn_def_id;
        let mut module = UpqModule::new("a64_opt_test");
        module.intern_default_types();
        module
            .fn_sigs
            .push(mk_sig(fn_id, "main", param_types, TY_I64));
        module.functions.push(arena.clone());
        module.entry_fn_id = Some(fn_id);

        let mut asm = A64Emitter::new();
        let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
        let fn_labels = BTreeMap::from([(fn_id, fn_lbl)]);
        LowerCtx::new(&mut asm, &module, &arena, &fn_labels, print_lbl, trap_lbl)
            .lower_function(fn_lbl)
            .expect("AArch64 lowering must succeed");
        asm.bind_label(print_lbl);
        asm.bind_label(trap_lbl);
        code_words(
            &asm.finish(0, A64TargetOs::Linux)
                .expect("AArch64 fixups must resolve")
                .code,
        )
    }

    #[test]
    fn a64_fused_cmp_imm12_and_b_cond_elides_cset_cbnz_and_const() {
        let mut cfg = CfgBuilder::new();
        let (b0, b_then, b_else) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
        cfg.switch_to_block(b0);
        let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let c10 = emit_const(&mut cfg, 10, pure_f());
        let cmp = emit_pure(
            &mut cfg,
            OpCode::ICmp,
            p0.raw(),
            c10.raw(),
            CmpPred::LtS as u32,
            TY_BOOL,
        );
        emit_op(
            &mut cfg,
            OpCode::Branch,
            meta_in(),
            term_f(),
            cmp.raw(),
            b_then.raw(),
            b_else.raw(),
            TY_UNIT,
        );
        cfg.add_edge(b0, b_then);
        cfg.add_edge(b0, b_else);

        cfg.switch_to_block(b_then);
        emit_ret(&mut cfg, p0);
        cfg.switch_to_block(b_else);
        let zero = emit_const(&mut cfg, 0, pure_f());
        emit_ret(&mut cfg, zero);

        let words = lower_single_fn_words(cfg.finish(3, 1), vec![TY_I64]);

        // CMP X9, #10 => 0xF100_0000 | (10 << 10) | (9 << 5) | 31 = 0xF100_293F
        let cmp_pos = words
            .iter()
            .position(|&w| w == 0xF100_293F)
            .expect("fused CMP X9, #10 must be emitted");
        let b_cond_word = words[cmp_pos + 1];
        assert_eq!(
            b_cond_word & 0xFF00_0010,
            0x5400_0000,
            "CMP #10 must be immediately followed by B.<cond>"
        );
        assert!(
            [A64Cond::Lt.enc(), A64Cond::Ge.enc()].contains(&(b_cond_word & 0xF)),
            "B.<cond> must test LT or inverted GE"
        );
        assert!(
            words.iter().all(|&w| (w & 0xFFFF_0FE0) != 0x9A9F_07E0),
            "CSET must be elided when ICmp is fused with Branch"
        );
        assert!(
            words
                .iter()
                .all(|&w| (w >> 24) != 0xB4 && (w >> 24) != 0xB5),
            "CBZ/CBNZ must be elided when ICmp is fused with Branch"
        );
        assert!(
            !words.contains(&0xD280_0149),
            "immediate-only constant #10 must not be materialized via MOVZ X9, #10"
        );
    }

    #[test]
    fn a64_imm12_alu_fusion_emits_sub_and_add_imm_without_movz() {
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let c1 = emit_const(&mut cfg, 1, pure_f());
        let sub = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), c1.raw(), 0, TY_I64);
        let c42 = emit_const(&mut cfg, 42, pure_f());
        let add = emit_pure(&mut cfg, OpCode::IAdd, sub.raw(), c42.raw(), 0, TY_I64);
        emit_ret(&mut cfg, add);

        let words = lower_single_fn_words(cfg.finish(4, 1), vec![TY_I64]);

        // SUB X9, X9, #1 => 0xD100_0529; ADD X9, X9, #42 => 0x9100_A929
        assert!(
            words.contains(&0xD100_0529),
            "SUB X9, X9, #1 must be emitted directly"
        );
        assert!(
            words.contains(&0x9100_A929),
            "ADD X9, X9, #42 must be emitted directly"
        );
        assert!(
            !words.contains(&0xD280_0029),
            "MOVZ X9, #1 must be skipped for immediate-only constant"
        );
        assert!(
            !words.contains(&0xD280_0549),
            "MOVZ X9, #42 must be skipped for immediate-only constant"
        );
        assert!(
            !words.contains(&0xCB0A_0129),
            "register-register SUB X9, X9, X10 must not be emitted"
        );
        assert!(
            !words.contains(&0x8B0A_0129),
            "register-register ADD X9, X9, X10 must not be emitted"
        );
    }

    #[test]
    fn a64_peephole_skips_self_move_and_fallthrough_branch() {
        use A64Reg as R;
        let mut asm = A64Emitter::new();
        let next = asm.new_label();

        asm.mov_rr(R::X9, R::X9);
        asm.mov_sp(R::SP, R::SP);
        asm.mov_rr(R::X0, R::X1);
        asm.b(next);
        asm.bind_label(next);
        asm.ret();

        let img = asm
            .finish(0, A64TargetOs::Linux)
            .expect("peephole finish must succeed");
        assert_eq!(code_words(&img.code), [0xAA01_03E0, OP_RET]);
    }

    /// Mirrors `gift-mk-mach-a64::verify_a64_stream` instruction invariants
    /// (non-empty, non-zero encodings, no supervisor/debug traps, and optional CT div ban).
    fn assert_mk_mach_a64_clean(words: &[u32], ct_mode: bool) {
        const EXC_MASK: u32 = 0xFFE0_001F;
        const EXC_TRAPS: [u32; 5] = [
            0xD400_0001,
            0xD400_0002,
            0xD400_0003,
            0xD420_0000,
            0xD440_0000,
        ];
        const DIV_MASK: u32 = 0x7FE0_F800;
        const DIV_PATTERN: u32 = 0x1AC0_0800;

        assert!(
            !words.is_empty(),
            "AArch64 instruction stream must be non-empty"
        );
        for (idx, &word) in words.iter().enumerate() {
            assert_ne!(word, 0, "illegal zero UDF word at instruction {idx}");
            assert!(
                !EXC_TRAPS.contains(&(word & EXC_MASK)),
                "forbidden supervisor/debug trap {word:#010x} at instruction {idx}"
            );
            if ct_mode {
                assert_ne!(
                    word & DIV_MASK,
                    DIV_PATTERN,
                    "forbidden variable-latency div {word:#010x} at instruction {idx}"
                );
            }
        }
    }

    #[test]
    fn a64_branchless_csel_for_select_encoding_and_lowering() {
        use A64Reg as R;
        let mut asm = A64Emitter::new();
        asm.cmp_imm(R::X9, 0);
        asm.csel(R::X0, R::X1, R::X2, A64Cond::Ne);
        asm.csel(R::X9, R::X10, R::X11, A64Cond::Ne);
        asm.ret();
        let img = asm
            .finish(0, A64TargetOs::Linux)
            .expect("CSEL emitter finish must succeed");
        let direct_words = code_words(&img.code);
        assert_eq!(
            direct_words,
            [0xF100_013F, 0x9A82_1020, 0x9A8B_1149, OP_RET]
        );
        assert_mk_mach_a64_clean(&direct_words, true);

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let cond = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let t_val = emit_pure(&mut cfg, OpCode::Param, 1, 0, 0, TY_I64);
        let f_val = emit_pure(&mut cfg, OpCode::Param, 2, 0, 0, TY_I64);
        let sel = emit_pure(
            &mut cfg,
            OpCode::Select,
            cond.raw(),
            t_val.raw(),
            f_val.raw(),
            TY_I64,
        );
        emit_ret(&mut cfg, sel);

        let words = lower_single_fn_words(cfg.finish(10, 1), vec![TY_I64, TY_I64, TY_I64]);
        let cmp_pos = words
            .iter()
            .position(|&w| w == 0xF100_013F)
            .expect("Select must emit CMP X9, #0");
        assert_eq!(
            words[cmp_pos + 1],
            0x9A8B_1149,
            "CMP X9, #0 must be immediately followed by CSEL X9, X10, X11, NE"
        );
        assert!(
            words
                .iter()
                .all(|&w| (w >> 26) != 0b000101 && !matches!(w >> 24, 0x54 | 0xB4 | 0xB5)),
            "branchless Select must emit zero branch instructions"
        );
        assert_mk_mach_a64_clean(&words, true);
    }

    #[test]
    fn a64_tail_call_lowers_to_epilogue_restore_and_unconditional_b() {
        let mut callee_cfg = CfgBuilder::new();
        let cb = callee_cfg.new_block();
        callee_cfg.switch_to_block(cb);
        let cp0 = emit_pure(&mut callee_cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let c1 = emit_const(&mut callee_cfg, 1, pure_f());
        let res = emit_pure(
            &mut callee_cfg,
            OpCode::IAdd,
            cp0.raw(),
            c1.raw(),
            0,
            TY_I64,
        );
        emit_ret(&mut callee_cfg, res);
        let callee_arena = callee_cfg.finish(2, 1);

        let mut caller_cfg = CfgBuilder::new();
        let ce = caller_cfg.new_block();
        caller_cfg.switch_to_block(ce);
        let p0 = emit_pure(&mut caller_cfg, OpCode::Param, 0, 0, 0, TY_I64);
        emit_op(
            &mut caller_cfg,
            OpCode::TailCall,
            meta_in(),
            term_f(),
            2,
            p0.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        );
        let caller_arena = caller_cfg.finish(1, 1);

        let mut module = UpqModule::new("a64_tailcall_test");
        module.intern_default_types();
        module.fn_sigs.push(mk_sig(1, "main", vec![TY_I64], TY_I64));
        module.fn_sigs.push(mk_sig(2, "add1", vec![TY_I64], TY_I64));
        module.functions.push(caller_arena.clone());
        module.functions.push(callee_arena.clone());
        module.entry_fn_id = Some(1);

        let mut asm = A64Emitter::new();
        let (caller_lbl, callee_lbl, print_lbl, trap_lbl) = (
            asm.new_label(),
            asm.new_label(),
            asm.new_label(),
            asm.new_label(),
        );
        let fn_labels = BTreeMap::from([(1, caller_lbl), (2, callee_lbl)]);

        LowerCtx::new(
            &mut asm,
            &module,
            &caller_arena,
            &fn_labels,
            print_lbl,
            trap_lbl,
        )
        .lower_function(caller_lbl)
        .expect("caller lowering must succeed");
        let callee_byte_off = asm.offset();

        LowerCtx::new(
            &mut asm,
            &module,
            &callee_arena,
            &fn_labels,
            print_lbl,
            trap_lbl,
        )
        .lower_function(callee_lbl)
        .expect("callee lowering must succeed");

        asm.bind_label(print_lbl);
        asm.bind_label(trap_lbl);
        let img = asm
            .finish(0, A64TargetOs::Linux)
            .expect("tail-call fixups must resolve");
        let words = code_words(&img.code);
        let callee_word_off = callee_byte_off / 4;
        let caller_words = &words[..callee_word_off];

        assert!(
            caller_words.iter().all(|&w| (w >> 26) != 0b100101),
            "TailCall must not emit BL"
        );
        let b_pos = caller_words
            .iter()
            .position(|&w| (w >> 26) == 0b000101)
            .expect("TailCall must emit unconditional B");
        assert!(b_pos >= 2, "B must be preceded by epilogue restore");
        assert_eq!(
            caller_words[b_pos - 2],
            0x9100_03BF,
            "MOV SP, FP must precede LDP"
        );
        assert_eq!(
            caller_words[b_pos - 1],
            0xA8C1_7BFD,
            "LDP FP, LR, [SP], #16 must precede B"
        );

        let imm26 = (caller_words[b_pos] & 0x03FF_FFFF) as i32;
        assert_eq!(
            (b_pos as isize + ((imm26 << 6) >> 6) as isize) as usize,
            callee_word_off
        );
        assert_mk_mach_a64_clean(&words, true);
    }

    #[test]
    fn a64_leaf_frame_elision_skips_stp_ldp_and_preserves_non_leaf_frame() {
        let mut leaf_cfg = CfgBuilder::new();
        let lb = leaf_cfg.new_block();
        leaf_cfg.switch_to_block(lb);
        let lp0 = emit_pure(&mut leaf_cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let lp1 = emit_pure(&mut leaf_cfg, OpCode::Param, 1, 0, 0, TY_I64);
        let sum = emit_pure(&mut leaf_cfg, OpCode::IAdd, lp0.raw(), lp1.raw(), 0, TY_I64);
        emit_ret(&mut leaf_cfg, sum);
        let leaf_words = lower_single_fn_words(leaf_cfg.finish(20, 1), vec![TY_I64, TY_I64]);

        for forbidden in [0xA9BF_7BFD, 0xA8C1_7BFD, 0x9100_03FD, 0x9100_03BF] {
            assert!(
                !leaf_words.contains(&forbidden),
                "leaf function must skip frame word {forbidden:#010x}"
            );
        }
        assert!(
            leaf_words.contains(&OP_RET),
            "leaf function must return directly via RET"
        );
        assert_mk_mach_a64_clean(&leaf_words, true);

        let mut spill_cfg = CfgBuilder::new();
        let sb = spill_cfg.new_block();
        spill_cfg.switch_to_block(sb);
        let sp0 = emit_pure(&mut spill_cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let slot = emit_op(
            &mut spill_cfg,
            OpCode::StackSlot,
            meta_in(),
            NodeFlags::EMPTY,
            0,
            0,
            0,
            TY_I64,
        );
        emit_op(
            &mut spill_cfg,
            OpCode::Store,
            meta_in(),
            NodeFlags::EMPTY,
            slot.raw(),
            sp0.raw(),
            0,
            TY_UNIT,
        );
        let loaded = emit_op(
            &mut spill_cfg,
            OpCode::Load,
            meta_in(),
            NodeFlags::EMPTY,
            slot.raw(),
            0,
            0,
            TY_I64,
        );
        emit_ret(&mut spill_cfg, loaded);
        let spill_words = lower_single_fn_words(spill_cfg.finish(21, 1), vec![TY_I64]);

        assert!(
            spill_words.contains(&0xA9BF_7BFD),
            "stack-using function must emit STP x29, x30"
        );
        assert!(
            spill_words.contains(&0xA8C1_7BFD),
            "stack-using function must emit LDP x29, x30"
        );
        assert_mk_mach_a64_clean(&spill_words, true);
    }

    #[test]
    fn a64_parallel_phi_swap_and_struct_bss_emit_cleanly() {
        let mut m = UpqModule::new("a64_phi_struct");
        m.intern_default_types();

        let mut cfg = CfgBuilder::new();
        let (b0, b1, b2) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
        for (s, d) in [(b0, b1), (b1, b1), (b1, b2)] {
            cfg.add_edge(s, d);
        }
        cfg.switch_to_block(b0);
        let (c1, c2, c0) = (
            emit_const(&mut cfg, 10, pure_f()),
            emit_const(&mut cfg, 20, pure_f()),
            emit_const(&mut cfg, 0, pure_f()),
        );
        emit_op(
            &mut cfg,
            OpCode::Jump,
            meta_in(),
            term_f(),
            b1.raw(),
            0,
            0,
            TY_UNIT,
        );

        cfg.switch_to_block(b1);
        let (o1, l1) = cfg.push_ext_operands(&[b0.raw(), c1.raw(), b1.raw(), 5]); // swapped phi_b
        let phi_a = emit_op(
            &mut cfg,
            OpCode::Phi,
            meta_ext(),
            pure_f(),
            o1,
            l1,
            0,
            TY_I64,
        );
        let (o2, l2) = cfg.push_ext_operands(&[b0.raw(), c2.raw(), b1.raw(), phi_a.raw()]);
        let phi_b = emit_op(
            &mut cfg,
            OpCode::Phi,
            meta_ext(),
            pure_f(),
            o2,
            l2,
            0,
            TY_I64,
        );
        emit_op(
            &mut cfg,
            OpCode::Branch,
            meta_in(),
            term_f(),
            c0.raw(),
            b1.raw(),
            b2.raw(),
            TY_UNIT,
        );

        cfg.switch_to_block(b2);
        let st = emit_struct_new(&mut cfg, &[phi_a.raw(), phi_b.raw()]);
        let p = emit_pure(&mut cfg, OpCode::StructProj, st.raw(), 1, 0, TY_I64);
        emit_ret(&mut cfg, p);

        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, cfg);
        m.entry_fn_id = Some(1);

        let img = compile_module_aarch64(&m, A64TargetOs::Linux).expect("a64 compile");
        assert_eq!(img.bss_fixups.len(), 1);
        let elf = emit_elf64_aarch64_from_image(&img);
        assert_eq!(
            read_u16_le(&elf, 56),
            3,
            "a64 ELF64 with StructNew must emit 3 phdrs"
        );
    }

    fn decode_adrp_page_delta(word: u32) -> i64 {
        let immlo = ((word >> 29) & 0x3) as i64;
        let immhi = ((word >> 5) & 0x7_FFFF) as i64;
        (((immhi << 2) | immlo) << 43) >> 43
    }

    #[test]
    fn a64_abi_sp_alignment_exit_group_and_callee_saved_invariants() {
        let mut callee_cfg = CfgBuilder::new();
        let cb = callee_cfg.new_block();
        callee_cfg.switch_to_block(cb);
        let p0 = emit_pure(&mut callee_cfg, OpCode::Param, 0, 0, 0, TY_I64);
        let p8 = emit_pure(&mut callee_cfg, OpCode::Param, 8, 0, 0, TY_I64);
        let sum = emit_pure(&mut callee_cfg, OpCode::IAdd, p0.raw(), p8.raw(), 0, TY_I64);
        emit_ret(&mut callee_cfg, sum);

        let mut main_cfg = CfgBuilder::new();
        let mb = main_cfg.new_block();
        main_cfg.switch_to_block(mb);
        let arg_ids: Vec<u32> = (1..=9u64)
            .map(|i| emit_const(&mut main_cfg, i, pure_f()).raw())
            .collect();
        let (ao, al) = main_cfg.push_ext_operands(&arg_ids);
        let call = emit_op(
            &mut main_cfg,
            OpCode::Call,
            meta_ext(),
            NodeFlags::EMPTY,
            2,
            ao,
            al,
            TY_I64,
        );
        emit_ret(&mut main_cfg, call);

        let mut m = UpqModule::new("a64_abi_invariants");
        m.intern_default_types();
        push_fn(&mut m, 1, "main", Vec::new(), TY_I64, main_cfg);
        push_fn(&mut m, 2, "sum9", vec![TY_I64; 9], TY_I64, callee_cfg);
        m.entry_fn_id = Some(1);

        let elf = emit_elf64_aarch64(&m).expect("AArch64 ABI ELF64 emission");
        let words = code_words(&elf[ELF64_A64_TEXT_FILE_OFFSET as usize..]);

        assert_eq!(
            words[1], 0xD280_0BC8,
            "_start must load LINUX_A64_SYS_EXIT_GROUP (94) into X8"
        );
        assert_eq!(words[2], 0xD400_0001, "_start must execute SVC #0");

        for &w in &words {
            if (w & 0xFFC0_03FF) == 0xD100_03FF {
                let imm12 = (w >> 10) & 0xFFF;
                assert_eq!(
                    imm12 % 16,
                    0,
                    "SUB SP, SP, #{imm12} violates 16-byte SP alignment"
                );
            }
            let rd = w & 0x1F;
            let is_branch_or_sys = matches!(w >> 26, 0b000101 | 0b100101)
                || matches!(w >> 24, 0x54 | 0xB4 | 0xB5 | 0xD4 | 0xD6)
                || matches!(w & 0xFFC0_0000, 0xF900_0000 | 0x3900_0000 | 0xA980_0000)
                || (w & 0xFFE0_0C00) == 0xF800_0000;
            if !is_branch_or_sys {
                assert!(
                    !(18..=28).contains(&rd),
                    "word {w:#010x} writes callee-saved/platform register X{rd}"
                );
            }
        }
        let stp_count = words.iter().filter(|&&w| w == 0xA9BF_7BFD).count();
        let ldp_count = words.iter().filter(|&&w| w == 0xA8C1_7BFD).count();
        assert!(
            stp_count >= 2 && ldp_count >= stp_count,
            "STP/LDP FP,LR prologue/epilogue mismatch"
        );
    }

    #[test]
    fn a64_adrp_add_bss_relocation_math_exact() {
        for &(pc_vaddr, bss_vaddr) in &[
            (0x0040_1040u64, 0x0040_2000u64),
            (0x0040_1FFCu64, 0x0040_2000u64),
            (0x0040_1000u64, 0x0040_5000u64),
            (0x0040_1234u64, 0x0050_0000u64),
        ] {
            let mut buf = (0x9000_0000u32 | A64Reg::X11.enc()).to_le_bytes();
            patch_adrp_bss(&mut buf, 0, pc_vaddr, bss_vaddr);
            let patched = u32::from_le_bytes(buf);
            assert_eq!(patched & 0x9F00_001F, 0x9000_0000 | A64Reg::X11.enc());
            let resolved = ((pc_vaddr & !0xFFF) as i64) + (decode_adrp_page_delta(patched) << 12);
            assert_eq!(
                resolved as u64, bss_vaddr,
                "ADRP relocation mismatch for pc={pc_vaddr:#x} bss={bss_vaddr:#x}"
            );
        }
    }

    #[test]
    fn a64_four_showcases_elf64_headers_relocations_and_ct_select() {
        // Showcase 01: Payment Ledger (StructNew + StructProj + Assert + Call).
        let s01 = {
            let mut m = UpqModule::new("01_payment_ledger");
            m.intern_default_types();
            let mut tcfg = CfgBuilder::new();
            let tb = tcfg.new_block();
            tcfg.switch_to_block(tb);
            let (led, amt) = (
                emit_pure(&mut tcfg, OpCode::Param, 0, 0, 0, TY_I64),
                emit_pure(&mut tcfg, OpCode::Param, 1, 0, 0, TY_I64),
            );
            let from_bal = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 0, 0, TY_I64);
            let to_bal = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 1, 0, TY_I64);
            let tot = emit_pure(&mut tcfg, OpCode::StructProj, led.raw(), 2, 0, TY_I64);
            let ok = emit_pure(
                &mut tcfg,
                OpCode::ICmp,
                from_bal.raw(),
                amt.raw(),
                CmpPred::GeS as u32,
                TY_BOOL,
            );
            emit_op(
                &mut tcfg,
                OpCode::Assert,
                meta_in(),
                NodeFlags::EMPTY,
                ok.raw(),
                0,
                0,
                TY_UNIT,
            );
            let nf = emit_pure(
                &mut tcfg,
                OpCode::ISub,
                from_bal.raw(),
                amt.raw(),
                0,
                TY_I64,
            );
            let nt = emit_pure(&mut tcfg, OpCode::IAdd, to_bal.raw(), amt.raw(), 0, TY_I64);
            let next = emit_struct_new(&mut tcfg, &[nf.raw(), nt.raw(), tot.raw()]);
            emit_ret(&mut tcfg, next);
            push_fn(&mut m, 2, "transfer", vec![TY_I64, TY_I64], TY_I64, tcfg);

            let mut mcfg = CfgBuilder::new();
            let mb = mcfg.new_block();
            mcfg.switch_to_block(mb);
            let (c1000, c250, c1250) = (
                emit_const(&mut mcfg, 1000, pure_f()),
                emit_const(&mut mcfg, 250, pure_f()),
                emit_const(&mut mcfg, 1250, pure_f()),
            );
            let init = emit_struct_new(&mut mcfg, &[c1000.raw(), c250.raw(), c1250.raw()]);
            let c150 = emit_const(&mut mcfg, 150, pure_f());
            let settled = emit_op(
                &mut mcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                init.raw(),
                c150.raw(),
                TY_I64,
            );
            let out = emit_pure(&mut mcfg, OpCode::StructProj, settled.raw(), 1, 0, TY_I64);
            emit_ret(&mut mcfg, out);
            push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
            m.entry_fn_id = Some(1);
            m
        };

        // Showcase 02: Fib Compute (recursion + Branch + print_i64).
        let s02 = {
            let mut m = UpqModule::new("02_fib_compute");
            m.intern_default_types();
            m.fn_sigs
                .push(mk_sig(100, "print_i64", vec![TY_I64], TY_UNIT));
            let mut fcfg = CfgBuilder::new();
            let (b0, b_base, b_rec) = (fcfg.new_block(), fcfg.new_block(), fcfg.new_block());
            for d in [b_base, b_rec] {
                fcfg.add_edge(b0, d);
            }
            fcfg.switch_to_block(b0);
            let n = emit_pure(&mut fcfg, OpCode::Param, 0, 0, 0, TY_I64);
            let c1 = emit_const(&mut fcfg, 1, pure_f());
            let cmp = emit_pure(
                &mut fcfg,
                OpCode::ICmp,
                n.raw(),
                c1.raw(),
                CmpPred::LeS as u32,
                TY_BOOL,
            );
            emit_op(
                &mut fcfg,
                OpCode::Branch,
                meta_in(),
                term_f(),
                cmp.raw(),
                b_base.raw(),
                b_rec.raw(),
                TY_UNIT,
            );
            fcfg.switch_to_block(b_base);
            emit_ret(&mut fcfg, n);
            fcfg.switch_to_block(b_rec);
            let c2 = emit_const(&mut fcfg, 2, pure_f());
            let n1 = emit_pure(&mut fcfg, OpCode::ISub, n.raw(), c1.raw(), 0, TY_I64);
            let n2 = emit_pure(&mut fcfg, OpCode::ISub, n.raw(), c2.raw(), 0, TY_I64);
            let r1 = emit_op(
                &mut fcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                n1.raw(),
                NodeId::NONE.raw(),
                TY_I64,
            );
            let r2 = emit_op(
                &mut fcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                n2.raw(),
                NodeId::NONE.raw(),
                TY_I64,
            );
            let sum = emit_pure(&mut fcfg, OpCode::IAdd, r1.raw(), r2.raw(), 0, TY_I64);
            emit_ret(&mut fcfg, sum);
            push_fn(&mut m, 2, "fib", vec![TY_I64], TY_I64, fcfg);

            let mut mcfg = CfgBuilder::new();
            let mb = mcfg.new_block();
            mcfg.switch_to_block(mb);
            let c8 = emit_const(&mut mcfg, 8, pure_f());
            let half = emit_op(
                &mut mcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                c8.raw(),
                NodeId::NONE.raw(),
                TY_I64,
            );
            let ans = emit_pure(&mut mcfg, OpCode::IAdd, half.raw(), half.raw(), 0, TY_I64);
            emit_op(
                &mut mcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                100,
                ans.raw(),
                NodeId::NONE.raw(),
                TY_UNIT,
            );
            emit_ret(&mut mcfg, ans);
            push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
            m.entry_fn_id = Some(1);
            m
        };

        // Showcase 03: Outcome4 Async (branchless arithmetic + ShrS + Assert).
        let s03 = {
            let mut m = UpqModule::new("03_outcome4_async");
            m.intern_default_types();
            let mut dcfg = CfgBuilder::new();
            let db = dcfg.new_block();
            dcfg.switch_to_block(db);
            let (len, epoch) = (
                emit_pure(&mut dcfg, OpCode::Param, 0, 0, 0, TY_I64),
                emit_pure(&mut dcfg, OpCode::Param, 1, 0, 0, TY_I64),
            );
            let (c0, c63) = (
                emit_const(&mut dcfg, 0, pure_f()),
                emit_const(&mut dcfg, 63, pure_f()),
            );
            let pos = emit_pure(
                &mut dcfg,
                OpCode::ICmp,
                epoch.raw(),
                c0.raw(),
                CmpPred::GtS as u32,
                TY_BOOL,
            );
            emit_op(
                &mut dcfg,
                OpCode::Assert,
                meta_in(),
                NodeFlags::EMPTY,
                pos.raw(),
                0,
                0,
                TY_UNIT,
            );
            let neg_len = emit_pure(&mut dcfg, OpCode::ISub, c0.raw(), len.raw(), 0, TY_I64);
            let sign = emit_pure(&mut dcfg, OpCode::ShrS, neg_len.raw(), c63.raw(), 0, TY_I64);
            let is_ok = emit_pure(&mut dcfg, OpCode::ISub, c0.raw(), sign.raw(), 0, TY_I64);
            let code = emit_pure(&mut dcfg, OpCode::IMul, is_ok.raw(), len.raw(), 0, TY_I64);
            emit_ret(&mut dcfg, code);
            push_fn(
                &mut m,
                2,
                "dispatch_frame",
                vec![TY_I64, TY_I64],
                TY_I64,
                dcfg,
            );

            let mut mcfg = CfgBuilder::new();
            let mb = mcfg.new_block();
            mcfg.switch_to_block(mb);
            let (c64, c1) = (
                emit_const(&mut mcfg, 64, pure_f()),
                emit_const(&mut mcfg, 1, pure_f()),
            );
            let res = emit_op(
                &mut mcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                c64.raw(),
                c1.raw(),
                TY_I64,
            );
            emit_ret(&mut mcfg, res);
            push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
            m.entry_fn_id = Some(1);
            m
        };

        // Showcase 04: CT MAC (StructNew + StructProj + BitXor + BitOr + CtSelect).
        let s04 = {
            let mut m = UpqModule::new("04_ct_mac");
            m.intern_default_types();
            let mut vcfg = CfgBuilder::new();
            let vb = vcfg.new_block();
            vcfg.switch_to_block(vb);
            let (exp, act) = (
                emit_pure(&mut vcfg, OpCode::Param, 0, 0, 0, TY_I64),
                emit_pure(&mut vcfg, OpCode::Param, 1, 0, 0, TY_I64),
            );
            let e0 = emit_pure(&mut vcfg, OpCode::StructProj, exp.raw(), 0, 0, TY_I64);
            let a0 = emit_pure(&mut vcfg, OpCode::StructProj, act.raw(), 0, 0, TY_I64);
            let e1 = emit_pure(&mut vcfg, OpCode::StructProj, exp.raw(), 1, 0, TY_I64);
            let a1 = emit_pure(&mut vcfg, OpCode::StructProj, act.raw(), 1, 0, TY_I64);
            let d0 = emit_pure(&mut vcfg, OpCode::BitXor, e0.raw(), a0.raw(), 0, TY_I64);
            let d1 = emit_pure(&mut vcfg, OpCode::BitXor, e1.raw(), a1.raw(), 0, TY_I64);
            let diff = emit_pure(&mut vcfg, OpCode::BitOr, d0.raw(), d1.raw(), 0, TY_I64);
            let (c0, c1) = (
                emit_const(&mut vcfg, 0, pure_f()),
                emit_const(&mut vcfg, 1, pure_f()),
            );
            let sel = emit_pure(
                &mut vcfg,
                OpCode::CtSelect,
                diff.raw(),
                c0.raw(),
                c1.raw(),
                TY_I64,
            );
            emit_ret(&mut vcfg, sel);
            push_fn(
                &mut m,
                2,
                "ct_verify_mac",
                vec![TY_I64, TY_I64],
                TY_I64,
                vcfg,
            );

            let mut mcfg = CfgBuilder::new();
            let mb = mcfg.new_block();
            mcfg.switch_to_block(mb);
            let (w0, w1) = (
                emit_const(&mut mcfg, 101, pure_f()),
                emit_const(&mut mcfg, 202, pure_f()),
            );
            let t_exp = emit_struct_new(&mut mcfg, &[w0.raw(), w1.raw()]);
            let t_act = emit_struct_new(&mut mcfg, &[w0.raw(), w1.raw()]);
            let ok = emit_op(
                &mut mcfg,
                OpCode::Call,
                meta_in(),
                NodeFlags::EMPTY,
                2,
                t_exp.raw(),
                t_act.raw(),
                TY_I64,
            );
            emit_ret(&mut mcfg, ok);
            push_fn(&mut m, 1, "main", Vec::new(), TY_I64, mcfg);
            m.entry_fn_id = Some(1);
            m
        };

        for (name, module, expect_bss, expect_csel) in [
            ("01_payment_ledger", s01, true, false),
            ("02_fib_compute", s02, false, false),
            ("03_outcome4_async", s03, false, false),
            ("04_ct_mac", s04, true, true),
        ] {
            let img = compile_module_aarch64(&module, A64TargetOs::Linux)
                .unwrap_or_else(|e| panic!("AArch64 compile failed for {name}: {e}"));
            let elf = emit_elf64_aarch64_from_image(&img);
            let text_off = ELF64_A64_TEXT_FILE_OFFSET as usize;
            assert_eq!(&elf[0..4], b"\x7FELF", "{name}: ELF magic");
            assert_eq!(read_u16_le(&elf, 16), ET_EXEC, "{name}: ET_EXEC");
            assert_eq!(read_u16_le(&elf, 18), EM_AARCH64, "{name}: EM_AARCH64");
            assert_eq!(
                read_u64_le(&elf, 24),
                ELF64_A64_TEXT_VADDR,
                "{name}: e_entry"
            );
            assert_eq!(
                read_u16_le(&elf, 56),
                if expect_bss { 3 } else { 2 },
                "{name}: e_phnum"
            );
            assert_eq!(
                read_u32_le(&elf, text_off + 4),
                0xD280_0BC8,
                "{name}: SYS_exit_group=94"
            );
            assert_eq!(
                read_u32_le(&elf, text_off + 8),
                0xD400_0001,
                "{name}: SVC #0"
            );

            let words = code_words(&elf[text_off..]);
            if expect_bss {
                assert!(
                    !img.bss_fixups.is_empty(),
                    "{name}: expected BSS ADRP fixups"
                );
                let bss_vaddr = read_u64_le(&elf, 64 + 56 + 16);
                for &fix_off in &img.bss_fixups {
                    let pc_vaddr = ELF64_A64_TEXT_VADDR + (fix_off as u64);
                    let resolved = ((pc_vaddr & !0xFFF) as i64)
                        + (decode_adrp_page_delta(read_u32_le(&elf, text_off + fix_off)) << 12);
                    assert_eq!(
                        resolved as u64, bss_vaddr,
                        "{name}: ADRP relocation must target bss_vaddr"
                    );
                }
            }
            if expect_csel {
                assert!(
                    words.contains(&0x9A8B_1149),
                    "{name}: expected branchless CSEL X9, X10, X11, NE"
                );
            }
        }
    }
}
