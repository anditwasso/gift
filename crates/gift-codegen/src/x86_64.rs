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
    (ri32: $($name:ident => $ext:expr;)*) => {
        $(pub fn $name(&mut self, dst: Reg, imm: i32) { self.emit_ri32($ext, dst, imm); })*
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
    fn emit_ri32(&mut self, ext: u8, dst: Reg, imm: i32) {
        self.emit_ext_r(0x81, ext, dst);
        self.code.extend_from_slice(&imm.to_le_bytes());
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
        mov_rr => 0x89;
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

    def_x86_ops!(ri32:
        add_ri32 => 0;
        sub_ri32 => 5;
        cmp_ri32 => 7;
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

    /// `mov dst, imm64` (64-bit immediate load).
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
        Ok(CompiledX86Image { code: self.code, entry_offset, iat_fixups: self.iat_fixups })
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
            asm.sub_ri32(Reg::Rsp, 40);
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
    asm.sub_ri32(Reg::Rsp, 96);
    asm.mov_rr(Reg::Rax, match abi { X86Abi::SysV => Reg::Rdi, X86Abi::Win64 => Reg::Rcx });

    // Trailing '\n' at [rsp + 79]; R8 is backward write cursor.
    asm.lea_rsp(Reg::R8, 79);
    asm.mov_ri32_u(Reg::R9, u32::from(b'\n'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);

    // Track sign in R11; negate if < 0 (negating i64::MIN yields 2^63 for unsigned div).
    let non_neg = asm.new_label();
    asm.xor_rr(Reg::R11, Reg::R11);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ge, non_neg);
    asm.mov_ri32_u(Reg::R11, 1);
    asm.neg_r(Reg::Rax);
    asm.bind_label(non_neg);

    let digit_loop = asm.new_label();
    asm.mov_ri32_u(Reg::R10, 10);
    asm.bind_label(digit_loop);
    asm.xor_rr(Reg::Rdx, Reg::Rdx);
    asm.div_r(Reg::R10);
    asm.add_ri32(Reg::Rdx, i32::from(b'0'));
    asm.sub_ri32(Reg::R8, 1);
    asm.mov_store_u8_ind(Reg::R8, Reg::Rdx);
    asm.test_rr(Reg::Rax, Reg::Rax);
    asm.jcc(Cc::Ne, digit_loop);

    let sign_done = asm.new_label();
    asm.test_rr(Reg::R11, Reg::R11);
    asm.jcc(Cc::E, sign_done);
    asm.sub_ri32(Reg::R8, 1);
    asm.mov_ri32_u(Reg::R9, u32::from(b'-'));
    asm.mov_store_u8_ind(Reg::R8, Reg::R9);
    asm.bind_label(sign_done);

    asm.lea_rsp(Reg::R9, 80);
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
            asm.mov_ri64(Reg::Rcx, -11); // STD_OUTPUT_HANDLE
            asm.call_rip_rel32(IAT_SLOT_GET_STD_HANDLE);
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

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum StorageLoc { Reg(Reg), Stack(i32), None }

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
            matches!(n.opcode(), Some(OpCode::Call | OpCode::TailCall | OpCode::CallIndirect))
        });

        let use_irc = !is_leaf || irc_plan.register_assigned >= linear_plan.register_assigned;
        let (plan_locations, plan_callee_saved): (&[Option<Location>], &[u8]) = if use_irc {
            (&irc_plan.locations, &irc_plan.used_callee_saved)
        } else {
            (&linear_plan.locations, &linear_plan.used_callee_saved)
        };

        let arg_regs = abi.arg_regs();
        let has_r8_r9_param = is_leaf
            && arena.nodes.iter().any(|n| {
                n.opcode() == Some(OpCode::Param)
                    && arg_regs.get(n.a as usize).is_some_and(|&r| matches!(r, Reg::R8 | Reg::R9))
            });

        let saved_regs: Vec<Reg> = plan_callee_saved
            .iter()
            .filter_map(|&enc| reg_from_enc(enc))
            .filter(|&reg| is_leaf || is_callee_saved_reg(reg))
            .collect();
        let saved_bytes = saved_regs.len() * 8;
        let reg_allowed = |reg: Reg| {
            if is_leaf { !(has_r8_r9_param && matches!(reg, Reg::R8 | Reg::R9)) }
            else { is_callee_saved_reg(reg) }
        };

        let mut locs = Vec::with_capacity(node_count);
        let mut spill_count = 0usize;
        for idx in 0..node_count {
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
        let total_below_rbp = align_up_16(saved_bytes + spill_count * 8 + call_area);
        let sub_rsp = total_below_rbp.saturating_sub(saved_bytes);
        let sub_rsp_i32 =
            i32::try_from(sub_rsp).map_err(|_| String::from("function stack frame too large"))?;

        Ok(Self { locs, saved_regs, sub_rsp_i32 })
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

struct LowerCtx<'a> {
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    abi: X86Abi,
    storage: &'a FnStorage,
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
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    for &reg in &storage.saved_regs {
        asm.push(reg);
    }
    if storage.sub_rsp_i32 > 0 {
        asm.sub_ri32(Reg::Rsp, storage.sub_rsp_i32);
    }

    let block_count = arena.block_spans.len();
    let block_labels: Vec<LabelId> = (0..block_count).map(|_| asm.new_label()).collect();
    let ctx = LowerCtx {
        module, arena, abi, storage: &storage, block_labels: &block_labels,
        fn_labels, print_i64_label, trap_label,
    };

    if block_count == 0 {
        for node_idx in 0..arena.nodes.len() {
            ctx.lower_node(asm, node_idx, None, None)?;
        }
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
    }

    asm.xor_rr(Reg::Rax, Reg::Rax);
    emit_epilogue(asm, &storage.saved_regs, storage.sub_rsp_i32);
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
        match self.resolve_operand(operand)? {
            StorageLoc::Reg(src) if src != reg => asm.mov_rr(reg, src),
            StorageLoc::Stack(disp) => asm.mov_load_rbp(reg, disp),
            StorageLoc::Reg(_) | StorageLoc::None => {}
        }
        Ok(())
    }

    fn operand_reg_or_load(&self, asm: &mut X86Asm, operand: u32, scratch: Reg) -> Result<Reg, String> {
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
        let node = self.arena.nodes[node_idx];
        let op = node
            .opcode()
            .ok_or_else(|| format!("invalid UPQ opcode {:#04x} at node {node_idx}", node.op))?;

        match op {
            OpCode::Nop | OpCode::Phi | OpCode::Assume | OpCode::ProofWitness
            | OpCode::GhostEval | OpCode::CostTick | OpCode::PotentialShift
            | OpCode::EndLoan | OpCode::Drop | OpCode::Fence => {}

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                self.emit_into(asm, node_idx, |a, dst| a.xor_rr(dst, dst));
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
                self.emit_into(asm, node_idx, |a, dst| a.mov_ri64(dst, val));
            }

            OpCode::IAdd | OpCode::ISub | OpCode::IMul
            | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => {
                let rhs = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                self.load_operand(asm, node.a, Reg::Rax)?;
                match op {
                    OpCode::IAdd => asm.add_rr(Reg::Rax, rhs),
                    OpCode::ISub => asm.sub_rr(Reg::Rax, rhs),
                    OpCode::IMul => asm.imul_rr(Reg::Rax, rhs),
                    OpCode::BitAnd => asm.and_rr(Reg::Rax, rhs),
                    OpCode::BitOr => asm.or_rr(Reg::Rax, rhs),
                    _ => asm.xor_rr(Reg::Rax, rhs),
                }
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::IDivS | OpCode::IRemS | OpCode::IDivU | OpCode::IRemU => {
                let signed = matches!(op, OpCode::IDivS | OpCode::IRemS);
                self.load_operand(asm, node.a, Reg::Rax)?;
                let divisor = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                asm.test_rr(divisor, divisor);
                asm.jcc(Cc::E, self.trap_label);
                if signed {
                    let safe_div = asm.new_label();
                    asm.cmp_ri32(divisor, -1);
                    asm.jcc(Cc::Ne, safe_div);
                    asm.mov_ri64(Reg::Rdx, i64::MIN);
                    asm.cmp_rr(Reg::Rax, Reg::Rdx);
                    asm.jcc(Cc::E, self.trap_label);
                    asm.bind_label(safe_div);
                    asm.cqo();
                    asm.idiv_r(divisor);
                } else {
                    asm.xor_rr(Reg::Rdx, Reg::Rdx);
                    asm.div_r(divisor);
                }
                let res = if matches!(op, OpCode::IDivS | OpCode::IDivU) { Reg::Rax } else { Reg::Rdx };
                self.store_result(asm, node_idx, res);
            }

            OpCode::INeg | OpCode::BitNot => {
                self.load_operand(asm, node.a, Reg::Rax)?;
                if op == OpCode::INeg { asm.neg_r(Reg::Rax); } else { asm.not_r(Reg::Rax); }
                self.store_result(asm, node_idx, Reg::Rax);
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
                let rhs = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                self.load_operand(asm, node.a, Reg::Rax)?;
                asm.cmp_rr(Reg::Rax, rhs);
                asm.setcc_al(Cc::from_cmp_pred(pred));
                asm.movzx_rax_al();
                self.store_result(asm, node_idx, Reg::Rax);
            }

            OpCode::Select | OpCode::CtSelect => {
                self.load_operand(asm, node.c, Reg::Rax)?;
                let true_reg = self.operand_reg_or_load(asm, node.b, Reg::Rcx)?;
                let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rdx)?;
                asm.test_rr(cond_reg, cond_reg);
                asm.cmovne_rr(Reg::Rax, true_reg);
                self.store_result(asm, node_idx, Reg::Rax);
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
                let cond_reg = self.operand_reg_or_load(asm, node.a, Reg::Rax)?;
                asm.test_rr(cond_reg, cond_reg);
                let has_phi = self.block_has_phi(then_idx) || self.block_has_phi(else_idx);
                if !has_phi {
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
                    self.emit_phi_copies(asm, cur_block, then_idx)?;
                    asm.jmp(then_lbl);
                    asm.bind_label(else_edge);
                    self.emit_phi_copies(asm, cur_block, else_idx)?;
                } else {
                    let then_edge = asm.new_label();
                    asm.jcc(Cc::Ne, then_edge);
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
                    asm.xor_rr(Reg::Rax, Reg::Rax);
                } else {
                    self.load_operand(asm, node.a, Reg::Rax)?;
                }
                emit_epilogue(asm, &self.storage.saved_regs, self.storage.sub_rsp_i32);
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
            emit_epilogue(asm, &self.storage.saved_regs, self.storage.sub_rsp_i32);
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
}
