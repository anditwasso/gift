// SPDX-License-Identifier: MPL-2.0
//! Real native SIMD machine-code emitter for x86-64 (SSE2 / AVX2 VEX-encoded)
//! and AArch64 (NEON 128-bit Advanced SIMD), plus direct SLP lowering bridges
//! consuming [`gift_ir::polyhedral_vec::SlpPack`] plans.
//!
//! Zero external crates (`std` only); `#![forbid(unsafe_code)]` inherited from crate root.

use std::collections::BTreeMap;

use gift_ir::polyhedral_vec::{SlpPack, SlpWidth};
use gift_ir::upq::{NodeId, OpCode};

use crate::x86_64::Reg;

macro_rules! define_x86_vreg {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub struct $name(pub u8);
        impl $name {
            #[must_use] pub const fn new(idx: u8) -> Self { Self(idx & 0x0F) }
            #[must_use] pub const fn idx(self) -> u8 { self.0 & 0x0F }
            #[must_use] pub const fn low3(self) -> u8 { self.0 & 0x07 }
            #[must_use] pub const fn is_ext(self) -> bool { (self.0 & 0x0F) >= 8 }
        }
    };
}

macro_rules! impl_asm_buf {
    ($name:ident) => {
        impl $name {
            /// Creates an empty instruction buffer.
            #[must_use]
            pub const fn new() -> Self {
                Self { buf: Vec::new() }
            }
            /// Returns the emitted machine-code bytes as a slice.
            #[must_use]
            pub fn as_bytes(&self) -> &[u8] {
                &self.buf
            }
            /// Consumes the emitter and returns the emitted machine-code byte vector.
            #[must_use]
            pub fn into_bytes(self) -> Vec<u8> {
                self.buf
            }
            /// Returns the number of emitted bytes.
            #[must_use]
            pub fn len(&self) -> usize {
                self.buf.len()
            }
            /// Returns `true` if no machine-code bytes have been emitted.
            #[must_use]
            pub fn is_empty(&self) -> bool {
                self.buf.is_empty()
            }
        }
    };
}

#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum VexMap {
    Of = 0x01,
    Of38 = 0x02,
}

#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum VexPp {
    None = 0x00,
    P66 = 0x01,
    PF3 = 0x02,
}

#[derive(Copy, Clone)]
struct SimdOpSpec {
    op: OpCode,
    map: VexMap,
    x86_opcode: u8,
    neon_base: u32,
}

/// Unified SLP scalar `OpCode` -> native x86-64 AVX2/SSE2 + AArch64 NEON encoding table.
const SIMD_OP_TABLE: &[SimdOpSpec] = &[
    SimdOpSpec {
        op: OpCode::IAdd,
        map: VexMap::Of,
        x86_opcode: 0xD4,
        neon_base: 0x4EE0_8400,
    },
    SimdOpSpec {
        op: OpCode::ISub,
        map: VexMap::Of,
        x86_opcode: 0xFB,
        neon_base: 0x6EE0_8400,
    },
    SimdOpSpec {
        op: OpCode::IMul,
        map: VexMap::Of38,
        x86_opcode: 0x40,
        neon_base: 0x4EA0_9C00,
    },
    SimdOpSpec {
        op: OpCode::BitAnd,
        map: VexMap::Of,
        x86_opcode: 0xDB,
        neon_base: 0x4E20_1C00,
    },
    SimdOpSpec {
        op: OpCode::BitOr,
        map: VexMap::Of,
        x86_opcode: 0xEB,
        neon_base: 0x4EA0_1C00,
    },
    SimdOpSpec {
        op: OpCode::BitXor,
        map: VexMap::Of,
        x86_opcode: 0xEF,
        neon_base: 0x6E20_1C00,
    },
];

fn lookup_simd_op(op: OpCode) -> Option<SimdOpSpec> {
    SIMD_OP_TABLE.iter().copied().find(|s| s.op == op)
}

// ============================================================================
// 1. x86-64 AVX2 (VEX 2-byte / 3-byte) & SSE2 Vector Emitter
// ============================================================================

define_x86_vreg!(
    /// 256-bit x86-64 AVX2 vector register (`ymm0..=ymm15`).
    YmmReg
);
define_x86_vreg!(
    /// 128-bit x86-64 SSE2 vector register (`xmm0..=xmm15`).
    XmmReg
);

/// Real x86-64 native SIMD machine-code emitter supporting 256-bit AVX2 and 128-bit SSE2.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct X86SimdAsm {
    buf: Vec<u8>,
}
impl_asm_buf!(X86SimdAsm);

macro_rules! avx2_rrr_ops {
    ($( $fn_name:ident => ($map:expr, $op:expr) ),* $(,)?) => {
        $( pub fn $fn_name(&mut self, dst: YmmReg, src1: YmmReg, src2: YmmReg) {
            self.emit_avx2_rrr($map, VexPp::P66, $op, dst, src1, src2);
        } )*
    };
}

macro_rules! sse2_rr_ops {
    ($( $fn_name:ident => ($map:expr, $op:expr) ),* $(,)?) => {
        $( pub fn $fn_name(&mut self, dst: XmmReg, src: XmmReg) {
            self.emit_sse2_rr($map, $op, dst, src);
        } )*
    };
}

impl X86SimdAsm {
    #[allow(clippy::too_many_arguments)]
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
        let (r_inv, b_inv) = (u8::from(!reg_ext), u8::from(!rm_ext));
        let tail =
            (vvvv_reg.map_or(0x0F, |i| (!i) & 0x0F) << 3) | (u8::from(l_256) << 2) | (pp as u8);
        if matches!(map, VexMap::Of) && !w && !rm_ext {
            self.buf.extend_from_slice(&[0xC5, (r_inv << 7) | tail]);
        } else {
            self.buf.extend_from_slice(&[
                0xC4,
                (r_inv << 7) | (1 << 6) | (b_inv << 5) | (map as u8),
                (u8::from(w) << 7) | tail,
            ]);
        }
    }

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
        self.buf
            .extend_from_slice(&[opcode, 0xC0 | (dst.low3() << 3) | src2.low3()]);
    }

    fn emit_mem_disp(&mut self, reg_low3: u8, base: Reg, disp: i32) {
        let base_low3 = base.low3();
        let (mod_bits, disp_len) = if disp == 0 && base_low3 != 5 {
            (0x00, 0)
        } else if i8::try_from(disp).is_ok() {
            (0x40, 1)
        } else {
            (0x80, 4)
        };
        self.buf.push(mod_bits | (reg_low3 << 3) | base_low3);
        if base_low3 == 4 {
            self.buf.push(0x24);
        }
        self.buf.extend_from_slice(&disp.to_le_bytes()[..disp_len]);
    }

    fn emit_vmovdqu(&mut self, opcode: u8, reg: YmmReg, base: Reg, disp: i32) {
        self.emit_vex(
            VexMap::Of,
            VexPp::PF3,
            true,
            false,
            reg.is_ext(),
            base.is_ext(),
            None,
        );
        self.buf.push(opcode);
        self.emit_mem_disp(reg.low3(), base, disp);
    }

    fn emit_sse2_rr(&mut self, map: VexMap, opcode: u8, dst: XmmReg, src: XmmReg) {
        self.buf.push(0x66);
        if dst.is_ext() || src.is_ext() {
            self.buf
                .push(0x40 | (u8::from(dst.is_ext()) << 2) | u8::from(src.is_ext()));
        }
        self.buf.push(0x0F);
        if matches!(map, VexMap::Of38) {
            self.buf.push(0x38);
        }
        self.buf
            .extend_from_slice(&[opcode, 0xC0 | (dst.low3() << 3) | src.low3()]);
    }

    avx2_rrr_ops! {
        vpaddq => (VexMap::Of, 0xD4), vpsubq => (VexMap::Of, 0xFB), vpaddd => (VexMap::Of, 0xFE),
        vpmulld => (VexMap::Of38, 0x40), vpand => (VexMap::Of, 0xDB), vpor => (VexMap::Of, 0xEB),
        vpxor => (VexMap::Of, 0xEF),
    }

    /// `VMOVDQU ymm1, [base + disp]`: unaligned 256-bit load.
    pub fn vmovdqu_load(&mut self, dst: YmmReg, base: Reg, disp: i32) {
        self.emit_vmovdqu(0x6F, dst, base, disp);
    }
    /// `VMOVDQU [base + disp], ymm1`: unaligned 256-bit store.
    pub fn vmovdqu_store(&mut self, base: Reg, disp: i32, src: YmmReg) {
        self.emit_vmovdqu(0x7F, src, base, disp);
    }
    /// `VZEROUPPER` (`C5 F8 77`): zero upper 128 bits of all YMM registers.
    pub fn vzeroupper(&mut self) {
        self.emit_vex(VexMap::Of, VexPp::None, false, false, false, false, None);
        self.buf.push(0x77);
    }

    sse2_rr_ops! {
        paddq => (VexMap::Of, 0xD4), psubq => (VexMap::Of, 0xFB), pand => (VexMap::Of, 0xDB),
        por => (VexMap::Of, 0xEB), pxor => (VexMap::Of, 0xEF), pmulld => (VexMap::Of38, 0x40),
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
    /// Constructs an AArch64 NEON vector register handle masked to 5 bits (`0..=31`).
    #[must_use]
    pub const fn new(idx: u8) -> Self {
        Self(idx & 0x1F)
    }
    /// Returns the 5-bit register index (`0..=31`).
    #[must_use]
    pub const fn idx(self) -> u8 {
        self.0 & 0x1F
    }
}

/// Real AArch64 128-bit NEON machine-code emitter producing little-endian 32-bit words.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct A64NeonAsm {
    buf: Vec<u8>,
}
impl_asm_buf!(A64NeonAsm);

macro_rules! neon_three_same_ops {
    ($( $fn_name:ident => $base:expr ),* $(,)?) => {
        $( pub fn $fn_name(&mut self, rd: VReg, rn: VReg, rm: VReg) { self.emit_three_same($base, rd, rn, rm); } )*
    };
}

impl A64NeonAsm {
    fn emit_word(&mut self, word: u32) {
        self.buf.extend_from_slice(&word.to_le_bytes());
    }
    fn emit_three_same(&mut self, base: u32, rd: VReg, rn: VReg, rm: VReg) {
        self.emit_word(
            base | (u32::from(rm.idx()) << 16) | (u32::from(rn.idx()) << 5) | u32::from(rd.idx()),
        );
    }
    fn emit_ldst1_2d(&mut self, base: u32, rt: VReg, base_xreg: u8) {
        self.emit_word(base | (u32::from(base_xreg & 0x1F) << 5) | u32::from(rt.idx()));
    }

    neon_three_same_ops! {
        add_2d => 0x4EE0_8400, sub_2d => 0x6EE0_8400, add_4s => 0x4EA0_8400, sub_4s => 0x6EA0_8400,
        mul_4s => 0x4EA0_9C00, and_16b => 0x4E20_1C00, orr_16b => 0x4EA0_1C00, eor_16b => 0x6E20_1C00,
    }

    /// `LD1 {Vt.2D}, [Xn]`: 128-bit single-structure vector load.
    pub fn ld1_2d(&mut self, rt: VReg, base_xreg: u8) {
        self.emit_ldst1_2d(0x4C40_7C00, rt, base_xreg);
    }
    /// `ST1 {Vt.2D}, [Xn]`: 128-bit single-structure vector store.
    pub fn st1_2d(&mut self, rt: VReg, base_xreg: u8) {
        self.emit_ldst1_2d(0x4C00_7C00, rt, base_xreg);
    }
}

// ============================================================================
// 3. SLP Pack Lowering Bridge (Upq SLP -> Native AVX2 / SSE2 & AArch64 NEON)
// ============================================================================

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
        self.lane_map
            .get(key)
            .copied()
            .unwrap_or_else(|| self.bind_result(key, count))
    }
    fn bind_result(&mut self, key: &[NodeId], count: u8) -> u8 {
        let reg = self.alloc_raw(count);
        self.lane_map.insert(key.to_vec(), reg);
        reg
    }
}

/// Lowers planned [`SlpPack`]s directly into native x86-64 AVX2 (`W4`) and SSE2 (`W2`) bytes.
#[must_use]
pub fn emit_slp_packs_x86_avx2(packs: &[SlpPack]) -> Vec<u8> {
    let (mut asm, mut alloc, mut emitted_avx2) =
        (X86SimdAsm::new(), DeterministicVecRegAlloc::new(16), false);
    for pack in packs {
        let lhs = alloc.resolve_or_alloc(&pack.lhs_operands, 1);
        let rhs = alloc.resolve_or_alloc(&pack.rhs_operands, 1);
        let dst = alloc.bind_result(&pack.lanes, 1);
        let Some(spec) = lookup_simd_op(pack.scalar_op) else {
            continue;
        };
        match pack.width {
            SlpWidth::W4 => {
                asm.emit_avx2_rrr(
                    spec.map,
                    VexPp::P66,
                    spec.x86_opcode,
                    YmmReg::new(dst),
                    YmmReg::new(lhs),
                    YmmReg::new(rhs),
                );
                emitted_avx2 = true;
            }
            SlpWidth::W2 => asm.emit_sse2_rr(
                spec.map,
                spec.x86_opcode,
                XmmReg::new(dst),
                XmmReg::new(rhs),
            ),
        }
    }
    if emitted_avx2 {
        asm.vzeroupper();
    }
    asm.into_bytes()
}

/// Lowers planned [`SlpPack`]s directly into native AArch64 128-bit NEON bytes (`W2` -> 1x, `W4` -> 2x).
#[must_use]
pub fn emit_slp_packs_a64_neon(packs: &[SlpPack]) -> Vec<u8> {
    let (mut asm, mut alloc) = (A64NeonAsm::new(), DeterministicVecRegAlloc::new(32));
    for pack in packs {
        let halves = match pack.width {
            SlpWidth::W2 => 1u8,
            SlpWidth::W4 => 2u8,
        };
        let lhs = alloc.resolve_or_alloc(&pack.lhs_operands, halves);
        let rhs = alloc.resolve_or_alloc(&pack.rhs_operands, halves);
        let dst = alloc.bind_result(&pack.lanes, halves);
        let Some(spec) = lookup_simd_op(pack.scalar_op) else {
            continue;
        };
        for h in 0..halves {
            asm.emit_three_same(
                spec.neon_base,
                VReg::new(dst.wrapping_add(h)),
                VReg::new(lhs.wrapping_add(h)),
                VReg::new(rhs.wrapping_add(h)),
            );
        }
    }
    asm.into_bytes()
}

#[cfg(test)]
#[path = "simd_native_tests.rs"]
mod tests;
