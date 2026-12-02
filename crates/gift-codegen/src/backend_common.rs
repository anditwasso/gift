#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Shared target-independent native backend foundation for `GPQ-SSA` (`UpqFunctionArena`)
//! and native binary containers (`elf64`, `macho64`, `pe64`).
//!
//! Extracts common analysis, leaf-function detection, strength-reduction, register-set
//! query, codegen telemetry, FIPS 180-4 SHA-256 digesting, alignment, canonical struct
//! layout, and SSA `Phi` parallel-copy sequentialization primitives shared across the
//! x86-64, AArch64, and RV64 native code generators and container emitters.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use gift_ir::module::UpqModule;
use gift_ir::unified_kernel::node_operand_ids;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, CALLEE_SAVED_REGS, Location};

/// Canonical byte stride of each struct field slot in native codegen.
const STRUCT_FIELD_SLOT_BYTES: u32 = 8;

/// FIPS 180-4 SHA-256 initial hash values (`H0..H7`).
const SHA256_IV: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// FIPS 180-4 SHA-256 round constants (`K[0..64]`).
const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Summary of SSA operand use counts and immediate-only constant eligibility for
/// a single [`UpqFunctionArena`] under a target immediate range `[min_imm, max_imm]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImmediateUseSummary {
    /// Dense `1:1` mask (`true` iff node `idx` is a live integer/boolean constant
    /// within `[min_imm, max_imm]` that is used at least once and exclusively in
    /// immediate-accepting operand positions).
    pub imm_only_consts: Vec<bool>,
    /// Dense `1:1` live SSA operand use count for each node index `0..arena.nodes.len()`.
    pub use_counts: Vec<u32>,
}

impl ImmediateUseSummary {
    /// Returns `true` if `id` is eligible for immediate-only folding without register
    /// materialization.
    #[must_use]
    pub fn is_imm_only(&self, id: NodeId) -> bool {
        !id.is_none()
            && self
                .imm_only_consts
                .get(id.index())
                .copied()
                .unwrap_or(false)
    }

    /// Returns the recorded live SSA use count for `id` (`0` if out of bounds or `NONE`).
    #[must_use]
    pub fn use_count(&self, id: NodeId) -> u32 {
        if id.is_none() {
            return 0;
        }
        self.use_counts.get(id.index()).copied().unwrap_or(0)
    }
}

/// Target-independent native code generation telemetry shared across x86-64,
/// AArch64, and RV64 backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NativeCodegenMetrics {
    /// Total emitted machine-code size in bytes.
    pub code_bytes: usize,
    /// Number of compare-and-branch pairs fused into a single conditional branch.
    pub fused_branches: usize,
    /// Number of operations lowered using an inlined immediate operand.
    pub imm_folded_ops: usize,
    /// Number of redundant instructions removed by post-isel peephole passes.
    pub peephole_eliminated: usize,
}

fn mark_non_imm(has_non_imm_use: &mut [bool], raw_node: u32) {
    if raw_node != NodeId::NONE.raw()
        && let Some(slot) = has_non_imm_use.get_mut(raw_node as usize)
    {
        *slot = true;
    }
}

fn decode_const_i64(node: UpqNode) -> Option<i64> {
    match node.opcode()? {
        OpCode::ConstInt => {
            let raw = node.imm64().unwrap_or_else(|| u64::from(node.a));
            Some(raw.cast_signed())
        }
        OpCode::ConstBool => Some(i64::from(node.a != 0)),
        _ => None,
    }
}

/// Analyzes all live nodes in `arena` to compute per-node SSA use counts and
/// identify constants within `[min_imm, max_imm]` that are consumed exclusively
/// in immediate-foldable operand positions.
///
/// Designed to be shared across x86-64 (`i8`/`i32`), AArch64 (`u12`: `0..=4095`),
/// and RV64 (`i12`: `-2048..=2047`).
#[must_use]
pub fn analyze_immediate_constants(
    arena: &UpqFunctionArena,
    min_imm: i64,
    max_imm: i64,
) -> ImmediateUseSummary {
    let n = arena.nodes.len();
    let mut use_counts = vec![0u32; n];
    let mut has_non_imm_use = vec![false; n];
    let mut operand_buf = Vec::new();

    for node in &arena.nodes {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };

        node_operand_ids(arena, node, &mut operand_buf);
        for &raw in &operand_buf {
            if let Some(slot) = use_counts.get_mut(raw as usize) {
                *slot = slot.saturating_add(1);
            }
        }

        match op {
            // Commutative ALU and integer compare instructions accept an immediate on
            // either operand slot, provided the same constant is not used on both sides.
            OpCode::IAdd | OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor | OpCode::ICmp => {
                if node.a == node.b {
                    mark_non_imm(&mut has_non_imm_use, node.a);
                }
            }
            // Asymmetric ALU and shift instructions accept an immediate only on RHS (`b`).
            OpCode::ISub | OpCode::Shl | OpCode::ShrU | OpCode::ShrS => {
                mark_non_imm(&mut has_non_imm_use, node.a);
            }
            // All other opcodes require materialized register/stack operands.
            _ => {
                for &raw in &operand_buf {
                    mark_non_imm(&mut has_non_imm_use, raw);
                }
            }
        }
    }

    let mut imm_only_consts = vec![false; n];
    if min_imm <= max_imm {
        let range = min_imm..=max_imm;
        for (idx, &node) in arena.nodes.iter().enumerate() {
            if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0
                || use_counts[idx] == 0
                || has_non_imm_use[idx]
            {
                continue;
            }
            if let Some(val) = decode_const_i64(node)
                && range.contains(&val)
            {
                imm_only_consts[idx] = true;
            }
        }
    }

    ImmediateUseSummary {
        imm_only_consts,
        use_counts,
    }
}

/// Returns `true` iff `arena` contains no live `Call`, `CallIndirect`, or
/// `EffPerform` nodes, enabling leaf frame-pointer elision across x86-64,
/// AArch64, and RV64 backends.
#[must_use]
pub fn is_leaf_function(arena: &UpqFunctionArena) -> bool {
    !arena.nodes.iter().any(|node| {
        (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
            && matches!(
                node.opcode(),
                Some(OpCode::Call | OpCode::CallIndirect | OpCode::EffPerform)
            )
    })
}

/// Strength-reduction helper mapping positive powers of two `2^k` to `Some(k)`
/// for `k in 1..63`, and returning `None` otherwise.
#[must_use]
pub fn is_power_of_two_shift(val: i64) -> Option<u8> {
    if val <= 1 {
        return None;
    }
    let bits = val.cast_unsigned();
    if bits.is_power_of_two() {
        let shift = u8::try_from(bits.trailing_zeros()).ok()?;
        if (1..63).contains(&shift) {
            return Some(shift);
        }
    }
    None
}

/// Returns `true` if `reg` belongs to the canonical [`ALLOCATABLE_REGS`] pool.
#[must_use]
pub fn is_allocatable_reg(reg: u8) -> bool {
    ALLOCATABLE_REGS.contains(&reg)
}

/// Returns `true` if `reg` belongs to the canonical [`CALLEE_SAVED_REGS`] set.
#[must_use]
pub fn is_callee_saved_reg(reg: u8) -> bool {
    CALLEE_SAVED_REGS.contains(&reg)
}

/// Collects distinct callee-saved register encodings used in `locations` in
/// deterministic [`CALLEE_SAVED_REGS`] order.
#[must_use]
pub fn collect_used_callee_saved(locations: &[Option<Location>]) -> Vec<u8> {
    let mut used = Vec::new();
    for &reg in &CALLEE_SAVED_REGS {
        if locations.contains(&Some(Location::Reg(reg))) {
            used.push(reg);
        }
    }
    used
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (i, &chunk) in block.as_chunks::<4>().0.iter().enumerate() {
        w[i] = u32::from_be_bytes(chunk);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;

    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Computes the canonical FIPS 180-4 SHA-256 digest of `data` without heap
/// allocation or external dependencies.
///
/// Shared across codegen container signing (such as Mach-O `LC_CODE_SIGNATURE`)
/// and reproducible artifact digests.
#[must_use]
pub fn sha256_digest(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_IV;
    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        sha256_compress(&mut state, block);
    }

    let mut tail = [0u8; 64];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;

    if rem.len() >= 56 {
        sha256_compress(&mut state, &tail);
        tail = [0u8; 64];
    }

    let bit_len = u64::try_from(data.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    tail[56..64].copy_from_slice(&bit_len.to_be_bytes());
    sha256_compress(&mut state, &tail);

    let mut out = [0u8; 32];
    for (word, dst) in state.iter().zip(out.as_chunks_mut::<4>().0.iter_mut()) {
        *dst = word.to_be_bytes();
    }
    out
}

/// Rounds `val` up to the next multiple of `align` (saturating on overflow).
///
/// Returns `val` unchanged when `align <= 1`.
#[must_use]
pub const fn align_up_u64(val: u64, align: u64) -> u64 {
    if align <= 1 {
        return val;
    }
    let rem = val % align;
    if rem == 0 {
        val
    } else {
        val.saturating_add(align - rem)
    }
}

/// Rounds `val` up to the next multiple of `align` (saturating on overflow).
///
/// Returns `val` unchanged when `align <= 1`.
#[must_use]
pub const fn align_up_usize(val: usize, align: usize) -> usize {
    if align <= 1 {
        return val;
    }
    let rem = val % align;
    if rem == 0 {
        val
    } else {
        val.saturating_add(align - rem)
    }
}

/// Returns the byte offset of `field_index` under the canonical 8-byte slot layout.
#[must_use]
pub fn struct_field_byte_offset(field_index: u32) -> u32 {
    field_index.saturating_mul(STRUCT_FIELD_SLOT_BYTES)
}

/// Returns the total byte size of a struct with `field_count` fields under the
/// canonical 8-byte slot layout.
#[must_use]
pub fn struct_total_byte_size(field_count: usize) -> u32 {
    u32::try_from(field_count)
        .unwrap_or(u32::MAX)
        .saturating_mul(STRUCT_FIELD_SLOT_BYTES)
}

/// Returns `true` if any function in `module` emits heap/arena allocations.
#[must_use]
pub fn module_uses_agg_arena(module: &UpqModule) -> bool {
    module.functions.iter().any(|f| {
        f.nodes.iter().any(|n| {
            matches!(
                n.opcode(),
                Some(
                    OpCode::StructNew
                        | OpCode::TupleNew
                        | OpCode::EnumNew
                        | OpCode::ArrayNew
                        | OpCode::SliceNew
                        | OpCode::Alloc
                        | OpCode::ConstSym
                )
            )
        })
    })
}

/// Decodes element/payload operand `NodeId`s for `EnumNew`, `ArrayNew`, `StructNew`, or `TupleNew`.
///
/// # Errors
///
/// Returns an error string if an extended operand slice `(off, len)` is out of bounds for `arena`.
pub fn decode_agg_or_enum_operands(
    arena: &UpqFunctionArena,
    node: UpqNode,
    op: OpCode,
) -> Result<Vec<u32>, String> {
    let none = NodeId::NONE.raw();
    match (op, node.meta_decoded().operand_enc()) {
        (OpCode::EnumNew, OperandEnc::ExtSlice) => arena
            .ext_slice(node.b, node.c)
            .map(<[u32]>::to_vec)
            .ok_or_else(|| format!("invalid EnumNew ext_operands ({}, {})", node.b, node.c)),
        (OpCode::EnumNew, _) => Ok([node.b, node.c]
            .into_iter()
            .filter(|&id| id != none)
            .collect()),
        (_, OperandEnc::ExtSlice) => arena
            .ext_slice(node.a, node.b)
            .map(<[u32]>::to_vec)
            .ok_or_else(|| {
                format!(
                    "invalid {} ext_operands ({}, {})",
                    op.name(),
                    node.a,
                    node.b
                )
            }),
        (OpCode::ArrayNew, _) => Ok([node.a, node.b, node.c]
            .into_iter()
            .filter(|&id| id != none)
            .collect()),
        _ => {
            let mut inline = Vec::new();
            if node.b != 0 || node.c != 0 {
                if node.b != none {
                    inline.push(node.b);
                }
                if node.c != 0 && node.c != none {
                    inline.push(node.c);
                }
            }
            Ok(inline)
        }
    }
}

/// Sequentializes parallel `(dst, src)` register or slot copies into an ordered
/// list of `(dst, src)` moves, eliding self-moves and breaking cycles via
/// `scratch_reg`.
///
/// Canonical SSA `Phi` edge elimination primitive shared across x86-64, AArch64,
/// and RV64 backends.
#[must_use]
pub fn resolve_parallel_copies(copies: &[(u32, u32)], scratch_reg: u32) -> Vec<(u32, u32)> {
    let mut pending: Vec<(u32, u32)> = copies
        .iter()
        .copied()
        .filter(|&(dst, src)| dst != src)
        .collect();
    let mut ordered = Vec::with_capacity(pending.len());

    while !pending.is_empty() {
        if let Some(ready_idx) = pending
            .iter()
            .position(|&(dst, _)| !pending.iter().any(|&(_, src)| src == dst))
        {
            ordered.push(pending.remove(ready_idx));
            continue;
        }

        // Every remaining destination is also read as a source: break a cycle by
        // spilling one destination into `scratch_reg` and redirecting reads from it.
        let break_idx = pending
            .iter()
            .position(|&(dst, _)| dst != scratch_reg)
            .unwrap_or(0);
        let saved_reg = pending[break_idx].0;
        if saved_reg == scratch_reg {
            ordered.push(pending.remove(break_idx));
            continue;
        }

        ordered.push((scratch_reg, saved_reg));
        for &mut (_, ref mut src) in &mut pending {
            if *src == saved_reg {
                *src = scratch_reg;
            }
        }
        pending.retain(|&(dst, src)| dst != src);
    }

    ordered
}
