//! Real native SIMD machine-code emitter for x86-64 (SSE2 / AVX2 VEX-encoded)
//! and AArch64 (NEON 128-bit Advanced SIMD), plus direct SLP lowering bridges
//! consuming [`gift_ir::polyhedral_vec::SlpPack`] plans.
//!
//! - **x86-64 (`X86SimdAsm`)**: emits hardware-exact 2-byte (`C5`) and 3-byte
//!   (`C4`) VEX-encoded 256-bit AVX2 instructions (`vpaddq`, `vpsubq`, `vpaddd`,
//!   `vpmulld`, `vpand`, `vpor`, `vpxor`, `vmovdqu` load/store, `vzeroupper`)
//!   as well as 128-bit legacy SSE2 fallback instructions (`paddq`, `psubq`,
//!   `pand`, `por`, `pxor`, plus 128-bit `pmulld`).
//! - **AArch64 (`A64NeonAsm`)**: emits hardware-exact 32-bit little-endian
//!   ARMv8-A NEON 128-bit vector instructions (`add_2d`, `sub_2d`, `add_4s`,
//!   `sub_4s`, `mul_4s`, `and_16b`, `orr_16b`, `eor_16b`, `ld1_2d`, `st1_2d`).
//! - **SLP Pack Lowering Bridge**: lowers [`SlpPack`] vectors produced by
//!   [`gift_ir::polyhedral_vec::plan_slp_vectorization`] directly into native
//!   x86-64 AVX2/SSE2 (`emit_slp_packs_x86_avx2`) and AArch64 NEON
//!   (`emit_slp_packs_a64_neon`) machine code bytes.
//!
//! Zero external crates (`std` only); `#![forbid(unsafe_code)]` inherited from
//! crate root; strictly deterministic (`BTreeMap`/`Vec` only).

use std::collections::BTreeMap;

use gift_ir::polyhedral_vec::{SlpPack, SlpWidth};
use gift_ir::upq::{NodeId, OpCode};

use crate::x86_64::Reg;

// ============================================================================
// 1. x86-64 AVX2 (VEX 2-byte / 3-byte) & SSE2 Vector Emitter
// ============================================================================

/// 256-bit x86-64 AVX2 vector register (`ymm0..=ymm15`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct YmmReg(pub u8);

impl YmmReg {
    /// Constructs a validated `YmmReg` in `0..=15` (masked to 4 bits).
    #[must_use]
    pub const fn new(idx: u8) -> Self {
        Self(idx & 0x0F)
    }

    /// Returns the 4-bit hardware register encoding (`0..=15`).
    #[must_use]
    pub const fn idx(self) -> u8 {
        self.0 & 0x0F
    }

    /// Returns the low 3 bits of the hardware register encoding (`0..=7`).
    #[must_use]
    pub const fn low3(self) -> u8 {
        self.0 & 0x07
    }

    /// Returns `true` if this register is in the extended bank (`ymm8..=ymm15`).
    #[must_use]
    pub const fn is_ext(self) -> bool {
        (self.0 & 0x0F) >= 8
    }
}

/// 128-bit x86-64 SSE2 vector register (`xmm0..=xmm15`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct XmmReg(pub u8);

impl XmmReg {
    /// Constructs a validated `XmmReg` in `0..=15` (masked to 4 bits).
    #[must_use]
    pub const fn new(idx: u8) -> Self {
        Self(idx & 0x0F)
    }

    /// Returns the 4-bit hardware register encoding (`0..=15`).
    #[must_use]
    pub const fn idx(self) -> u8 {
        self.0 & 0x0F
    }

    /// Returns the low 3 bits of the hardware register encoding (`0..=7`).
    #[must_use]
    pub const fn low3(self) -> u8 {
        self.0 & 0x07
    }

    /// Returns `true` if this register is in the extended bank (`xmm8..=xmm15`).
    #[must_use]
    pub const fn is_ext(self) -> bool {
        (self.0 & 0x0F) >= 8
    }
}

/// VEX `mmmmm` opcode map selector.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum VexMap {
    /// Leading `0F` opcode map (`mmmmm = 0b00001`).
    Of = 0x01,
    /// Leading `0F 38` opcode map (`mmmmm = 0b00010`).
    Of38 = 0x02,
}

/// VEX `pp` implied mandatory legacy prefix.
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum VexPp {
    /// No implied prefix (`pp = 0b00`).
    None = 0x00,
    /// Implied `0x66` prefix (`pp = 0b01`).
    P66 = 0x01,
    /// Implied `0xF3` prefix (`pp = 0b10`).
    PF3 = 0x02,
}

/// Real x86-64 native SIMD machine-code emitter supporting 256-bit AVX2
/// (2-byte `C5` and 3-byte `C4` VEX prefixes) and 128-bit SSE2 encodings.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct X86SimdAsm {
    buf: Vec<u8>,
}

impl X86SimdAsm {
    /// Creates an empty x86-64 SIMD instruction buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Returns the emitted byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Consumes the emitter and returns the emitted machine-code bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Returns the number of emitted bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Returns `true` if no bytes have been emitted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Emits a minimal VEX prefix (2-byte `0xC5` when eligible, otherwise 3-byte `0xC4`).
    fn emit_vex(
        &mut self,
        map: VexMap,
        pp: VexPp,
        l_256: bool,
        w: bool,
        reg_ext: bool,
        rm_ext: bool,
        vvvv_reg: Option<u8>,
    ) {
        let r_inv = u8::from(!reg_ext);
        let x_inv = 1u8;
        let b_inv = u8::from(!rm_ext);
        let vvvv = match vvvv_reg {
            Some(idx) => (!idx) & 0x0F,
            None => 0x0F,
        };
        let l_bit = u8::from(l_256);
        let pp_bits = pp as u8;

        let can_use_2byte = matches!(map, VexMap::Of) && !w && !rm_ext;
        if can_use_2byte {
            self.buf.push(0xC5);
            self.buf
                .push((r_inv << 7) | (vvvv << 3) | (l_bit << 2) | pp_bits);
        } else {
            let w_bit = u8::from(w);
            self.buf.push(0xC4);
            self.buf
                .push((r_inv << 7) | (x_inv << 6) | (b_inv << 5) | (map as u8));
            self.buf
                .push((w_bit << 7) | (vvvv << 3) | (l_bit << 2) | pp_bits);
        }
    }

    /// Emits a 3-operand 256-bit AVX2 register-register instruction (`dst = src1 OP src2`).
    fn emit_avx2_rrr(
        &mut self,
        map: VexMap,
        pp: VexPp,
        opcode: u8,
        dst: YmmReg,
        src1: YmmReg,
        src2: YmmReg,
    ) {
        self.emit_vex(
            map,
            pp,
            true,
            false,
            dst.is_ext(),
            src2.is_ext(),
            Some(src1.idx()),
        );
        self.buf.push(opcode);
        let modrm = 0xC0 | (dst.low3() << 3) | src2.low3();
        self.buf.push(modrm);
    }

    /// Emits ModRM (+ optional SIB and displacement) for `[base + disp]`.
    fn emit_mem_disp(&mut self, reg_low3: u8, base: Reg, disp: i32) {
        let base_low3 = base.low3();
        let needs_sib = base_low3 == 4; // Rsp / R12

        if disp == 0 && base_low3 != 5 {
            // mod = 00 (no displacement)
            self.buf.push((reg_low3 << 3) | base_low3);
            if needs_sib {
                self.buf.push(0x24);
            }
        } else if let Ok(disp8) = i8::try_from(disp) {
            // mod = 01 (disp8)
            self.buf.push(0x40 | (reg_low3 << 3) | base_low3);
            if needs_sib {
                self.buf.push(0x24);
            }
            self.buf.push(disp8.to_le_bytes()[0]);
        } else {
            // mod = 10 (disp32)
            self.buf.push(0x80 | (reg_low3 << 3) | base_low3);
            if needs_sib {
                self.buf.push(0x24);
            }
            self.buf.extend_from_slice(&disp.to_le_bytes());
        }
    }

    /// `VPADDQ ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG D4 /r`): packed 4×64-bit integer add.
    pub fn vpaddq(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xD4, dst, src1, src2);
    }

    /// `VPSUBQ ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG FB /r`): packed 4×64-bit integer sub.
    pub fn vpsubq(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xFB, dst, src1, src2);
    }

    /// `VPADDD ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG FE /r`): packed 8×32-bit integer add.
    pub fn vpaddd(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xFE, dst, src1, src2);
    }

    /// `VPMULLD ymm1, ymm2, ymm3` (`VEX.256.66.0F38.WIG 40 /r`): packed 8×32-bit integer multiply.
    pub fn vpmulld(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of38, VexPp::P66, 0x40, dst, src1, src2);
    }

    /// `VPAND ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG DB /r`): 256-bit bitwise AND.
    pub fn vpand(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xDB, dst, src1, src2);
    }

    /// `VPOR ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG EB /r`): 256-bit bitwise OR.
    pub fn vpor(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xEB, dst, src1, src2);
    }

    /// `VPXOR ymm1, ymm2, ymm3` (`VEX.256.66.0F.WIG EF /r`): 256-bit bitwise XOR.
    pub fn vpxor(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
        self.emit_avx2_rrr(VexMap::Of, VexPp::P66, 0xEF, dst, src1, src2);
    }

    /// `VMOVDQU ymm1, [base + disp]` (`VEX.256.F3.0F.WIG 6F /r`): unaligned 256-bit load.
    pub fn vmovdqu_load(&mut self, dst: YmmReg, base: Reg, disp: i32) {
        self.emit_vex(
            VexMap::Of,
            VexPp::PF3,
            true,
            false,
            dst.is_ext(),
            base.is_ext(),
            None,
        );
        self.buf.push(0x6F);
        self.emit_mem_disp(dst.low3(), base, disp);
    }

    /// `VMOVDQU [base + disp], ymm1` (`VEX.256.F3.0F.WIG 7F /r`): unaligned 256-bit store.
    pub fn vmovdqu_store(&mut self, base: Reg, disp: i32, src: YmmReg) {
        self.emit_vex(
            VexMap::Of,
            VexPp::PF3,
            true,
            false,
            src.is_ext(),
            base.is_ext(),
            None,
        );
        self.buf.push(0x7F);
        self.emit_mem_disp(src.low3(), base, disp);
    }

    /// `VZEROUPPER` (`VEX.128.0F.WIG 77` -> `C5 F8 77`): zero upper 128 bits of all YMM registers.
    pub fn vzeroupper(&mut self) {
        self.emit_vex(VexMap::Of, VexPp::None, false, false, false, false, None);
        self.buf.push(0x77);
    }

    /// Emits a legacy 128-bit SSE2 register-register instruction (`66 [REX] 0F <op> /r`).
    fn emit_sse2_rr(&mut self, opcode: u8, dst: XmmReg, src: XmmReg) {
        self.buf.push(0x66);
        if dst.is_ext() || src.is_ext() {
            let rex = 0x40 | (u8::from(dst.is_ext()) << 2) | u8::from(src.is_ext());
            self.buf.push(rex);
        }
        self.buf.push(0x0F);
        self.buf.push(opcode);
        let modrm = 0xC0 | (dst.low3() << 3) | src.low3();
        self.buf.push(modrm);
    }

    /// `PADDQ xmm1, xmm2` (`66 [REX] 0F D4 /r`): packed 2×64-bit integer add (SSE2).
    pub fn paddq(&mut self, dst: XmmReg, src: XmmReg) {
        self.emit_sse2_rr(0xD4, dst, src);
    }

    /// `PSUBQ xmm1, xmm2` (`66 [REX] 0F FB /r`): packed 2×64-bit integer sub (SSE2).
    pub fn psubq(&mut self, dst: XmmReg, src: XmmReg) {
        self.emit_sse2_rr(0xFB, dst, src);
    }

    /// `PAND xmm1, xmm2` (`66 [REX] 0F DB /r`): 128-bit bitwise AND (SSE2).
    pub fn pand(&mut self, dst: XmmReg, src: XmmReg) {
        self.emit_sse2_rr(0xDB, dst, src);
    }

    /// `POR xmm1, xmm2` (`66 [REX] 0F EB /r`): 128-bit bitwise OR (SSE2).
    pub fn por(&mut self, dst: XmmReg, src: XmmReg) {
        self.emit_sse2_rr(0xEB, dst, src);
    }

    /// `PXOR xmm1, xmm2` (`66 [REX] 0F EF /r`): 128-bit bitwise XOR (SSE2).
    pub fn pxor(&mut self, dst: XmmReg, src: XmmReg) {
        self.emit_sse2_rr(0xEF, dst, src);
    }

    /// `PMULLD xmm1, xmm2` (`66 [REX] 0F 38 40 /r`): packed 4×32-bit integer multiply (128-bit).
    pub fn pmulld(&mut self, dst: XmmReg, src: XmmReg) {
        self.buf.push(0x66);
        if dst.is_ext() || src.is_ext() {
            let rex = 0x40 | (u8::from(dst.is_ext()) << 2) | u8::from(src.is_ext());
            self.buf.push(rex);
        }
        self.buf.push(0x0F);
        self.buf.push(0x38);
        self.buf.push(0x40);
        let modrm = 0xC0 | (dst.low3() << 3) | src.low3();
        self.buf.push(modrm);
    }
}

// ============================================================================
// 2. AArch64 NEON 128-bit Advanced SIMD Vector Emitter
// ============================================================================

/// 128-bit AArch64 NEON vector register (`v0..=v31`).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct VReg(pub u8);

impl VReg {
    /// Constructs a validated `VReg` in `0..=31` (masked to 5 bits).
    #[must_use]
    pub const fn new(idx: u8) -> Self {
        Self(idx & 0x1F)
    }

    /// Returns the 5-bit hardware register encoding (`0..=31`).
    #[must_use]
    pub const fn idx(self) -> u8 {
        self.0 & 0x1F
    }
}

/// Real AArch64 128-bit NEON machine-code emitter producing little-endian
/// 32-bit ARMv8-A Advanced SIMD instruction words.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct A64NeonAsm {
    buf: Vec<u8>,
}

impl A64NeonAsm {
    /// Creates an empty AArch64 NEON instruction buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Returns the emitted little-endian instruction byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Consumes the emitter and returns the emitted little-endian instruction bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Returns the number of emitted bytes (always a multiple of 4).
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Returns `true` if no instructions have been emitted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Emits a single 32-bit little-endian AArch64 instruction word.
    fn emit_word(&mut self, word: u32) {
        self.buf.extend_from_slice(&word.to_le_bytes());
    }

    /// Encodes a 3-same Advanced SIMD instruction: `base | (rm << 16) | (rn << 5) | rd`.
    fn emit_three_same(&mut self, base: u32, rd: VReg, rn: VReg, rm: VReg) {
        let word = base
            | (u32::from(rm.idx()) << 16)
            | (u32::from(rn.idx()) << 5)
            | u32::from(rd.idx());
        self.emit_word(word);
    }

    /// `ADD Vd.2D, Vn.2D, Vm.2D` (base `0x4EE0_8400`): 2×64-bit integer add.
    pub fn add_2d(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x4EE0_8400, rd, rn, rm);
    }

    /// `SUB Vd.2D, Vn.2D, Vm.2D` (base `0x6EE0_8400`): 2×64-bit integer sub.
    pub fn sub_2d(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x6EE0_8400, rd, rn, rm);
    }

    /// `ADD Vd.4S, Vn.4S, Vm.4S` (base `0x4EA0_8400`): 4×32-bit integer add.
    pub fn add_4s(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x4EA0_8400, rd, rn, rm);
    }

    /// `SUB Vd.4S, Vn.4S, Vm.4S` (base `0x6EA0_8400`): 4×32-bit integer sub.
    pub fn sub_4s(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x6EA0_8400, rd, rn, rm);
    }

    /// `MUL Vd.4S, Vn.4S, Vm.4S` (base `0x4EA0_9C00`): 4×32-bit integer multiply.
    pub fn mul_4s(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x4EA0_9C00, rd, rn, rm);
    }

    /// `AND Vd.16B, Vn.16B, Vm.16B` (base `0x4E20_1C00`): 128-bit bitwise AND.
    pub fn and_16b(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x4E20_1C00, rd, rn, rm);
    }

    /// `ORR Vd.16B, Vn.16B, Vm.16B` (base `0x4EA0_1C00`): 128-bit bitwise OR.
    pub fn orr_16b(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x4EA0_1C00, rd, rn, rm);
    }

    /// `EOR Vd.16B, Vn.16B, Vm.16B` (base `0x6E20_1C00`): 128-bit bitwise XOR.
    pub fn eor_16b(&mut self, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_three_same(0x6E20_1C00, rd, rn, rm);
    }

    /// `LD1 {Vt.2D}, [Xn]` (base `0x4C40_7C00`): 128-bit single-structure vector load.
    pub fn ld1_2d(&mut self, rt: VReg, base_xreg: u8) {
        let rn = u32::from(base_xreg & 0x1F);
        let word = 0x4C40_7C00 | (rn << 5) | u32::from(rt.idx());
        self.emit_word(word);
    }

    /// `ST1 {Vt.2D}, [Xn]` (base `0x4C00_7C00`): 128-bit single-structure vector store.
    pub fn st1_2d(&mut self, rt: VReg, base_xreg: u8) {
        let rn = u32::from(base_xreg & 0x1F);
        let word = 0x4C00_7C00 | (rn << 5) | u32::from(rt.idx());
        self.emit_word(word);
    }
}

// ============================================================================
// 3. SLP Pack Lowering Bridge (Upq SLP -> Native AVX2 / SSE2 & AArch64 NEON)
// ============================================================================

/// Deterministic virtual vector register allocator over packed `Vec<NodeId>` lane keys.
struct DeterministicVecRegAlloc {
    reg_limit: u8,
    next_reg: u8,
    lane_map: BTreeMap<Vec<NodeId>, u8>,
}

impl DeterministicVecRegAlloc {
    const fn new(reg_limit: u8) -> Self {
        Self {
            reg_limit,
            next_reg: 0,
            lane_map: BTreeMap::new(),
        }
    }

    fn alloc_raw(&mut self, count: u8) -> u8 {
        let reg = self.next_reg % self.reg_limit;
        self.next_reg = self.next_reg.wrapping_add(count) % self.reg_limit;
        reg
    }

    fn resolve_or_alloc(&mut self, key: &[NodeId], count: u8) -> u8 {
        if let Some(&reg) = self.lane_map.get(key) {
            return reg;
        }
        let reg = self.alloc_raw(count);
        self.lane_map.insert(key.to_vec(), reg);
        reg
    }

    fn bind_result(&mut self, key: &[NodeId], count: u8) -> u8 {
        let reg = self.alloc_raw(count);
        self.lane_map.insert(key.to_vec(), reg);
        reg
    }
}

/// Lowers planned [`SlpPack`]s directly into native x86-64 AVX2 (for `W4`
/// 256-bit packs) and SSE2 (for `W2` 128-bit packs) machine-code bytes.
///
/// Appends a trailing `VZEROUPPER` (`C5 F8 77`) whenever at least one 256-bit
/// AVX2 instruction was emitted.
#[must_use]
pub fn emit_slp_packs_x86_avx2(packs: &[SlpPack]) -> Vec<u8> {
    let mut asm = X86SimdAsm::new();
    let mut alloc = DeterministicVecRegAlloc::new(16);
    let mut emitted_avx2 = false;

    for pack in packs {
        let lhs_idx = alloc.resolve_or_alloc(&pack.lhs_operands, 1);
        let rhs_idx = alloc.resolve_or_alloc(&pack.rhs_operands, 1);
        let dst_idx = alloc.bind_result(&pack.lanes, 1);

        match pack.width {
            SlpWidth::W4 => {
                let dst = YmmReg::new(dst_idx);
                let lhs = YmmReg::new(lhs_idx);
                let rhs = YmmReg::new(rhs_idx);
                match pack.scalar_op {
                    OpCode::IAdd => {
                        asm.vpaddq(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    OpCode::ISub => {
                        asm.vpsubq(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    OpCode::IMul => {
                        asm.vpmulld(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    OpCode::BitAnd => {
                        asm.vpand(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    OpCode::BitOr => {
                        asm.vpor(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    OpCode::BitXor => {
                        asm.vpxor(dst, lhs, rhs);
                        emitted_avx2 = true;
                    }
                    _ => {}
                }
            }
            SlpWidth::W2 => {
                let dst = XmmReg::new(dst_idx);
                let rhs = XmmReg::new(rhs_idx);
                match pack.scalar_op {
                    OpCode::IAdd => asm.paddq(dst, rhs),
                    OpCode::ISub => asm.psubq(dst, rhs),
                    OpCode::IMul => asm.pmulld(dst, rhs),
                    OpCode::BitAnd => asm.pand(dst, rhs),
                    OpCode::BitOr => asm.por(dst, rhs),
                    OpCode::BitXor => asm.pxor(dst, rhs),
                    _ => {}
                }
            }
        }
    }

    if emitted_avx2 {
        asm.vzeroupper();
    }

    asm.into_bytes()
}

/// Emits a single 128-bit AArch64 NEON operation matching `scalar_op`.
fn emit_neon_binop(asm: &mut A64NeonAsm, op: OpCode, rd: VReg, rn: VReg, rm: VReg) {
    match op {
        OpCode::IAdd => asm.add_2d(rd, rn, rm),
        OpCode::ISub => asm.sub_2d(rd, rn, rm),
        OpCode::IMul => asm.mul_4s(rd, rn, rm),
        OpCode::BitAnd => asm.and_16b(rd, rn, rm),
        OpCode::BitOr => asm.orr_16b(rd, rn, rm),
        OpCode::BitXor => asm.eor_16b(rd, rn, rm),
        _ => {}
    }
}

/// Lowers planned [`SlpPack`]s directly into native AArch64 128-bit NEON
/// machine-code bytes.
///
/// - `SlpWidth::W2` lowers to one 128-bit NEON instruction (4 bytes).
/// - `SlpWidth::W4` (256-bit logical width) lowers to a pair of 128-bit NEON
///   instructions covering the low and high halves (8 bytes).
#[must_use]
pub fn emit_slp_packs_a64_neon(packs: &[SlpPack]) -> Vec<u8> {
    let mut asm = A64NeonAsm::new();
    let mut alloc = DeterministicVecRegAlloc::new(32);

    for pack in packs {
        match pack.width {
            SlpWidth::W2 => {
                let lhs_idx = alloc.resolve_or_alloc(&pack.lhs_operands, 1);
                let rhs_idx = alloc.resolve_or_alloc(&pack.rhs_operands, 1);
                let dst_idx = alloc.bind_result(&pack.lanes, 1);
                emit_neon_binop(
                    &mut asm,
                    pack.scalar_op,
                    VReg::new(dst_idx),
                    VReg::new(lhs_idx),
                    VReg::new(rhs_idx),
                );
            }
            SlpWidth::W4 => {
                let lhs_base = alloc.resolve_or_alloc(&pack.lhs_operands, 2);
                let rhs_base = alloc.resolve_or_alloc(&pack.rhs_operands, 2);
                let dst_base = alloc.bind_result(&pack.lanes, 2);

                // Low 128-bit half (lanes 0..2)
                emit_neon_binop(
                    &mut asm,
                    pack.scalar_op,
                    VReg::new(dst_base),
                    VReg::new(lhs_base),
                    VReg::new(rhs_base),
                );
                // High 128-bit half (lanes 2..4)
                emit_neon_binop(
                    &mut asm,
                    pack.scalar_op,
                    VReg::new(dst_base.wrapping_add(1)),
                    VReg::new(lhs_base.wrapping_add(1)),
                    VReg::new(rhs_base.wrapping_add(1)),
                );
            }
        }
    }

    asm.into_bytes()
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::polyhedral_vec::plan_slp_vectorization;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        BlockSpan, MultGrade, NodeFlags, NodeMeta, OperandEnc, TypeId, UnwindTier,
        UpqFunctionArena, UpqNode, ZoneTag,
    };

    fn make_pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        UpqNode::new(
            op,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            NodeId::NONE.raw(),
        )
    }

    fn make_param(idx: u32) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        UpqNode::new(
            OpCode::Param,
            meta,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            NodeId::NONE.raw(),
            NodeId::NONE.raw(),
        )
    }

    fn read_le_u32_words(bytes: &[u8]) -> Vec<u32> {
        assert_eq!(bytes.len() % 4, 0);
        bytes
            .as_chunks::<4>().0.iter()
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    }

    #[test]
    fn test_x86_avx2_vex_2byte_and_3byte_exact_bytes() {
        let mut asm = X86SimdAsm::new();
        asm.vpaddq(YmmReg(0), YmmReg(1), YmmReg(2));
        assert_eq!(asm.as_bytes(), &[0xC5, 0xF5, 0xD4, 0xC2]);

        // Extended registers force 3-byte C4 VEX prefix.
        let mut ext = X86SimdAsm::new();
        ext.vpaddq(YmmReg(8), YmmReg(9), YmmReg(10));
        assert_eq!(ext.as_bytes(), &[0xC4, 0x41, 0x35, 0xD4, 0xC2]);

        // vpsubq, vpaddd, vpand, vpor, vpxor
        let mut ops = X86SimdAsm::new();
        ops.vpsubq(YmmReg(3), YmmReg(4), YmmReg(5));
        assert_eq!(&ops.as_bytes()[0..4], &[0xC5, 0xDD, 0xFB, 0xDD]);

        let mut addd = X86SimdAsm::new();
        addd.vpaddd(YmmReg(0), YmmReg(1), YmmReg(2));
        assert_eq!(addd.as_bytes(), &[0xC5, 0xF5, 0xFE, 0xC2]);

        // vpmulld uses 0F38 map -> mandatory 3-byte C4 VEX prefix.
        let mut mul = X86SimdAsm::new();
        mul.vpmulld(YmmReg(0), YmmReg(1), YmmReg(2));
        assert_eq!(mul.as_bytes(), &[0xC4, 0xE2, 0x75, 0x40, 0xC2]);

        let mut bit = X86SimdAsm::new();
        bit.vpand(YmmReg(0), YmmReg(1), YmmReg(2));
        bit.vpor(YmmReg(0), YmmReg(1), YmmReg(2));
        bit.vpxor(YmmReg(0), YmmReg(1), YmmReg(2));
        assert_eq!(
            bit.as_bytes(),
            &[
                0xC5, 0xF5, 0xDB, 0xC2, // vpand
                0xC5, 0xF5, 0xEB, 0xC2, // vpor
                0xC5, 0xF5, 0xEF, 0xC2, // vpxor
            ]
        );
    }

    #[test]
    fn test_x86_avx2_vmovdqu_and_vzeroupper() {
        let mut asm = X86SimdAsm::new();
        asm.vmovdqu_load(YmmReg(0), Reg::Rdi, 0);
        asm.vmovdqu_load(YmmReg(1), Reg::Rsp, 32);
        asm.vmovdqu_store(Reg::Rdi, 0, YmmReg(0));
        asm.vzeroupper();

        assert_eq!(
            asm.as_bytes(),
            &[
                0xC5, 0xFE, 0x6F, 0x07, // vmovdqu ymm0, [rdi]
                0xC5, 0xFE, 0x6F, 0x4C, 0x24, 0x20, // vmovdqu ymm1, [rsp + 32]
                0xC5, 0xFE, 0x7F, 0x07, // vmovdqu [rdi], ymm0
                0xC5, 0xF8, 0x77, // vzeroupper
            ]
        );
    }

    #[test]
    fn test_x86_sse2_fallback_exact_bytes() {
        let mut asm = X86SimdAsm::new();
        asm.paddq(XmmReg(0), XmmReg(1));
        asm.paddq(XmmReg(8), XmmReg(9));
        asm.psubq(XmmReg(2), XmmReg(3));
        asm.pand(XmmReg(0), XmmReg(1));
        asm.por(XmmReg(0), XmmReg(1));
        asm.pxor(XmmReg(0), XmmReg(0));

        assert_eq!(
            asm.as_bytes(),
            &[
                0x66, 0x0F, 0xD4, 0xC1, // paddq xmm0, xmm1
                0x66, 0x45, 0x0F, 0xD4, 0xC1, // paddq xmm8, xmm9
                0x66, 0x0F, 0xFB, 0xD3, // psubq xmm2, xmm3
                0x66, 0x0F, 0xDB, 0xC1, // pand xmm0, xmm1
                0x66, 0x0F, 0xEB, 0xC1, // por xmm0, xmm1
                0x66, 0x0F, 0xEF, 0xC0, // pxor xmm0, xmm0
            ]
        );
    }

    #[test]
    fn test_a64_neon_exact_32bit_instruction_words() {
        let mut asm = A64NeonAsm::new();
        asm.add_2d(VReg(0), VReg(0), VReg(0));
        asm.add_2d(VReg(2), VReg(1), VReg(3));
        asm.sub_2d(VReg(0), VReg(0), VReg(0));
        asm.add_4s(VReg(0), VReg(0), VReg(0));
        asm.sub_4s(VReg(0), VReg(0), VReg(0));
        asm.mul_4s(VReg(4), VReg(5), VReg(6));
        asm.and_16b(VReg(0), VReg(0), VReg(0));
        asm.orr_16b(VReg(0), VReg(0), VReg(0));
        asm.eor_16b(VReg(0), VReg(0), VReg(0));
        asm.ld1_2d(VReg(7), 1);
        asm.st1_2d(VReg(7), 2);

        let words = read_le_u32_words(asm.as_bytes());
        assert_eq!(
            words,
            vec![
                0x4EE0_8400, // add v0.2d, v0.2d, v0.2d
                0x4EE3_8422, // add v2.2d, v1.2d, v3.2d
                0x6EE0_8400, // sub v0.2d, v0.2d, v0.2d
                0x4EA0_8400, // add v0.4s, v0.4s, v0.4s
                0x6EA0_8400, // sub v0.4s, v0.4s, v0.4s
                0x4EA6_9CA4, // mul v4.4s, v5.4s, v6.4s
                0x4E20_1C00, // and v0.16b, v0.16b, v0.16b
                0x4EA0_1C00, // orr v0.16b, v0.16b, v0.16b
                0x6E20_1C00, // eor v0.16b, v0.16b, v0.16b
                0x4C40_7C27, // ld1 {v7.2d}, [x1]
                0x4C00_7C47, // st1 {v7.2d}, [x2]
            ]
        );
    }

    #[test]
    fn test_end_to_end_slp_vectorization_to_avx2_and_neon() {
        let mut arena = UpqFunctionArena::new(42, 1);
        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        // 8 scalar parameters: a0..a3, b0..b3
        let mut a = Vec::new();
        let mut b = Vec::new();
        for idx in 0..4u32 {
            a.push(arena.push_node(make_param(idx), ty_i64, span));
        }
        for idx in 4..8u32 {
            b.push(arena.push_node(make_param(idx), ty_i64, span));
        }

        // Level 1: 4 independent IAdd nodes: s_k = a_k + b_k
        let mut sums = Vec::new();
        for k in 0..4 {
            sums.push(arena.push_node(make_pure_binop(OpCode::IAdd, a[k], b[k]), ty_i64, span));
        }

        // Level 2: 4 independent IMul nodes consuming Level 1: p_k = s_k * a_k
        for k in 0..4 {
            arena.push_node(make_pure_binop(OpCode::IMul, sums[k], a[k]), ty_i64, span);
        }

        let node_len = u32::try_from(arena.node_count()).expect("fits in u32");
        arena.push_block(BlockSpan::new(0, node_len));

        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 2);
        assert_eq!(packs[0].scalar_op, OpCode::IAdd);
        assert_eq!(packs[0].width, SlpWidth::W4);
        assert_eq!(packs[1].scalar_op, OpCode::IMul);
        assert_eq!(packs[1].width, SlpWidth::W4);

        // Lower to x86-64 AVX2:
        // Pack 0 (IAdd): lhs=ymm0, rhs=ymm1, dst=ymm2 -> vpaddq ymm2, ymm0, ymm1 (4 bytes)
        // Pack 1 (IMul): lhs=ymm2 (reused from pack 0!), rhs=ymm0 (reused!), dst=ymm3
        //                -> vpmulld ymm3, ymm2, ymm0 (5 bytes)
        // Trailing vzeroupper -> C5 F8 77 (3 bytes)
        let x86_bytes = emit_slp_packs_x86_avx2(&packs);
        assert_eq!(x86_bytes.len(), 4 + 5 + 3);
        assert_eq!(x86_bytes[0], 0xC5); // 2-byte VEX for vpaddq
        assert_eq!(x86_bytes[2], 0xD4); // vpaddq opcode
        assert_eq!(x86_bytes[4], 0xC4); // 3-byte VEX for vpmulld (0F38)
        assert_eq!(x86_bytes[7], 0x40); // vpmulld opcode
        assert_eq!(&x86_bytes[9..12], &[0xC5, 0xF8, 0x77]); // vzeroupper

        // Lower to AArch64 NEON:
        // Two W4 packs -> 2 * 2 = 4 NEON 128-bit instructions (16 bytes).
        let neon_bytes = emit_slp_packs_a64_neon(&packs);
        let neon_words = read_le_u32_words(&neon_bytes);
        assert_eq!(neon_words.len(), 4);
        // Pack 0 (IAdd, W4): add_2d(v4, v0, v2) and add_2d(v5, v1, v3)
        assert_eq!(neon_words[0], 0x4EE0_8400 | (2 << 16) | 4);
        assert_eq!(neon_words[1], 0x4EE0_8400 | (3 << 16) | (1 << 5) | 5);
        // Pack 1 (IMul, W4): mul_4s(v6, v4, v0) and mul_4s(v7, v5, v1)
        assert_eq!(neon_words[2], 0x4EA0_9C00 | (4 << 5) | 6);
        assert_eq!(neon_words[3], 0x4EA0_9C00 | (1 << 16) | (5 << 5) | 7);

        // Determinism check across repeated invocations
        assert_eq!(x86_bytes, emit_slp_packs_x86_avx2(&packs));
        assert_eq!(neon_bytes, emit_slp_packs_a64_neon(&packs));
    }

    #[test]
    fn test_end_to_end_slp_width_two_lowering() {
        let mut arena = UpqFunctionArena::new(43, 1);
        let ty_i64 = TypeId(1);
        let span = DebugSpan::default();

        let a0 = arena.push_node(make_param(0), ty_i64, span);
        let a1 = arena.push_node(make_param(1), ty_i64, span);
        let b0 = arena.push_node(make_param(2), ty_i64, span);
        let b1 = arena.push_node(make_param(3), ty_i64, span);

        // 2-wide IMul is strictly profitable under the SLP cost model.
        arena.push_node(make_pure_binop(OpCode::IMul, a0, b0), ty_i64, span);
        arena.push_node(make_pure_binop(OpCode::IMul, a1, b1), ty_i64, span);

        let node_len = u32::try_from(arena.node_count()).expect("fits in u32");
        arena.push_block(BlockSpan::new(0, node_len));

        let packs = plan_slp_vectorization(&arena);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].width, SlpWidth::W2);
        assert_eq!(packs[0].scalar_op, OpCode::IMul);

        // W2 uses 128-bit XMM path (no vzeroupper needed).
        let x86_bytes = emit_slp_packs_x86_avx2(&packs);
        assert_eq!(x86_bytes, &[0x66, 0x0F, 0x38, 0x40, 0xD1]);

        // W2 uses 1 NEON 128-bit instruction (mul v2.4s, v0.4s, v1.4s).
        let neon_bytes = emit_slp_packs_a64_neon(&packs);
        let neon_words = read_le_u32_words(&neon_bytes);
        assert_eq!(neon_words, vec![0x4EA0_9C00 | (1 << 16) | 2]);
    }
}
