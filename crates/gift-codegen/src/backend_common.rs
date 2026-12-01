#![forbid(unsafe_code)]
//! Shared target-independent native backend skeleton for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! Extracts common analysis, leaf-function detection, strength-reduction, register-set
//! query, and codegen telemetry primitives shared across the x86-64, AArch64, and RV64
//! native code generators.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use gift_ir::unified_kernel::node_operand_ids;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, UpqFunctionArena, UpqNode};

use crate::regalloc::{ALLOCATABLE_REGS, CALLEE_SAVED_REGS, Location};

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
        !id.is_none() && self.imm_only_consts.get(id.index()).copied().unwrap_or(false)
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

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, ZoneTag};

    fn meta(grade: MultGrade) -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, grade, OperandEnc::Inline3)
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
            UpqNode::new(OpCode::IAdd, meta(MultGrade::Unrestricted), pure, p0.raw(), c_small_pos.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t1 = cfg.emit(
            UpqNode::new(OpCode::IAdd, meta(MultGrade::Unrestricted), pure, t0.raw(), c_neg.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t2 = cfg.emit(
            UpqNode::new(OpCode::ISub, meta(MultGrade::Unrestricted), pure, t1.raw(), c_u12_only.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Non-immediate LHS of ISub: ISub(7, t2)
        let t3 = cfg.emit(
            UpqNode::new(OpCode::ISub, meta(MultGrade::Unrestricted), pure, c_lhs_sub.raw(), t2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Dead consumer must not count as a use or disqualify c_small_pos.
        let _dead_ret = cfg.emit(
            UpqNode::new(OpCode::Return, meta(MultGrade::Zero), dead, c_small_pos.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        // Live Return uses c_ret_used (mixed with an IAdd use) -> not immediate-only.
        let _t4 = cfg.emit(
            UpqNode::new(OpCode::IAdd, meta(MultGrade::Unrestricted), pure, t3.raw(), c_ret_used.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = cfg.emit(
            UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, c_ret_used.raw(), 0, 0),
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
            UpqNode::new(OpCode::Call, meta(MultGrade::Unrestricted), dead, 1, NodeId::NONE.raw(), NodeId::NONE.raw()),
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
                UpqNode::new(op, meta(MultGrade::Unrestricted), NodeFlags::EMPTY, 1, NodeId::NONE.raw(), NodeId::NONE.raw()),
                TY_I64,
                DebugSpan::DUMMY,
            );
            cfg.emit(
                UpqNode::new(OpCode::Return, meta(MultGrade::Zero), term, res.raw(), 0, 0),
                TY_UNIT,
                DebugSpan::DUMMY,
            );
            assert!(!is_leaf_function(&cfg.finish(3, 1)), "expected {op:?} to be non-leaf");
        }
    }

    #[test]
    fn is_power_of_two_shift_covers_boundaries_and_non_powers() {
        for non_pow in [i64::MIN, -16, -2, -1, 0, 1, 3, 5, 6, 12, (1_i64 << 62) + 1, i64::MAX] {
            assert_eq!(is_power_of_two_shift(non_pow), None, "unexpected shift for {non_pow}");
        }
        for k in 1u8..63 {
            let val = 1_i64 << k;
            assert_eq!(is_power_of_two_shift(val), Some(k), "expected 2^{k} -> Some({k})");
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
}
