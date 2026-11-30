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

use crate::regalloc::{ALLOCATABLE_REGS, Location, allocate_registers};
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
    /// Unsigned below (`CF == 1`).
    B = 0x2,
    /// Unsigned above or equal (`CF == 0`).
    Ae = 0x3,
    /// Equal / zero (`ZF == 1`).
    E = 0x4,
    /// Not equal / not zero (`ZF == 0`).
    Ne = 0x5,
    /// Unsigned below or equal (`CF == 1 || ZF == 1`).
    Be = 0x6,
    /// Unsigned above (`CF == 0 && ZF == 0`).
    A = 0x7,
    /// Signed less (`SF != OF`).
    L = 0xC,
    /// Signed greater or equal (`SF == OF`).
    Ge = 0xD,
    /// Signed less or equal (`ZF == 1 || SF != OF`).
    Le = 0xE,
    /// Signed greater (`ZF == 0 && SF == OF`).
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
    /// Byte offset of the 4-byte `rel32` field inside the code buffer.
    pub patch_offset: usize,
    /// Target label whose resolved offset will be patched.
    pub target: LabelId,
}

/// Compiled flat x86-64 machine-code image ready for ELF64 or PE64 emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CompiledX86Image {
    /// Flat machine-code bytes (all internal `rel32` branches/calls resolved).
    pub code: Vec<u8>,
    /// Byte offset of `_start` inside `code`.
    pub entry_offset: usize,
    /// Win64 RIP-relative IAT fixups: `(disp32_patch_offset, iat_slot_index)` where
    /// slot `0 = ExitProcess`, `1 = GetStdHandle`, `2 = WriteFile`.
    pub iat_fixups: Vec<(usize, u8)>,
}

/// Direct x86-64 machine-code assembler with label binding, `rel32` fixups,
/// and Win64 RIP-relative IAT call tracking.
#[derive(Debug, Default, Clone)]
pub struct X86Asm {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Rel32Fixup>,
    iat_fixups: Vec<(usize, u8)>,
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

    /// Binds `label` to the current code offset.
    pub fn bind_label(&mut self, label: LabelId) {
        let idx = label.0 as usize;
        assert!(idx < self.labels.len(), "X86Asm::bind_label: invalid label");
        self.labels[idx] = Some(self.code.len());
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

    /// `endbr64` (`F3 0F 1E FA`) — Intel CET indirect-branch landing pad.
    pub fn endbr64(&mut self) {
        self.code.extend_from_slice(&[0xF3, 0x0F, 0x1E, 0xFA]);
    }

    /// `push r64`.
    pub fn push(&mut self, r: Reg) {
        if r.is_ext() {
            self.code.push(Self::rex(false, false, false, true));
        }
        self.code.push(0x50 | r.low3());
    }

    /// `pop r64`.
    pub fn pop(&mut self, r: Reg) {
        if r.is_ext() {
            self.code.push(Self::rex(false, false, false, true));
        }
        self.code.push(0x58 | r.low3());
    }

    /// `mov dst, src` (64-bit register-to-register).
    pub fn mov_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x89);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `mov dst, imm64` (64-bit immediate load).
    pub fn mov_ri64(&mut self, dst: Reg, imm: i64) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xB8 | dst.low3());
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `mov dst32, imm32` (zero-extends 32-bit immediate into 64-bit register).
    pub fn mov_ri32_u(&mut self, dst: Reg, imm: u32) {
        if dst.is_ext() {
            self.code.push(Self::rex(false, false, false, true));
        }
        self.code.push(0xB8 | dst.low3());
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `mov dst, [rbp + disp32]`.
    pub fn mov_load_rbp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(Self::rex(true, dst.is_ext(), false, false));
        self.code.push(0x8B);
        self.code.push(Self::modrm(2, dst.low3(), Reg::Rbp.low3()));
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    /// `mov [rbp + disp32], src`.
    pub fn mov_store_rbp(&mut self, disp32: i32, src: Reg) {
        self.code.push(Self::rex(true, src.is_ext(), false, false));
        self.code.push(0x89);
        self.code.push(Self::modrm(2, src.low3(), Reg::Rbp.low3()));
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    /// `mov dst, [rsp + disp32]`.
    pub fn mov_load_rsp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(Self::rex(true, dst.is_ext(), false, false));
        self.code.push(0x8B);
        self.code.push(Self::modrm(2, dst.low3(), Reg::Rsp.low3()));
        self.code.push(0x24); // SIB: base=RSP, no index
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    /// `mov [rsp + disp32], src`.
    pub fn mov_store_rsp(&mut self, disp32: i32, src: Reg) {
        self.code.push(Self::rex(true, src.is_ext(), false, false));
        self.code.push(0x89);
        self.code.push(Self::modrm(2, src.low3(), Reg::Rsp.low3()));
        self.code.push(0x24); // SIB: base=RSP, no index
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    /// `lea dst, [rsp + disp32]`.
    pub fn lea_rsp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(Self::rex(true, dst.is_ext(), false, false));
        self.code.push(0x8D);
        self.code.push(Self::modrm(2, dst.low3(), Reg::Rsp.low3()));
        self.code.push(0x24); // SIB: base=RSP, no index
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    /// `mov byte ptr [addr], src_low8`.
    pub fn mov_store_u8_ind(&mut self, addr: Reg, src: Reg) {
        if src.enc() >= 4 || addr.is_ext() {
            self.code
                .push(Self::rex(false, src.is_ext(), false, addr.is_ext()));
        }
        self.code.push(0x88);
        match addr.low3() {
            4 => {
                // RSP / R12 requires SIB byte
                self.code.push(Self::modrm(0, src.low3(), 4));
                self.code.push(0x24);
            }
            5 => {
                // RBP / R13 requires disp8=0 with mod=01
                self.code.push(Self::modrm(1, src.low3(), 5));
                self.code.push(0x00);
            }
            rm => {
                self.code.push(Self::modrm(0, src.low3(), rm));
            }
        }
    }

    /// `add dst, src`.
    pub fn add_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x01);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `add dst, imm32` (sign-extended 32-bit immediate).
    pub fn add_ri32(&mut self, dst: Reg, imm: i32) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0x81);
        self.code.push(Self::modrm(3, 0, dst.low3()));
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `sub dst, src`.
    pub fn sub_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x29);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `sub dst, imm32` (sign-extended 32-bit immediate).
    pub fn sub_ri32(&mut self, dst: Reg, imm: i32) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0x81);
        self.code.push(Self::modrm(3, 5, dst.low3()));
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `imul dst, src` (64-bit signed/wrapping multiply).
    pub fn imul_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(dst, src));
        self.code.push(0x0F);
        self.code.push(0xAF);
        self.code.push(Self::modrm(3, dst.low3(), src.low3()));
    }

    /// `cqo` (`48 99`) — sign-extend `RAX` into `RDX:RAX`.
    pub fn cqo(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x99]);
    }

    /// `idiv divisor` — signed divide `RDX:RAX` by `divisor` (`RAX = quot`, `RDX = rem`).
    pub fn idiv_r(&mut self, divisor: Reg) {
        self.code
            .push(Self::rex(true, false, false, divisor.is_ext()));
        self.code.push(0xF7);
        self.code.push(Self::modrm(3, 7, divisor.low3()));
    }

    /// `div divisor` — unsigned divide `RDX:RAX` by `divisor` (`RAX = quot`, `RDX = rem`).
    pub fn div_r(&mut self, divisor: Reg) {
        self.code
            .push(Self::rex(true, false, false, divisor.is_ext()));
        self.code.push(0xF7);
        self.code.push(Self::modrm(3, 6, divisor.low3()));
    }

    /// `neg dst`.
    pub fn neg_r(&mut self, dst: Reg) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xF7);
        self.code.push(Self::modrm(3, 3, dst.low3()));
    }

    /// `not dst`.
    pub fn not_r(&mut self, dst: Reg) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xF7);
        self.code.push(Self::modrm(3, 2, dst.low3()));
    }

    /// `and dst, src`.
    pub fn and_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x21);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `or dst, src`.
    pub fn or_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x09);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `xor dst, src`.
    pub fn xor_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(src, dst));
        self.code.push(0x31);
        self.code.push(Self::modrm(3, src.low3(), dst.low3()));
    }

    /// `shl dst, cl`.
    pub fn shl_cl(&mut self, dst: Reg) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xD3);
        self.code.push(Self::modrm(3, 4, dst.low3()));
    }

    /// `shr dst, cl`.
    pub fn shr_cl(&mut self, dst: Reg) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xD3);
        self.code.push(Self::modrm(3, 5, dst.low3()));
    }

    /// `sar dst, cl`.
    pub fn sar_cl(&mut self, dst: Reg) {
        self.code.push(Self::rex(true, false, false, dst.is_ext()));
        self.code.push(0xD3);
        self.code.push(Self::modrm(3, 7, dst.low3()));
    }

    /// `cmp lhs, rhs`.
    pub fn cmp_rr(&mut self, lhs: Reg, rhs: Reg) {
        self.code.push(Self::rex_w(rhs, lhs));
        self.code.push(0x39);
        self.code.push(Self::modrm(3, rhs.low3(), lhs.low3()));
    }

    /// `cmp lhs, imm32` (sign-extended 32-bit immediate).
    pub fn cmp_ri32(&mut self, lhs: Reg, imm: i32) {
        self.code.push(Self::rex(true, false, false, lhs.is_ext()));
        self.code.push(0x81);
        self.code.push(Self::modrm(3, 7, lhs.low3()));
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// `test a, b`.
    pub fn test_rr(&mut self, a: Reg, b: Reg) {
        self.code.push(Self::rex_w(b, a));
        self.code.push(0x85);
        self.code.push(Self::modrm(3, b.low3(), a.low3()));
    }

    /// `setcc al` (`0F (90|cc) C0`).
    pub fn setcc_al(&mut self, cc: Cc) {
        self.code
            .extend_from_slice(&[0x0F, 0x90 | (cc as u8), 0xC0]);
    }

    /// `movzx rax, al` (`48 0F B6 C0`).
    pub fn movzx_rax_al(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
    }

    /// `cmovne dst, src` (branchless constant-time select when `ZF == 0`).
    pub fn cmovne_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(Self::rex_w(dst, src));
        self.code.push(0x0F);
        self.code.push(0x45);
        self.code.push(Self::modrm(3, dst.low3(), src.low3()));
    }

    /// `jmp rel32` to `label`.
    pub fn jmp(&mut self, label: LabelId) {
        self.code.push(0xE9);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.fixups.push(Rel32Fixup {
            patch_offset,
            target: label,
        });
    }

    /// `jcc rel32` to `label`.
    pub fn jcc(&mut self, cc: Cc, label: LabelId) {
        self.code.push(0x0F);
        self.code.push(0x80 | (cc as u8));
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.fixups.push(Rel32Fixup {
            patch_offset,
            target: label,
        });
    }

    /// `call rel32` to `label`.
    pub fn call(&mut self, label: LabelId) {
        self.code.push(0xE8);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.fixups.push(Rel32Fixup {
            patch_offset,
            target: label,
        });
    }

    /// `call qword ptr [rip + disp32]` (`FF 15 <disp32>`) recording a Win64 IAT fixup slot.
    pub fn call_rip_rel32(&mut self, fixup_slot: u8) {
        self.code.extend_from_slice(&[0xFF, 0x15]);
        let patch_offset = self.code.len();
        self.code.extend_from_slice(&[0u8; 4]);
        self.iat_fixups.push((patch_offset, fixup_slot));
    }

    /// `syscall` (`0F 05`).
    pub fn syscall(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0x05]);
    }

    /// `ud2` (`0F 0B`) — deterministic hardware trap.
    pub fn ud2(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0x0B]);
    }

    /// `ret` (`C3`).
    pub fn ret(&mut self) {
        self.code.push(0xC3);
    }

    /// Resolves all internal `rel32` fixups and returns a finalized [`CompiledX86Image`].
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
        })
    }
}

/// Compiles a complete [`UpqModule`] into a flat x86-64 machine-code image for `abi`.
///
/// Emits:
/// 1. `_start` entry stub (`entry_offset = 0`) calling `main` and exiting cleanly via
///    `SYS_exit(60)` on `SysV` or `ExitProcess` (IAT slot 0) on `Win64`.
/// 2. `__gift_trap` deterministic trap stub (`ud2`).
/// 3. `__gift_print_i64` signed 64-bit decimal printer (`SYS_write(1, ...)` on `SysV`,
///    `GetStdHandle(-11)` + `WriteFile` on `Win64`).
/// 4. Every [`UpqFunctionArena`] in `module.functions`.
pub fn compile_upq_module_x86_64(
    module: &UpqModule,
    abi: X86Abi,
) -> Result<CompiledX86Image, String> {
    let entry_fn_id = resolve_entry_fn_id(module)?;

    let mut asm = X86Asm::new();
    let trap_label = asm.new_label();
    let print_i64_label = asm.new_label();

    let mut fn_labels: BTreeMap<u64, LabelId> = BTreeMap::new();
    for arena in &module.functions {
        let lbl = asm.new_label();
        fn_labels.insert(arena.fn_def_id, lbl);
    }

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
        let fn_label = fn_labels[&arena.fn_def_id];
        lower_function(
            &mut asm,
            module,
            arena,
            abi,
            fn_label,
            &fn_labels,
            print_i64_label,
            trap_label,
        )?;
    }

    asm.finish(entry_offset)
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, String> {
    if let Some(id) = module.entry_fn_id {
        return Ok(id);
    }
    if let Some(sig) = module.find_sig_by_name("main") {
        return Ok(sig.fn_def_id);
    }
    if module.functions.len() == 1 {
        return Ok(module.functions[0].fn_def_id);
    }
    Err(String::from(
        "UpqModule has no entry_fn_id and no `main` function",
    ))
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
            // 32-byte shadow space + 8-byte alignment to keep RSP 16-byte aligned.
            asm.sub_ri32(Reg::Rsp, 40);
            asm.call(main_label);
            asm.mov_rr(Reg::Rcx, Reg::Rax);
            asm.call_rip_rel32(IAT_SLOT_EXIT_PROCESS);
            asm.ud2();
        }
    }
}

/// Emits `__gift_print_i64(val: i64)`: converts signed `i64` (including `i64::MIN`)
/// into ASCII decimal + `'\n'` inside a stack buffer and writes to stdout.
fn emit_print_i64(asm: &mut X86Asm, abi: X86Abi, label: LabelId) {
    asm.bind_label(label);
    asm.endbr64();
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    // 96-byte frame (16-byte aligned):
    //   [rsp + 0..32)  Win64 shadow space
    //   [rsp + 32..40) Win64 WriteFile 5th arg (lpOverlapped = NULL)
    //   [rsp + 40..48) Win64 DWORD written out-param
    //   [rsp + 48..80) 32-byte ASCII decimal buffer (max "-9223372036854775808\n" = 21B)
    //   [rsp + 80..96) scratch save slots for buf_ptr & buf_len across Win64 calls
    asm.sub_ri32(Reg::Rsp, 96);

    // Load argument into RAX without clobbering Win64 callee-saved RDI/RSI.
    match abi {
        X86Abi::SysV => asm.mov_rr(Reg::Rax, Reg::Rdi),
        X86Abi::Win64 => asm.mov_rr(Reg::Rax, Reg::Rcx),
    }

    // Write trailing '\n' at [rsp + 79]; R8 is the backward write cursor.
    asm.lea_rsp(Reg::R8, 79);
    asm.mov_ri32_u(Reg::R9, u32::from(b'\n'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);

    // Track sign in R11 (0 = non-negative, 1 = negative) and negate if < 0.
    // Note: negating i64::MIN yields 0x8000_0000_0000_0000 which unsigned `div`
    // formats cleanly as "9223372036854775808".
    let non_neg = asm.new_label();
    asm.xor_rr(Reg::R11, Reg::R11);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ge, non_neg);
    asm.mov_ri32_u(Reg::R11, 1);
    asm.neg_r(Reg::Rax);
    asm.bind_label(non_neg);

    // Extract base-10 digits in reverse using unsigned division by 10.
    let digit_loop = asm.new_label();
    asm.mov_ri32_u(Reg::R10, 10);
    asm.bind_label(digit_loop);
    asm.xor_rr(Reg::Rdx, Reg::Rdx);
    asm.div_r(Reg::R10); // RAX = quot, RDX = rem (0..=9)
    asm.add_ri32(Reg::Rdx, i32::from(b'0'));
    asm.sub_ri32(Reg::R8, 1);
    asm.mov_store_u8_ind(Reg::R8, Reg::Rdx);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ne, digit_loop);

    // Prepend '-' when negative.
    let sign_done = asm.new_label();
    asm.test_rr(Reg::R11, Reg::R11);
    asm.jcc(Cc::E, sign_done);
    asm.sub_ri32(Reg::R8, 1);
    asm.mov_ri32_u(Reg::R9, u32::from(b'-'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);
    asm.bind_label(sign_done);

    // R9 = (rsp + 80) - R8 = total byte count.
    asm.lea_rsp(Reg::R9, 80);
    asm.sub_rr(Reg::R9, Reg::R8);

    match abi {
        X86Abi::SysV => {
            // SYS_write(fd=1, buf=R8, len=R9)
            asm.mov_ri32_u(Reg::Rdi, 1);
            asm.mov_rr(Reg::Rsi, Reg::R8);
            asm.mov_rr(Reg::Rdx, Reg::R9);
            asm.mov_ri32_u(Reg::Rax, 1); // SYS_write
            asm.syscall();
        }
        X86Abi::Win64 => {
            // Preserve buf ptr & len across GetStdHandle(-11).
            asm.mov_store_rsp(80, Reg::R8);
            asm.mov_store_rsp(88, Reg::R9);
            asm.mov_ri64(Reg::Rcx, -11); // STD_OUTPUT_HANDLE
            asm.call_rip_rel32(IAT_SLOT_GET_STD_HANDLE);

            // WriteFile(hStdOut=RAX, lpBuf=[rsp+80], nBytes=[rsp+88], lpWritten=&[rsp+40], lpOverlapped=NULL)
            asm.mov_rr(Reg::Rcx, Reg::Rax);
            asm.mov_load_rsp(Reg::Rdx, 80);
            asm.mov_load_rsp(Reg::R8, 88);
            asm.lea_rsp(Reg::R9, 40);
            asm.xor_rr(Reg::Rax, Reg::Rax);
            asm.mov_store_rsp(32, Reg::Rax);
            asm.call_rip_rel32(IAT_SLOT_WRITE_FILE);
        }
    }

    asm.xor_rr(Reg::Rax, Reg::Rax);
    asm.mov_rr(Reg::Rsp, Reg::Rbp);
    asm.pop(Reg::Rbp);
    asm.ret();
}

#[inline]
fn spill_slot_disp(saved_bytes: usize, spill_idx: usize) -> Result<i32, String> {
    let offset = (spill_idx + 1)
        .checked_mul(8)
        .and_then(|v| v.checked_add(saved_bytes))
        .ok_or_else(|| String::from("stack slot offset overflow"))?;
    let disp = i32::try_from(offset).map_err(|_| String::from("stack frame exceeds i32 range"))?;
    Ok(-disp)
}

#[inline]
const fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

/// Maps a non-scratch allocatable hardware register encoding from [`crate::regalloc`]
/// (`Rbx = 3`, `R8 = 8 .. R15 = 15`) to [`Reg`], never colliding with `Rax`/`Rcx`/`Rdx`.
#[inline]
const fn reg_from_enc(enc: u8) -> Option<Reg> {
    match enc {
        3 => Some(Reg::Rbx),
        8 => Some(Reg::R8),
        9 => Some(Reg::R9),
        10 => Some(Reg::R10),
        11 => Some(Reg::R11),
        12 => Some(Reg::R12),
        13 => Some(Reg::R13),
        14 => Some(Reg::R14),
        15 => Some(Reg::R15),
        _ => None,
    }
}

/// Returns `true` if `reg` is callee-saved under both System V AMD64 and Windows x64 ABIs
/// (`Rbx`, `R12`, `R13`, `R14`, `R15`).
#[inline]
const fn is_callee_saved_reg(reg: Reg) -> bool {
    matches!(reg, Reg::Rbx | Reg::R12 | Reg::R13 | Reg::R14 | Reg::R15)
}

/// Resolved per-node storage location during x86-64 function lowering.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum StorageLoc {
    Reg(Reg),
    Stack(i32),
    None,
}

/// Per-function register-allocation and stack-frame storage plan.
struct FnStorage {
    locs: Vec<StorageLoc>,
    saved_regs: Vec<Reg>,
    sub_rsp_i32: i32,
}

impl FnStorage {
    fn build(module: &UpqModule, arena: &UpqFunctionArena, abi: X86Abi) -> Result<Self, String> {
        let node_count = arena.nodes.len();
        let irc_plan = allocate_registers_irc(arena, ALLOCATABLE_REGS.len());
        let linear_plan = allocate_registers(arena);
        let is_leaf = !arena.nodes.iter().any(|n| {
            matches!(
                n.opcode(),
                Some(OpCode::Call | OpCode::TailCall | OpCode::CallIndirect)
            )
        });

        if !is_leaf {
            // Non-leaf function: keep George & Appel IRC coalesced assignments in
            // callee-saved registers (`Rbx`, `R12`..`R15`), which are preserved across
            // both System V AMD64 and Windows x64 ABI calls; spill volatile-colored or
            // spilled values to RBP-relative stack slots while preserving 16-byte RSP alignment.
            let saved_regs: Vec<Reg> = irc_plan
                .used_callee_saved
                .iter()
                .filter_map(|&enc| reg_from_enc(enc))
                .filter(|&reg| is_callee_saved_reg(reg))
                .collect();
            let saved_bytes = saved_regs.len() * 8;

            let mut locs = Vec::with_capacity(node_count);
            let mut spill_count = 0usize;
            for idx in 0..node_count {
                let loc = match irc_plan.locations.get(idx).copied().flatten() {
                    Some(Location::Reg(enc)) => match reg_from_enc(enc) {
                        Some(reg) if is_callee_saved_reg(reg) => StorageLoc::Reg(reg),
                        _ => {
                            let disp = spill_slot_disp(saved_bytes, spill_count)?;
                            spill_count += 1;
                            StorageLoc::Stack(disp)
                        }
                    },
                    Some(Location::SpillSlot(_)) => {
                        let disp = spill_slot_disp(saved_bytes, spill_count)?;
                        spill_count += 1;
                        StorageLoc::Stack(disp)
                    }
                    None => StorageLoc::None,
                };
                locs.push(loc);
            }

            let max_stack_call_args = compute_max_stack_call_args(module, arena, abi);
            let call_area = align_up_16(abi.shadow_space_bytes() + max_stack_call_args * 8);
            // Keep RSP 16-byte aligned below saved RBP (`saved_bytes + sub_rsp` is a multiple of 16)
            // and keep `[rsp .. rsp + call_area)` disjoint from `[rbp - saved_bytes - spill_count * 8 .. rbp)`.
            let total_below_rbp = align_up_16(saved_bytes + spill_count * 8 + call_area);
            let sub_rsp = total_below_rbp.saturating_sub(saved_bytes);
            let sub_rsp_i32 = i32::try_from(sub_rsp)
                .map_err(|_| String::from("function stack frame too large"))?;
            return Ok(Self {
                locs,
                saved_regs,
                sub_rsp_i32,
            });
        }

        // Leaf function: prefer George & Appel IRC coalesced assignments whenever IRC
        // places at least as many values in hardware registers as linear-scan, saving
        // and restoring `used_callee_saved` in the prologue/epilogue.
        let use_irc = irc_plan.register_assigned >= linear_plan.register_assigned;
        let (plan_locations, plan_callee_saved): (&[Option<Location>], &[u8]) = if use_irc {
            (&irc_plan.locations, &irc_plan.used_callee_saved)
        } else {
            (&linear_plan.locations, &linear_plan.used_callee_saved)
        };

        let arg_regs = abi.arg_regs();
        let has_r8_r9_param = arena.nodes.iter().any(|n| {
            n.opcode() == Some(OpCode::Param)
                && arg_regs
                    .get(n.a as usize)
                    .is_some_and(|&r| matches!(r, Reg::R8 | Reg::R9))
        });

        let saved_regs: Vec<Reg> = plan_callee_saved
            .iter()
            .filter_map(|&enc| reg_from_enc(enc))
            .collect();
        let saved_bytes = saved_regs.len() * 8;

        let mut locs = Vec::with_capacity(node_count);
        let mut spill_count = 0usize;
        for idx in 0..node_count {
            let loc = match plan_locations.get(idx).copied().flatten() {
                Some(Location::Reg(enc)) => match reg_from_enc(enc) {
                    Some(reg) if !(has_r8_r9_param && matches!(reg, Reg::R8 | Reg::R9)) => {
                        StorageLoc::Reg(reg)
                    }
                    _ => {
                        let disp = spill_slot_disp(saved_bytes, spill_count)?;
                        spill_count += 1;
                        StorageLoc::Stack(disp)
                    }
                },
                Some(Location::SpillSlot(_)) => {
                    let disp = spill_slot_disp(saved_bytes, spill_count)?;
                    spill_count += 1;
                    StorageLoc::Stack(disp)
                }
                None => StorageLoc::None,
            };
            locs.push(loc);
        }

        // Keep RSP 16-byte aligned below saved RBP: `saved_bytes + sub_rsp` is a multiple of 16.
        let total_below_rbp = align_up_16(saved_bytes + spill_count * 8);
        let sub_rsp = total_below_rbp.saturating_sub(saved_bytes);
        let sub_rsp_i32 =
            i32::try_from(sub_rsp).map_err(|_| String::from("function stack frame too large"))?;

        Ok(Self {
            locs,
            saved_regs,
            sub_rsp_i32,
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
            StorageLoc::Stack(_) | StorageLoc::None => None,
        }
    }
}

fn emit_epilogue(asm: &mut X86Asm, saved_regs: &[Reg], sub_rsp_i32: i32) {
    if saved_regs.is_empty() {
        asm.mov_rr(Reg::Rsp, Reg::Rbp);
    } else {
        if sub_rsp_i32 > 0 {
            asm.add_ri32(Reg::Rsp, sub_rsp_i32);
        }
        for &reg in saved_regs.iter().rev() {
            asm.pop(reg);
        }
    }
    asm.pop(Reg::Rbp);
    asm.ret();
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

    // Deterministic Sea-of-Nodes Global Code Motion scheduling sanity check.
    let gcm_plan = run_gcm(arena);
    if !verify_gcm_dominance_soundness(arena, &gcm_plan) {
        return Err(format!(
            "UpqFunctionArena fn_def_id={} failed GCM dominance soundness check",
            arena.fn_def_id
        ));
    }

    let node_count = arena.nodes.len();
    let storage = FnStorage::build(module, arena, abi)?;

    // Function prologue (16-byte aligned RSP after `push rbp` + callee-saved pushes + `sub rsp`).
    asm.bind_label(fn_label);
    asm.endbr64();
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    for &reg in &storage.saved_regs {
        asm.push(reg);
    }
    if storage.sub_rsp_i32 > 0 {
        asm.sub_ri32(Reg::Rsp, storage.sub_rsp_i32);
    }

    let block_count = arena.block_spans.len();
    let mut block_labels = Vec::with_capacity(block_count);
    for _ in 0..block_count {
        block_labels.push(asm.new_label());
    }

    if block_count == 0 {
        for node_idx in 0..node_count {
            lower_node(
                asm,
                module,
                arena,
                abi,
                node_idx,
                None,
                None,
                &storage,
                &block_labels,
                fn_labels,
                print_i64_label,
                trap_label,
            )?;
        }
    } else {
        // Emit basic blocks in Pettis-Hansen hot-chain order (sinking cold trap blocks to tail)
        // and elide redundant fall-through jumps targeting the immediately following block.
        let layout = plan_pettis_hansen_layout(arena);
        for (pos, &block_raw) in layout.ordered_blocks.iter().enumerate() {
            let block_idx = block_raw as usize;
            let span = arena.block_spans[block_idx];
            let next_block = layout.ordered_blocks.get(pos + 1).map(|&b| b as usize);
            asm.bind_label(block_labels[block_idx]);
            let start = span.node_start as usize;
            let end = start + (span.node_len as usize);
            for node_idx in start..end {
                let fallthrough_block = if node_idx + 1 == end {
                    next_block
                } else {
                    None
                };
                lower_node(
                    asm,
                    module,
                    arena,
                    abi,
                    node_idx,
                    Some(block_raw),
                    fallthrough_block,
                    &storage,
                    &block_labels,
                    fn_labels,
                    print_i64_label,
                    trap_label,
                )?;
            }
        }
    }

    // Defensive epilogue in case the last block had no explicit Return terminator.
    asm.xor_rr(Reg::Rax, Reg::Rax);
    emit_epilogue(asm, &storage.saved_regs, storage.sub_rsp_i32);

    Ok(())
}

fn compute_max_stack_call_args(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    abi: X86Abi,
) -> usize {
    let reg_cap = abi.arg_regs().len();
    let mut max_stack = 0usize;
    for node in &arena.nodes {
        if matches!(node.opcode(), Some(OpCode::Call | OpCode::TailCall)) {
            let arg_count = match node.meta_decoded().operand_enc() {
                OperandEnc::ExtSlice => node.c as usize,
                _ => {
                    let callee_id = u64::from(node.a);
                    module
                        .find_sig_by_id(callee_id)
                        .map_or(2, |sig| sig.param_count as usize)
                }
            };
            max_stack = max_stack.max(arg_count.saturating_sub(reg_cap));
        }
    }
    max_stack
}

/// Emits phi-node copies along the CFG edge `from_block -> target_block`.
fn emit_phi_copies_for_edge(
    asm: &mut X86Asm,
    arena: &UpqFunctionArena,
    from_block: Option<u32>,
    target_block: usize,
    storage: &FnStorage,
) -> Result<(), String> {
    let Some(pred_raw) = from_block else {
        return Ok(());
    };
    let Some(span) = arena.block_spans.get(target_block) else {
        return Ok(());
    };
    let start = span.node_start as usize;
    let end = start + (span.node_len as usize);
    let mut copies: Vec<(usize, u32)> = Vec::new();
    for node_idx in start..end {
        let node = arena.nodes[node_idx];
        if node.opcode() != Some(OpCode::Phi) {
            break;
        }
        if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
            && let Some(pairs) = arena.ext_slice(node.a, node.b)
        {
            for chunk in pairs.as_chunks::<2>().0 {
                if chunk[0] == pred_raw {
                    let src_raw = chunk[1];
                    if (src_raw as usize) < arena.nodes.len() {
                        copies.push((node_idx, src_raw));
                    }
                }
            }
        }
    }

    if copies.is_empty() {
        return Ok(());
    }

    if copies.len() == 1 {
        let (dst_idx, src_raw) = copies[0];
        if let Some(dst_reg) = storage.reg_of(dst_idx) {
            load_operand(asm, arena, src_raw, dst_reg, storage)?;
        } else {
            load_operand(asm, arena, src_raw, Reg::Rax, storage)?;
            store_result(asm, dst_idx, Reg::Rax, storage);
        }
        return Ok(());
    }

    // Multiple phi copies on the same edge: stage via push/pop for exact parallel-copy semantics.
    for &(_, src_raw) in &copies {
        if let Some(src_reg) = storage.reg_of(src_raw as usize) {
            asm.push(src_reg);
        } else {
            load_operand(asm, arena, src_raw, Reg::Rax, storage)?;
            asm.push(Reg::Rax);
        }
    }
    for &(dst_idx, _) in copies.iter().rev() {
        if let Some(dst_reg) = storage.reg_of(dst_idx) {
            asm.pop(dst_reg);
        } else {
            asm.pop(Reg::Rax);
            store_result(asm, dst_idx, Reg::Rax, storage);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn lower_node(
    asm: &mut X86Asm,
    module: &UpqModule,
    arena: &UpqFunctionArena,
    abi: X86Abi,
    node_idx: usize,
    cur_block: Option<u32>,
    fallthrough_block: Option<usize>,
    storage: &FnStorage,
    block_labels: &[LabelId],
    fn_labels: &BTreeMap<u64, LabelId>,
    print_i64_label: LabelId,
    trap_label: LabelId,
) -> Result<(), String> {
    let node = arena.nodes[node_idx];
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
        | OpCode::Drop
        | OpCode::Fence => {}

        OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
            if let Some(dst_reg) = storage.reg_of(node_idx) {
                asm.xor_rr(dst_reg, dst_reg);
            } else {
                asm.xor_rr(Reg::Rax, Reg::Rax);
                store_result(asm, node_idx, Reg::Rax, storage);
            }
        }

        OpCode::Param => {
            let param_idx = node.a as usize;
            let arg_regs = abi.arg_regs();
            if param_idx < arg_regs.len() {
                store_result(asm, node_idx, arg_regs[param_idx], storage);
            } else {
                // Caller stack arguments sit above saved RBP (8B) + return address (8B)
                // + Win64 shadow space (32B on Win64, 0B on SysV).
                let stack_idx = param_idx - arg_regs.len();
                let caller_disp = 16 + (abi.shadow_space_bytes() as i32) + (stack_idx as i32) * 8;
                if let Some(dst_reg) = storage.reg_of(node_idx) {
                    asm.mov_load_rbp(dst_reg, caller_disp);
                } else {
                    asm.mov_load_rbp(Reg::Rax, caller_disp);
                    store_result(asm, node_idx, Reg::Rax, storage);
                }
            }
        }

        OpCode::ConstInt => {
            let val = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
            if let Some(dst_reg) = storage.reg_of(node_idx) {
                asm.mov_ri64(dst_reg, val);
            } else {
                asm.mov_ri64(Reg::Rax, val);
                store_result(asm, node_idx, Reg::Rax, storage);
            }
        }

        OpCode::ConstBool => {
            let val = i64::from(node.a != 0);
            if let Some(dst_reg) = storage.reg_of(node_idx) {
                asm.mov_ri64(dst_reg, val);
            } else {
                asm.mov_ri64(Reg::Rax, val);
                store_result(asm, node_idx, Reg::Rax, storage);
            }
        }

        OpCode::IAdd => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.add_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::ISub => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.sub_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::IMul => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.imul_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::IDivS | OpCode::IRemS => {
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            let divisor = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            // Mandatory div-by-zero trap check (R-03).
            asm.test_rr(divisor, divisor);
            asm.jcc(Cc::E, trap_label);
            // Guard against i64::MIN / -1 hardware SIGFPE.
            let safe_div = asm.new_label();
            asm.cmp_ri32(divisor, -1);
            asm.jcc(Cc::Ne, safe_div);
            asm.mov_ri64(Reg::Rdx, i64::MIN);
            asm.cmp_rr(Reg::Rax, Reg::Rdx);
            asm.jcc(Cc::E, trap_label);
            asm.bind_label(safe_div);

            asm.cqo();
            asm.idiv_r(divisor);
            let result_reg = if op == OpCode::IDivS {
                Reg::Rax
            } else {
                Reg::Rdx
            };
            store_result(asm, node_idx, result_reg, storage);
        }

        OpCode::IDivU | OpCode::IRemU => {
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            let divisor = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            asm.test_rr(divisor, divisor);
            asm.jcc(Cc::E, trap_label);
            asm.xor_rr(Reg::Rdx, Reg::Rdx);
            asm.div_r(divisor);
            let result_reg = if op == OpCode::IDivU {
                Reg::Rax
            } else {
                Reg::Rdx
            };
            store_result(asm, node_idx, result_reg, storage);
        }

        OpCode::INeg => {
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.neg_r(Reg::Rax);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::BitAnd => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.and_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::BitOr => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.or_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::BitXor => {
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.xor_rr(Reg::Rax, rhs);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::BitNot => {
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.not_r(Reg::Rax);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            load_operand(asm, arena, node.b, Reg::Rcx, storage)?;
            match op {
                OpCode::Shl => asm.shl_cl(Reg::Rax),
                OpCode::ShrU => asm.shr_cl(Reg::Rax),
                OpCode::ShrS => asm.sar_cl(Reg::Rax),
                _ => {}
            }
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::ICmp => {
            let pred = CmpPred::from_u32(node.c)
                .ok_or_else(|| format!("invalid ICmp predicate {} at node {node_idx}", node.c))?;
            let rhs = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            asm.cmp_rr(Reg::Rax, rhs);
            asm.setcc_al(Cc::from_cmp_pred(pred));
            asm.movzx_rax_al();
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::Select | OpCode::CtSelect => {
            load_operand(asm, arena, node.c, Reg::Rax, storage)?;
            let true_reg = operand_reg_or_load(asm, arena, node.b, Reg::Rcx, storage)?;
            let cond_reg = operand_reg_or_load(asm, arena, node.a, Reg::Rdx, storage)?;
            asm.test_rr(cond_reg, cond_reg);
            asm.cmovne_rr(Reg::Rax, true_reg);
            store_result(asm, node_idx, Reg::Rax, storage);
        }

        OpCode::Load
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::Dup => {
            if let Some(dst_reg) = storage.reg_of(node_idx) {
                load_operand(asm, arena, node.a, dst_reg, storage)?;
            } else {
                load_operand(asm, arena, node.a, Reg::Rax, storage)?;
                store_result(asm, node_idx, Reg::Rax, storage);
            }
        }

        OpCode::Store => {
            let target_slot = node.a as usize;
            if target_slot >= arena.nodes.len() {
                return Err(format!("Store target slot {target_slot} out of bounds"));
            }
            load_operand(asm, arena, node.b, Reg::Rax, storage)?;
            store_result(asm, target_slot, Reg::Rax, storage);
        }

        OpCode::Jump => {
            let target_idx = node.a as usize;
            let target_lbl = *block_labels
                .get(target_idx)
                .ok_or_else(|| format!("Jump target block {target_idx} out of bounds"))?;
            emit_phi_copies_for_edge(asm, arena, cur_block, target_idx, storage)?;
            if fallthrough_block != Some(target_idx) {
                asm.jmp(target_lbl);
            }
        }

        OpCode::Branch => {
            let then_idx = node.b as usize;
            let else_idx = node.c as usize;
            let then_lbl = *block_labels
                .get(then_idx)
                .ok_or_else(|| format!("Branch then-block {then_idx} out of bounds"))?;
            let else_lbl = *block_labels
                .get(else_idx)
                .ok_or_else(|| format!("Branch else-block {else_idx} out of bounds"))?;
            let cond_reg = operand_reg_or_load(asm, arena, node.a, Reg::Rax, storage)?;
            asm.test_rr(cond_reg, cond_reg);
            // If phi copies are needed on either edge, emit trampoline edges only when required;
            // elide the trailing unconditional `jmp` whenever an edge falls through directly.
            let then_has_phi = block_has_phi(arena, then_idx);
            let else_has_phi = block_has_phi(arena, else_idx);
            if !then_has_phi && !else_has_phi {
                if fallthrough_block == Some(else_idx) {
                    asm.jcc(Cc::Ne, then_lbl);
                } else if fallthrough_block == Some(then_idx) {
                    asm.jcc(Cc::E, else_lbl);
                } else {
                    asm.jcc(Cc::Ne, then_lbl);
                    asm.jmp(else_lbl);
                }
            } else if fallthrough_block == Some(else_idx) {
                let else_edge = asm.new_label();
                asm.jcc(Cc::E, else_edge);
                emit_phi_copies_for_edge(asm, arena, cur_block, then_idx, storage)?;
                asm.jmp(then_lbl);
                asm.bind_label(else_edge);
                emit_phi_copies_for_edge(asm, arena, cur_block, else_idx, storage)?;
            } else {
                let then_edge = asm.new_label();
                asm.jcc(Cc::Ne, then_edge);
                emit_phi_copies_for_edge(asm, arena, cur_block, else_idx, storage)?;
                asm.jmp(else_lbl);
                asm.bind_label(then_edge);
                emit_phi_copies_for_edge(asm, arena, cur_block, then_idx, storage)?;
                if fallthrough_block != Some(then_idx) {
                    asm.jmp(then_lbl);
                }
            }
        }

        OpCode::Call | OpCode::TailCall => {
            lower_call(
                asm,
                module,
                arena,
                abi,
                node_idx,
                storage,
                fn_labels,
                print_i64_label,
                trap_label,
                op == OpCode::TailCall,
            )?;
        }

        OpCode::Return => {
            if node.a == NodeId::NONE.raw() {
                asm.xor_rr(Reg::Rax, Reg::Rax);
            } else {
                load_operand(asm, arena, node.a, Reg::Rax, storage)?;
            }
            emit_epilogue(asm, &storage.saved_regs, storage.sub_rsp_i32);
        }

        OpCode::Trap | OpCode::Unreachable => {
            asm.ud2();
        }

        OpCode::Assert => {
            let cond_reg = operand_reg_or_load(asm, arena, node.a, Reg::Rax, storage)?;
            asm.test_rr(cond_reg, cond_reg);
            asm.jcc(Cc::E, trap_label);
        }

        other => {
            return Err(format!(
                "unsupported UPQ opcode {} ({:#04x}) in x86-64 lowering at node {node_idx}",
                other.name(),
                other.as_u8()
            ));
        }
    }

    Ok(())
}

fn block_has_phi(arena: &UpqFunctionArena, block_idx: usize) -> bool {
    let Some(span) = arena.block_spans.get(block_idx) else {
        return false;
    };
    if span.node_len == 0 {
        return false;
    }
    arena
        .nodes
        .get(span.node_start as usize)
        .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
}

fn load_operand(
    asm: &mut X86Asm,
    arena: &UpqFunctionArena,
    operand: u32,
    reg: Reg,
    storage: &FnStorage,
) -> Result<(), String> {
    let idx = operand as usize;
    if idx >= arena.nodes.len() {
        return Err(format!(
            "operand NodeId({operand}) out of bounds (node_count={})",
            arena.nodes.len()
        ));
    }
    match storage.loc(idx) {
        StorageLoc::Reg(src) => {
            if src != reg {
                asm.mov_rr(reg, src);
            }
        }
        StorageLoc::Stack(disp) => {
            asm.mov_load_rbp(reg, disp);
        }
        StorageLoc::None => {
            return Err(format!("operand NodeId({operand}) has no assigned storage"));
        }
    }
    Ok(())
}

/// Returns the operand's assigned hardware register directly when register-allocated,
/// otherwise loads it from its stack slot into `scratch` and returns `scratch`.
fn operand_reg_or_load(
    asm: &mut X86Asm,
    arena: &UpqFunctionArena,
    operand: u32,
    scratch: Reg,
    storage: &FnStorage,
) -> Result<Reg, String> {
    let idx = operand as usize;
    if idx >= arena.nodes.len() {
        return Err(format!(
            "operand NodeId({operand}) out of bounds (node_count={})",
            arena.nodes.len()
        ));
    }
    match storage.loc(idx) {
        StorageLoc::Reg(src) => Ok(src),
        StorageLoc::Stack(disp) => {
            asm.mov_load_rbp(scratch, disp);
            Ok(scratch)
        }
        StorageLoc::None => Err(format!("operand NodeId({operand}) has no assigned storage")),
    }
}

fn store_result(asm: &mut X86Asm, node_idx: usize, src: Reg, storage: &FnStorage) {
    match storage.loc(node_idx) {
        StorageLoc::Reg(dst) => {
            if dst != src {
                asm.mov_rr(dst, src);
            }
        }
        StorageLoc::Stack(disp) => {
            asm.mov_store_rbp(disp, src);
        }
        StorageLoc::None => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_call(
    asm: &mut X86Asm,
    module: &UpqModule,
    arena: &UpqFunctionArena,
    abi: X86Abi,
    node_idx: usize,
    storage: &FnStorage,
    fn_labels: &BTreeMap<u64, LabelId>,
    print_i64_label: LabelId,
    trap_label: LabelId,
    is_tail: bool,
) -> Result<(), String> {
    let node = arena.nodes[node_idx];
    let callee_id = u64::from(node.a);

    let target_label = if let Some(&lbl) = fn_labels.get(&callee_id) {
        lbl
    } else if let Some(sig) = module.find_sig_by_id(callee_id) {
        match BuiltinIntrinsic::from_name(&sig.name) {
            Some(BuiltinIntrinsic::PrintI64) => print_i64_label,
            Some(BuiltinIntrinsic::Trap) => trap_label,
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

    let args: Vec<u32> = match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena
            .ext_slice(node.b, node.c)
            .ok_or_else(|| {
                format!(
                    "Call ext_operands slice ({}, {}) out of bounds",
                    node.b, node.c
                )
            })?
            .to_vec(),
        _ => {
            let expected = module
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

    let arg_regs = abi.arg_regs();
    let shadow = abi.shadow_space_bytes() as i32;

    // Place overflow stack arguments first using RAX as scratch.
    for (i, &arg_id) in args.iter().enumerate().skip(arg_regs.len()) {
        let stack_off = shadow + ((i - arg_regs.len()) as i32) * 8;
        load_operand(asm, arena, arg_id, Reg::Rax, storage)?;
        asm.mov_store_rsp(stack_off, Reg::Rax);
    }

    // Load register arguments directly from local RBP slots.
    for (i, &arg_id) in args.iter().enumerate().take(arg_regs.len()) {
        load_operand(asm, arena, arg_id, arg_regs[i], storage)?;
    }

    asm.call(target_label);
    store_result(asm, node_idx, Reg::Rax, storage);

    if is_tail {
        emit_epilogue(asm, &storage.saved_regs, storage.sub_rsp_i32);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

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
        assert_eq!(img.code[4], 0x55); // push rbp
        assert_eq!(&img.code[5..8], &[0x48, 0x89, 0xE5]); // mov rbp, rsp
        assert_eq!(*img.code.last().expect("non-empty code"), 0xC3); // ret
        assert!(img.iat_fixups.is_empty());
    }

    #[test]
    fn compile_win64_records_all_three_iat_fixup_slots() {
        let mut module = UpqModule::new("win64_demo");
        module.intern_default_types();

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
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

        let img = compile_upq_module_x86_64(&module, X86Abi::Win64).expect("win64 codegen");
        assert_eq!(img.entry_offset, 0);
        let slots: Vec<u8> = img.iat_fixups.iter().map(|&(_, s)| s).collect();
        assert!(slots.contains(&IAT_SLOT_EXIT_PROCESS));
        assert!(slots.contains(&IAT_SLOT_GET_STD_HANDLE));
        assert!(slots.contains(&IAT_SLOT_WRITE_FILE));
    }

    #[test]
    fn leaf_regalloc_and_pettis_hansen_fallthrough_elision() {
        let pure_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // 1. Leaf arithmetic function: verify linear-scan callee-saved register allocation
        //    and compact code emission (far smaller than stack-slot-only lowering).
        let mut arith_cfg = CfgBuilder::new();
        let entry = arith_cfg.new_block();
        arith_cfg.switch_to_block(entry);
        let c1 = arith_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                10,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c2 = arith_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                20,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let s1 = arith_cfg.emit(
            UpqNode::new(OpCode::IAdd, pure_meta, pure_flags, c1.raw(), c2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c3 = arith_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                30,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c4 = arith_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                5,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let s2 = arith_cfg.emit(
            UpqNode::new(OpCode::ISub, pure_meta, pure_flags, c3.raw(), c4.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let prod = arith_cfg.emit(
            UpqNode::new(OpCode::IMul, pure_meta, pure_flags, s1.raw(), s2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c5 = arith_cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                pure_flags,
                7,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let total = arith_cfg.emit(
            UpqNode::new(OpCode::IAdd, pure_meta, pure_flags, prod.raw(), c5.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        arith_cfg.emit(
            UpqNode::new(OpCode::Return, term_meta, term_flags, total.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let arith_arena = arith_cfg.finish(1, 1);

        let reg_plan = allocate_registers(&arith_arena);
        assert!(reg_plan.register_assigned > 0);
        assert_eq!(reg_plan.register_assigned, reg_plan.total_values);
        assert!(!reg_plan.used_callee_saved.is_empty());
        assert_eq!(reg_plan.spill_slots, 0);

        let mut arith_mod = UpqModule::new("leaf_arith");
        arith_mod.intern_default_types();
        arith_mod.fn_sigs.push(IrFnSig {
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
        arith_mod.functions.push(arith_arena.clone());
        arith_mod.entry_fn_id = Some(1);

        let mut arith_asm = X86Asm::new();
        let fn_lbl = arith_asm.new_label();
        let print_lbl = arith_asm.new_label();
        let trap_lbl = arith_asm.new_label();
        let mut fn_labels = BTreeMap::new();
        fn_labels.insert(1, fn_lbl);
        lower_function(
            &mut arith_asm,
            &arith_mod,
            &arith_arena,
            X86Abi::SysV,
            fn_lbl,
            &fn_labels,
            print_lbl,
            trap_lbl,
        )
        .expect("leaf arithmetic lowering must succeed");
        arith_asm.bind_label(print_lbl);
        arith_asm.bind_label(trap_lbl);
        let arith_img = arith_asm.finish(0).expect("fixups must resolve");
        // Callee-saved RBX push (0x53) / pop (0x5B) emitted, and compact register-allocated code
        // (stack-slot lowering of 5 constants + 4 binops exceeds 190 bytes).
        assert!(arith_img.code.contains(&0x53));
        assert!(arith_img.code.contains(&0x5B));
        assert!(
            arith_img.code.len() < 160,
            "expected compact register-allocated leaf code, got {} bytes",
            arith_img.code.len()
        );

        // 2. Pettis-Hansen layout: cold trap block (b1) sits between b0 and hot chain (b2 -> b3).
        //    Verify b1 is sunk to tail and redundant fall-through `jmp`s on b0->b2 and b2->b3 are elided.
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

        let mut ph_mod = UpqModule::new("pettis_hansen_demo");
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

        let mut ph_asm = X86Asm::new();
        let ph_fn_lbl = ph_asm.new_label();
        let ph_print_lbl = ph_asm.new_label();
        let ph_trap_lbl = ph_asm.new_label();
        let mut ph_fn_labels = BTreeMap::new();
        ph_fn_labels.insert(2, ph_fn_lbl);
        lower_function(
            &mut ph_asm,
            &ph_mod,
            &ph_arena,
            X86Abi::SysV,
            ph_fn_lbl,
            &ph_fn_labels,
            ph_print_lbl,
            ph_trap_lbl,
        )
        .expect("Pettis-Hansen lowering must succeed");

        // Only the single conditional branch to the cold trap block remains;
        // both fall-through jumps (b0->b2_hot and b2_hot->b3_exit) were elided.
        assert_eq!(ph_asm.fixups.len(), 1);
        ph_asm.bind_label(ph_print_lbl);
        ph_asm.bind_label(ph_trap_lbl);
        let ph_img = ph_asm.finish(0).expect("fixups must resolve");

        // Cold `ud2` (`0F 0B`) must be emitted AFTER the hot `ret` (`C3`) of `b3_exit`.
        let hot_ret_pos = ph_img
            .code
            .iter()
            .position(|&b| b == 0xC3)
            .expect("hot return must be emitted");
        let cold_ud2_pos = ph_img
            .code
            .windows(2)
            .position(|w| w == [0x0F, 0x0B])
            .expect("cold trap ud2 must be emitted");
        assert!(
            cold_ud2_pos > hot_ret_pos,
            "cold trap ud2 at {cold_ud2_pos} must appear after hot ret at {hot_ret_pos}"
        );
    }

    #[test]
    fn non_leaf_irc_callee_saved_regalloc_and_stack_alignment() {
        let pure_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let pure_flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // Callee: helper(x: i64) -> i64 { x + 1 }
        let mut helper_cfg = CfgBuilder::new();
        let h_entry = helper_cfg.new_block();
        helper_cfg.switch_to_block(h_entry);
        let hx = helper_cfg.emit(
            UpqNode::new(OpCode::Param, pure_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let h1 = helper_cfg.emit(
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
        let hsum = helper_cfg.emit(
            UpqNode::new(OpCode::IAdd, pure_meta, pure_flags, hx.raw(), h1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        helper_cfg.emit(
            UpqNode::new(OpCode::Return, term_meta, term_flags, hsum.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let helper_arena = helper_cfg.finish(2, 1);

        // Non-leaf caller: caller(a: i64, b: i64) -> i64 { helper(a) + a + b }
        // Both `a` and `b` stay live across `Call(helper, a)` and must be placed
        // in callee-saved IRC registers (`Rbx`/`R12`..`R15`).
        let mut caller_cfg = CfgBuilder::new();
        let c_entry = caller_cfg.new_block();
        caller_cfg.switch_to_block(c_entry);
        let p0 = caller_cfg.emit(
            UpqNode::new(OpCode::Param, pure_meta, pure_flags, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = caller_cfg.emit(
            UpqNode::new(OpCode::Param, pure_meta, pure_flags, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call_res = caller_cfg.emit(
            UpqNode::new(
                OpCode::Call,
                pure_meta,
                NodeFlags::EMPTY,
                2,
                p0.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum1 = caller_cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                pure_meta,
                pure_flags,
                call_res.raw(),
                p0.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum2 = caller_cfg.emit(
            UpqNode::new(OpCode::IAdd, pure_meta, pure_flags, sum1.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        caller_cfg.emit(
            UpqNode::new(OpCode::Return, term_meta, term_flags, sum2.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let caller_arena = caller_cfg.finish(1, 1);

        let gcm_plan = run_gcm(&caller_arena);
        assert!(verify_gcm_dominance_soundness(&caller_arena, &gcm_plan));

        let mut module = UpqModule::new("non_leaf_irc");
        module.intern_default_types();
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("main"),
            param_count: 2,
            param_types: vec![TY_I64, TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("helper"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(caller_arena.clone());
        module.functions.push(helper_arena);
        module.entry_fn_id = Some(1);

        for abi in [X86Abi::SysV, X86Abi::Win64] {
            let storage = FnStorage::build(&module, &caller_arena, abi)
                .expect("non-leaf FnStorage build must succeed");
            assert!(
                !storage.saved_regs.is_empty(),
                "non-leaf function must allocate callee-saved IRC registers"
            );
            assert!(
                storage.saved_regs.iter().all(|&r| is_callee_saved_reg(r)),
                "non-leaf saved_regs must only contain callee-saved registers"
            );
            for node_id in [p0, p1, call_res] {
                let reg = storage
                    .reg_of(node_id.raw() as usize)
                    .expect("live-across-call value must reside in a callee-saved register");
                assert!(
                    is_callee_saved_reg(reg),
                    "expected callee-saved register for node {}, got {reg:?}",
                    node_id.raw()
                );
            }

            let sub_rsp = usize::try_from(storage.sub_rsp_i32).expect("non-negative sub_rsp");
            let total_below_rbp = storage.saved_regs.len() * 8 + sub_rsp;
            assert_eq!(
                total_below_rbp % 16,
                0,
                "stack frame below saved RBP must remain 16-byte aligned (got {total_below_rbp})"
            );
            if abi == X86Abi::Win64 {
                assert!(
                    sub_rsp >= 32,
                    "Win64 non-leaf frame must reserve 32-byte shadow space (got {sub_rsp})"
                );
            }

            let img = compile_upq_module_x86_64(&module, abi)
                .expect("non-leaf module compilation must succeed");
            // Callee-saved RBX push (0x53) / pop (0x5B) must be emitted in prologue/epilogue.
            assert!(img.code.contains(&0x53));
            assert!(img.code.contains(&0x5B));
        }
    }
}
