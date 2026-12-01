//! Real 0-`rustc` x86-64 machine-code assembler and `UpqModule` lowering engine.
//!
//! Emits native x86-64 machine code for both System V AMD64 (`SysV`) and
//! Windows x64 (`Win64`) ABIs, including `_start`, `__gift_print_i64`, and
//! full GPQ-SSA function lowering from [`gift_ir::module::UpqModule`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use std::collections::BTreeMap;

use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::sea_of_nodes_gcm::{run_gcm, verify_gcm_dominance_soundness};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena};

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
    Rax = 0, Rcx = 1, Rdx = 2, Rbx = 3, Rsp = 4, Rbp = 5, Rsi = 6, Rdi = 7,
    R8 = 8, R9 = 9, R10 = 10, R11 = 11, R12 = 12, R13 = 13, R14 = 14, R15 = 15,
}

impl Reg {
    /// Returns the 4-bit hardware register encoding (`0..=15`).
    #[must_use]
    pub const fn enc(self) -> u8 { self as u8 }
    /// Returns the low 3 bits of the hardware encoding (`0..=7`).
    #[must_use]
    pub const fn low3(self) -> u8 { (self as u8) & 0x07 }
    /// Returns `true` if this register requires a REX extension bit (`R8..=R15`).
    #[must_use]
    pub const fn is_ext(self) -> bool { (self as u8) >= 8 }
}

/// x86-64 condition code encodings for `SETcc` (`0F 90+cc`) and `Jcc` (`0F 80+cc`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Cc {
    B = 0x2, Ae = 0x3, E = 0x4, Ne = 0x5, Be = 0x6, A = 0x7,
    L = 0xC, Ge = 0xD, Le = 0xE, G = 0xF,
}

impl Cc {
    /// Converts a GPQ-SSA [`CmpPred`] to its corresponding x86-64 [`Cc`].
    #[must_use]
    pub const fn from_cmp_pred(pred: CmpPred) -> Self {
        match pred {
            CmpPred::Eq => Self::E,   CmpPred::Ne => Self::Ne,
            CmpPred::LtS => Self::L,  CmpPred::LeS => Self::Le,
            CmpPred::GtS => Self::G,  CmpPred::GeS => Self::Ge,
            CmpPred::LtU => Self::B,  CmpPred::LeU => Self::Be,
            CmpPred::GtU => Self::A,  CmpPred::GeU => Self::Ae,
        }
    }

    /// Returns the logical inverse condition code (e.g., `Le` <-> `G`, `E` <-> `Ne`).
    #[must_use]
    pub const fn invert(self) -> Self {
        match self {
            Self::B => Self::Ae,  Self::Ae => Self::B,
            Self::E => Self::Ne,  Self::Ne => Self::E,
            Self::Be => Self::A,  Self::A => Self::Be,
            Self::L => Self::Ge,  Self::Ge => Self::L,
            Self::Le => Self::G,  Self::G => Self::Le,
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
    /// Integer parameter registers in ABI order.
    #[must_use]
    pub const fn arg_regs(self) -> &'static [Reg] {
        match self {
            Self::SysV => &[Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9],
            Self::Win64 => &[Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9],
        }
    }

    /// Required outgoing shadow space bytes before `call` (`0` on SysV, `32` on Win64).
    #[must_use]
    pub const fn shadow_space_bytes(self) -> usize {
        match self { Self::SysV => 0, Self::Win64 => 32 }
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
    (fixed: $($name:ident => $bytes:expr;)*) => {
        $(pub fn $name(&mut self) { self.code.extend_from_slice(&$bytes); })*
    };
    (op_r: $($name:ident => $base:expr;)*) => {
        $(pub fn $name(&mut self, r: Reg) { self.emit_op_r($base, r); })*
    };
    (rr: $($name:ident => $op:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, src: Reg) { self.emit_rr($op, dst, src); })*
    };
    (op0f_rr: $($name:ident => $op2:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, src: Reg) { self.emit_0f_rr($op2, dst, src); })*
    };
    (ext_r: $($name:ident => ($op:expr, $ext:expr);)*) => {
        $(pub fn $name(&mut self, r: Reg) { self.emit_ext_r($op, $ext, r); })*
    };
    (ri8: $($name:ident => $ext:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, imm: i8) { self.emit_ri8($ext, dst, imm); })*
    };
    (ri32: $($name:ident => $ext:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, imm: i32) { self.emit_ri32($ext, dst, imm); })*
    };
    (ri_smart: $($name:ident => $ext:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, imm: i32) { self.emit_ri($ext, dst, imm); })*
    };
    (disp_load: $($name:ident => ($op:expr, $base:expr);)*) => {
        $(pub fn $name(&mut self, dst: Reg, disp32: i32) {
            self.emit_base_disp32($op, dst, $base, disp32);
        })*
    };
    (disp_store: $($name:ident => ($op:expr, $base:expr);)*) => {
        $(pub fn $name(&mut self, disp32: i32, src: Reg) {
            self.emit_base_disp32($op, src, $base, disp32);
        })*
    };
    (rel32: $($name:ident => $op:expr;)*) => {
        $(pub fn $name(&mut self, label: LabelId) { self.emit_rel32(&[$op], label); })*
    };
}

impl X86Asm {
    /// Creates an empty [`X86Asm`] buffer.
    #[must_use]
    pub fn new() -> Self { Self::default() }

    /// Returns the current byte length (write cursor) of the emitted code buffer.
    #[must_use]
    pub fn offset(&self) -> usize { self.code.len() }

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
            Self::rex_w(src, dst), op, Self::modrm(3, src.low3(), dst.low3()),
        ]);
    }

    #[inline]
    fn emit_0f_rr(&mut self, op2: u8, dst: Reg, src: Reg) {
        self.code.extend_from_slice(&[
            Self::rex_w(dst, src), 0x0F, op2, Self::modrm(3, dst.low3(), src.low3()),
        ]);
    }

    #[inline]
    fn emit_ext_r(&mut self, op: u8, ext: u8, r: Reg) {
        self.code.extend_from_slice(&[
            Self::rex(true, false, false, r.is_ext()), op, Self::modrm(3, ext, r.low3()),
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
    fn emit_base_disp32(&mut self, op: u8, reg: Reg, base: Reg, disp32: i32) {
        self.code.extend_from_slice(&[
            Self::rex(true, reg.is_ext(), false, base.is_ext()),
            op,
            Self::modrm(2, reg.low3(), base.low3()),
        ]);
        if base.low3() == 4 {
            self.code.push(0x24); // SIB: base=RSP/R12, no index
        }
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    #[inline]
    fn emit_rel32(&mut self, opcode: &[u8], target: LabelId) {
        self.code.extend_from_slice(opcode);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.fixups.push(Rel32Fixup { patch_offset, target });
    }

    def_x86_ops!(fixed:
        endbr64 => [0xF3, 0x0F, 0x1E, 0xFA];
        cqo => [0x48, 0x99];
        movzx_rax_al => [0x48, 0x0F, 0xB6, 0xC0];
        syscall => [0x0F, 0x05];
        ud2 => [0x0F, 0x0B];
        ret => [0xC3];
    );

    def_x86_ops!(op_r:
        push => 0x50;
        pop => 0x58;
    );

    def_x86_ops!(rr:
        add_rr => 0x01;
        sub_rr => 0x29;
        and_rr => 0x21;
        or_rr => 0x09;
        xor_rr => 0x31;
        cmp_rr => 0x39;
        test_rr => 0x85;
    );

    def_x86_ops!(op0f_rr:
        imul_rr => 0xAF;
        cmovne_rr => 0x45;
    );

    def_x86_ops!(ext_r:
        idiv_r => (0xF7, 7);
        div_r => (0xF7, 6);
        neg_r => (0xF7, 3);
        not_r => (0xF7, 2);
        shl_cl => (0xD3, 4);
        shr_cl => (0xD3, 5);
        sar_cl => (0xD3, 7);
    );

    def_x86_ops!(ri8:
        add_ri8 => 0;
        or_ri8 => 1;
        and_ri8 => 4;
        sub_ri8 => 5;
        xor_ri8 => 6;
        cmp_ri8 => 7;
    );

    def_x86_ops!(ri32:
        add_ri32 => 0;
        sub_ri32 => 5;
        cmp_ri32 => 7;
    );

    def_x86_ops!(ri_smart:
        add_ri => 0;
        or_ri => 1;
        and_ri => 4;
        sub_ri => 5;
        xor_ri => 6;
        cmp_ri => 7;
    );

    def_x86_ops!(disp_load:
        mov_load_rbp => (0x8B, Reg::Rbp);
        mov_load_rsp => (0x8B, Reg::Rsp);
        lea_rsp => (0x8D, Reg::Rsp);
    );

    def_x86_ops!(disp_store:
        mov_store_rbp => (0x89, Reg::Rbp);
        mov_store_rsp => (0x89, Reg::Rsp);
    );

    def_x86_ops!(rel32:
        jmp => 0xE9;
        call => 0xE8;
    );

    /// `mov dst, src` with peephole elision for self-copies (`mov r, r`) and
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

    /// `xor dst32, src32` (2-3 bytes; zero-extends into 64-bit register when `dst == src`).
    pub fn xor_r32(&mut self, dst: Reg, src: Reg) {
        if dst.is_ext() || src.is_ext() {
            self.code.push(Self::rex(false, src.is_ext(), false, dst.is_ext()));
        }
        self.code.extend_from_slice(&[0x31, Self::modrm(3, src.low3(), dst.low3())]);
    }

    /// `mov dst, imm64` (10-byte 64-bit immediate load).
    pub fn mov_ri64(&mut self, dst: Reg, imm: i64) {
        self.code.extend_from_slice(&[
            Self::rex(true, false, false, dst.is_ext()), 0xB8 | dst.low3(),
        ]);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `mov dst32, imm32` (zero-extends 32-bit immediate into 64-bit register).
    pub fn mov_ri32_u(&mut self, dst: Reg, imm: u32) {
        self.emit_op_r(0xB8, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `mov dst64, sign_extend(imm32)` (`REX.W C7 /0 id`, 7 bytes).
    pub fn mov_ri32_sext(&mut self, dst: Reg, imm: i32) {
        self.emit_ext_r(0xC7, 0, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// Compact 64-bit immediate load: selects `xor r32, r32` (0), `mov r32, imm32`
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
            return;
        }
        if let Ok(disp8) = i8::try_from(disp) {
            self.code.extend_from_slice(&[
                Self::rex(true, dst.is_ext(), false, base.is_ext()),
                0x8D,
                Self::modrm(1, dst.low3(), base.low3()),
            ]);
            if base.low3() == 4 {
                self.code.push(0x24); // SIB: base=RSP/R12, no index
            }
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
        assert!(index != Reg::Rsp, "X86Asm::lea_base_index: RSP cannot be index register");
        self.code.push(Self::rex(true, dst.is_ext(), index.is_ext(), base.is_ext()));
        self.code.push(0x8D);
        if base.low3() == 5 {
            self.code.extend_from_slice(&[
                Self::modrm(1, dst.low3(), 4),
                Self::modrm(0, index.low3(), base.low3()),
                0x00,
            ]);
        } else {
            self.code.extend_from_slice(&[
                Self::modrm(0, dst.low3(), 4),
                Self::modrm(0, index.low3(), base.low3()),
            ]);
        }
    }

    /// `mov byte ptr [addr], src_low8`.
    pub fn mov_store_u8_ind(&mut self, addr: Reg, src: Reg) {
        if src.enc() >= 4 || addr.is_ext() {
            self.code.push(Self::rex(false, src.is_ext(), false, addr.is_ext()));
        }
        self.code.push(0x88);
        match addr.low3() {
            4 => self.code.extend_from_slice(&[Self::modrm(0, src.low3(), 4), 0x24]),
            5 => self.code.extend_from_slice(&[Self::modrm(1, src.low3(), 5), 0x00]),
            rm => self.code.push(Self::modrm(0, src.low3(), rm)),
        }
    }

    /// `setcc al` (`0F (90|cc) C0`).
    pub fn setcc_al(&mut self, cc: Cc) {
        self.code.extend_from_slice(&[0x0F, 0x90 | (cc as u8), 0xC0]);
    }

    /// `jcc rel32` to `label`.
    pub fn jcc(&mut self, cc: Cc, label: LabelId) {
        self.emit_rel32(&[0x0F, 0x80 | (cc as u8)], label);
    }

    /// `call qword ptr [rip + disp32]` (`FF 15 <disp32>`) recording a Win64 IAT fixup slot.
    pub fn call_rip_rel32(&mut self, fixup_slot: u8) {
        self.code.extend_from_slice(&[0xFF, 0x15]);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.iat_fixups.push((patch_offset, fixup_slot));
    }

    /// `lea dst, [rip + disp32]` recording a static BSS aggregate-arena fixup.
    pub fn lea_rip_rel32_bss(&mut self, dst: Reg) {
        self.code.extend_from_slice(&[
            Self::rex(true, dst.is_ext(), false, false),
            0x8D,
            Self::modrm(0, dst.low3(), 5),
        ]);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.bss_fixups.push(patch_offset);
    }

    /// `mov dst, qword ptr [base + disp32]`.
    pub fn mov_load_base_disp(&mut self, dst: Reg, base: Reg, disp32: i32) {
        self.emit_base_disp32(0x8B, dst, base, disp32);
    }

    /// `mov qword ptr [base + disp32], src`.
    pub fn mov_store_base_disp(&mut self, base: Reg, disp32: i32, src: Reg) {
        self.emit_base_disp32(0x89, src, base, disp32);
    }

    /// Resolves all internal `rel32` fixups and returns a finalized [`CompiledX86Image`].
    pub fn finish(mut self, entry_offset: usize) -> Result<CompiledX86Image, String> {
        for fixup in &self.fixups {
            let target_off = self.labels
                .get(fixup.target.0 as usize)
                .and_then(|opt| *opt)
                .ok_or_else(|| format!("unbound x86-64 label {}", fixup.target.0))?;
            let next_rip = fixup.patch_offset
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
pub fn compile_upq_module_x86_64(
    module: &UpqModule,
    abi: X86Abi,
) -> Result<CompiledX86Image, String> {
    let entry_fn_id = resolve_entry_fn_id(module)?;
    let mut asm = X86Asm::new();
    let (trap_label, print_i64_label) = (asm.new_label(), asm.new_label());

    let fn_labels: BTreeMap<u64, LabelId> = module
        .functions
        .iter()
        .map(|arena| (arena.fn_def_id, asm.new_label()))
        .collect();
    let main_label = *fn_labels
        .get(&entry_fn_id)
        .ok_or_else(|| format!("entry function fn_def_id={entry_fn_id} not found in module"))?;

    // 1. `_start` at byte offset 0.
    let entry_offset = asm.offset();
    emit_start_stub(&mut asm, abi, main_label);

    // 2. `__gift_trap` deterministic hardware trap.
    asm.bind_label(trap_label);
    asm.endbr64();
    asm.ud2();

    // 3. `__gift_print_i64` runtime helper.
    emit_print_i64(&mut asm, abi, print_i64_label);

    // 4. Lower every function arena in `module.functions`.
    for arena in &module.functions {
        lower_function(
            &mut asm, module, arena, abi, fn_labels[&arena.fn_def_id],
            &fn_labels, print_i64_label, trap_label,
        )?;
    }

    asm.finish(entry_offset)
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, String> {
    module
        .entry_fn_id
        .or_else(|| module.find_sig_by_name("main").map(|s| s.fn_def_id))
        .or_else(|| (module.functions.len() == 1).then(|| module.functions[0].fn_def_id))
        .ok_or_else(|| String::from("UpqModule has no entry_fn_id and no `main` function"))
}

fn emit_start_stub(asm: &mut X86Asm, abi: X86Abi, main_label: LabelId) {
    asm.endbr64();
    match abi {
        X86Abi::SysV => {
            asm.call(main_label);
            asm.mov_rr(Reg::Rdi, Reg::Rax);
            asm.mov_ri32_u(Reg::Rax, 60); // SYS_exit
            asm.syscall();
            asm.ud2();
        }
        X86Abi::Win64 => {
            // 32B shadow space + 8B alignment to keep RSP 16-byte aligned.
            asm.sub_ri(Reg::Rsp, 40);
            asm.call(main_label);
            asm.mov_rr(Reg::Rcx, Reg::Rax);
            asm.call_rip_rel32(IAT_SLOT_EXIT_PROCESS);
            asm.ud2();
        }
    }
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
    asm.mov_rr(Reg::Rax, match abi { X86Abi::SysV => Reg::Rdi, X86Abi::Win64 => Reg::Rcx });

    // Trailing '\n' at [rsp + 79]; R8 is backward write cursor.
    asm.lea_base_disp(Reg::R8, Reg::Rsp, 79);
    asm.mov_ri32_u(Reg::R9, u32::from(b'\n'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);

    // Track sign in R11; negate if < 0 (negating i64::MIN yields 2^63 for unsigned div).
    let non_neg = asm.new_label();
    asm.xor_r32(Reg::R11, Reg::R11);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ge, non_neg);
    asm.mov_ri32_u(Reg::R11, 1);
    asm.neg_r(Reg::Rax);
    asm.bind_label(non_neg);

    let digit_loop = asm.new_label();
    asm.mov_ri32_u(Reg::R10, 10);
    asm.bind_label(digit_loop);
    asm.xor_r32(Reg::Rdx, Reg::Rdx);
    asm.div_r(Reg::R10);
    asm.add_ri(Reg::Rdx, i32::from(b'0'));
    asm.sub_ri(Reg::R8, 1);
    asm.mov_store_u8_ind(Reg::R8, Reg::Rdx);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ne, digit_loop);

    let sign_done = asm.new_label();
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
    None, None, None, Some(Reg::Rbx), None, None, None, None,
    Some(Reg::R8), Some(Reg::R9), Some(Reg::R10), Some(Reg::R11),
    Some(Reg::R12), Some(Reg::R13), Some(Reg::R14), Some(Reg::R15),
];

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
const fn align_up_16(n: usize) -> usize { (n + 15) & !15 }

#[inline]
const fn reg_from_enc(enc: u8) -> Option<Reg> {
    if (enc as usize) < ALLOC_REG_TABLE.len() { ALLOC_REG_TABLE[enc as usize] } else { None }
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
            OpCode::Nop | OpCode::Phi | OpCode::Assume | OpCode::ProofWitness
            | OpCode::GhostEval | OpCode::CostTick | OpCode::PotentialShift
            | OpCode::EndLoan | OpCode::Drop | OpCode::Fence
        )
    )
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
        let mut elided_const = vec![None; n];
        let mut deferred_lea = vec![None; n];
        let mut fused_branch_icmp = vec![None; n];
        let mut skip_emit = vec![false; n];
        let mut direct_to_rax = vec![false; n];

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
                    let end = (start + s.node_len as usize).min(n);
                    (start, end)
                })
                .collect()
        };

        for (start, end) in ranges {
            if start >= end {
                continue;
            }

            // 2a. Compare-Branch Fusion: Branch(cond, then, else) consuming same-block ICmp.
            let last_idx = end - 1;
            let last_node = arena.nodes[last_idx];
            if last_node.opcode() == Some(OpCode::Branch) {
                let cond_idx = last_node.a as usize;
                if cond_idx >= start
                    && cond_idx < last_idx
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
                let candidate = match node.opcode() {
                    Some(OpCode::IAdd) => {
                        let a_idx = node.a as usize;
                        let b_idx = node.b as usize;
                        if let Some(imm) = elided_const
                            .get(b_idx)
                            .copied()
                            .flatten()
                            .and_then(|v| i32::try_from(v).ok())
                            && a_idx < n
                            && !skip_emit[a_idx]
                        {
                            Some((node.a, imm))
                        } else if let Some(imm) = elided_const
                            .get(a_idx)
                            .copied()
                            .flatten()
                            .and_then(|v| i32::try_from(v).ok())
                            && b_idx < n
                            && !skip_emit[b_idx]
                        {
                            Some((node.b, imm))
                        } else {
                            None
                        }
                    }
                    Some(OpCode::ISub) => {
                        let a_idx = node.a as usize;
                        let b_idx = node.b as usize;
                        if let Some(disp) = elided_const
                            .get(b_idx)
                            .copied()
                            .flatten()
                            .and_then(|v| i32::try_from(v).ok())
                            .and_then(i32::checked_neg)
                            && a_idx < n
                            && !skip_emit[a_idx]
                        {
                            Some((node.a, disp))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };

                let Some((base, disp)) = candidate else { continue; };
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
                        call_uses_arg(module, arena, next_node, idx_raw)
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
                if val_idx >= start
                    && val_idx < last_idx
                    && !skip_emit[val_idx]
                    && use_count[val_idx] == 1
                    && ((val_idx + 1)..last_idx)
                        .all(|k| skip_emit[k] || is_noop_opcode(arena.nodes[k].opcode()))
                    && matches!(
                        arena.nodes[val_idx].opcode(),
                        Some(
                            OpCode::IAdd | OpCode::ISub | OpCode::IMul
                            | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor
                            | OpCode::INeg | OpCode::BitNot
                            | OpCode::Shl | OpCode::ShrU | OpCode::ShrS
                            | OpCode::IDivS | OpCode::IDivU | OpCode::IRemS | OpCode::IRemU
                            | OpCode::ICmp | OpCode::Select | OpCode::CtSelect
                        )
                    )
                {
                    direct_to_rax[val_idx] = true;
                }
            }
        }

        Self { elided_const, deferred_lea, fused_branch_icmp, skip_emit, direct_to_rax }
    }

    #[inline]
    fn needs_storage(&self, node_idx: usize) -> bool {
        !self.skip_emit.get(node_idx).copied().unwrap_or(false)
            && !self.direct_to_rax.get(node_idx).copied().unwrap_or(false)
    }
}

fn call_uses_arg(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    node: gift_ir::upq::UpqNode,
    arg_raw: u32,
) -> bool {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena
            .ext_slice(node.b, node.c)
            .is_some_and(|args| args.contains(&arg_raw)),
        _ => {
            let expected = module
                .find_sig_by_id(u64::from(node.a))
                .map_or(0, |s| s.param_count as usize);
            (expected >= 1 && node.b == arg_raw) || (expected >= 2 && node.c == arg_raw)
        }
    }
}

fn count_node_uses(module: &UpqModule, arena: &UpqFunctionArena) -> Vec<u32> {
    let n = arena.nodes.len();
    let mut uses = vec![0u32; n];
    let bump = |uses: &mut [u32], raw: u32| {
        if let Some(slot) = uses.get_mut(raw as usize) {
            *slot = slot.saturating_add(1);
        }
    };

    for node in &arena.nodes {
        let Some(op) = node.opcode() else { continue; };
        match op {
            OpCode::Phi => {
                if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                    && let Some(pairs) = arena.ext_slice(node.a, node.b)
                {
                    for chunk in pairs.as_chunks::<2>().0 {
                        bump(&mut uses, chunk[1]);
                    }
                }
            }
            OpCode::IAdd | OpCode::ISub | OpCode::IMul
            | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor
            | OpCode::IDivS | OpCode::IRemS | OpCode::IDivU | OpCode::IRemU
            | OpCode::Shl | OpCode::ShrU | OpCode::ShrS
            | OpCode::ICmp | OpCode::Store => {
                bump(&mut uses, node.a);
                bump(&mut uses, node.b);
            }
            OpCode::INeg | OpCode::BitNot
            | OpCode::Load | OpCode::SExt | OpCode::ZExt
            | OpCode::Trunc | OpCode::BitCast | OpCode::Dup
            | OpCode::StructProj | OpCode::TupleProj
            | OpCode::Branch | OpCode::Assert => {
                bump(&mut uses, node.a);
            }
            OpCode::StructNew | OpCode::TupleNew => {
                if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
                    if let Some(fields) = arena.ext_slice(node.a, node.b) {
                        for &f in fields {
                            bump(&mut uses, f);
                        }
                    }
                } else if node.b != 0 || node.c != 0 {
                    if node.b != NodeId::NONE.raw() {
                        bump(&mut uses, node.b);
                    }
                    if node.c != 0 && node.c != NodeId::NONE.raw() {
                        bump(&mut uses, node.c);
                    }
                }
            }
            OpCode::Select | OpCode::CtSelect => {
                bump(&mut uses, node.a);
                bump(&mut uses, node.b);
                bump(&mut uses, node.c);
            }
            OpCode::Return => {
                if node.a != NodeId::NONE.raw() {
                    bump(&mut uses, node.a);
                }
            }
            OpCode::Call | OpCode::TailCall => {
                match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => {
                        if let Some(args) = arena.ext_slice(node.b, node.c) {
                            for &arg in args {
                                bump(&mut uses, arg);
                            }
                        }
                    }
                    _ => {
                        let expected = module
                            .find_sig_by_id(u64::from(node.a))
                            .map_or(0, |s| s.param_count as usize);
                        if expected >= 1 && node.b != NodeId::NONE.raw() {
                            bump(&mut uses, node.b);
                        }
                        if expected >= 2 && node.c != NodeId::NONE.raw() {
                            bump(&mut uses, node.c);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    uses
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum StorageLoc { Reg(Reg), Stack(i32), None }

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
            matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall | OpCode::CallIndirect))
        });
        let irc_k = if is_leaf { ALLOCATABLE_REGS.len() } else { CALLEE_SAVED_REGS.len() };
        let irc_plan = allocate_registers_irc(arena, irc_k);
        let linear_plan = allocate_registers(arena);

        let use_irc = !is_leaf || irc_plan.register_assigned >= linear_plan.register_assigned;
        let (plan_locations, plan_callee_saved): (&[Option<Location>], &[u8]) = if use_irc {
            (&irc_plan.locations, &irc_plan.used_callee_saved)
        } else {
            (&linear_plan.locations, &linear_plan.used_callee_saved)
        };

        let arg_regs = abi.arg_regs();
        let has_stack_params = arena.nodes.iter().any(|n| {
            n.opcode() == Some(OpCode::Param) && (n.a as usize) >= arg_regs.len()
        });
        let has_r8_r9_param = is_leaf
            && arena.nodes.iter().any(|n| {
                n.opcode() == Some(OpCode::Param)
                    && arg_regs.get(n.a as usize).is_some_and(|&r| matches!(r, Reg::R8 | Reg::R9))
            });

        let reg_allowed = |reg: Reg| {
            if is_leaf { !(has_r8_r9_param && matches!(reg, Reg::R8 | Reg::R9)) }
            else { is_callee_saved_reg(reg) }
        };

        // Determine which physical registers are actually used after eliding
        // immediate-only constants, fused ICmps, deferred LEAs, and direct-to-rax returns.
        let mut used_reg_mask = 0u16;
        for idx in 0..node_count {
            if !analysis.needs_storage(idx) {
                continue;
            }
            if let Some(Location::Reg(enc)) = plan_locations.get(idx).copied().flatten()
                && let Some(reg) = reg_from_enc(enc)
                && reg_allowed(reg)
            {
                used_reg_mask |= 1u16 << reg.enc();
            }
        }

        let saved_regs: Vec<Reg> = plan_callee_saved
            .iter()
            .filter_map(|&enc| reg_from_enc(enc))
            .filter(|&reg| (used_reg_mask & (1u16 << reg.enc())) != 0)
            .filter(|&reg| is_leaf || is_callee_saved_reg(reg))
            .collect();
        let saved_bytes = saved_regs.len() * 8;

        let mut locs = Vec::with_capacity(node_count);
        let mut spill_count = 0usize;
        for idx in 0..node_count {
            if !analysis.needs_storage(idx) {
                locs.push(StorageLoc::None);
                continue;
            }
            let Some(entry) = plan_locations.get(idx).copied().flatten() else {
                locs.push(StorageLoc::None);
                continue;
            };
            let loc = if let Location::Reg(enc) = entry
                && let Some(reg) = reg_from_enc(enc)
                && reg_allowed(reg)
            {
                StorageLoc::Reg(reg)
            } else {
                let disp = spill_slot_disp(saved_bytes, spill_count)?;
                spill_count += 1;
                StorageLoc::Stack(disp)
            };
            locs.push(loc);
        }

        let call_area = if is_leaf { 0 } else {
            let max_stack = compute_max_stack_call_args(module, arena, abi);
            align_up_16(abi.shadow_space_bytes() + max_stack * 8)
        };
        let omit_fp = is_leaf && spill_count == 0 && !has_stack_params;
        let sub_rsp = if omit_fp {
            0
        } else {
            let total_below_rbp = align_up_16(saved_bytes + spill_count * 8 + call_area);
            total_below_rbp.saturating_sub(saved_bytes)
        };
        let sub_rsp_i32 =
            i32::try_from(sub_rsp).map_err(|_| String::from("function stack frame too large"))?;

        Ok(Self { locs, saved_regs, sub_rsp_i32, omit_fp, analysis })
    }

    #[inline]
    fn loc(&self, node_idx: usize) -> StorageLoc {
        self.locs.get(node_idx).copied().unwrap_or(StorageLoc::None)
    }

    #[inline]
    fn reg_of(&self, node_idx: usize) -> Option<Reg> {
        match self.loc(node_idx) { StorageLoc::Reg(r) => Some(r), _ => None }
    }
}

fn emit_epilogue_no_ret(asm: &mut X86Asm, saved_regs: &[Reg], sub_rsp_i32: i32, omit_fp: bool) {
    if saved_regs.is_empty() {
        if sub_rsp_i32 > 0 {
            if omit_fp {
                asm.add_ri(Reg::Rsp, sub_rsp_i32);
            } else {
                asm.mov_rr(Reg::Rsp, Reg::Rbp);
            }
        }
    } else {
        if sub_rsp_i32 > 0 {
            asm.add_ri(Reg::Rsp, sub_rsp_i32);
        }
        for &reg in saved_regs.iter().rev() {
            asm.pop(reg);
        }
    }
    if !omit_fp {
        asm.pop(Reg::Rbp);
    }
}

fn emit_epilogue(asm: &mut X86Asm, saved_regs: &[Reg], sub_rsp_i32: i32, omit_fp: bool) {
    emit_epilogue_no_ret(asm, saved_regs, sub_rsp_i32, omit_fp);
    asm.ret();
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
        return Err(format!("UpqFunctionArena fn_def_id={} failed structural validation", arena.fn_def_id));
    }
    let gcm_plan = run_gcm(arena);
    if !verify_gcm_dominance_soundness(arena, &gcm_plan) {
        return Err(format!("UpqFunctionArena fn_def_id={} failed GCM dominance soundness check", arena.fn_def_id));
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
        module, arena, abi, storage: &storage, body_label, block_labels: &block_labels,
        fn_labels, print_i64_label, trap_label,
    };

    let ends_with_terminator = if block_count == 0 {
        for node_idx in 0..arena.nodes.len() {
            ctx.lower_node(asm, node_idx, None, None)?;
        }
        arena
            .nodes
            .last()
            .and_then(|n| n.opcode())
            .is_some_and(OpCode::is_terminator)
    } else {
        let layout = plan_pettis_hansen_layout(arena);
        for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
            let block_idx = block_raw as usize;
            let span = arena.block_spans[block_idx];
            let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
            asm.bind_label(block_labels[block_idx]);
            let start = span.node_start as usize;
            let end = start + (span.node_len as usize);
            for node_idx in start..end {
                let fallthrough = (node_idx + 1 == end).then_some(next_block).flatten();
                ctx.lower_node(asm, node_idx, Some(block_raw), fallthrough)?;
            }
        }
        layout
            .ordered_blocks
            .last()
            .and_then(|&b| arena.block_spans.get(b as usize))
            .filter(|span| span.node_len > 0)
            .and_then(|span| arena.nodes.get((span.node_start + span.node_len - 1) as usize))
            .and_then(|n| n.opcode())
            .is_some_and(OpCode::is_terminator)
    };

    if !ends_with_terminator {
        asm.xor_r32(Reg::Rax, Reg::Rax);
        emit_epilogue(asm, &storage.saved_regs, storage.sub_rsp_i32, storage.omit_fp);
    }
    Ok(())
}

fn compute_max_stack_call_args(module: &UpqModule, arena: &UpqFunctionArena, abi: X86Abi) -> usize {
    let reg_cap = abi.arg_regs().len();
    arena
        .nodes
        .iter()
        .filter(|n| matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall)))
        .map(|node| {
            let arg_count = match node.meta_decoded().operand_enc() {
                OperandEnc::ExtSlice => node.c as usize,
                _ => module.find_sig_by_id(u64::from(node.a)).map_or(2, |s| s.param_count as usize),
            };
            arg_count.saturating_sub(reg_cap)
        })
        .max()
        .unwrap_or(0)
}

impl LowerCtx<'_> {
    #[inline]
    fn elided_const(&self, operand: u32) -> Option<i64> {
        self.storage.analysis.elided_const.get(operand as usize).copied().flatten()
    }

    #[inline]
    fn elided_i32(&self, operand: u32) -> Option<i32> {
        self.elided_const(operand).and_then(|v| i32::try_from(v).ok())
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
            return Err(format!("operand NodeId({operand}) out of bounds (node_count={})", self.arena.nodes.len()));
        }
        match self.storage.loc(idx) {
            StorageLoc::None => Err(format!("operand NodeId({operand}) has no assigned storage")),
            loc => Ok(loc),
        }
    }

    fn load_operand(&self, asm: &mut X86Asm, operand: u32, reg: Reg) -> Result<(), String> {
        let idx = operand as usize;
        if let Some(val) = self.elided_const(operand) {
            asm.mov_imm(reg, val);
            return Ok(());
        }
        if let Some((base, disp)) = self.storage.analysis.deferred_lea.get(idx).copied().flatten() {
            return self.emit_add_sub_imm(asm, reg, base, disp, true);
        }
        match self.resolve_operand(operand)? {
            StorageLoc::Reg(src) if src != reg => asm.mov_rr(reg, src),
            StorageLoc::Stack(disp) => asm.mov_load_rbp(reg, disp),
            StorageLoc::Reg(_) | StorageLoc::None => {}
        }
        Ok(())
    }

    fn operand_reg_or_load(&self, asm: &mut X86Asm, operand: u32, scratch: Reg) -> Result<Reg, String> {
        let idx = operand as usize;
        if let Some(val) = self.elided_const(operand) {
            asm.mov_imm(scratch, val);
            return Ok(scratch);
        }
        if let Some((base, disp)) = self.storage.analysis.deferred_lea.get(idx).copied().flatten() {
            self.emit_add_sub_imm(asm, scratch, base, disp, true)?;
            return Ok(scratch);
        }
        match self.resolve_operand(operand)? {
            StorageLoc::Reg(src) => Ok(src),
            StorageLoc::Stack(disp) => { asm.mov_load_rbp(scratch, disp); Ok(scratch) }
            StorageLoc::None => unreachable!(),
        }
    }

    fn store_result(&self, asm: &mut X86Asm, node_idx: usize, src: Reg) {
        match self.storage.loc(node_idx) {
            StorageLoc::Reg(dst) if dst != src => asm.mov_rr(dst, src),
            StorageLoc::Stack(disp) => asm.mov_store_rbp(disp, src),
            StorageLoc::Reg(_) | StorageLoc::None => {}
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
        match self.resolve_operand(src)? {
            StorageLoc::Reg(src_reg) => {
                if dst == src_reg {
                    if imm != 0 {
                        if is_add { asm.add_ri(dst, imm); } else { asm.sub_ri(dst, imm); }
                    }
                } else {
                    let disp_opt = if is_add { Some(imm) } else { imm.checked_neg() };
                    if let Some(disp) = disp_opt {
                        asm.lea_base_disp(dst, src_reg, disp);
                    } else {
                        asm.mov_rr(dst, src_reg);
                        asm.sub_ri(dst, imm);
                    }
                }
            }
            StorageLoc::Stack(stack_disp) => {
                asm.mov_load_rbp(dst, stack_disp);
                if imm != 0 {
                    if is_add { asm.add_ri(dst, imm); } else { asm.sub_ri(dst, imm); }
                }
            }
            StorageLoc::None => unreachable!(),
        }
        Ok(())
    }

    /// Emits `cmp` for `lhs` vs `rhs` using immediate `cmp r64, imm8/32` whenever
    /// either operand is an elided `i32` constant, returning the effective [`Cc`].
    fn emit_cmp(
        &self,
        asm: &mut X86Asm,
        lhs: u32,
        rhs: u32,
        pred: CmpPred,
    ) -> Result<Cc, String> {
        if let Some(imm) = self.elided_i32(rhs) {
            let lhs_reg = self.operand_reg_or_load(asm, lhs, Reg::Rax)?;
            asm.cmp_ri(lhs_reg, imm);
            return Ok(Cc::from_cmp_pred(pred));
        }
        if let Some(imm) = self.elided_i32(lhs) {
            let rhs_reg = self.operand_reg_or_load(asm, rhs, Reg::Rax)?;
            asm.cmp_ri(rhs_reg, imm);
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
        else { return Ok(()); };
        let start = span.node_start as usize;
        let end = start + (span.node_len as usize);
        let mut copies: Vec<(usize, u32)> = Vec::new();
        for node_idx in start..end {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) { break; }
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
                    if let Some(src_reg) = self.storage.reg_of(src_raw as usize) {
                        asm.push(src_reg);
                    } else {
                        self.load_operand(asm, src_raw, Reg::Rax)?;
                        asm.push(Reg::Rax);
                    }
                }
                for &(dst_idx, _) in copies.iter().rev() {
                    if let Some(dst_reg) = self.storage.reg_of(dst_idx) {
                        asm.pop(dst_reg);
                    } else {
                        asm.pop(Reg::Rax);
                        self.store_result(asm, dst_idx, Reg::Rax);
                    }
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
        if self.storage.analysis.skip_emit.get(node_idx).copied().unwrap_or(false) {
            return Ok(());
        }

        let node = self.arena.nodes[node_idx];
        let op = node
            .opcode()
            .ok_or_else(|| format!("invalid UPQ opcode {:#04x} at node {node_idx}", node.op))?;

        match op {
            OpCode::Nop | OpCode::Phi | OpCode::Assume | OpCode::ProofWitness
            | OpCode::GhostEval | OpCode::CostTick | OpCode::PotentialShift
            | OpCode::EndLoan | OpCode::Drop | OpCode::Fence => {}

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                self.emit_into(asm, node_idx, |a, dst| a.xor_r32(dst, dst));
            }

            OpCode::Param => {
                let param_idx = node.a as usize;
                let arg_regs = self.abi.arg_regs();
                if let Some(&arg_reg) = arg_regs.get(param_idx) {
                    self.store_result(asm, node_idx, arg_reg);
                } else {
                    let stack_idx = param_idx - arg_regs.len();
                    let disp = 16 + (self.abi.shadow_space_bytes() as i32) + (stack_idx as i32) * 8;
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
                    if rhs == dst {
                        let lhs = self.operand_reg_or_load(a, node.a, Reg::Rcx)?;
                        a.add_rr(dst, lhs);
                    } else {
                        self.load_operand(a, node.a, dst)?;
                        a.add_rr(dst, rhs);
                    }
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
                self.emit_into_try(asm, node_idx, |a, dst| {
                    if !matches!(op, OpCode::IMul) {
                        let imm_pair = self
                            .elided_i32(node.b)
                            .map(|imm| (node.a, imm))
                            .or_else(|| self.elided_i32(node.a).map(|imm| (node.b, imm)));
                        if let Some((other, imm)) = imm_pair {
                            self.load_operand(a, other, dst)?;
                            match op {
                                OpCode::BitAnd => a.and_ri(dst, imm),
                                OpCode::BitOr => a.or_ri(dst, imm),
                                _ => a.xor_ri(dst, imm),
                            }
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
                    match op {
                        OpCode::IMul => a.imul_rr(dst, other),
                        OpCode::BitAnd => a.and_rr(dst, other),
                        OpCode::BitOr => a.or_rr(dst, other),
                        _ => a.xor_rr(dst, other),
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
                let res = if matches!(op, OpCode::IDivS | OpCode::IDivU) { Reg::Rax } else { Reg::Rdx };
                if self.storage.analysis.direct_to_rax.get(node_idx).copied().unwrap_or(false) {
                    if res != Reg::Rax {
                        asm.mov_rr(Reg::Rax, res);
                    }
                } else {
                    self.store_result(asm, node_idx, res);
                }
            }

            OpCode::INeg | OpCode::BitNot => {
                self.emit_into_try(asm, node_idx, |a, dst| {
                    self.load_operand(a, node.a, dst)?;
                    if op == OpCode::INeg { a.neg_r(dst); } else { a.not_r(dst); }
                    Ok(())
                })?;
            }

            OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
                self.load_operand(asm, node.a, Reg::Rax)?;
                self.load_operand(asm, node.b, Reg::Rcx)?;
                match op {
                    OpCode::Shl => asm.shl_cl(Reg::Rax),
                    OpCode::ShrU => asm.shr_cl(Reg::Rax),
                    _ => asm.sar_cl(Reg::Rax),
                }
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c)
                    .ok_or_else(|| format!("invalid ICmp predicate {} at node {node_idx}", node.c))?;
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

            OpCode::Load | OpCode::SExt | OpCode::ZExt
            | OpCode::Trunc | OpCode::BitCast | OpCode::Dup => {
                self.emit_into_try(asm, node_idx, |a, dst| self.load_operand(a, node.a, dst))?;
            }

            OpCode::Store => {
                let target_slot = node.a as usize;
                if target_slot >= self.arena.nodes.len() {
                    return Err(format!("Store target slot {target_slot} out of bounds"));
                }
                self.load_operand(asm, node.b, Reg::Rax)?;
                self.store_result(asm, target_slot, Reg::Rax);
            }

            OpCode::StructNew | OpCode::TupleNew => {
                let field_ids: Vec<u32> = match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => self
                        .arena
                        .ext_slice(node.a, node.b)
                        .ok_or_else(|| {
                            format!(
                                "aggregate ext_operands slice ({}, {}) out of bounds at node {node_idx}",
                                node.a, node.b
                            )
                        })?
                        .to_vec(),
                    _ => {
                        let mut inline = Vec::new();
                        if node.b != 0 || node.c != 0 {
                            if node.b != NodeId::NONE.raw() {
                                inline.push(node.b);
                            }
                            if node.c != 0 && node.c != NodeId::NONE.raw() {
                                inline.push(node.c);
                            }
                        }
                        inline
                    }
                };
                let alloc_bytes = i32::try_from(field_ids.len().max(1).saturating_mul(8))
                    .map_err(|_| format!("aggregate too large at node {node_idx}"))?;
                asm.lea_rip_rel32_bss(Reg::Rdx);
                asm.mov_load_base_disp(Reg::Rax, Reg::Rdx, 0);
                asm.lea_base_disp(Reg::Rcx, Reg::Rax, alloc_bytes);
                asm.mov_store_base_disp(Reg::Rdx, 0, Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rdx);
                asm.add_ri(Reg::Rax, 8);
                for (i, field_id) in field_ids.into_iter().enumerate() {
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

            OpCode::Jump => {
                let target_idx = node.a as usize;
                let target_lbl = *self.block_labels.get(target_idx)
                    .ok_or_else(|| format!("Jump target block {target_idx} out of bounds"))?;
                self.emit_phi_copies(asm, cur_block, target_idx)?;
                if fallthrough_block != Some(target_idx) {
                    asm.jmp(target_lbl);
                }
            }

            OpCode::Branch => {
                let (then_idx, else_idx) = (node.b as usize, node.c as usize);
                let then_lbl = *self.block_labels.get(then_idx)
                    .ok_or_else(|| format!("Branch then-block {then_idx} out of bounds"))?;
                let else_lbl = *self.block_labels.get(else_idx)
                    .ok_or_else(|| format!("Branch else-block {else_idx} out of bounds"))?;

                let true_cc = if let Some(icmp_idx) = self
                    .storage
                    .analysis
                    .fused_branch_icmp
                    .get(node_idx)
                    .copied()
                    .flatten()
                {
                    let icmp_node = self.arena.nodes[icmp_idx];
                    let pred = CmpPred::from_u32(icmp_node.c).ok_or_else(|| {
                        format!("invalid ICmp predicate {} at node {icmp_idx}", icmp_node.c)
                    })?;
                    self.emit_cmp(asm, icmp_node.a, icmp_node.b, pred)?
                } else {
                    let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rax)?;
                    asm.test_rr(cond_reg, cond_reg);
                    Cc::Ne
                };
                let false_cc = true_cc.invert();

                let has_phi = self.block_has_phi(then_idx) || self.block_has_phi(else_idx);
                if !has_phi {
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
                self.lower_call(asm, node_idx, op == OpCode::TailCall)?;
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    asm.xor_r32(Reg::Rax, Reg::Rax);
                } else if !self
                    .storage
                    .analysis
                    .direct_to_rax
                    .get(node.a as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    self.load_operand(asm, node.a, Reg::Rax)?;
                }
                emit_epilogue(
                    asm,
                    &self.storage.saved_regs,
                    self.storage.sub_rsp_i32,
                    self.storage.omit_fp,
                );
            }

            OpCode::Trap | OpCode::Unreachable => asm.ud2(),

            OpCode::Assert => {
                let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rax)?;
                asm.test_rr(cond_reg, cond_reg);
                asm.jcc(Cc::E, self.trap_label);
            }

            other => {
                return Err(format!(
                    "unsupported UPQ opcode {} ({:#04x}) in x86-64 lowering at node {node_idx}",
                    other.name(), other.as_u8()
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
                _ => return Err(format!("unresolved external callee `{}` (fn_def_id={callee_id})", sig.name)),
            }
        } else {
            return Err(format!("unresolved callee fn_def_id={callee_id} at node {node_idx}"));
        };

        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self.arena
                .ext_slice(node.b, node.c)
                .ok_or_else(|| format!("Call ext_operands slice ({}, {}) out of bounds", node.b, node.c))?
                .to_vec(),
            _ => {
                let expected = self.module.find_sig_by_id(callee_id).map_or(0, |s| s.param_count as usize);
                let mut inline = Vec::with_capacity(expected.min(2));
                if expected >= 1 && node.b != NodeId::NONE.raw() { inline.push(node.b); }
                if expected >= 2 && node.c != NodeId::NONE.raw() { inline.push(node.c); }
                inline
            }
        };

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
                emit_epilogue_no_ret(
                    asm,
                    &self.storage.saved_regs,
                    self.storage.sub_rsp_i32,
                    self.storage.omit_fp,
                );
                asm.jmp(target_label);
            }
            return Ok(());
        }

        let shadow = self.abi.shadow_space_bytes() as i32;
        for (i, &arg_id) in args.iter().enumerate().skip(arg_regs.len()) {
            let stack_off = shadow + ((i - arg_regs.len()) as i32) * 8;
            self.load_operand(asm, arg_id, Reg::Rax)?;
            asm.mov_store_rsp(stack_off, Reg::Rax);
        }
        for (i, &arg_id) in args.iter().enumerate().take(arg_regs.len()) {
            self.load_operand(asm, arg_id, arg_regs[i])?;
        }

        asm.call(target_label);
        self.store_result(asm, node_idx, Reg::Rax);
        if is_tail {
            emit_epilogue(
                asm,
                &self.storage.saved_regs,
                self.storage.sub_rsp_i32,
                self.storage.omit_fp,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn pure_meta() -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::Inline3)
    }

    fn emit_const(cfg: &mut CfgBuilder, v: u64) -> NodeId {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        cfg.emit(
            UpqNode::with_imm64(OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, flags, v, 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32) -> NodeId {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        cfg.emit(UpqNode::new(op, pure_meta(), flags, a, b, 0), TY_I64, DebugSpan::DUMMY)
    }

    fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) {
        let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3);
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        cfg.emit(UpqNode::new(op, meta, flags, a, b, c), TY_UNIT, DebugSpan::DUMMY);
    }

    fn make_sig(fn_def_id: u64, name: &str, param_count: u16) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: u32::from(param_count),
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn make_module(name: &str, entry_id: u64, fns: Vec<(IrFnSig, UpqFunctionArena)>) -> UpqModule {
        let mut module = UpqModule::new(name);
        module.intern_default_types();
        for (sig, arena) in fns {
            module.fn_sigs.push(sig);
            module.functions.push(arena);
        }
        module.entry_fn_id = Some(entry_id);
        module
    }

    fn lower_single_sysv(module: &UpqModule, arena: &UpqFunctionArena) -> (usize, CompiledX86Image) {
        let mut asm = X86Asm::new();
        let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
        let fn_labels = BTreeMap::from([(arena.fn_def_id, fn_lbl)]);
        lower_function(&mut asm, module, arena, X86Abi::SysV, fn_lbl, &fn_labels, print_lbl, trap_lbl)
            .expect("single-function lowering must succeed");
        let fixup_count = asm.fixups.len();
        asm.bind_label(print_lbl);
        asm.bind_label(trap_lbl);
        (fixup_count, asm.finish(0).expect("fixups must resolve"))
    }

    #[test]
    fn x86_asm_encodes_core_instructions_and_rel32_fixups() {
        let mut asm = X86Asm::new();
        let target = asm.new_label();
        asm.endbr64();
        asm.push(Reg::Rbp);
        asm.mov_rr(Reg::Rbp, Reg::Rsp);
        asm.mov_ri64(Reg::Rax, 42);
        asm.mov_store_rbp(-8, Reg::Rax);
        asm.mov_load_rbp(Reg::Rcx, -8);
        asm.add_rr(Reg::Rax, Reg::Rcx);
        asm.cmp_rr(Reg::Rax, Reg::Rcx);
        asm.setcc_al(Cc::G);
        asm.movzx_rax_al();
        asm.jmp(target);
        asm.ud2();
        asm.bind_label(target);
        asm.pop(Reg::Rbp);
        asm.ret();

        let img = asm.finish(0).expect("label fixup must resolve");
        assert_eq!(&img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
        assert_eq!(img.code[4], 0x55);
        assert_eq!(&img.code[5..8], &[0x48, 0x89, 0xE5]);
        assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
        assert!(img.iat_fixups.is_empty());
    }

    #[test]
    fn compile_win64_records_all_three_iat_fixup_slots() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let c = emit_const(&mut cfg, 7);
        emit_term(&mut cfg, OpCode::Return, c.raw(), 0, 0);
        let module = make_module("win64_demo", 1, vec![(make_sig(1, "main", 0), cfg.finish(1, 1))]);

        let img = compile_upq_module_x86_64(&module, X86Abi::Win64).expect("win64 codegen");
        assert_eq!(img.entry_offset, 0);
        let slots: Vec<u8> = img.iat_fixups.iter().map(|&(_, s)| s).collect();
        assert!(slots.contains(&IAT_SLOT_EXIT_PROCESS));
        assert!(slots.contains(&IAT_SLOT_GET_STD_HANDLE));
        assert!(slots.contains(&IAT_SLOT_WRITE_FILE));
    }

    #[test]
    fn leaf_regalloc_and_pettis_hansen_fallthrough_elision() {
        let mut arith_cfg = CfgBuilder::new();
        let entry = arith_cfg.new_block();
        arith_cfg.switch_to_block(entry);
        let (c1, c2) = (emit_const(&mut arith_cfg, 10), emit_const(&mut arith_cfg, 20));
        let s1 = emit_pure(&mut arith_cfg, OpCode::IAdd, c1.raw(), c2.raw());
        let (c3, c4) = (emit_const(&mut arith_cfg, 30), emit_const(&mut arith_cfg, 5));
        let s2 = emit_pure(&mut arith_cfg, OpCode::ISub, c3.raw(), c4.raw());
        let prod = emit_pure(&mut arith_cfg, OpCode::IMul, s1.raw(), s2.raw());
        let c5 = emit_const(&mut arith_cfg, 7);
        let total = emit_pure(&mut arith_cfg, OpCode::IAdd, prod.raw(), c5.raw());
        emit_term(&mut arith_cfg, OpCode::Return, total.raw(), 0, 0);
        let arith_arena = arith_cfg.finish(1, 1);

        let reg_plan = allocate_registers(&arith_arena);
        assert!(reg_plan.register_assigned > 0);
        assert_eq!(reg_plan.register_assigned, reg_plan.total_values);
        assert!(!reg_plan.used_callee_saved.is_empty());
        assert_eq!(reg_plan.spill_slots, 0);

        let arith_mod = make_module("leaf_arith", 1, vec![(make_sig(1, "main", 0), arith_arena.clone())]);
        let (_, arith_img) = lower_single_sysv(&arith_mod, &arith_arena);
        assert!(arith_img.code.contains(&0x53));
        assert!(arith_img.code.contains(&0x5B));
        assert!(arith_img.code.len() < 160);

        // Pettis-Hansen layout: cold trap block (b1) sunk to tail; fall-through jumps elided.
        let mut cfg = CfgBuilder::new();
        let (b0, b1_cold, b2_hot, b3_exit) = (cfg.new_block(), cfg.new_block(), cfg.new_block(), cfg.new_block());
        cfg.switch_to_block(b0);
        let cond = emit_const(&mut cfg, 1);
        emit_term(&mut cfg, OpCode::Branch, cond.raw(), b2_hot.raw(), b1_cold.raw());
        cfg.add_edge(b0, b1_cold);
        cfg.add_edge(b0, b2_hot);
        cfg.switch_to_block(b1_cold);
        emit_term(&mut cfg, OpCode::Trap, 0, 0, 0);
        cfg.switch_to_block(b2_hot);
        let val = emit_const(&mut cfg, 42);
        emit_term(&mut cfg, OpCode::Jump, b3_exit.raw(), 0, 0);
        cfg.add_edge(b2_hot, b3_exit);
        cfg.switch_to_block(b3_exit);
        emit_term(&mut cfg, OpCode::Return, val.raw(), 0, 0);

        let ph_arena = cfg.finish(2, 1);
        let layout = plan_pettis_hansen_layout(&ph_arena);
        assert_eq!(layout.cold_blocks, vec![b1_cold.raw()]);
        assert_eq!(layout.ordered_blocks, vec![b0.raw(), b2_hot.raw(), b3_exit.raw(), b1_cold.raw()]);
        assert!(layout.fallthrough_edges >= 2);

        let ph_mod = make_module("pettis_hansen_demo", 2, vec![(make_sig(2, "main", 0), ph_arena.clone())]);
        let (fixup_count, ph_img) = lower_single_sysv(&ph_mod, &ph_arena);
        assert_eq!(fixup_count, 1);
        let hot_ret_pos = ph_img.code.iter().position(|&b| b == 0xC3).expect("hot return");
        let cold_ud2_pos = ph_img.code.windows(2).position(|w| w == [0x0F, 0x0B]).expect("cold trap ud2");
        assert!(cold_ud2_pos > hot_ret_pos);
    }

    #[test]
    fn non_leaf_irc_callee_saved_regalloc_and_stack_alignment() {
        let mut helper_cfg = CfgBuilder::new();
        let h_entry = helper_cfg.new_block();
        helper_cfg.switch_to_block(h_entry);
        let hx = emit_pure(&mut helper_cfg, OpCode::Param, 0, 0);
        let h1 = emit_const(&mut helper_cfg, 1);
        let hsum = emit_pure(&mut helper_cfg, OpCode::IAdd, hx.raw(), h1.raw());
        emit_term(&mut helper_cfg, OpCode::Return, hsum.raw(), 0, 0);
        let helper_arena = helper_cfg.finish(2, 1);

        let mut caller_cfg = CfgBuilder::new();
        let c_entry = caller_cfg.new_block();
        caller_cfg.switch_to_block(c_entry);
        let p0 = emit_pure(&mut caller_cfg, OpCode::Param, 0, 0);
        let p1 = emit_pure(&mut caller_cfg, OpCode::Param, 1, 0);
        let call_res = caller_cfg.emit(
            UpqNode::new(OpCode::Call, pure_meta(), NodeFlags::EMPTY, 2, p0.raw(), NodeId::NONE.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum1 = emit_pure(&mut caller_cfg, OpCode::IAdd, call_res.raw(), p0.raw());
        let sum2 = emit_pure(&mut caller_cfg, OpCode::IAdd, sum1.raw(), p1.raw());
        emit_term(&mut caller_cfg, OpCode::Return, sum2.raw(), 0, 0);
        let caller_arena = caller_cfg.finish(1, 1);

        let gcm_plan = run_gcm(&caller_arena);
        assert!(verify_gcm_dominance_soundness(&caller_arena, &gcm_plan));

        let module = make_module(
            "non_leaf_irc",
            1,
            vec![(make_sig(1, "main", 2), caller_arena.clone()), (make_sig(2, "helper", 1), helper_arena)],
        );

        for abi in [X86Abi::SysV, X86Abi::Win64] {
            let storage = FnStorage::build(&module, &caller_arena, abi).expect("non-leaf FnStorage");
            assert!(!storage.saved_regs.is_empty());
            assert!(storage.saved_regs.iter().all(|&r| is_callee_saved_reg(r)));
            for node_id in [p0, p1, call_res] {
                let reg = storage.reg_of(node_id.raw() as usize).expect("live-across-call callee-saved reg");
                assert!(is_callee_saved_reg(reg));
            }
            let sub_rsp = usize::try_from(storage.sub_rsp_i32).expect("non-negative sub_rsp");
            assert_eq!((storage.saved_regs.len() * 8 + sub_rsp) % 16, 0);
            if abi == X86Abi::Win64 { assert!(sub_rsp >= 32); }
            let img = compile_upq_module_x86_64(&module, abi).expect("non-leaf module compilation");
            assert!(img.code.contains(&0x53));
            assert!(img.code.contains(&0x5B));
        }
    }

    #[test]
    fn short_imm_lea_and_peephole_mov_elision() {
        let mut asm = X86Asm::new();
        asm.cmp_ri(Reg::Rbx, 1);
        asm.lea_base_disp(Reg::Rdi, Reg::Rbx, -1);
        asm.lea_base_disp(Reg::Rdi, Reg::R12, -2);
        asm.mov_rr(Reg::Rax, Reg::Rax); // elided self-copy
        asm.mov_rr(Reg::R12, Reg::Rax);
        asm.mov_rr(Reg::Rax, Reg::R12); // elided reverse copy
        let lbl = asm.new_label();
        asm.bind_label(lbl);
        asm.mov_rr(Reg::Rax, Reg::R12); // must NOT be elided across label
        let img = asm.finish(0).expect("peephole asm");

        assert_eq!(&img.code[0..4], &[0x48, 0x83, 0xFB, 0x01]); // cmp rbx, 1
        assert_eq!(&img.code[4..8], &[0x48, 0x8D, 0x7B, 0xFF]); // lea rdi, [rbx - 1]
        assert_eq!(&img.code[8..13], &[0x49, 0x8D, 0x7C, 0x24, 0xFE]); // lea rdi, [r12 - 2]
        assert_eq!(&img.code[13..16], &[0x49, 0x89, 0xC4]); // mov r12, rax
        assert_eq!(&img.code[16..19], &[0x4C, 0x89, 0xE0]); // mov rax, r12 (post-label)
        assert_eq!(img.code.len(), 19);
    }

    #[test]
    fn fib_compare_branch_fusion_lea_and_zero_dead_epilogue() {
        let mut cfg = CfgBuilder::new();
        let (b_entry, b_base, b_rec) = (cfg.new_block(), cfg.new_block(), cfg.new_block());
        cfg.switch_to_block(b_entry);
        let n = emit_pure(&mut cfg, OpCode::Param, 0, 0);
        let c1_cmp = emit_const(&mut cfg, 1);
        let cmp = cfg.emit(
            UpqNode::new(OpCode::ICmp, pure_meta(), NodeFlags::EMPTY.with(NodeFlags::IS_PURE), n.raw(), c1_cmp.raw(), CmpPred::LeS as u32),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_term(&mut cfg, OpCode::Branch, cmp.raw(), b_base.raw(), b_rec.raw());
        cfg.add_edge(b_entry, b_base);
        cfg.add_edge(b_entry, b_rec);

        cfg.switch_to_block(b_base);
        emit_term(&mut cfg, OpCode::Return, n.raw(), 0, 0);

        cfg.switch_to_block(b_rec);
        let c1 = emit_const(&mut cfg, 1);
        let n_m1 = emit_pure(&mut cfg, OpCode::ISub, n.raw(), c1.raw());
        let f1 = cfg.emit(
            UpqNode::new(OpCode::Call, pure_meta(), NodeFlags::EMPTY, 1, n_m1.raw(), NodeId::NONE.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c2 = emit_const(&mut cfg, 2);
        let n_m2 = emit_pure(&mut cfg, OpCode::ISub, n.raw(), c2.raw());
        let f2 = cfg.emit(
            UpqNode::new(OpCode::Call, pure_meta(), NodeFlags::EMPTY, 1, n_m2.raw(), NodeId::NONE.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = emit_pure(&mut cfg, OpCode::IAdd, f1.raw(), f2.raw());
        emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);

        let fib_arena = cfg.finish(1, 1);
        let module = make_module("fib_opt", 1, vec![(make_sig(1, "fib", 1), fib_arena.clone())]);
        let storage = FnStorage::build(&module, &fib_arena, X86Abi::SysV).expect("fib storage");
        assert!(!storage.saved_regs.contains(&Reg::R13));

        let n_reg = storage.reg_of(n.raw() as usize).expect("n must be in a callee-saved reg");
        let (_, img) = lower_single_sysv(&module, &fib_arena);

        let mut cmp_asm = X86Asm::new();
        cmp_asm.cmp_ri(n_reg, 1);
        let cmp_bytes = cmp_asm.finish(0).expect("cmp bytes").code;
        assert!(img.code.windows(cmp_bytes.len()).any(|w| w == cmp_bytes.as_slice()));
        assert!(!img.code.windows(4).any(|w| w == [0x48, 0x0F, 0xB6, 0xC0]));

        let mut lea1_asm = X86Asm::new();
        lea1_asm.lea_base_disp(Reg::Rdi, n_reg, -1);
        let lea1_bytes = lea1_asm.finish(0).expect("lea -1 bytes").code;
        assert!(img.code.windows(lea1_bytes.len()).any(|w| w == lea1_bytes.as_slice()));

        let mut lea2_asm = X86Asm::new();
        lea2_asm.lea_base_disp(Reg::Rdi, n_reg, -2);
        let lea2_bytes = lea2_asm.finish(0).expect("lea -2 bytes").code;
        assert!(img.code.windows(lea2_bytes.len()).any(|w| w == lea2_bytes.as_slice()));

        // No push r13 (`41 55`) / pop r13 (`41 5D`) and no dead trailing xor eax, eax epilogue.
        assert!(!img.code.windows(2).any(|w| w == [0x41, 0x55]));
        assert!(!img.code.windows(2).any(|w| w == [0x41, 0x5D]));
        assert!(!img.code.windows(2).any(|w| w == [0x31, 0xC0]));
        assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
    }

    #[test]
    fn branchless_select_emits_cmovne_without_jumps() {
        let mut asm = X86Asm::new();
        asm.cmovne_rr(Reg::Rax, Reg::Rcx);
        asm.cmovne_rr(Reg::R8, Reg::R9);
        let enc_img = asm.finish(0).expect("cmovne encoding");
        assert_eq!(&enc_img.code[0..4], &[0x48, 0x0F, 0x45, 0xC1]);
        assert_eq!(&enc_img.code[4..8], &[0x4D, 0x0F, 0x45, 0xC1]);

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let cond = emit_pure(&mut cfg, OpCode::Param, 0, 0);
        let t_val = emit_pure(&mut cfg, OpCode::Param, 1, 0);
        let f_val = emit_pure(&mut cfg, OpCode::Param, 2, 0);
        let sel = cfg.emit(
            UpqNode::new(
                OpCode::Select,
                pure_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                cond.raw(),
                t_val.raw(),
                f_val.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_term(&mut cfg, OpCode::Return, sel.raw(), 0, 0);

        let arena = cfg.finish(1, 1);
        let module = make_module("select_cmovne", 1, vec![(make_sig(1, "sel", 3), arena.clone())]);
        let (fixup_count, img) = lower_single_sysv(&module, &arena);

        assert_eq!(fixup_count, 0, "Select must lower branchlessly with zero jumps");
        assert!(img.code.windows(2).any(|w| w == [0x0F, 0x45]), "must emit CMOVNE (0F 45)");
        assert!(!img.code.windows(2).any(|w| w == [0x0F, 0x84] || w == [0x0F, 0x85]));
        assert_eq!(&img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
        assert_eq!(*img.code.last().expect("non-empty code"), 0xC3);
    }

    #[test]
    fn leaf_function_omits_frame_pointer_prologue_and_epilogue() {
        let mut const_cfg = CfgBuilder::new();
        let cb0 = const_cfg.new_block();
        const_cfg.switch_to_block(cb0);
        let c42 = emit_const(&mut const_cfg, 42);
        emit_term(&mut const_cfg, OpCode::Return, c42.raw(), 0, 0);
        let const_arena = const_cfg.finish(1, 1);
        let const_mod = make_module(
            "leaf_const",
            1,
            vec![(make_sig(1, "const42", 0), const_arena.clone())],
        );

        for abi in [X86Abi::SysV, X86Abi::Win64] {
            let st = FnStorage::build(&const_mod, &const_arena, abi).expect("leaf storage");
            assert!(st.omit_fp);
            assert_eq!(st.sub_rsp_i32, 0);
            assert!(st.saved_regs.is_empty());
        }
        let (_, const_img) = lower_single_sysv(&const_mod, &const_arena);
        // Exact minimal leaf sequence: `endbr64; mov eax, 42; ret` (10 bytes, zero RBP traffic).
        assert_eq!(
            const_img.code,
            vec![0xF3, 0x0F, 0x1E, 0xFA, 0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3]
        );

        let mut add_cfg = CfgBuilder::new();
        let ab0 = add_cfg.new_block();
        add_cfg.switch_to_block(ab0);
        let pa = emit_pure(&mut add_cfg, OpCode::Param, 0, 0);
        let pb = emit_pure(&mut add_cfg, OpCode::Param, 1, 0);
        let sum = emit_pure(&mut add_cfg, OpCode::IAdd, pa.raw(), pb.raw());
        emit_term(&mut add_cfg, OpCode::Return, sum.raw(), 0, 0);
        let add_arena = add_cfg.finish(2, 1);
        let add_mod = make_module(
            "leaf_add",
            2,
            vec![(make_sig(2, "add_pair", 2), add_arena.clone())],
        );

        let add_st = FnStorage::build(&add_mod, &add_arena, X86Abi::SysV).expect("add storage");
        assert!(add_st.omit_fp);
        assert_eq!(add_st.sub_rsp_i32, 0);
        let (_, add_img) = lower_single_sysv(&add_mod, &add_arena);
        assert_eq!(&add_img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
        assert!(!add_img.code.windows(4).any(|w| w == [0x55, 0x48, 0x89, 0xE5]));
        assert!(!add_img.code.contains(&0x55));
        assert!(!add_img.code.contains(&0x5D));
        assert_eq!(*add_img.code.last().expect("non-empty code"), 0xC3);
    }

    #[test]
    fn tail_call_elimination_self_recursive_and_sibcall() {
        // 1. Self-recursive tail call: `sum_down(n, acc)` loops via `jmp body_label` with zero `call`.
        let mut self_cfg = CfgBuilder::new();
        let (b_entry, b_base, b_rec) = (self_cfg.new_block(), self_cfg.new_block(), self_cfg.new_block());
        self_cfg.switch_to_block(b_entry);
        let n = emit_pure(&mut self_cfg, OpCode::Param, 0, 0);
        let acc = emit_pure(&mut self_cfg, OpCode::Param, 1, 0);
        let c0 = emit_const(&mut self_cfg, 0);
        let cmp = self_cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                pure_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                n.raw(),
                c0.raw(),
                CmpPred::Eq as u32,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_term(&mut self_cfg, OpCode::Branch, cmp.raw(), b_base.raw(), b_rec.raw());
        self_cfg.add_edge(b_entry, b_base);
        self_cfg.add_edge(b_entry, b_rec);

        self_cfg.switch_to_block(b_base);
        emit_term(&mut self_cfg, OpCode::Return, acc.raw(), 0, 0);

        self_cfg.switch_to_block(b_rec);
        let c1 = emit_const(&mut self_cfg, 1);
        let n1 = emit_pure(&mut self_cfg, OpCode::ISub, n.raw(), c1.raw());
        let acc1 = emit_pure(&mut self_cfg, OpCode::IAdd, acc.raw(), n.raw());
        emit_term(&mut self_cfg, OpCode::TailCall, 1, n1.raw(), acc1.raw());

        let self_arena = self_cfg.finish(1, 1);
        let self_mod = make_module(
            "tco_self",
            1,
            vec![(make_sig(1, "sum_down", 2), self_arena.clone())],
        );

        let mut asm = X86Asm::new();
        let (fn_lbl, print_lbl, trap_lbl) = (asm.new_label(), asm.new_label(), asm.new_label());
        let fn_labels = BTreeMap::from([(1u64, fn_lbl)]);
        lower_function(
            &mut asm, &self_mod, &self_arena, X86Abi::SysV, fn_lbl, &fn_labels, print_lbl, trap_lbl,
        )
        .expect("self tail-call lowering");
        let call_fixups = asm
            .fixups
            .iter()
            .filter(|f| asm.code[f.patch_offset - 1] == 0xE8)
            .count();
        let jmp_fixups: Vec<Rel32Fixup> = asm
            .fixups
            .iter()
            .copied()
            .filter(|f| asm.code[f.patch_offset - 1] == 0xE9)
            .collect();
        assert_eq!(call_fixups, 0, "self-recursive TailCall must not emit `call` (0xE8)");
        assert_eq!(jmp_fixups.len(), 1, "self-recursive TailCall must emit a `jmp` back to body");
        let body_off = asm.labels[jmp_fixups[0].target.0 as usize].expect("bound body_label");
        assert!(body_off > 4, "self-recursive jump must skip prologue and land at function body");
        asm.bind_label(print_lbl);
        asm.bind_label(trap_lbl);
        let self_img = asm.finish(0).expect("self tco fixups");
        assert_eq!(&self_img.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);

        // 2. Sibling tail call (sibcall): `wrapper(x)` tears down its frame and `jmp`s to `helper`.
        let mut helper_cfg = CfgBuilder::new();
        let hb0 = helper_cfg.new_block();
        helper_cfg.switch_to_block(hb0);
        let hx = emit_pure(&mut helper_cfg, OpCode::Param, 0, 0);
        let h1 = emit_const(&mut helper_cfg, 1);
        let hsum = emit_pure(&mut helper_cfg, OpCode::IAdd, hx.raw(), h1.raw());
        emit_term(&mut helper_cfg, OpCode::Return, hsum.raw(), 0, 0);
        let helper_arena = helper_cfg.finish(2, 1);

        let mut wrap_cfg = CfgBuilder::new();
        let wb0 = wrap_cfg.new_block();
        wrap_cfg.switch_to_block(wb0);
        let wx = emit_pure(&mut wrap_cfg, OpCode::Param, 0, 0);
        emit_term(&mut wrap_cfg, OpCode::TailCall, 2, wx.raw(), NodeId::NONE.raw());
        let wrap_arena = wrap_cfg.finish(1, 1);

        let sib_mod = make_module(
            "tco_sibcall",
            1,
            vec![
                (make_sig(1, "wrapper", 1), wrap_arena.clone()),
                (make_sig(2, "helper", 1), helper_arena),
            ],
        );

        let mut sib_asm = X86Asm::new();
        let (wrap_lbl, help_lbl, s_print, s_trap) = (
            sib_asm.new_label(),
            sib_asm.new_label(),
            sib_asm.new_label(),
            sib_asm.new_label(),
        );
        let sib_labels = BTreeMap::from([(1u64, wrap_lbl), (2u64, help_lbl)]);
        lower_function(
            &mut sib_asm, &sib_mod, &wrap_arena, X86Abi::SysV, wrap_lbl, &sib_labels, s_print, s_trap,
        )
        .expect("sibcall lowering");
        assert!(
            sib_asm.fixups.iter().all(|f| sib_asm.code[f.patch_offset - 1] != 0xE8),
            "sibcall must not emit `call` (0xE8)"
        );
        assert_eq!(sib_asm.fixups.len(), 1);
        let sib_fix = sib_asm.fixups[0];
        assert_eq!(sib_asm.code[sib_fix.patch_offset - 1], 0xE9);
        assert_eq!(sib_fix.target, help_lbl);
        assert_eq!(sib_asm.code[sib_fix.patch_offset - 2], 0x5D, "epilogue `pop rbp` must precede sibcall `jmp`");
        sib_asm.bind_label(help_lbl);
        sib_asm.bind_label(s_print);
        sib_asm.bind_label(s_trap);
        let _ = sib_asm.finish(0).expect("sibcall fixups");

        for abi in [X86Abi::SysV, X86Abi::Win64] {
            let full = compile_upq_module_x86_64(&sib_mod, abi).expect("full sibcall module");
            assert_eq!(&full.code[0..4], &[0xF3, 0x0F, 0x1E, 0xFA]);
        }
    }
}
