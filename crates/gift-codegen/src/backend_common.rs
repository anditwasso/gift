#![forbid(unsafe_code)]
//! Shared target-independent native backend foundation for `GPQ-SSA` (`UpqFunctionArena`)
//! and native binary containers (`elf64`, `macho64`, `pe64`).
//!
//! Extracts common analysis, leaf-function detection, strength-reduction, register-set
//! query, codegen telemetry, FIPS 180-4 SHA-256 digesting, alignment, canonical struct
//! layout, and SSA `Phi` parallel-copy sequentialization primitives shared across the
//! x86-64, AArch64, and RV64 native code generators and container emitters.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use gift_ir::unified_kernel::node_operand_ids;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, UpqFunctionArena, UpqNode};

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

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, ZoneTag};

    fn meta(grade: MultGrade) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            grade,
            OperandEnc::Inline3,
        )
    }

    fn const_i64(val: i64, flags: NodeFlags) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            flags,
            val.cast_unsigned(),
            0,
        )
    }

    #[test]
    fn analyze_immediate_constants_respects_target_ranges_and_use_sites() {
        let empty = UpqFunctionArena::new(1, 1);
        let empty_summary = analyze_immediate_constants(&empty, -2048, 2047);
        assert!(empty_summary.imm_only_consts.is_empty());
        assert!(empty_summary.use_counts.is_empty());

        let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        let dead = NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED);

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let p0 = cfg.emit(
            UpqNode::new(OpCode::Param, meta(MultGrade::Unrestricted), pure, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c_small_pos = cfg.emit(const_i64(42, pure), TY_I64, DebugSpan::DUMMY);
        let c_neg = cfg.emit(const_i64(-100, pure), TY_I64, DebugSpan::DUMMY);
        let c_u12_only = cfg.emit(const_i64(3000, pure), TY_I64, DebugSpan::DUMMY);
        let c_lhs_sub = cfg.emit(const_i64(7, pure), TY_I64, DebugSpan::DUMMY);
        let c_ret_used = cfg.emit(const_i64(9, pure), TY_I64, DebugSpan::DUMMY);
        let c_unused = cfg.emit(const_i64(5, pure), TY_I64, DebugSpan::DUMMY);

        // Immediate-only uses: IAdd(p0, 42), IAdd(t0, -100), ISub(t1, 3000)
        let t0 = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta(MultGrade::Unrestricted),
                pure,
                p0.raw(),
                c_small_pos.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t1 = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta(MultGrade::Unrestricted),
                pure,
                t0.raw(),
                c_neg.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t2 = cfg.emit(
            UpqNode::new(
                OpCode::ISub,
                meta(MultGrade::Unrestricted),
                pure,
                t1.raw(),
                c_u12_only.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Non-immediate LHS of ISub: ISub(7, t2)
        let t3 = cfg.emit(
            UpqNode::new(
                OpCode::ISub,
                meta(MultGrade::Unrestricted),
                pure,
                c_lhs_sub.raw(),
                t2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Dead consumer must not count as a use or disqualify c_small_pos.
        let _dead_ret = cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta(MultGrade::Zero),
                dead,
                c_small_pos.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        // Live Return uses c_ret_used (mixed with an IAdd use) -> not immediate-only.
        let _t4 = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta(MultGrade::Unrestricted),
                pure,
                t3.raw(),
                c_ret_used.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta(MultGrade::Zero),
                term,
                c_ret_used.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = cfg.finish(2, 1);

        // RV64 i12: [-2048, 2047]
        let rv64 = analyze_immediate_constants(&arena, -2048, 2047);
        assert_eq!(rv64.use_count(c_small_pos), 1);
        assert_eq!(rv64.use_count(c_ret_used), 2);
        assert_eq!(rv64.use_count(c_unused), 0);
        assert!(rv64.is_imm_only(c_small_pos));
        assert!(rv64.is_imm_only(c_neg));
        assert!(!rv64.is_imm_only(c_u12_only));
        assert!(!rv64.is_imm_only(c_lhs_sub));
        assert!(!rv64.is_imm_only(c_ret_used));
        assert!(!rv64.is_imm_only(c_unused));

        // AArch64 u12: [0, 4095]
        let a64 = analyze_immediate_constants(&arena, 0, 4095);
        assert!(a64.is_imm_only(c_small_pos));
        assert!(!a64.is_imm_only(c_neg));
        assert!(a64.is_imm_only(c_u12_only));

        // x86-64 i32: [i32::MIN, i32::MAX]
        let x64 = analyze_immediate_constants(&arena, i64::from(i32::MIN), i64::from(i32::MAX));
        assert!(x64.is_imm_only(c_small_pos));
        assert!(x64.is_imm_only(c_neg));
        assert!(x64.is_imm_only(c_u12_only));
        assert!(!x64.is_imm_only(NodeId::NONE));
    }

    #[test]
    fn is_leaf_function_detects_calls_indirect_calls_and_effects() {
        let pure = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let term = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        let dead = NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED);

        // Empty arena is a leaf.
        assert!(is_leaf_function(&UpqFunctionArena::new(1, 1)));

        // Pure arithmetic + Return + dead Call is still a leaf.
        let mut leaf_cfg = CfgBuilder::new();
        let b0 = leaf_cfg.new_block();
        leaf_cfg.switch_to_block(b0);
        let c = leaf_cfg.emit(const_i64(10, pure), TY_I64, DebugSpan::DUMMY);
        let _dead_call = leaf_cfg.emit(
            UpqNode::new(
                OpCode::Call,
                meta(MultGrade::Unrestricted),
                dead,
                1,
                NodeId::NONE.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        leaf_cfg.emit(
            UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, c.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        assert!(is_leaf_function(&leaf_cfg.finish(2, 1)));

        // Live Call, CallIndirect, and EffPerform each mark the function non-leaf.
        for op in [OpCode::Call, OpCode::CallIndirect, OpCode::EffPerform] {
            let mut cfg = CfgBuilder::new();
            let blk = cfg.new_block();
            cfg.switch_to_block(blk);
            let res = cfg.emit(
                UpqNode::new(
                    op,
                    meta(MultGrade::Unrestricted),
                    NodeFlags::EMPTY,
                    1,
                    NodeId::NONE.raw(),
                    NodeId::NONE.raw(),
                ),
                TY_I64,
                DebugSpan::DUMMY,
            );
            cfg.emit(
                UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, res.raw(), 0, 0),
                TY_UNIT,
                DebugSpan::DUMMY,
            );
            assert!(
                !is_leaf_function(&cfg.finish(3, 1)),
                "expected {op:?} to be non-leaf"
            );
        }
    }

    #[test]
    fn is_power_of_two_shift_covers_boundaries_and_non_powers() {
        for non_pow in [
            i64::MIN,
            -16,
            -2,
            -1,
            0,
            1,
            3,
            5,
            6,
            12,
            (1_i64 << 62) + 1,
            i64::MAX,
        ] {
            assert_eq!(
                is_power_of_two_shift(non_pow),
                None,
                "unexpected shift for {non_pow}"
            );
        }
        for k in 1u8..63 {
            let val = 1_i64 << k;
            assert_eq!(
                is_power_of_two_shift(val),
                Some(k),
                "expected 2^{k} -> Some({k})"
            );
        }
    }

    #[test]
    fn regalloc_helpers_and_metrics_default_behave_deterministically() {
        assert!(is_allocatable_reg(ALLOCATABLE_REGS[0]));
        assert!(is_callee_saved_reg(CALLEE_SAVED_REGS[0]));
        assert!(!is_callee_saved_reg(8));

        let locs = [
            Some(Location::Reg(15)),
            Some(Location::SpillSlot(0)),
            Some(Location::Reg(8)),
            Some(Location::Reg(3)),
            Some(Location::Reg(15)),
            None,
        ];
        assert_eq!(collect_used_callee_saved(&locs), vec![3, 15]);
        assert_eq!(NativeCodegenMetrics::default().code_bytes, 0);
    }

    #[test]
    fn sha256_digest_matches_fips_180_4_test_vectors() {
        // FIPS 180-4 / NIST empty string ""
        let expected_empty: [u8; 32] = [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55,
        ];
        assert_eq!(sha256_digest(b""), expected_empty);

        // FIPS 180-4 single-block vector "abc"
        let expected_abc: [u8; 32] = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(sha256_digest(b"abc"), expected_abc);

        // FIPS 180-4 two-block boundary vector (56 bytes -> triggers extra padding block)
        let expected_56: [u8; 32] = [
            0x24, 0x8d, 0x6a, 0x61, 0xd2, 0x06, 0x38, 0xb8, 0xe5, 0xc0, 0x26, 0x93, 0x0c, 0x3e,
            0x60, 0x39, 0xa3, 0x3c, 0xe4, 0x59, 0x64, 0xff, 0x21, 0x67, 0xf6, 0xec, 0xed, 0xd4,
            0x19, 0xdb, 0x06, 0xc1,
        ];
        assert_eq!(
            sha256_digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            expected_56
        );
    }

    #[test]
    fn alignment_and_struct_layout_helpers_handle_boundaries() {
        assert_eq!(align_up_u64(0, 16), 0);
        assert_eq!(align_up_u64(1, 16), 16);
        assert_eq!(align_up_u64(16, 16), 16);
        assert_eq!(align_up_u64(17, 16), 32);
        assert_eq!(align_up_u64(4097, 4096), 8192);
        assert_eq!(align_up_u64(13, 0), 13);
        assert_eq!(align_up_u64(13, 1), 13);
        assert_eq!(align_up_u64(10, 6), 12);
        assert_eq!(align_up_u64(u64::MAX, 16), u64::MAX);

        assert_eq!(align_up_usize(0, 8), 0);
        assert_eq!(align_up_usize(5, 8), 8);
        assert_eq!(align_up_usize(8, 8), 8);
        assert_eq!(align_up_usize(4097, 4096), 8192);
        assert_eq!(align_up_usize(7, 0), 7);
        assert_eq!(align_up_usize(7, 1), 7);
        assert_eq!(align_up_usize(usize::MAX, 8), usize::MAX);

        assert_eq!(struct_field_byte_offset(0), 0);
        assert_eq!(struct_field_byte_offset(1), 8);
        assert_eq!(struct_field_byte_offset(5), 40);
        assert_eq!(struct_total_byte_size(0), 0);
        assert_eq!(struct_total_byte_size(1), 8);
        assert_eq!(struct_total_byte_size(4), 32);
    }

    fn simulate_moves(initial: &[u32; 8], moves: &[(u32, u32)]) -> [u32; 8] {
        let mut regs = *initial;
        for &(dst, src) in moves {
            regs[dst as usize] = regs[src as usize];
        }
        regs
    }

    #[test]
    fn resolve_parallel_copies_handles_self_moves_chains_and_cycles() {
        const SCRATCH: u32 = 7;
        let initial = [10, 20, 30, 40, 50, 60, 70, 0];

        // Self-move elision.
        assert!(resolve_parallel_copies(&[(1, 1), (2, 2)], SCRATCH).is_empty());

        // Chain: (1 <- 2, 2 <- 3), tested in both input orders.
        for chain in [&[(1, 2), (2, 3)][..], &[(2, 3), (1, 2)][..]] {
            let seq = resolve_parallel_copies(chain, SCRATCH);
            assert_eq!(seq, vec![(1, 2), (2, 3)]);
            let after = simulate_moves(&initial, &seq);
            assert_eq!(after[1], initial[2]);
            assert_eq!(after[2], initial[3]);
            assert_eq!(after[3], initial[3]);
        }

        // Swap cycle: (1 <- 2, 2 <- 1).
        let swap_seq = resolve_parallel_copies(&[(1, 2), (2, 1)], SCRATCH);
        assert_eq!(swap_seq, vec![(SCRATCH, 1), (1, 2), (2, SCRATCH)]);
        let after_swap = simulate_moves(&initial, &swap_seq);
        assert_eq!(after_swap[1], initial[2]);
        assert_eq!(after_swap[2], initial[1]);

        // 3-cycle + independent chain + self-move in one batch.
        let mixed = [(1, 2), (2, 3), (3, 1), (4, 5), (5, 5), (0, 1)];
        let mixed_seq = resolve_parallel_copies(&mixed, SCRATCH);
        let after_mixed = simulate_moves(&initial, &mixed_seq);
        assert_eq!(after_mixed[0], initial[1]);
        assert_eq!(after_mixed[1], initial[2]);
        assert_eq!(after_mixed[2], initial[3]);
        assert_eq!(after_mixed[3], initial[1]);
        assert_eq!(after_mixed[4], initial[5]);
        assert_eq!(after_mixed[5], initial[5]);
    }
}
