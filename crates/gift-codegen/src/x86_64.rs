// SPDX-License-Identifier: MPL-2.0
//! Direct x86-64 machine-code assembler and `UpqModule` lowering engine.
//!
//! Emits native x86-64 machine code for both System V AMD64 (`SysV`) and
//! Windows x64 (`Win64`) ABIs, including `_start`, `__gift_print_i64`, and
//! full GPQ-SSA function lowering from [`gift_ir::module::UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root (`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`).

use std::collections::BTreeMap;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, IrTypeInfo, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, CALLEE_SAVED_REGS, Location, allocate_registers};
use crate::ssa_graph_color::allocate_registers_irc;

/// Win64 IAT fixup slot index for `ExitProcess`.
pub const IAT_SLOT_EXIT_PROCESS: u8 = 0;
/// Win64 IAT fixup slot index for `GetStdHandle`.
pub const IAT_SLOT_GET_STD_HANDLE: u8 = 1;
/// Win64 IAT fixup slot index for `WriteFile`.
pub const IAT_SLOT_WRITE_FILE: u8 = 2;

/// Full 16-register x86-64 general-purpose register set (`Rax = 0 .. R15 = 15`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rbx = 3,
    Rsp = 4,
    Rbp = 5,
    Rsi = 6,
    Rdi = 7,
    R8 = 8,
    R9 = 9,
    R10 = 10,
    R11 = 11,
    R12 = 12,
    R13 = 13,
    R14 = 14,
    R15 = 15,
}

impl Reg {
    /// Returns the 4-bit hardware register encoding (`0..=15`).
    #[must_use]
    pub const fn enc(self) -> u8 {
        self as u8
    }
    /// Returns the low 3 bits of the hardware encoding (`0..=7`).
    #[must_use]
    pub const fn low3(self) -> u8 {
        (self as u8) & 0x07
    }
    /// Returns `true` if this register requires a REX extension bit (`R8..=R15`).
    #[must_use]
    pub const fn is_ext(self) -> bool {
        (self as u8) >= 8
    }
}

/// x86-64 condition code encodings for `SETcc` (`0F 90+cc`) and `Jcc` (`0F 80+cc`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Cc {
    B = 0x2,
    Ae = 0x3,
    E = 0x4,
    Ne = 0x5,
    Be = 0x6,
    A = 0x7,
    L = 0xC,
    Ge = 0xD,
    Le = 0xE,
    G = 0xF,
}

impl Cc {
    /// Converts a GPQ-SSA [`CmpPred`] to its corresponding x86-64 [`Cc`].
    #[must_use]
    pub const fn from_cmp_pred(pred: CmpPred) -> Self {
        match pred {
            CmpPred::Eq => Self::E,
            CmpPred::Ne => Self::Ne,
            CmpPred::LtS => Self::L,
            CmpPred::LeS => Self::Le,
            CmpPred::GtS => Self::G,
            CmpPred::GeS => Self::Ge,
            CmpPred::LtU => Self::B,
            CmpPred::LeU => Self::Be,
            CmpPred::GtU => Self::A,
            CmpPred::GeU => Self::Ae,
        }
    }

    /// Returns the logical inverse condition code (e.g., `Le` <-> `G`, `E` <-> `Ne`).
    #[must_use]
    pub const fn invert(self) -> Self {
        match self {
            Self::B => Self::Ae,
            Self::Ae => Self::B,
            Self::E => Self::Ne,
            Self::Ne => Self::E,
            Self::Be => Self::A,
            Self::A => Self::Be,
            Self::L => Self::Ge,
            Self::Ge => Self::L,
            Self::Le => Self::G,
            Self::G => Self::Le,
        }
    }
}

#[inline]
const fn swap_cmp_pred(pred: CmpPred) -> CmpPred {
    match pred {
        CmpPred::Eq => CmpPred::Eq,
        CmpPred::Ne => CmpPred::Ne,
        CmpPred::LtS => CmpPred::GtS,
        CmpPred::LeS => CmpPred::GeS,
        CmpPred::GtS => CmpPred::LtS,
        CmpPred::GeS => CmpPred::LeS,
        CmpPred::LtU => CmpPred::GtU,
        CmpPred::LeU => CmpPred::GeU,
        CmpPred::GtU => CmpPred::LtU,
        CmpPred::GeU => CmpPred::LeU,
    }
}

/// Target x86-64 calling convention and OS syscall/import ABI.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum X86Abi {
    /// System V AMD64 ABI (Linux x86-64 syscalls).
    SysV,
    /// Microsoft x64 ABI (Windows PE64 IAT calls + 32-byte shadow space).
    Win64,
}

impl X86Abi {
    /// Returns the integer parameter registers in ABI order.
    #[must_use]
    pub const fn arg_regs(self) -> &'static [Reg] {
        match self {
            Self::SysV => &[Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9],
            Self::Win64 => &[Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9],
        }
    }

    /// Returns the required outgoing shadow-space size in bytes before `call` (`0` on SysV, `32` on Win64).
    #[must_use]
    pub const fn shadow_space_bytes(self) -> usize {
        match self {
            Self::SysV => 0,
            Self::Win64 => 32,
        }
    }
}

/// Opaque local/function code label identifier managed by [`X86Asm`].
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LabelId(pub u32);

/// Pending 32-bit PC-relative (`rel32`) jump or call fixup entry.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Rel32Fixup {
    pub patch_offset: usize,
    pub target: LabelId,
}

/// Compiled flat x86-64 machine-code image ready for ELF64 or PE64 emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CompiledX86Image {
    pub code: Vec<u8>,
    pub entry_offset: usize,
    /// Win64 RIP-relative IAT fixups: `(disp32_patch_offset, iat_slot_index)`.
    pub iat_fixups: Vec<(usize, u8)>,
    /// RIP-relative static BSS aggregate-arena fixups: `disp32_patch_offset`.
    pub bss_fixups: Vec<usize>,
}

/// Direct x86-64 machine-code assembler with label binding, `rel32` fixups,
/// peephole redundant-copy elision, and Win64 RIP-relative IAT call tracking.
#[derive(Debug, Default, Clone)]
pub struct X86Asm {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Rel32Fixup>,
    iat_fixups: Vec<(usize, u8)>,
    bss_fixups: Vec<usize>,
    /// Tracks `(code_len_after_mov, dst, src)` for immediately-adjacent `mov` peephole elision.
    last_mov: Option<(usize, Reg, Reg)>,
}

macro_rules! def_x86_ops {
    (fixed: $($name:ident => $bytes:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self) { self.code.extend_from_slice(&$bytes); })*
    };
    (op_r: $($name:ident => $base:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, r: Reg) { self.emit_op_r($base, r); })*
    };
    (rr: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, src: Reg) { self.emit_rr($op, dst, src); })*
    };
    (op0f_rr: $($name:ident => $op2:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, src: Reg) { self.emit_0f_rr($op2, dst, src); })*
    };
    (ext_r: $($name:ident => ($op:expr, $ext:expr)),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, r: Reg) { self.emit_ext_r($op, $ext, r); })*
    };
    (ri8: $($name:ident => $ext:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, imm: i8) { self.emit_ri8($ext, dst, imm); })*
    };
    (ri32: $($name:ident => $ext:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, imm: i32) { self.emit_ri32($ext, dst, imm); })*
    };
    (ri_smart: $($name:ident => $ext:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, imm: i32) { self.emit_ri($ext, dst, imm); })*
    };
    (disp_load: $($name:ident => ($op:expr, $base:expr)),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, dst: Reg, disp32: i32) { self.emit_base_disp32($op, dst, $base, disp32); })*
    };
    (disp_store: $($name:ident => ($op:expr, $base:expr)),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, disp32: i32, src: Reg) { self.emit_base_disp32($op, src, $base, disp32); })*
    };
    (rel32: $($name:ident => $op:expr),* $(,)?) => {
        $(#[doc = concat!("Emits x86-64 `", stringify!($name), "`.")] pub fn $name(&mut self, label: LabelId) { self.emit_rel32(&[$op], label); })*
    };
}

impl X86Asm {
    /// Creates an empty [`X86Asm`] buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current byte length (write cursor) of the emitted code buffer.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    /// Allocates a fresh unbound [`LabelId`].
    pub fn new_label(&mut self) -> LabelId {
        let id = u32::try_from(self.labels.len()).expect("X86Asm label count overflow");
        self.labels.push(None);
        LabelId(id)
    }

    /// Binds `label` to the current code offset (clearing any pending peephole `mov` window).
    pub fn bind_label(&mut self, label: LabelId) {
        let idx = label.0 as usize;
        assert!(idx < self.labels.len(), "X86Asm::bind_label: invalid label");
        self.labels[idx] = Some(self.code.len());
        self.last_mov = None;
    }

    #[inline]
    const fn rex(w: bool, r: bool, x: bool, b: bool) -> u8 {
        0x40 | ((w as u8) << 3) | ((r as u8) << 2) | ((x as u8) << 1) | (b as u8)
    }

    #[inline]
    const fn rex_w(reg_field: Reg, rm_field: Reg) -> u8 {
        Self::rex(true, reg_field.is_ext(), false, rm_field.is_ext())
    }

    #[inline]
    const fn modrm(mode: u8, reg: u8, rm: u8) -> u8 {
        ((mode & 0x03) << 6) | ((reg & 0x07) << 3) | (rm & 0x07)
    }

    #[inline]
    fn emit_op_r(&mut self, base: u8, r: Reg) {
        if r.is_ext() {
            self.code.push(Self::rex(false, false, false, true));
        }
        self.code.push(base | r.low3());
    }

    #[inline]
    fn emit_rr(&mut self, op: u8, dst: Reg, src: Reg) {
        self.code.extend_from_slice(&[
            Self::rex_w(src, dst),
            op,
            Self::modrm(3, src.low3(), dst.low3()),
        ]);
    }

    #[inline]
    fn emit_0f_rr(&mut self, op2: u8, dst: Reg, src: Reg) {
        self.code.extend_from_slice(&[
            Self::rex_w(dst, src),
            0x0F,
            op2,
            Self::modrm(3, dst.low3(), src.low3()),
        ]);
    }

    #[inline]
    fn emit_ext_r(&mut self, op: u8, ext: u8, r: Reg) {
        self.code.extend_from_slice(&[
            Self::rex(true, false, false, r.is_ext()),
            op,
            Self::modrm(3, ext, r.low3()),
        ]);
    }

    #[inline]
    fn emit_ri8(&mut self, ext: u8, dst: Reg, imm: i8) {
        self.emit_ext_r(0x83, ext, dst);
        self.code.push(imm as u8);
    }

    #[inline]
    fn emit_ri32(&mut self, ext: u8, dst: Reg, imm: i32) {
        self.emit_ext_r(0x81, ext, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    #[inline]
    fn emit_ri(&mut self, ext: u8, dst: Reg, imm: i32) {
        if let Ok(imm8) = i8::try_from(imm) {
            self.emit_ri8(ext, dst, imm8);
        } else {
            self.emit_ri32(ext, dst, imm);
        }
    }

    #[inline]
    fn emit_mem_base(&mut self, op: u8, mode: u8, reg: Reg, base: Reg) {
        self.code.extend_from_slice(&[
            Self::rex(true, reg.is_ext(), false, base.is_ext()),
            op,
            Self::modrm(mode, reg.low3(), base.low3()),
        ]);
        if base.low3() == 4 {
            self.code.push(0x24); // SIB: base=RSP/R12, no index
        }
    }

    #[inline]
    fn emit_base_disp32(&mut self, op: u8, reg: Reg, base: Reg, disp32: i32) {
        self.emit_mem_base(op, 2, reg, base);
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    #[inline]
    fn emit_disp32_placeholder(&mut self) -> usize {
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        patch_offset
    }

    #[inline]
    fn emit_rel32(&mut self, opcode: &[u8], target: LabelId) {
        self.code.extend_from_slice(opcode);
        let patch_offset = self.emit_disp32_placeholder();
        self.fixups.push(Rel32Fixup {
            patch_offset,
            target,
        });
    }

    def_x86_ops!(fixed:
        endbr64 => [0xF3, 0x0F, 0x1E, 0xFA], cqo => [0x48, 0x99],
        movzx_rax_al => [0x48, 0x0F, 0xB6, 0xC0], syscall => [0x0F, 0x05],
        ud2 => [0x0F, 0x0B], ret => [0xC3], mfence => [0x0F, 0xAE, 0xF0],
    );
    def_x86_ops!(op_r: push => 0x50, pop => 0x58);
    def_x86_ops!(rr:
        add_rr => 0x01, sub_rr => 0x29, and_rr => 0x21, or_rr => 0x09,
        xor_rr => 0x31, cmp_rr => 0x39, test_rr => 0x85,
    );
    def_x86_ops!(op0f_rr: imul_rr => 0xAF, cmovne_rr => 0x45);
    def_x86_ops!(ext_r:
        idiv_r => (0xF7, 7), div_r => (0xF7, 6), neg_r => (0xF7, 3), not_r => (0xF7, 2),
        shl_cl => (0xD3, 4), shr_cl => (0xD3, 5), sar_cl => (0xD3, 7),
    );
    def_x86_ops!(ri8: add_ri8 => 0, or_ri8 => 1, and_ri8 => 4, sub_ri8 => 5, xor_ri8 => 6, cmp_ri8 => 7);
    def_x86_ops!(ri32: add_ri32 => 0, sub_ri32 => 5, cmp_ri32 => 7);
    def_x86_ops!(ri_smart: add_ri => 0, or_ri => 1, and_ri => 4, sub_ri => 5, xor_ri => 6, cmp_ri => 7);
    def_x86_ops!(disp_load:
        mov_load_rbp => (0x8B, Reg::Rbp), mov_load_rsp => (0x8B, Reg::Rsp), lea_rsp => (0x8D, Reg::Rsp),
    );
    def_x86_ops!(disp_store: mov_store_rbp => (0x89, Reg::Rbp), mov_store_rsp => (0x89, Reg::Rsp));
    def_x86_ops!(rel32: jmp => 0xE9, call => 0xE8);

    /// Emits `mov dst, src` with peephole elision for self-copies (`mov r, r`) and
    /// immediately-adjacent reverse/duplicate copies (`mov a, b; mov b, a`).
    pub fn mov_rr(&mut self, dst: Reg, src: Reg) {
        if dst == src {
            return;
        }
        if let Some((end_off, prev_dst, prev_src)) = self.last_mov
            && end_off == self.code.len()
            && ((dst == prev_src && src == prev_dst) || (dst == prev_dst && src == prev_src))
        {
            return;
        }
        self.emit_rr(0x89, dst, src);
        self.last_mov = Some((self.code.len(), dst, src));
    }

    /// Emits `xor dst32, src32` (2-3 bytes; zero-extends into 64-bit register when `dst == src`).
    pub fn xor_r32(&mut self, dst: Reg, src: Reg) {
        if dst.is_ext() || src.is_ext() {
            self.code
                .push(Self::rex(false, src.is_ext(), false, dst.is_ext()));
        }
        self.code
            .extend_from_slice(&[0x31, Self::modrm(3, src.low3(), dst.low3())]);
    }

    /// Emits `mov dst32, dst32` (`[REX] 89 /r`), zero-extending the lower 32 bits of `dst` into 64 bits.
    pub fn zext_r32(&mut self, dst: Reg) {
        if dst.is_ext() {
            self.code.push(Self::rex(false, true, false, true));
        }
        self.code
            .extend_from_slice(&[0x89, Self::modrm(3, dst.low3(), dst.low3())]);
    }

    /// Emits `shl dst, imm8` (`REX.W C1 /4 ib`), shifting `dst` left by `imm & 63`.
    pub fn shl_ri8(&mut self, dst: Reg, imm: u8) {
        self.emit_ext_r(0xC1, 4, dst);
        self.code.push(imm);
    }

    /// Emits `sar dst, imm8` (`REX.W C1 /7 ib`), arithmetic right-shifting `dst` by `imm & 63`.
    pub fn sar_ri8(&mut self, dst: Reg, imm: u8) {
        self.emit_ext_r(0xC1, 7, dst);
        self.code.push(imm);
    }

    /// Emits `mov dst, imm64` (10-byte 64-bit immediate load).
    pub fn mov_ri64(&mut self, dst: Reg, imm: i64) {
        self.code.extend_from_slice(&[
            Self::rex(true, false, false, dst.is_ext()),
            0xB8 | dst.low3(),
        ]);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// Emits `mov dst32, imm32` (zero-extends 32-bit immediate into 64-bit register).
    pub fn mov_ri32_u(&mut self, dst: Reg, imm: u32) {
        self.emit_op_r(0xB8, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// Emits `mov dst64, sign_extend(imm32)` (`REX.W C7 /0 id`, 7 bytes).
    pub fn mov_ri32_sext(&mut self, dst: Reg, imm: i32) {
        self.emit_ext_r(0xC7, 0, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// Emits a compact 64-bit immediate load selecting `xor r32, r32` (0), `mov r32, imm32`
    /// (`1..=u32::MAX`), `mov r64, imm32_sext` (`i32::MIN..=-1`), or `movabs`.
    pub fn mov_imm(&mut self, dst: Reg, imm: i64) {
        if imm == 0 {
            self.xor_r32(dst, dst);
        } else if let Ok(u32_val) = u32::try_from(imm) {
            self.mov_ri32_u(dst, u32_val);
        } else if let Ok(i32_val) = i32::try_from(imm) {
            self.mov_ri32_sext(dst, i32_val);
        } else {
            self.mov_ri64(dst, imm);
        }
    }

    /// 3-address `lea dst, [base + disp]` using `disp8` (`-128..=127`) when possible.
    pub fn lea_base_disp(&mut self, dst: Reg, base: Reg, disp: i32) {
        if disp == 0 {
            self.mov_rr(dst, base);
        } else if let Ok(disp8) = i8::try_from(disp) {
            self.emit_mem_base(0x8D, 1, dst, base);
            self.code.push(disp8 as u8);
        } else {
            self.emit_base_disp32(0x8D, dst, base, disp);
        }
    }

    /// 3-address `lea dst, [base + index]` (1-instruction non-destructive addition).
    pub fn lea_base_index(&mut self, dst: Reg, mut base: Reg, mut index: Reg) {
        if index == Reg::Rsp || (base.low3() == 5 && index.low3() != 5) {
            core::mem::swap(&mut base, &mut index);
        }
        assert!(
            index != Reg::Rsp,
            "X86Asm::lea_base_index: RSP cannot be index register"
        );
        let needs_disp0 = base.low3() == 5;
        self.code.extend_from_slice(&[
            Self::rex(true, dst.is_ext(), index.is_ext(), base.is_ext()),
            0x8D,
            Self::modrm(u8::from(needs_disp0), dst.low3(), 4),
            Self::modrm(0, index.low3(), base.low3()),
        ]);
        if needs_disp0 {
            self.code.push(0x00);
        }
    }

    /// Emits `mov byte ptr [addr], src_low8`.
    pub fn mov_store_u8_ind(&mut self, addr: Reg, src: Reg) {
        if src.enc() >= 4 || addr.is_ext() {
            self.code
                .push(Self::rex(false, src.is_ext(), false, addr.is_ext()));
        }
        self.code.push(0x88);
        match addr.low3() {
            4 => self
                .code
                .extend_from_slice(&[Self::modrm(0, src.low3(), 4), 0x24]),
            5 => self
                .code
                .extend_from_slice(&[Self::modrm(1, src.low3(), 5), 0x00]),
            rm => self.code.push(Self::modrm(0, src.low3(), rm)),
        }
    }

    /// Emits `setcc al` (`0F (90|cc) C0`).
    pub fn setcc_al(&mut self, cc: Cc) {
        self.code
            .extend_from_slice(&[0x0F, 0x90 | (cc as u8), 0xC0]);
    }

    /// Emits `jcc rel32` targeting `label`.
    pub fn jcc(&mut self, cc: Cc, label: LabelId) {
        self.emit_rel32(&[0x0F, 0x80 | (cc as u8)], label);
    }

    /// Emits `call qword ptr [rip + disp32]` (`FF 15 <disp32>`) and records a Win64 IAT fixup slot.
    pub fn call_rip_rel32(&mut self, fixup_slot: u8) {
        self.code.extend_from_slice(&[0xFF, 0x15]);
        let patch_offset = self.emit_disp32_placeholder();
        self.iat_fixups.push((patch_offset, fixup_slot));
    }

    /// Emits `lea dst, [rip + disp32]` and records a static BSS aggregate-arena fixup.
    pub fn lea_rip_rel32_bss(&mut self, dst: Reg) {
        self.code.extend_from_slice(&[
            Self::rex(true, dst.is_ext(), false, false),
            0x8D,
            Self::modrm(0, dst.low3(), 5),
        ]);
        let patch_offset = self.emit_disp32_placeholder();
        self.bss_fixups.push(patch_offset);
    }

    /// Emits `mov dst, qword ptr [base + disp32]`.
    pub fn mov_load_base_disp(&mut self, dst: Reg, base: Reg, disp32: i32) {
        self.emit_base_disp32(0x8B, dst, base, disp32);
    }

    /// Emits `mov qword ptr [base + disp32], src`.
    pub fn mov_store_base_disp(&mut self, base: Reg, disp32: i32, src: Reg) {
        self.emit_base_disp32(0x89, src, base, disp32);
    }

    /// Resolves all internal `rel32` fixups and returns a finalized [`CompiledX86Image`].
    ///
    /// # Errors
    ///
    /// Returns an error string if a fixup targets an unbound label, a patch offset overflows,
    /// or a `rel32` displacement falls outside signed 32-bit range.
    pub fn finish(mut self, entry_offset: usize) -> Result<CompiledX86Image, String> {
        for fixup in &self.fixups {
            let target_off = self
                .labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .ok_or_else(|| format!("unbound x86-64 label {}", fixup.target.0))?;
            let next_rip = fixup
                .patch_offset
                .checked_add(4)
                .ok_or_else(|| String::from("rel32 patch offset overflow"))?;
            let delta = (target_off as isize) - (next_rip as isize);
            let rel32 = i32::try_from(delta)
                .map_err(|_| format!("rel32 displacement out of range: {delta}"))?;
            self.code[fixup.patch_offset..next_rip].copy_from_slice(&rel32.to_le_bytes());
        }
        Ok(CompiledX86Image {
            code: self.code,
            entry_offset,
            iat_fixups: self.iat_fixups,
            bss_fixups: self.bss_fixups,
        })
    }
}

/// Compiles a complete [`UpqModule`] into a flat x86-64 machine-code image for `abi`.
///
/// # Errors
///
/// Returns an error string if entry-point resolution, arena validation, function lowering,
/// or `rel32` fixup resolution fails.
pub fn compile_upq_module_x86_64(
    module: &UpqModule,
    abi: X86Abi,
) -> Result<CompiledX86Image, String> {
    let entry_fn_id = module
        .entry_fn_id
        .or_else(|| module.find_sig_by_name("main").map(|s| s.fn_def_id))
        .or_else(|| (module.functions.len() == 1).then(|| module.functions[0].fn_def_id))
        .ok_or_else(|| String::from("UpqModule has no entry_fn_id and no `main` function"))?;
    let mut asm = X86Asm::new();
    let (trap_label, print_i64_label) = (asm.new_label(), asm.new_label());
    let fn_labels: BTreeMap<u64, LabelId> = module
        .functions
        .iter()
        .map(|a| (a.fn_def_id, asm.new_label()))
        .collect();
    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or_else(|| format!("entry function fn_def_id={entry_fn_id} not found in module"))?;

    let entry_offset = asm.offset();
    emit_start_stub(&mut asm, abi, main_label);

    asm.bind_label(trap_label);
    asm.endbr64();
    asm.ud2();

    emit_print_i64(&mut asm, abi, print_i64_label);

    for arena in &module.functions {
        lower_function(
            &mut asm,
            module,
            arena,
            abi,
            fn_labels[&arena.fn_def_id],
            &fn_labels,
            print_i64_label,
            trap_label,
        )?;
    }

    asm.finish(entry_offset)
}

fn emit_start_stub(asm: &mut X86Asm, abi: X86Abi, main_label: LabelId) {
    asm.endbr64();
    match abi {
        X86Abi::SysV => {
            asm.call(main_label);
            asm.mov_rr(Reg::Rdi, Reg::Rax);
            asm.mov_ri32_u(Reg::Rax, 60); // SYS_exit
            asm.syscall();
        }
        X86Abi::Win64 => {
            // 32B shadow space + 8B alignment to keep RSP 16-byte aligned.
            asm.sub_ri(Reg::Rsp, 40);
            asm.call(main_label);
            asm.mov_rr(Reg::Rcx, Reg::Rax);
            asm.call_rip_rel32(IAT_SLOT_EXIT_PROCESS);
        }
    }
    asm.ud2();
}

/// Emits `__gift_print_i64(val: i64)`: formats signed `i64` (including `i64::MIN`)
/// as ASCII decimal + `'\n'` on the stack and writes it to stdout.
fn emit_print_i64(asm: &mut X86Asm, abi: X86Abi, label: LabelId) {
    asm.bind_label(label);
    asm.endbr64();
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    // 96B aligned frame: [0..32) Win64 shadow, [32..40) lpOverlapped,
    // [40..48) DWORD written, [48..80) 32B ASCII buffer, [80..96) ptr/len save slots.
    asm.sub_ri(Reg::Rsp, 96);
    asm.mov_rr(Reg::Rax, abi.arg_regs()[0]);

    // Trailing '\n' at [rsp + 79]; R8 is backward write cursor.
    asm.lea_base_disp(Reg::R8, Reg::Rsp, 79);
    asm.mov_ri32_u(Reg::R9, u32::from(b'\n'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);

    // Track sign in R11; negate if < 0 (negating i64::MIN yields 2^63 for unsigned div).
    let (non_neg, digit_loop, sign_done) = (asm.new_label(), asm.new_label(), asm.new_label());
    asm.xor_r32(Reg::R11, Reg::R11);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ge, non_neg);
    asm.mov_ri32_u(Reg::R11, 1);
    asm.neg_r(Reg::Rax);
    asm.bind_label(non_neg);

    asm.mov_ri32_u(Reg::R10, 10);
    asm.bind_label(digit_loop);
    asm.xor_r32(Reg::Rdx, Reg::Rdx);
    asm.div_r(Reg::R10);
    asm.add_ri(Reg::Rdx, i32::from(b'0'));
    asm.sub_ri(Reg::R8, 1);
    asm.mov_store_u8_ind(Reg::R8, Reg::Rdx);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ne, digit_loop);

    asm.test_rr(Reg::R11, Reg::R11);
    asm.jcc(Cc::E, sign_done);
    asm.sub_ri(Reg::R8, 1);
    asm.mov_ri32_u(Reg::R9, u32::from(b'-'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);
    asm.bind_label(sign_done);

    asm.lea_base_disp(Reg::R9, Reg::Rsp, 80);
    asm.sub_rr(Reg::R9, Reg::R8);

    match abi {
        X86Abi::SysV => {
            asm.mov_ri32_u(Reg::Rdi, 1);
            asm.mov_rr(Reg::Rsi, Reg::R8);
            asm.mov_rr(Reg::Rdx, Reg::R9);
            asm.mov_ri32_u(Reg::Rax, 1); // SYS_write
            asm.syscall();
        }
        X86Abi::Win64 => {
            asm.mov_store_rsp(80, Reg::R8);
            asm.mov_store_rsp(88, Reg::R9);
            asm.mov_imm(Reg::Rcx, -11); // STD_OUTPUT_HANDLE
            asm.call_rip_rel32(IAT_SLOT_GET_STD_HANDLE);
            asm.mov_rr(Reg::Rcx, Reg::Rax);
            asm.mov_load_rsp(Reg::Rdx, 80);
            asm.mov_load_rsp(Reg::R8, 88);
            asm.lea_base_disp(Reg::R9, Reg::Rsp, 40);
            asm.xor_r32(Reg::Rax, Reg::Rax);
            asm.mov_store_rsp(32, Reg::Rax);
            asm.call_rip_rel32(IAT_SLOT_WRITE_FILE);
        }
    }

    asm.xor_r32(Reg::Rax, Reg::Rax);
    asm.mov_rr(Reg::Rsp, Reg::Rbp);
    asm.pop(Reg::Rbp);
    asm.ret();
}

const ALLOC_REG_TABLE: [Option<Reg>; 16] = [
    None,
    None,
    None,
    Some(Reg::Rbx),
    None,
    None,
    None,
    None,
    Some(Reg::R8),
    Some(Reg::R9),
    Some(Reg::R10),
    Some(Reg::R11),
    Some(Reg::R12),
    Some(Reg::R13),
    Some(Reg::R14),
    Some(Reg::R15),
];

/// Table-driven encoding descriptors for commutative binary ALU ops, unary ops, and shifts.
#[derive(Copy, Clone)]
struct CommAluOp {
    op: OpCode,
    ri_ext: Option<u8>,
    rr_op: u8,
    is_0f: bool,
}

const COMM_ALU_TABLE: &[CommAluOp] = &[
    CommAluOp {
        op: OpCode::IMul,
        ri_ext: None,
        rr_op: 0xAF,
        is_0f: true,
    },
    CommAluOp {
        op: OpCode::BitAnd,
        ri_ext: Some(4),
        rr_op: 0x21,
        is_0f: false,
    },
    CommAluOp {
        op: OpCode::BitOr,
        ri_ext: Some(1),
        rr_op: 0x09,
        is_0f: false,
    },
    CommAluOp {
        op: OpCode::BitXor,
        ri_ext: Some(6),
        rr_op: 0x31,
        is_0f: false,
    },
];

const UNARY_EXT_TABLE: &[(OpCode, u8, u8)] = &[(OpCode::INeg, 0xF7, 3), (OpCode::BitNot, 0xF7, 2)];
const SHIFT_EXT_TABLE: &[(OpCode, u8)] = &[(OpCode::Shl, 4), (OpCode::ShrU, 5), (OpCode::ShrS, 7)];

#[inline]
fn spill_slot_disp(saved_bytes: usize, spill_idx: usize) -> Result<i32, String> {
    let offset = (spill_idx + 1)
        .checked_mul(8)
        .and_then(|v| v.checked_add(saved_bytes))
        .ok_or_else(|| String::from("stack slot offset overflow"))?;
    i32::try_from(offset)
        .map(|d| -d)
        .map_err(|_| String::from("stack frame exceeds i32 range"))
}

#[inline]
const fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

#[inline]
const fn reg_from_enc(enc: u8) -> Option<Reg> {
    if (enc as usize) < ALLOC_REG_TABLE.len() {
        ALLOC_REG_TABLE[enc as usize]
    } else {
        None
    }
}

#[inline]
const fn is_callee_saved_reg(reg: Reg) -> bool {
    matches!(reg, Reg::Rbx | Reg::R12 | Reg::R13 | Reg::R14 | Reg::R15)
}

#[inline]
const fn is_noop_opcode(op: Option<OpCode>) -> bool {
    matches!(
        op,
        Some(
            OpCode::Nop
                | OpCode::Phi
                | OpCode::Assume
                | OpCode::ProofWitness
                | OpCode::GhostEval
                | OpCode::CostTick
                | OpCode::PotentialShift
                | OpCode::EndLoan
                | OpCode::Drop
        )
    )
}

#[inline]
const fn is_direct_to_rax_op(op: Option<OpCode>) -> bool {
    matches!(
        op,
        Some(
            OpCode::IAdd
                | OpCode::ISub
                | OpCode::IMul
                | OpCode::BitAnd
                | OpCode::BitOr
                | OpCode::BitXor
                | OpCode::INeg
                | OpCode::BitNot
                | OpCode::Shl
                | OpCode::ShrU
                | OpCode::ShrS
                | OpCode::IDivS
                | OpCode::IDivU
                | OpCode::IRemS
                | OpCode::IRemU
                | OpCode::ICmp
                | OpCode::Select
                | OpCode::CtSelect
        )
    )
}

enum OperandList<'a> {
    Slice(&'a [u32]),
    Inline([u32; 2], usize),
}

impl OperandList<'_> {
    fn as_slice(&self) -> &[u32] {
        match self {
            Self::Slice(s) => s,
            Self::Inline(arr, len) => &arr[..*len],
        }
    }

    fn from_inline(a: Option<u32>, b: Option<u32>) -> Self {
        let mut arr = [0u32; 2];
        let mut len = 0;
        if let Some(v) = a {
            arr[len] = v;
            len += 1;
        }
        if let Some(v) = b {
            arr[len] = v;
            len += 1;
        }
        Self::Inline(arr, len)
    }
}

fn call_operands<'a>(
    module: &UpqModule,
    arena: &'a UpqFunctionArena,
    node: UpqNode,
) -> Option<OperandList<'a>> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena.ext_slice(node.b, node.c).map(OperandList::Slice),
        _ => {
            let expected = module
                .find_sig_by_id(u64::from(node.a))
                .map_or(0, |s| s.param_count as usize);
            let a = (expected >= 1 && node.b != NodeId::NONE.raw()).then_some(node.b);
            let b = (expected >= 2 && node.c != NodeId::NONE.raw()).then_some(node.c);
            Some(OperandList::from_inline(a, b))
        }
    }
}

/// Pre-lowering SSA analysis for immediate-only constant elision, compare-branch
/// fusion, deferred 3-address `LEA` for `Call`/`Return`, and direct-to-`rax` returns.
struct FnAnalysis {
    elided_const: Vec<Option<i64>>,
    deferred_lea: Vec<Option<(u32, i32)>>,
    fused_branch_icmp: Vec<Option<usize>>,
    skip_emit: Vec<bool>,
    direct_to_rax: Vec<bool>,
}

impl FnAnalysis {
    fn analyze(module: &UpqModule, arena: &UpqFunctionArena) -> Self {
        let n = arena.nodes.len();
        let use_count = count_node_uses(module, arena);
        let (mut elided_const, mut deferred_lea, mut fused_branch_icmp) =
            (vec![None; n], vec![None; n], vec![None; n]);
        let (mut skip_emit, mut direct_to_rax) = (vec![false; n], vec![false; n]);

        // 1. Immediate-only constant elision: never materialize i32-range or single-use constants.
        for (idx, node) in arena.nodes.iter().enumerate() {
            let const_val = match node.opcode() {
                Some(OpCode::ConstInt) => {
                    Some(node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64)
                }
                Some(OpCode::ConstBool) => Some(i64::from(node.a != 0)),
                _ => None,
            };
            if let Some(val) = const_val
                && (i32::try_from(val).is_ok() || use_count[idx] <= 1)
            {
                elided_const[idx] = Some(val);
                skip_emit[idx] = true;
            }
        }

        // 2. Per-block fusion passes.
        let ranges: Vec<(usize, usize)> = if arena.block_spans.is_empty() {
            vec![(0, n)]
        } else {
            arena
                .block_spans
                .iter()
                .map(|s| {
                    let start = s.node_start as usize;
                    (start, (start + s.node_len as usize).min(n))
                })
                .collect()
        };

        for (start, end) in ranges {
            if start >= end {
                continue;
            }
            let last_idx = end - 1;
            let last_node = arena.nodes[last_idx];

            // 2a. Compare-Branch Fusion: Branch(cond, then, else) consuming same-block ICmp.
            if last_node.opcode() == Some(OpCode::Branch) {
                let cond_idx = last_node.a as usize;
                if (start..last_idx).contains(&cond_idx)
                    && arena.nodes[cond_idx].opcode() == Some(OpCode::ICmp)
                    && CmpPred::from_u32(arena.nodes[cond_idx].c).is_some()
                    && ((cond_idx + 1)..last_idx)
                        .all(|k| skip_emit[k] || is_noop_opcode(arena.nodes[k].opcode()))
                {
                    fused_branch_icmp[last_idx] = Some(cond_idx);
                    if use_count[cond_idx] == 1 {
                        skip_emit[cond_idx] = true;
                    }
                }
            }

            // 2b. Deferred 3-address LEA for single-use IAdd/ISub with i32 immediate
            //     feeding an immediately following Call/TailCall or Return.
            for idx in (start..end).rev() {
                if skip_emit[idx] || use_count[idx] != 1 {
                    continue;
                }
                let node = arena.nodes[idx];
                let imm32_of = |id: u32| {
                    elided_const
                        .get(id as usize)
                        .copied()
                        .flatten()
                        .and_then(|v| i32::try_from(v).ok())
                };
                let live = |id: u32| (id as usize) < n && !skip_emit[id as usize];
                let candidate = match node.opcode() {
                    Some(OpCode::IAdd) => imm32_of(node.b)
                        .filter(|_| live(node.a))
                        .map(|imm| (node.a, imm))
                        .or_else(|| {
                            imm32_of(node.a)
                                .filter(|_| live(node.b))
                                .map(|imm| (node.b, imm))
                        }),
                    Some(OpCode::ISub) => imm32_of(node.b)
                        .and_then(i32::checked_neg)
                        .filter(|_| live(node.a))
                        .map(|d| (node.a, d)),
                    _ => None,
                };
                let Some((base, disp)) = candidate else {
                    continue;
                };
                let Some(next_idx) = ((idx + 1)..end)
                    .find(|&k| !skip_emit[k] && !is_noop_opcode(arena.nodes[k].opcode()))
                else {
                    continue;
                };
                let next_node = arena.nodes[next_idx];
                let idx_raw = idx as u32;
                let consumed_by_next = match next_node.opcode() {
                    Some(OpCode::Return) => next_node.a == idx_raw,
                    Some(OpCode::Call | OpCode::TailCall) => {
                        call_operands(module, arena, next_node)
                            .is_some_and(|a| a.as_slice().contains(&idx_raw))
                    }
                    _ => false,
                };
                if consumed_by_next {
                    deferred_lea[idx] = Some((base, disp));
                    skip_emit[idx] = true;
                }
            }

            // 2c. Direct-to-Rax for single-use arithmetic/bitwise/cmp immediately before Return.
            if last_node.opcode() == Some(OpCode::Return) && last_node.a != NodeId::NONE.raw() {
                let val_idx = last_node.a as usize;
                if (start..last_idx).contains(&val_idx)
                    && !skip_emit[val_idx]
                    && use_count[val_idx] == 1
                    && ((val_idx + 1)..last_idx)
                        .all(|k| skip_emit[k] || is_noop_opcode(arena.nodes[k].opcode()))
                    && is_direct_to_rax_op(arena.nodes[val_idx].opcode())
                {
                    direct_to_rax[val_idx] = true;
                }
            }
        }

        Self {
            elided_const,
            deferred_lea,
            fused_branch_icmp,
            skip_emit,
            direct_to_rax,
        }
    }

    #[inline]
    fn is_skipped(&self, idx: usize) -> bool {
        self.skip_emit.get(idx).copied().unwrap_or(false)
    }

    #[inline]
    fn is_direct_to_rax(&self, idx: usize) -> bool {
        self.direct_to_rax.get(idx).copied().unwrap_or(false)
    }

    #[inline]
    fn needs_storage(&self, idx: usize) -> bool {
        !self.is_skipped(idx) && !self.is_direct_to_rax(idx)
    }
}

fn count_node_uses(module: &UpqModule, arena: &UpqFunctionArena) -> Vec<u32> {
    let mut uses = vec![0u32; arena.nodes.len()];
    let mut bump = |raw: u32| {
        if let Some(slot) = uses.get_mut(raw as usize) {
            *slot = slot.saturating_add(1);
        }
    };
    for node in &arena.nodes {
        let Some(op) = node.opcode() else {
            continue;
        };
        match op {
            OpCode::Phi => {
                if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                    && let Some(pairs) = arena.ext_slice(node.a, node.b)
                {
                    for chunk in pairs.as_chunks::<2>().0 {
                        bump(chunk[1]);
                    }
                }
            }
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::IDivU
            | OpCode::IRemU
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS
            | OpCode::ICmp
            | OpCode::Store => {
                bump(node.a);
                bump(node.b);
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
            | OpCode::Branch
            | OpCode::Assert => bump(node.a),
            OpCode::IndexAddr | OpCode::SliceNew | OpCode::SliceGet | OpCode::MemCopy => {
                bump(node.a);
                bump(node.b);
            }
            OpCode::StructNew | OpCode::TupleNew | OpCode::ArrayNew | OpCode::EnumNew => {
                if let Ok(fields) =
                    crate::backend_common::decode_agg_or_enum_operands(arena, *node, op)
                {
                    for f in fields {
                        bump(f);
                    }
                }
            }
            OpCode::Select | OpCode::CtSelect | OpCode::SliceSet => {
                bump(node.a);
                bump(node.b);
                bump(node.c);
            }
            OpCode::Return if node.a != NodeId::NONE.raw() => bump(node.a),
            OpCode::Call | OpCode::TailCall => {
                if let Some(args) = call_operands(module, arena, *node) {
                    for &arg in args.as_slice() {
                        bump(arg);
                    }
                }
            }
            _ => {}
        }
    }
    uses
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum StorageLoc {
    Reg(Reg),
    Stack(i32),
    None,
}

struct FnStorage {
    locs: Vec<StorageLoc>,
    saved_regs: Vec<Reg>,
    sub_rsp_i32: i32,
    omit_fp: bool,
    analysis: FnAnalysis,
}

impl FnStorage {
    fn build(module: &UpqModule, arena: &UpqFunctionArena, abi: X86Abi) -> Result<Self, String> {
        let node_count = arena.nodes.len();
        let analysis = FnAnalysis::analyze(module, arena);
        let is_leaf = !arena.nodes.iter().any(|n| {
            matches!(
                n.opcode(),
                Some(OpCode::Call | OpCode::TailCall | OpCode::CallIndirect)
            )
        });
        let irc_k = if is_leaf {
            ALLOCATABLE_REGS.len()
        } else {
            CALLEE_SAVED_REGS.len()
        };
        let (irc_plan, linear_plan) = (
            allocate_registers_irc(arena, irc_k),
            allocate_registers(arena),
        );
        let (plan_locations, plan_callee_saved): (&[Option<Location>], &[u8]) =
            if !is_leaf || irc_plan.register_assigned >= linear_plan.register_assigned {
                (&irc_plan.locations, &irc_plan.used_callee_saved)
            } else {
                (&linear_plan.locations, &linear_plan.used_callee_saved)
            };

        let arg_regs = abi.arg_regs();
        let has_stack_params = arena
            .nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::Param) && (n.a as usize) >= arg_regs.len());
        let has_r8_r9_param = is_leaf
            && arena.nodes.iter().any(|n| {
                n.opcode() == Some(OpCode::Param)
                    && arg_regs
                        .get(n.a as usize)
                        .is_some_and(|&r| matches!(r, Reg::R8 | Reg::R9))
            });
        let reg_allowed = |reg: Reg| {
            if is_leaf {
                !(has_r8_r9_param && matches!(reg, Reg::R8 | Reg::R9))
            } else {
                is_callee_saved_reg(reg)
            }
        };
        let assigned_reg = |idx: usize| -> Option<Reg> {
            match plan_locations.get(idx).copied().flatten()? {
                Location::Reg(enc) => reg_from_enc(enc).filter(|&r| reg_allowed(r)),
                _ => None,
            }
        };

        let mut used_reg_mask = 0u16;
        for idx in 0..node_count {
            if analysis.needs_storage(idx)
                && let Some(reg) = assigned_reg(idx)
            {
                used_reg_mask |= 1u16 << reg.enc();
            }
        }
        let saved_regs: Vec<Reg> = plan_callee_saved
            .iter()
            .filter_map(|&enc| reg_from_enc(enc))
            .filter(|&r| {
                (used_reg_mask & (1u16 << r.enc())) != 0 && (is_leaf || is_callee_saved_reg(r))
            })
            .collect();
        let saved_bytes = saved_regs.len() * 8;

        let mut locs = Vec::with_capacity(node_count);
        let mut spill_count = 0usize;
        for idx in 0..node_count {
            let loc = if !analysis.needs_storage(idx)
                || plan_locations.get(idx).copied().flatten().is_none()
            {
                StorageLoc::None
            } else if let Some(reg) = assigned_reg(idx) {
                StorageLoc::Reg(reg)
            } else {
                let disp = spill_slot_disp(saved_bytes, spill_count)?;
                spill_count += 1;
                StorageLoc::Stack(disp)
            };
            locs.push(loc);
        }

        let call_area = if is_leaf {
            0
        } else {
            let reg_cap = arg_regs.len();
            let max_stack = arena
                .nodes
                .iter()
                .filter(|n| matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall)))
                .map(|node| {
                    let argc = match node.meta_decoded().operand_enc() {
                        OperandEnc::ExtSlice => node.c as usize,
                        _ => module
                            .find_sig_by_id(u64::from(node.a))
                            .map_or(2, |s| s.param_count as usize),
                    };
                    argc.saturating_sub(reg_cap)
                })
                .max()
                .unwrap_or(0);
            align_up_16(abi.shadow_space_bytes() + max_stack * 8)
        };
        let omit_fp = is_leaf && spill_count == 0 && !has_stack_params;
        let sub_rsp = if omit_fp {
            0
        } else {
            align_up_16(saved_bytes + spill_count * 8 + call_area).saturating_sub(saved_bytes)
        };
        let sub_rsp_i32 =
            i32::try_from(sub_rsp).map_err(|_| String::from("function stack frame too large"))?;

        Ok(Self {
            locs,
            saved_regs,
            sub_rsp_i32,
            omit_fp,
            analysis,
        })
    }

    #[inline]
    fn loc(&self, node_idx: usize) -> StorageLoc {
        self.locs.get(node_idx).copied().unwrap_or(StorageLoc::None)
    }

    #[inline]
    fn reg_of(&self, node_idx: usize) -> Option<Reg> {
        match self.loc(node_idx) {
            StorageLoc::Reg(r) => Some(r),
            _ => None,
        }
    }

    fn emit_epilogue(&self, asm: &mut X86Asm, with_ret: bool) {
        if self.saved_regs.is_empty() {
            if self.sub_rsp_i32 > 0 {
                if self.omit_fp {
                    asm.add_ri(Reg::Rsp, self.sub_rsp_i32);
                } else {
                    asm.mov_rr(Reg::Rsp, Reg::Rbp);
                }
            }
        } else {
            if self.sub_rsp_i32 > 0 {
                asm.add_ri(Reg::Rsp, self.sub_rsp_i32);
            }
            for &reg in self.saved_regs.iter().rev() {
                asm.pop(reg);
            }
        }
        if !self.omit_fp {
            asm.pop(Reg::Rbp);
        }
        if with_ret {
            asm.ret();
        }
    }
}

/// Resolves `(bit_width, is_signed)` for a cast operand/result `TypeId`, falling back to `hint_b`.
fn resolve_cast_width(types: &[IrTypeInfo], ty: TypeId, hint_b: u32) -> (u8, bool) {
    if let Some(info) = types.iter().find(|t| t.id == ty) {
        match info.name.as_str() {
            "Bool" | "bool" => return (1, false),
            "I8" | "i8" => return (8, true),
            "U8" | "u8" => return (8, false),
            "I16" | "i16" => return (16, true),
            "U16" | "u16" => return (16, false),
            "I32" | "i32" => return (32, true),
            "U32" | "u32" => return (32, false),
            "I64" | "i64" | "Int" | "ISize" => {
                if matches!(hint_b, 1 | 8 | 16 | 32) {
                    return (hint_b as u8, true);
                }
                return (64, true);
            }
            "U64" | "u64" | "USize" => {
                if matches!(hint_b, 1 | 8 | 16 | 32) {
                    return (hint_b as u8, false);
                }
                return (64, false);
            }
            _ => match info.size_bytes {
                1 => return (8, false),
                2 => return (16, false),
                4 => return (32, false),
                _ => {}
            },
        }
    }
    if matches!(hint_b, 1 | 8 | 16 | 32 | 64) {
        (hint_b as u8, false)
    } else {
        (64, false)
    }
}

/// Emits x86-64 unsigned width masking on `dst` for `width` in `{1, 8, 16, 32}`.
fn emit_zext_mask(asm: &mut X86Asm, dst: Reg, width: u8) {
    match width {
        1 => asm.and_ri(dst, 0x1),
        8 => asm.and_ri(dst, 0xFF),
        16 => asm.and_ri(dst, 0xFFFF),
        32 => asm.zext_r32(dst),
        _ => {}
    }
}

struct LowerCtx<'a> {
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    abi: X86Abi,
    storage: &'a FnStorage,
    body_label: LabelId,
    block_labels: &'a [LabelId],
    fn_labels: &'a BTreeMap<u64, LabelId>,
    print_i64_label: LabelId,
    trap_label: LabelId,
}

#[allow(clippy::too_many_arguments)]
fn lower_function(
    asm: &mut X86Asm,
    module: &UpqModule,
    arena: &UpqFunctionArena,
    abi: X86Abi,
    fn_label: LabelId,
    fn_labels: &BTreeMap<u64, LabelId>,
    print_i64_label: LabelId,
    trap_label: LabelId,
) -> Result<(), String> {
    if !arena.validate() {
        return Err(format!(
            "UpqFunctionArena fn_def_id={} failed structural validation",
            arena.fn_def_id
        ));
    }
    let gcm_plan = run_gcm(arena);
    if !verify_gcm_dominance_soundness(arena, &gcm_plan) {
        return Err(format!(
            "UpqFunctionArena fn_def_id={} failed GCM dominance soundness check",
            arena.fn_def_id
        ));
    }

    let storage = FnStorage::build(module, arena, abi)?;
    asm.bind_label(fn_label);
    asm.endbr64();
    if !storage.omit_fp {
        asm.push(Reg::Rbp);
        asm.mov_rr(Reg::Rbp, Reg::Rsp);
    }
    for &reg in &storage.saved_regs {
        asm.push(reg);
    }
    if storage.sub_rsp_i32 > 0 {
        asm.sub_ri(Reg::Rsp, storage.sub_rsp_i32);
    }

    let block_count = arena.block_spans.len();
    let block_labels: Vec<LabelId> = (0..block_count).map(|_| asm.new_label()).collect();
    let body_label = if block_count > 0 {
        block_labels[0]
    } else {
        let lbl = asm.new_label();
        asm.bind_label(lbl);
        lbl
    };
    let ctx = LowerCtx {
        module,
        arena,
        abi,
        storage: &storage,
        body_label,
        block_labels: &block_labels,
        fn_labels,
        print_i64_label,
        trap_label,
    };

    let mut last_node_idx = None;
    if block_count == 0 {
        for node_idx in 0..arena.nodes.len() {
            ctx.lower_node(asm, node_idx, None, None)?;
            last_node_idx = Some(node_idx);
        }
    } else {
        let layout = plan_pettis_hansen_layout(arena);
        for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
            let block_idx = block_raw as usize;
            let span = arena.block_spans[block_idx];
            let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
            asm.bind_label(block_labels[block_idx]);
            let (start, end) = (
                span.node_start as usize,
                (span.node_start + span.node_len) as usize,
            );
            for node_idx in start..end {
                let fallthrough = (node_idx + 1 == end).then_some(next_block).flatten();
                ctx.lower_node(asm, node_idx, Some(block_raw), fallthrough)?;
                last_node_idx = Some(node_idx);
            }
        }
    }

    let ends_with_terminator = last_node_idx
        .and_then(|i| arena.nodes.get(i))
        .and_then(|n| n.opcode())
        .is_some_and(OpCode::is_terminator);
    if !ends_with_terminator {
        asm.xor_r32(Reg::Rax, Reg::Rax);
        storage.emit_epilogue(asm, true);
    }
    Ok(())
}

impl LowerCtx<'_> {
    #[inline]
    fn elided_const(&self, operand: u32) -> Option<i64> {
        self.storage
            .analysis
            .elided_const
            .get(operand as usize)
            .copied()
            .flatten()
    }

    #[inline]
    fn elided_i32(&self, operand: u32) -> Option<i32> {
        self.elided_const(operand)
            .and_then(|v| i32::try_from(v).ok())
    }

    fn emit_into(&self, asm: &mut X86Asm, node_idx: usize, f: impl FnOnce(&mut X86Asm, Reg)) {
        if let Some(dst) = self.storage.reg_of(node_idx) {
            f(asm, dst);
        } else {
            f(asm, Reg::Rax);
            self.store_result(asm, node_idx, Reg::Rax);
        }
    }

    fn emit_into_try(
        &self,
        asm: &mut X86Asm,
        node_idx: usize,
        f: impl FnOnce(&mut X86Asm, Reg) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(dst) = self.storage.reg_of(node_idx) {
            f(asm, dst)
        } else {
            f(asm, Reg::Rax)?;
            self.store_result(asm, node_idx, Reg::Rax);
            Ok(())
        }
    }

    fn resolve_operand(&self, operand: u32) -> Result<StorageLoc, String> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(format!(
                "operand NodeId({operand}) out of bounds (node_count={})",
                self.arena.nodes.len()
            ));
        }
        match self.storage.loc(idx) {
            StorageLoc::None => Err(format!("operand NodeId({operand}) has no assigned storage")),
            loc => Ok(loc),
        }
    }

    fn operand_reg_or_load(
        &self,
        asm: &mut X86Asm,
        operand: u32,
        scratch: Reg,
    ) -> Result<Reg, String> {
        if let Some(val) = self.elided_const(operand) {
            asm.mov_imm(scratch, val);
            return Ok(scratch);
        }
        if let Some((base, disp)) = self
            .storage
            .analysis
            .deferred_lea
            .get(operand as usize)
            .copied()
            .flatten()
        {
            self.emit_add_sub_imm(asm, scratch, base, disp, true)?;
            return Ok(scratch);
        }
        match self.resolve_operand(operand)? {
            StorageLoc::Reg(src) => Ok(src),
            StorageLoc::Stack(disp) => {
                asm.mov_load_rbp(scratch, disp);
                Ok(scratch)
            }
            StorageLoc::None => unreachable!(),
        }
    }

    fn load_operand(&self, asm: &mut X86Asm, operand: u32, reg: Reg) -> Result<(), String> {
        let actual = self.operand_reg_or_load(asm, operand, reg)?;
        asm.mov_rr(reg, actual);
        Ok(())
    }

    fn store_result(&self, asm: &mut X86Asm, node_idx: usize, src: Reg) {
        match self.storage.loc(node_idx) {
            StorageLoc::Reg(dst) => asm.mov_rr(dst, src),
            StorageLoc::Stack(disp) => asm.mov_store_rbp(disp, src),
            StorageLoc::None => {}
        }
    }

    /// Emits `dst = src +/- imm` using 3-address `lea dst, [src + disp8/32]` when
    /// `dst != src`, or in-place `add/sub r64, imm8/32` when `dst == src`.
    fn emit_add_sub_imm(
        &self,
        asm: &mut X86Asm,
        dst: Reg,
        src: u32,
        imm: i32,
        is_add: bool,
    ) -> Result<(), String> {
        if let Some(src_val) = self.elided_const(src) {
            let res = if is_add {
                src_val.wrapping_add(i64::from(imm))
            } else {
                src_val.wrapping_sub(i64::from(imm))
            };
            asm.mov_imm(dst, res);
            return Ok(());
        }
        let apply_ri = |a: &mut X86Asm| {
            if imm != 0 {
                a.emit_ri(if is_add { 0 } else { 5 }, dst, imm);
            }
        };
        match self.resolve_operand(src)? {
            StorageLoc::Reg(src_reg) if dst == src_reg => apply_ri(asm),
            StorageLoc::Reg(src_reg) => {
                if let Some(disp) = if is_add { Some(imm) } else { imm.checked_neg() } {
                    asm.lea_base_disp(dst, src_reg, disp);
                } else {
                    asm.mov_rr(dst, src_reg);
                    asm.sub_ri(dst, imm);
                }
            }
            StorageLoc::Stack(stack_disp) => {
                asm.mov_load_rbp(dst, stack_disp);
                apply_ri(asm);
            }
            StorageLoc::None => unreachable!(),
        }
        Ok(())
    }

    /// Emits `cmp` for `lhs` vs `rhs` using immediate `cmp r64, imm8/32` whenever
    /// either operand is an elided `i32` constant, returning the effective [`Cc`].
    fn emit_cmp(&self, asm: &mut X86Asm, lhs: u32, rhs: u32, pred: CmpPred) -> Result<Cc, String> {
        if let Some(imm) = self.elided_i32(rhs) {
            let r = self.operand_reg_or_load(asm, lhs, Reg::Rax)?;
            asm.cmp_ri(r, imm);
            return Ok(Cc::from_cmp_pred(pred));
        }
        if let Some(imm) = self.elided_i32(lhs) {
            let r = self.operand_reg_or_load(asm, rhs, Reg::Rax)?;
            asm.cmp_ri(r, imm);
            return Ok(Cc::from_cmp_pred(swap_cmp_pred(pred)));
        }
        let rhs_reg = self.operand_reg_or_load(asm, rhs, Reg::Rcx)?;
        let lhs_reg = self.operand_reg_or_load(asm, lhs, Reg::Rax)?;
        asm.cmp_rr(lhs_reg, rhs_reg);
        Ok(Cc::from_cmp_pred(pred))
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        self.arena
            .block_spans
            .get(block_idx)
            .filter(|s| s.node_len > 0)
            .and_then(|s| self.arena.nodes.get(s.node_start as usize))
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
    }

    fn emit_phi_copies(
        &self,
        asm: &mut X86Asm,
        from_block: Option<u32>,
        target_block: usize,
    ) -> Result<(), String> {
        let (Some(pred_raw), Some(span)) = (from_block, self.arena.block_spans.get(target_block))
        else {
            return Ok(());
        };
        let (start, end) = (
            span.node_start as usize,
            (span.node_start + span.node_len) as usize,
        );
        let mut copies = Vec::new();
        for node_idx in start..end {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = self.arena.ext_slice(node.a, node.b)
            {
                for chunk in pairs.as_chunks::<2>().0 {
                    if chunk[0] == pred_raw && (chunk[1] as usize) < self.arena.nodes.len() {
                        copies.push((node_idx, chunk[1]));
                    }
                }
            }
        }
        match copies.as_slice() {
            [] => Ok(()),
            &[(dst_idx, src_raw)] => {
                self.emit_into_try(asm, dst_idx, |a, dst| self.load_operand(a, src_raw, dst))
            }
            _ => {
                for &(_, src_raw) in &copies {
                    let src_reg = self.operand_reg_or_load(asm, src_raw, Reg::Rax)?;
                    asm.push(src_reg);
                }
                for &(dst_idx, _) in copies.iter().rev() {
                    self.emit_into(asm, dst_idx, |a, dst| a.pop(dst));
                }
                Ok(())
            }
        }
    }

    fn lower_node(
        &self,
        asm: &mut X86Asm,
        node_idx: usize,
        cur_block: Option<u32>,
        fallthrough_block: Option<usize>,
    ) -> Result<(), String> {
        if self.storage.analysis.is_skipped(node_idx) {
            return Ok(());
        }

        let node = self.arena.nodes[node_idx];
        let op = node
            .opcode()
            .ok_or_else(|| format!("invalid UPQ opcode {:#04x} at node {node_idx}", node.op))?;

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

            OpCode::Fence => asm.mfence(),

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot | OpCode::ZoneBridge => {
                self.emit_into(asm, node_idx, |a, dst| a.xor_r32(dst, dst));
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                let arg_regs = self.abi.arg_regs();
                if let Some(&arg_reg) = arg_regs.get(param_idx) {
                    self.store_result(asm, node_idx, arg_reg);
                } else {
                    let disp = 16
                        + (self.abi.shadow_space_bytes() as i32)
                        + ((param_idx - arg_regs.len()) as i32) * 8;
                    self.emit_into(asm, node_idx, |a, dst| a.mov_load_rbp(dst, disp));
                }
            }

            OpCode::ConstInt | OpCode::ConstBool => {
                let val = if op == OpCode::ConstInt {
                    node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64
                } else {
                    i64::from(node.a != 0)
                };
                self.emit_into(asm, node_idx, |a, dst| a.mov_imm(dst, val));
            }

            OpCode::IAdd => {
                self.emit_into_try(asm, node_idx, |a, dst| {
                    if let Some(imm) = self.elided_i32(node.b) {
                        return self.emit_add_sub_imm(a, dst, node.a, imm, true);
                    }
                    if let Some(imm) = self.elided_i32(node.a) {
                        return self.emit_add_sub_imm(a, dst, node.b, imm, true);
                    }
                    if let (Some(ra), Some(rb)) = (
                        self.storage.reg_of(node.a as usize),
                        self.storage.reg_of(node.b as usize),
                    ) {
                        if dst == ra {
                            a.add_rr(dst, rb);
                        } else if dst == rb {
                            a.add_rr(dst, ra);
                        } else {
                            a.lea_base_index(dst, ra, rb);
                        }
                        return Ok(());
                    }
                    let rhs = self.operand_reg_or_load(a, node.b, Reg::Rcx)?;
                    let other = if rhs == dst {
                        self.operand_reg_or_load(a, node.a, Reg::Rcx)?
                    } else {
                        self.load_operand(a, node.a, dst)?;
                        rhs
                    };
                    a.add_rr(dst, other);
                    Ok(())
                })?;
            }

            OpCode::ISub => {
                self.emit_into_try(asm, node_idx, |a, dst| {
                    if let Some(imm) = self.elided_i32(node.b) {
                        return self.emit_add_sub_imm(a, dst, node.a, imm, false);
                    }
                    let mut rhs = self.operand_reg_or_load(a, node.b, Reg::Rcx)?;
                    if rhs == dst {
                        a.mov_rr(Reg::Rcx, rhs);
                        rhs = Reg::Rcx;
                    }
                    self.load_operand(a, node.a, dst)?;
                    a.sub_rr(dst, rhs);
                    Ok(())
                })?;
            }

            OpCode::IMul | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => {
                let spec = COMM_ALU_TABLE
                    .iter()
                    .copied()
                    .find(|s| s.op == op)
                    .expect("comm ALU spec");
                self.emit_into_try(asm, node_idx, |a, dst| {
                    if let Some(ext) = spec.ri_ext {
                        let imm_pair = self
                            .elided_i32(node.b)
                            .map(|imm| (node.a, imm))
                            .or_else(|| self.elided_i32(node.a).map(|imm| (node.b, imm)));
                        if let Some((other, imm)) = imm_pair {
                            self.load_operand(a, other, dst)?;
                            a.emit_ri(ext, dst, imm);
                            return Ok(());
                        }
                    }
                    let rhs = self.operand_reg_or_load(a, node.b, Reg::Rcx)?;
                    let other = if rhs == dst {
                        self.operand_reg_or_load(a, node.a, Reg::Rcx)?
                    } else {
                        self.load_operand(a, node.a, dst)?;
                        rhs
                    };
                    if spec.is_0f {
                        a.emit_0f_rr(spec.rr_op, dst, other);
                    } else {
                        a.emit_rr(spec.rr_op, dst, other);
                    }
                    Ok(())
                })?;
            }

            OpCode::IDivS | OpCode::IRemS | OpCode::IDivU | OpCode::IRemU => {
                let signed = matches!(op, OpCode::IDivS | OpCode::IRemS);
                self.load_operand(asm, node.a, Reg::Rax)?;
                let divisor = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                asm.test_rr(divisor, divisor);
                asm.jcc(Cc::E, self.trap_label);
                if signed {
                    let safe_div = asm.new_label();
                    asm.cmp_ri(divisor, -1);
                    asm.jcc(Cc::Ne, safe_div);
                    asm.mov_ri64(Reg::Rdx, i64::MIN);
                    asm.cmp_rr(Reg::Rax, Reg::Rdx);
                    asm.jcc(Cc::E, self.trap_label);
                    asm.bind_label(safe_div);
                    asm.cqo();
                    asm.idiv_r(divisor);
                } else {
                    asm.xor_r32(Reg::Rdx, Reg::Rdx);
                    asm.div_r(divisor);
                }
                let res = if matches!(op, OpCode::IDivS | OpCode::IDivU) {
                    Reg::Rax
                } else {
                    Reg::Rdx
                };
                if self.storage.analysis.is_direct_to_rax(node_idx) {
                    asm.mov_rr(Reg::Rax, res);
                } else {
                    self.store_result(asm, node_idx, res);
                }
            }

            OpCode::INeg | OpCode::BitNot => {
                let (_, opcode, ext) = UNARY_EXT_TABLE
                    .iter()
                    .copied()
                    .find(|&(o, _, _)| o == op)
                    .expect("unary op");
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    a.emit_ext_r(opcode, ext, dst);
                    Ok(())
                })?;
            }

            OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
                let (_, ext) = SHIFT_EXT_TABLE
                    .iter()
                    .copied()
                    .find(|&(o, _)| o == op)
                    .expect("shift op");
                self.load_operand(asm, node.a, Reg::Rax)?;
                self.load_operand(asm, node.b, Reg::Rcx)?;
                asm.emit_ext_r(0xD3, ext, Reg::Rax);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or_else(|| {
                    format!("invalid ICmp predicate {} at node {node_idx}", node.c)
                })?;
                let cc = self.emit_cmp(asm, node.a, node.b, pred)?;
                asm.setcc_al(cc);
                asm.movzx_rax_al();
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::Select | OpCode::CtSelect => {
                // Branchless `CMOVNE` (`REX.W 0F 45 /r`):
                // load `false_val` into `dst`, `test cond, cond`, `cmovne dst, true_val`.
                let true_reg = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rdx)?;
                let dst = match self.storage.reg_of(node_idx) {
                    Some(r) if r != true_reg && r != cond_reg => r,
                    _ => Reg::Rax,
                };
                self.load_operand(asm, node.c, dst)?;
                asm.test_rr(cond_reg, cond_reg);
                asm.cmovne_rr(dst, true_reg);
                if self.storage.reg_of(node_idx) != Some(dst) {
                    self.store_result(asm, node_idx, dst);
                }
            }

            OpCode::Load | OpCode::BitCast | OpCode::Dup => {
                let is_slot = op != OpCode::Load
                    || self
                        .arena
                        .nodes
                        .get(node.a as usize)
                        .and_then(|n| n.opcode())
                        == Some(OpCode::StackSlot);
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    if !is_slot {
                        a.mov_load_base_disp(dst, dst, 0);
                    }
                    Ok(())
                })?;
            }

            OpCode::SExt => {
                let src_ty = self
                    .arena
                    .types
                    .get(node.a as usize)
                    .copied()
                    .unwrap_or(TypeId(0));
                let (width, _) = resolve_cast_width(&self.module.types, src_ty, node.b);
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    if width < 64 {
                        let shift = 64 - width;
                        a.shl_ri8(dst, shift);
                        a.sar_ri8(dst, shift);
                    }
                    Ok(())
                })?;
            }

            OpCode::ZExt => {
                let dst_ty = self.arena.types.get(node_idx).copied().unwrap_or(TypeId(0));
                let src_ty = self
                    .arena
                    .types
                    .get(node.a as usize)
                    .copied()
                    .unwrap_or(TypeId(0));
                let (dst_w, _) = resolve_cast_width(&self.module.types, dst_ty, 0);
                let (src_w, _) = resolve_cast_width(&self.module.types, src_ty, node.b);
                let width = if dst_w < 64 { dst_w } else { src_w };
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    emit_zext_mask(a, dst, width);
                    Ok(())
                })?;
            }

            OpCode::Trunc => {
                let dst_ty = self.arena.types.get(node_idx).copied().unwrap_or(TypeId(0));
                let (width, is_signed) = resolve_cast_width(&self.module.types, dst_ty, node.b);
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    if width < 64 {
                        if is_signed {
                            let shift = 64 - width;
                            a.shl_ri8(dst, shift);
                            a.sar_ri8(dst, shift);
                        } else {
                            emit_zext_mask(a, dst, width);
                        }
                    }
                    Ok(())
                })?;
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(format!("Store target slot {target_slot} out of bounds"));
                }
                let is_stack_slot = self.arena.nodes.get(target_slot).and_then(|n| n.opcode())
                    == Some(OpCode::StackSlot);
                if is_stack_slot {
                    self.load_operand(asm, node.b, Reg::Rax)?;
                    self.store_result(asm, target_slot, Reg::Rax);
                } else {
                    self.load_operand(asm, node.a, Reg::Rdx)?;
                    self.load_operand(asm, node.b, Reg::Rax)?;
                    asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rax);
                }
            }

            OpCode::StructNew | OpCode::TupleNew => {
                let fields =
                    crate::backend_common::decode_agg_or_enum_operands(self.arena, node, op)?;
                let alloc_bytes = i32::try_from(fields.len().max(1).saturating_mul(8))
                    .map_err(|_| format!("aggregate too large at node {node_idx}"))?;
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                for (i, field_id) in fields.into_iter().enumerate() {
                    self.load_operand(asm, field_id, Reg::Rcx)?;
                    let off = i32::try_from(i.saturating_mul(8))
                        .map_err(|_| format!("field offset overflow at node {node_idx}"))?;
                    asm.mov_store_base_disp(Reg::Rax, off, Reg::Rcx);
                }
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::StructProj | OpCode::TupleProj => {
                let off = i32::try_from((node.b as usize).saturating_mul(8))
                    .map_err(|_| format!("projection offset overflow at node {node_idx}"))?;
                self.emit_into_try(asm, node_idx, |a, dst| {
                    let base_reg = self.operand_reg_or_load(a, node.a, Reg::Rax)?;
                    a.mov_load_base_disp(dst, base_reg, off);
                    Ok(())
                })?;
            }

            OpCode::FieldAddr => {
                let off = i32::try_from((node.b as usize).saturating_mul(8))
                    .map_err(|_| format!("FieldAddr offset overflow at node {node_idx}"))?;
                self.emit_into_try(asm, node_idx, |a, dst| {
                    let base_reg = self.operand_reg_or_load(a, node.a, Reg::Rax)?;
                    a.lea_base_disp(dst, base_reg, off);
                    Ok(())
                })?;
            }

            OpCode::Alloc => {
                let alloc_bytes = i32::try_from(u64::from(node.a.max(1)).saturating_mul(8))
                    .map_err(|_| format!("Alloc too large at node {node_idx}"))?;
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::EnumNew => {
                let payload = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::EnumNew,
                )?;
                let alloc_bytes = i32::try_from((1 + payload.len()).saturating_mul(8))
                    .map_err(|_| format!("enum too large at node {node_idx}"))?;
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                asm.mov_imm(Reg::Rcx, i64::from(node.a));
                asm.mov_store_base_disp(Reg::Rax, 0, Reg::Rcx);
                for (i, field_id) in payload.into_iter().enumerate() {
                    self.load_operand(asm, field_id, Reg::Rcx)?;
                    let off = i32::try_from((i + 1).saturating_mul(8))
                        .map_err(|_| format!("enum offset overflow at node {node_idx}"))?;
                    asm.mov_store_base_disp(Reg::Rax, off, Reg::Rcx);
                }
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::EnumTag => {
                self.emit_into_try(asm, node_idx, |a, dst| {
                    let base_reg = self.operand_reg_or_load(a, node.a, Reg::Rax)?;
                    a.mov_load_base_disp(dst, base_reg, 0);
                    Ok(())
                })?;
            }

            OpCode::EnumPayload => {
                let off = i32::try_from((node.b as usize).saturating_add(1).saturating_mul(8))
                    .map_err(|_| format!("EnumPayload offset overflow at node {node_idx}"))?;
                self.emit_into_try(asm, node_idx, |a, dst| {
                    let base_reg = self.operand_reg_or_load(a, node.a, Reg::Rax)?;
                    a.mov_load_base_disp(dst, base_reg, off);
                    Ok(())
                })?;
            }

            OpCode::ArrayNew => {
                let elems = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::ArrayNew,
                )?;
                let alloc_bytes = i32::try_from((2 + elems.len()).saturating_mul(8))
                    .map_err(|_| format!("array too large at node {node_idx}"))?;
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, 16);
                asm.mov_store_base_disp(Reg::Rax, 0, Reg::Rcx);
                asm.mov_imm(Reg::Rcx, elems.len() as i64);
                asm.mov_store_base_disp(Reg::Rax, 8, Reg::Rcx);
                for (i, elem_id) in elems.into_iter().enumerate() {
                    self.load_operand(asm, elem_id, Reg::Rcx)?;
                    let off = i32::try_from((i + 2).saturating_mul(8))
                        .map_err(|_| format!("array offset overflow at node {node_idx}"))?;
                    asm.mov_store_base_disp(Reg::Rax, off, Reg::Rcx);
                }
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::IndexAddr => {
                self.load_operand(asm, node.a, Reg::Rdx)?;
                self.load_operand(asm, node.b, Reg::Rcx)?;
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 8);
                asm.cmp_rr(Reg::Rcx, Reg::Rax);
                asm.jcc(Cc::A, self.trap_label);
                asm.mov_load_base_disp(Reg::Rdx, Reg::Rdx, 0);
                asm.shl_ri8(Reg::Rcx, 3);
                asm.lea_base_index(Reg::Rax, Reg::Rdx, Reg::Rcx);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::SliceNew => {
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, 16);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                self.load_operand(asm, node.a, Reg::Rcx)?;
                asm.mov_store_base_disp(Reg::Rax, 0, Reg::Rcx);
                self.load_operand(asm, node.b, Reg::Rcx)?;
                asm.mov_store_base_disp(Reg::Rax, 8, Reg::Rcx);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::SliceLen => {
                self.emit_into_try(asm, node_idx, |a, dst| {
                    let base_reg = self.operand_reg_or_load(a, node.a, Reg::Rax)?;
                    a.mov_load_base_disp(dst, base_reg, 8);
                    Ok(())
                })?;
            }

            OpCode::SliceGet => {
                self.load_operand(asm, node.a, Reg::Rdx)?;
                self.load_operand(asm, node.b, Reg::Rcx)?;
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 8);
                asm.cmp_rr(Reg::Rcx, Reg::Rax);
                asm.jcc(Cc::Ae, self.trap_label);
                asm.mov_load_base_disp(Reg::Rdx, Reg::Rdx, 0);
                asm.shl_ri8(Reg::Rcx, 3);
                asm.lea_base_index(Reg::Rdx, Reg::Rdx, Reg::Rcx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::SliceSet => {
                self.load_operand(asm, node.a, Reg::Rdx)?;
                self.load_operand(asm, node.b, Reg::Rcx)?;
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 8);
                asm.cmp_rr(Reg::Rcx, Reg::Rax);
                asm.jcc(Cc::Ae, self.trap_label);
                asm.mov_load_base_disp(Reg::Rdx, Reg::Rdx, 0);
                asm.shl_ri8(Reg::Rcx, 3);
                asm.lea_base_index(Reg::Rdx, Reg::Rdx, Reg::Rcx);
                self.load_operand(asm, node.c, Reg::Rax)?;
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rax);
                asm.xor_r32(Reg::Rax, Reg::Rax);
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::ConstSym => {
                if let Some(s) = (node.b == 0)
                    .then(|| self.module.resolve_str_lit(node.a))
                    .flatten()
                {
                    let bytes = s.as_bytes();
                    let alloc_bytes = i32::try_from((2 + bytes.len()).saturating_mul(8))
                        .map_err(|_| format!("string literal too large at node {node_idx}"))?;
                    asm.lea_rip_rel32_bss(Reg::Rdx);
                    asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                    asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                    asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                    asm.add_rr(Reg::Rax, Reg::Rdx);
                    asm.add_ri(Reg::Rax, 8);
                    asm.lea_base_disp(Reg::Rcx, Reg::Rax, 16);
                    asm.mov_store_base_disp(Reg::Rax, 0, Reg::Rcx);
                    asm.mov_imm(Reg::Rcx, bytes.len() as i64);
                    asm.mov_store_base_disp(Reg::Rax, 8, Reg::Rcx);
                    for (i, &b) in bytes.iter().enumerate() {
                        asm.mov_imm(Reg::Rcx, i64::from(b));
                        let off = i32::try_from((i + 2).saturating_mul(8)).unwrap_or(16);
                        asm.mov_store_base_disp(Reg::Rax, off, Reg::Rcx);
                    }
                    self.store_result(asm, node_idx, Reg::Rax);
                } else {
                    let val = if node.b == 0 {
                        i64::from(node.a)
                    } else {
                        ((u64::from(node.b) << 32) | u64::from(node.a)) as i64
                    };
                    asm.mov_imm(Reg::Rax, val);
                    self.store_result(asm, node_idx, Reg::Rax);
                }
            }

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = *self
                    .block_labels
                    .get(target_idx)
                    .ok_or_else(|| format!("Jump target block {target_idx} out of bounds"))?;
                self.emit_phi_copies(asm, cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    asm.jmp(target_lbl);
                }
            }

            OpCode::Branch => {
                let (then_idx, else_idx) = (node.b as usize, node.c as usize);
                let then_lbl = *self
                    .block_labels
                    .get(then_idx)
                    .ok_or_else(|| format!("Branch then-block {then_idx} out of bounds"))?;
                let else_lbl = *self
                    .block_labels
                    .get(else_idx)
                    .ok_or_else(|| format!("Branch else-block {else_idx} out of bounds"))?;

                let true_cc = if let Some(icmp_idx) = self
                    .storage
                    .analysis
                    .fused_branch_icmp
                    .get(node_idx)
                    .copied()
                    .flatten()
                {
                    let icmp = self.arena.nodes[icmp_idx];
                    let pred = CmpPred::from_u32(icmp.c).ok_or_else(|| {
                        format!("invalid ICmp predicate {} at node {icmp_idx}", icmp.c)
                    })?;
                    self.emit_cmp(asm, icmp.a, icmp.b, pred)?
                } else {
                    let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rax)?;
                    asm.test_rr(cond_reg, cond_reg);
                    Cc::Ne
                };
                let false_cc = true_cc.invert();

                if !self.block_has_phi(then_idx) && !self.block_has_phi(else_idx) {
                    if fallthrough_block == Some(else_idx) {
                        asm.jcc(true_cc, then_lbl);
                    } else if fallthrough_block == Some(then_idx) {
                        asm.jcc(false_cc, else_lbl);
                    } else {
                        asm.jcc(true_cc, then_lbl);
                        asm.jmp(else_lbl);
                    }
                } else if fallthrough_block == Some(else_idx) {
                    let else_edge = asm.new_label();
                    asm.jcc(false_cc, else_edge);
                    self.emit_phi_copies(asm, cur_block, then_idx)?;
                    asm.jmp(then_lbl);
                    asm.bind_label(else_edge);
                    self.emit_phi_copies(asm, cur_block, else_idx)?;
                } else {
                    let then_edge = asm.new_label();
                    asm.jcc(true_cc, then_edge);
                    self.emit_phi_copies(asm, cur_block, else_idx)?;
                    asm.jmp(else_lbl);
                    asm.bind_label(then_edge);
                    self.emit_phi_copies(asm, cur_block, then_idx)?;
                    if fallthrough_block != Some(then_idx) {
                        asm.jmp(then_lbl);
                    }
                }
            }

            OpCode::Call | OpCode::TailCall => {
                self.lower_call(asm, node_idx, op == OpCode::TailCall)?
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    asm.xor_r32(Reg::Rax, Reg::Rax);
                } else if !self.storage.analysis.is_direct_to_rax(node.a as usize) {
                    self.load_operand(asm, node.a, Reg::Rax)?;
                }
                self.storage.emit_epilogue(asm, true);
            }

            OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => asm.ud2(),

            OpCode::Assert => {
                let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rax)?;
                asm.test_rr(cond_reg, cond_reg);
                asm.jcc(Cc::E, self.trap_label);
            }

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
                return Err(format!(
                    "unsupported UPQ opcode {} ({:#04x}) in x86-64 lowering at node {node_idx}",
                    op.name(),
                    op.as_u8()
                ));
            }
        }
        Ok(())
    }

    fn lower_call(&self, asm: &mut X86Asm, node_idx: usize, is_tail: bool) -> Result<(), String> {
        let node = self.arena.nodes[node_idx];
        let callee_id = u64::from(node.a);

        let target_label = if let Some(&lbl) = self.fn_labels.get(&callee_id) {
            lbl
        } else if let Some(sig) = self.module.find_sig_by_id(callee_id) {
            match BuiltinIntrinsic::from_name(&sig.name) {
                Some(BuiltinIntrinsic::PrintI64) => self.print_i64_label,
                Some(BuiltinIntrinsic::Trap) => self.trap_label,
                _ => {
                    return Err(format!(
                        "unresolved external callee `{}` (fn_def_id={callee_id})",
                        sig.name
                    ));
                }
            }
        } else {
            return Err(format!(
                "unresolved callee fn_def_id={callee_id} at node {node_idx}"
            ));
        };

        let args_list = call_operands(self.module, self.arena, node).ok_or_else(|| {
            format!(
                "Call ext_operands slice ({}, {}) out of bounds",
                node.b, node.c
            )
        })?;
        let args = args_list.as_slice();
        let arg_regs = self.abi.arg_regs();

        // Tail-Call Elimination (TCE) when all arguments fit in ABI registers:
        // self-recursive tail calls move args and `jmp` back to `body_label` (O(1) stack);
        // sibling tail calls move args, tear down the frame, and `jmp target_label`.
        if is_tail && args.len() <= arg_regs.len() {
            for (i, &arg_id) in args.iter().enumerate() {
                self.load_operand(asm, arg_id, arg_regs[i])?;
            }
            if callee_id == self.arena.fn_def_id {
                asm.jmp(self.body_label);
            } else {
                self.storage.emit_epilogue(asm, false);
                asm.jmp(target_label);
            }
            return Ok(());
        }

        let shadow = self.abi.shadow_space_bytes() as i32;
        for (i, &arg_id) in args.iter().enumerate().skip(arg_regs.len()) {
            self.load_operand(asm, arg_id, Reg::Rax)?;
            asm.mov_store_rsp(shadow + ((i - arg_regs.len()) as i32) * 8, Reg::Rax);
        }
        for (i, &arg_id) in args.iter().enumerate().take(arg_regs.len()) {
            self.load_operand(asm, arg_id, arg_regs[i])?;
        }

        asm.call(target_label);
        self.store_result(asm, node_idx, Reg::Rax);
        if is_tail {
            self.storage.emit_epilogue(asm, true);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "x86_64_p1_tests.rs"]
mod p1_tests;
#[cfg(test)]
#[path = "x86_64_p2_tests.rs"]
mod p2_tests;
#[cfg(test)]
#[path = "x86_64_p3_tests.rs"]
mod p3_tests;
#[cfg(test)]
#[path = "x86_64_p4_tests.rs"]
mod p4_tests;
