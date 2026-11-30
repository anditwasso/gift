#![forbid(unsafe_code)]
//! Poletto & Sarkar Linear-Scan Register Allocator for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! Allocates SSA values across the 9 non-ABI/non-scratch x86-64 general-purpose
//! registers (`rbx`, `r12`–`r15`, `r8`–`r11`), keeping `rax`, `rcx`, `rdx`, `rsp`,
//! `rbp`, `rsi`, and `rdi` free for ABI arguments, division/shift scratch, and frame
//! management.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use gift_ir::upq::{NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// The 9 allocatable x86-64 general-purpose registers in deterministic allocation order:
/// `rbx (3)`, `r12 (12)`, `r13 (13)`, `r14 (14)`, `r15 (15)`, `r8 (8)`, `r9 (9)`,
/// `r10 (10)`, `r11 (11)`.
///
/// Registers `rax (0)`, `rcx (1)`, `rdx (2)`, `rsp (4)`, `rbp (5)`, `rsi (6)`, and
/// `rdi (7)` are reserved for ABI calling conventions, scratch operations, and stack/frame
/// pointers.
pub const ALLOCATABLE_REGS: [u8; 9] = [3, 12, 13, 14, 15, 8, 9, 10, 11];

/// Subset of [`ALLOCATABLE_REGS`] that are callee-saved under both System V AMD64
/// and Windows x64 ABIs (`rbx`, `r12`, `r13`, `r14`, `r15`).
pub const CALLEE_SAVED_REGS: [u8; 5] = [3, 12, 13, 14, 15];

/// Physical storage location assigned to an SSA node by linear-scan allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    /// Hardware x86-64 GPR encoding (`0..=15`, matching `x86_64::Reg`).
    Reg(u8),
    /// Deterministic zero-based stack spill slot index.
    SpillSlot(u32),
}

/// Closed linear live range `[start, end]` for a single value-producing SSA node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveInterval {
    /// Dense index into `UpqFunctionArena::nodes`.
    pub node_id: u32,
    /// Linear program point where the value is defined.
    pub start: u32,
    /// Last linear program point where the value is live.
    pub end: u32,
}

/// Complete register-allocation plan for a single `UpqFunctionArena`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegAllocPlan {
    /// Dense 1:1 per-node assignment (`None` for non-value or dead/erased nodes).
    pub locations: Vec<Option<Location>>,
    /// Total number of distinct spill slots allocated (`0..spill_slots`).
    pub spill_slots: u32,
    /// Unique callee-saved GPR encodings used in `locations`, in deterministic order.
    pub used_callee_saved: Vec<u8>,
    /// Number of value-producing nodes assigned to a physical register.
    pub register_assigned: usize,
    /// Total number of value-producing nodes considered by the allocator.
    pub total_values: usize,
}

impl RegAllocPlan {
    /// Returns the integer percentage (`0..=100`) of values assigned to hardware registers.
    ///
    /// Returns `100` when `total_values == 0`.
    #[must_use]
    pub fn register_hit_rate_pct(&self) -> u32 {
        if self.total_values == 0 {
            return 100;
        }
        let scaled = self.register_assigned.saturating_mul(100) / self.total_values;
        u32::try_from(scaled).unwrap_or(100)
    }
}

/// Computes sorted closed `[start, end]` live intervals for every live, value-producing
/// node in `arena`.
///
/// Intervals are sorted by increasing `(start, end, node_id)`. When `block_spans`
/// contain CFG back-edges (`target_block <= current_block`), intervals live across
/// the loop header are extended through the end of the back-edge block.
#[must_use]
pub fn compute_live_intervals(arena: &UpqFunctionArena) -> Vec<LiveInterval> {
    let node_count = arena.nodes.len();
    if node_count == 0 {
        return Vec::new();
    }

    let mut is_value = vec![false; node_count];
    let mut end_pos = vec![0u32; node_count];

    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        if let Some(op) = node.opcode()
            && defines_value(op)
        {
            is_value[idx] = true;
            end_pos[idx] = idx as u32;
        }
    }

    let mut operands_buf = Vec::with_capacity(8);
    for (use_idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };
        operands_buf.clear();
        collect_node_operands(arena, *node, op, &mut operands_buf);
        let use_pos = use_idx as u32;
        for &raw_op in &operands_buf {
            let op_idx = raw_op as usize;
            if op_idx < node_count && is_value[op_idx] && use_pos > end_pos[op_idx] {
                end_pos[op_idx] = use_pos;
            }
        }
    }

    // Extend intervals across CFG loop back-edges so loop-carried and loop-invariant
    // values remain live through the entire loop body.
    let back_edges = collect_loop_back_edges(arena);
    if !back_edges.is_empty() {
        for &(header_start, back_edge_end, header_block_idx, pred_block_idx) in &back_edges {
            for (idx, &val) in is_value.iter().enumerate() {
                if !val {
                    continue;
                }
                let start = idx as u32;
                if start <= header_start && end_pos[idx] >= header_start {
                    end_pos[idx] = end_pos[idx].max(back_edge_end);
                }
            }
            // Also extend values fed into loop-header Phi nodes along the back-edge.
            if let Some(header_span) = arena.block_spans.get(header_block_idx) {
                let h_start = header_span.node_start as usize;
                let h_end = h_start.saturating_add(header_span.node_len as usize).min(node_count);
                for phi_node in &arena.nodes[h_start..h_end] {
                    if phi_node.opcode() != Some(OpCode::Phi) {
                        break;
                    }
                    if matches!(phi_node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                        && let Some(pairs) = arena.ext_slice(phi_node.a, phi_node.b)
                    {
                        let (chunks, _) = pairs.as_chunks::<2>();
                        for chunk in chunks {
                            if chunk[0] == pred_block_idx {
                                let src_idx = chunk[1] as usize;
                                if src_idx < node_count && is_value[src_idx] {
                                    end_pos[src_idx] = end_pos[src_idx].max(back_edge_end);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut intervals = Vec::new();
    for (idx, &val) in is_value.iter().enumerate() {
        if val {
            let start = idx as u32;
            intervals.push(LiveInterval {
                node_id: start,
                start,
                end: end_pos[idx].max(start),
            });
        }
    }

    intervals.sort_by_key(|iv| (iv.start, iv.end, iv.node_id));
    intervals
}

/// Active interval currently occupying one of [`ALLOCATABLE_REGS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveEntry {
    interval: LiveInterval,
    reg_slot: usize,
}

/// Runs Poletto & Sarkar Linear-Scan Register Allocation over `arena` using
/// [`ALLOCATABLE_REGS`].
///
/// Guarantees that no two intervals with overlapping closed `[start, end]` ranges
/// share the same hardware register, and spills the longest-ending active interval
/// to a deterministic `Location::SpillSlot(u32)` whenever live pressure exceeds 9.
#[must_use]
pub fn allocate_registers(arena: &UpqFunctionArena) -> RegAllocPlan {
    let intervals = compute_live_intervals(arena);
    let total_values = intervals.len();
    let mut locations: Vec<Option<Location>> = vec![None; arena.nodes.len()];

    let mut active: Vec<ActiveEntry> = Vec::with_capacity(ALLOCATABLE_REGS.len());
    let mut reg_in_use = [false; ALLOCATABLE_REGS.len()];
    let mut next_spill_slot: u32 = 0;

    for iv in intervals {
        // 1. ExpireOldIntervals: free registers whose intervals ended strictly before `iv.start`.
        let mut expired = 0usize;
        while expired < active.len() && active[expired].interval.end < iv.start {
            reg_in_use[active[expired].reg_slot] = false;
            expired += 1;
        }
        if expired > 0 {
            active.drain(0..expired);
        }

        // 2. Assign a free register if one is available; otherwise spill longest-ending interval.
        if let Some(reg_slot) = reg_in_use.iter().position(|&used| !used) {
            reg_in_use[reg_slot] = true;
            locations[iv.node_id as usize] = Some(Location::Reg(ALLOCATABLE_REGS[reg_slot]));
            insert_active_sorted(&mut active, ActiveEntry { interval: iv, reg_slot });
        } else if let Some(&longest) = active.last()
            && longest.interval.end > iv.end
        {
            // Evict the longest-ending active interval to a spill slot and give its register to `iv`.
            let _ = active.pop();
            let slot = next_spill_slot;
            next_spill_slot = next_spill_slot.saturating_add(1);
            locations[longest.interval.node_id as usize] = Some(Location::SpillSlot(slot));
            locations[iv.node_id as usize] =
                Some(Location::Reg(ALLOCATABLE_REGS[longest.reg_slot]));
            insert_active_sorted(
                &mut active,
                ActiveEntry {
                    interval: iv,
                    reg_slot: longest.reg_slot,
                },
            );
        } else {
            // Current interval ends at or after all active intervals; spill it directly.
            let slot = next_spill_slot;
            next_spill_slot = next_spill_slot.saturating_add(1);
            locations[iv.node_id as usize] = Some(Location::SpillSlot(slot));
        }
    }

    let register_assigned = locations
        .iter()
        .filter(|loc| matches!(loc, Some(Location::Reg(_))))
        .count();

    let mut used_callee_saved = Vec::with_capacity(CALLEE_SAVED_REGS.len());
    for &reg in &CALLEE_SAVED_REGS {
        if locations.contains(&Some(Location::Reg(reg))) {
            used_callee_saved.push(reg);
        }
    }

    RegAllocPlan {
        locations,
        spill_slots: next_spill_slot,
        used_callee_saved,
        register_assigned,
        total_values,
    }
}

/// Inserts `entry` into `active`, maintaining ascending `(interval.end, interval.node_id)` order.
fn insert_active_sorted(active: &mut Vec<ActiveEntry>, entry: ActiveEntry) {
    let key = (entry.interval.end, entry.interval.node_id);
    let pos = active
        .binary_search_by_key(&key, |e| (e.interval.end, e.interval.node_id))
        .unwrap_or_else(|idx| idx);
    active.insert(pos, entry);
}

/// Returns `true` if `op` produces a runtime SSA value that requires a storage location.
const fn defines_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::Store
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::MemCopy
            | OpCode::Fence
            | OpCode::SliceSet
            | OpCode::EffAbort
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::EpochBarrier
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::VecStore
    )
}

/// Extracts all `NodeId` operand references consumed by `node` into `out`.
fn collect_node_operands(
    arena: &UpqFunctionArena,
    node: UpqNode,
    op: OpCode,
    out: &mut Vec<u32>,
) {
    let enc = node.meta_decoded().operand_enc();
    let none = NodeId::NONE.raw();

    match op {
        // Zero-operand or immediate/block-only opcodes.
        OpCode::Nop
        | OpCode::Param
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Fence
        | OpCode::EvidenceGet
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CostTick
        | OpCode::PotentialShift => {}

        // Phi: ExtSlice carries (pred_block_id, value_node_id) pairs.
        OpCode::Phi => match enc {
            OperandEnc::ExtSlice => {
                if let Some(pairs) = arena.ext_slice(node.a, node.b) {
                    let (chunks, _) = pairs.as_chunks::<2>();
                    for chunk in chunks {
                        if chunk[1] != none {
                            out.push(chunk[1]);
                        }
                    }
                }
            }
            OperandEnc::Inline3 => {
                push_if_some(out, node.a, none);
                push_if_some(out, node.b, none);
                push_if_some(out, node.c, none);
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        },

        // Control-flow / single-value consumers (`node.a` only; `b`/`c` are block IDs or unused).
        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::ClosureEnv
        | OpCode::EffAbort
        | OpCode::EvidencePush
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => {
            push_if_some(out, node.a, none);
        }

        // Direct calls: `node.a` is callee fn_def_id; args are in ExtSlice(b, c) or inline (b, c).
        OpCode::Call | OpCode::TailCall => match enc {
            OperandEnc::ExtSlice => {
                if let Some(args) = arena.ext_slice(node.b, node.c) {
                    for &arg in args {
                        push_if_some(out, arg, none);
                    }
                }
            }
            OperandEnc::Inline3 => {
                push_if_some(out, node.b, none);
                push_if_some(out, node.c, none);
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        },

        // Indirect call: `node.a` is callee pointer; args in ExtSlice(b, c) or inline (b, c).
        OpCode::CallIndirect => {
            push_if_some(out, node.a, none);
            match enc {
                OperandEnc::ExtSlice => {
                    if let Some(args) = arena.ext_slice(node.b, node.c) {
                        for &arg in args {
                            push_if_some(out, arg, none);
                        }
                    }
                }
                OperandEnc::Inline3 => {
                    push_if_some(out, node.b, none);
                    push_if_some(out, node.c, none);
                }
                OperandEnc::Imm64 | OperandEnc::VecDesc => {}
            }
        }

        // Binary value consumers (`node.a`, `node.b`; `node.c` is predicate/field/flags/unused).
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::Store
        | OpCode::FieldAddr
        | OpCode::IndexAddr
        | OpCode::SliceGet
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            push_if_some(out, node.a, none);
            push_if_some(out, node.b, none);
        }

        // Ternary value consumers (`node.a`, `node.b`, `node.c`).
        OpCode::Select | OpCode::CtSelect | OpCode::MemCopy | OpCode::SliceSet => {
            push_if_some(out, node.a, none);
            push_if_some(out, node.b, none);
            push_if_some(out, node.c, none);
        }

        // Aggregate / variadic constructors.
        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::SliceNew => match enc {
            OperandEnc::ExtSlice => {
                if let Some(elems) = arena.ext_slice(node.a, node.b) {
                    for &elem in elems {
                        push_if_some(out, elem, none);
                    }
                }
            }
            OperandEnc::Inline3 => {
                push_if_some(out, node.a, none);
                push_if_some(out, node.b, none);
                push_if_some(out, node.c, none);
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        },

        // Tagged / effect / allocation constructors with metadata in `a` and operands in `(b, c)`.
        OpCode::EnumNew
        | OpCode::Alloc
        | OpCode::ReuseConstruct
        | OpCode::ClosureNew
        | OpCode::EffPerform
        | OpCode::EffHandle
        | OpCode::EffResume => match enc {
            OperandEnc::ExtSlice => {
                if let Some(args) = arena.ext_slice(node.b, node.c) {
                    for &arg in args {
                        push_if_some(out, arg, none);
                    }
                }
            }
            OperandEnc::Inline3 => {
                push_if_some(out, node.a, none);
                push_if_some(out, node.b, none);
                push_if_some(out, node.c, none);
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        },
    }
}

#[inline]
fn push_if_some(out: &mut Vec<u32>, raw_id: u32, none_sentinel: u32) {
    if raw_id != none_sentinel {
        out.push(raw_id);
    }
}

/// Collects CFG loop back-edges as `(header_node_start, back_edge_node_end, header_block_idx, pred_block_idx)`.
fn collect_loop_back_edges(arena: &UpqFunctionArena) -> Vec<(u32, u32, usize, u32)> {
    let mut edges = Vec::new();
    let block_count = arena.block_spans.len();
    if block_count == 0 {
        return edges;
    }

    for (blk_idx, span) in arena.block_spans.iter().enumerate() {
        if span.node_len == 0 {
            continue;
        }
        let back_edge_end = span.node_start.saturating_add(span.node_len - 1);
        let Some(term) = arena.nodes.get(back_edge_end as usize) else {
            continue;
        };
        let Some(op) = term.opcode() else {
            continue;
        };

        let mut targets = [None; 2];
        match op {
            OpCode::Jump => {
                targets[0] = Some(term.a as usize);
            }
            OpCode::Branch => {
                targets[0] = Some(term.b as usize);
                targets[1] = Some(term.c as usize);
            }
            _ => {}
        }

        for target in targets.into_iter().flatten() {
            if target <= blk_idx
                && let Some(header_span) = arena.block_spans.get(target)
            {
                edges.push((header_span.node_start, back_edge_end, target, blk_idx as u32));
            }
        }
    }

    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn pure_inline_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn const_i64(val: u64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val,
            0,
        )
    }

    fn binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            pure_inline_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            0,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    /// Verifies the fundamental linear-scan safety invariant: no two intervals with
    /// overlapping closed `[start, end]` ranges are assigned the same hardware register.
    fn assert_no_register_conflicts(intervals: &[LiveInterval], plan: &RegAllocPlan) {
        for (i, a) in intervals.iter().enumerate() {
            let Some(Location::Reg(reg_a)) = plan.locations[a.node_id as usize] else {
                continue;
            };
            assert!(
                ALLOCATABLE_REGS.contains(&reg_a),
                "register {reg_a} is outside ALLOCATABLE_REGS"
            );
            for b in &intervals[(i + 1)..] {
                if let Some(Location::Reg(reg_b)) = plan.locations[b.node_id as usize]
                    && reg_a == reg_b
                {
                    let disjoint = a.end < b.start || b.end < a.start;
                    assert!(
                        disjoint,
                        "register conflict on reg {reg_a} between {a:?} and {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn empty_arena_produces_empty_plan_with_full_hit_rate() {
        let arena = UpqFunctionArena::new(1, 1);
        let intervals = compute_live_intervals(&arena);
        assert!(intervals.is_empty());

        let plan = allocate_registers(&arena);
        assert!(plan.locations.is_empty());
        assert_eq!(plan.spill_slots, 0);
        assert!(plan.used_callee_saved.is_empty());
        assert_eq!(plan.register_assigned, 0);
        assert_eq!(plan.total_values, 0);
        assert_eq!(plan.register_hit_rate_pct(), 100);
    }

    #[test]
    fn low_pressure_function_achieves_100_pct_register_allocation() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let p0 = cfg.emit(
            UpqNode::new(
                OpCode::Param,
                pure_inline_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c1 = cfg.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c2 = cfg.emit(const_i64(32), TY_I64, DebugSpan::DUMMY);
        let sum = cfg.emit(binop(OpCode::IAdd, p0, c1), TY_I64, DebugSpan::DUMMY);
        let prod = cfg.emit(binop(OpCode::IMul, sum, c2), TY_I64, DebugSpan::DUMMY);
        let ret = cfg.emit(ret_node(prod), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(1, 1);
        let intervals = compute_live_intervals(&arena);
        let plan = allocate_registers(&arena);

        assert_eq!(plan.total_values, 5);
        assert_eq!(plan.register_assigned, 5);
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(plan.register_hit_rate_pct(), 100);
        assert_eq!(plan.locations[ret.index()], None);
        assert!(!plan.used_callee_saved.is_empty());
        assert_no_register_conflicts(&intervals, &plan);
    }

    #[test]
    fn sequential_chain_reuses_expired_registers_without_spilling() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let mut acc = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        for step in 2u64..=20 {
            let k = cfg.emit(const_i64(step), TY_I64, DebugSpan::DUMMY);
            acc = cfg.emit(binop(OpCode::IAdd, acc, k), TY_I64, DebugSpan::DUMMY);
        }
        cfg.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(2, 1);
        let intervals = compute_live_intervals(&arena);
        let plan = allocate_registers(&arena);

        assert_eq!(plan.total_values, 39);
        assert_eq!(plan.register_assigned, 39);
        assert_eq!(plan.spill_slots, 0);
        assert_eq!(plan.register_hit_rate_pct(), 100);
        assert_no_register_conflicts(&intervals, &plan);
    }

    #[test]
    fn high_pressure_spills_cleanly_when_more_than_9_values_live() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        // Define 12 constants that are all simultaneously live until summed at the end.
        let mut vals = Vec::with_capacity(12);
        for i in 0u64..12 {
            vals.push(cfg.emit(const_i64(i + 1), TY_I64, DebugSpan::DUMMY));
        }

        // Consume all 12 values so all 12 overlap at node 11.
        let mut acc = vals[0];
        for &v in vals.iter().skip(1) {
            acc = cfg.emit(binop(OpCode::IAdd, acc, v), TY_I64, DebugSpan::DUMMY);
        }
        cfg.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(3, 1);
        let intervals = compute_live_intervals(&arena);
        let plan = allocate_registers(&arena);

        assert_eq!(plan.total_values, 23);
        assert!(
            plan.spill_slots >= 3,
            "expected at least 3 spill slots for 12 simultaneously live values, got {}",
            plan.spill_slots
        );
        assert_eq!(
            plan.register_assigned + (plan.spill_slots as usize),
            plan.total_values
        );
        assert!(plan.register_hit_rate_pct() < 100);
        assert_eq!(plan.used_callee_saved, CALLEE_SAVED_REGS.to_vec());

        // Verify spill slot numbering is contiguous and deterministic (0..spill_slots).
        let mut observed_slots: Vec<u32> = plan
            .locations
            .iter()
            .filter_map(|loc| match loc {
                Some(Location::SpillSlot(s)) => Some(*s),
                _ => None,
            })
            .collect();
        observed_slots.sort_unstable();
        let expected_slots: Vec<u32> = (0..plan.spill_slots).collect();
        assert_eq!(observed_slots, expected_slots);

        assert_no_register_conflicts(&intervals, &plan);
    }

    #[test]
    fn spill_evicts_longest_ending_active_interval() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        // 9 long-lived values (`v0..v8`), with `v0` ending furthest away.
        let mut long_vals = Vec::with_capacity(9);
        for i in 0u64..9 {
            long_vals.push(cfg.emit(const_i64(i), TY_I64, DebugSpan::DUMMY));
        }

        // 10th value `short` is defined at node 9 and immediately consumed at node 10.
        let short = cfg.emit(const_i64(999), TY_I64, DebugSpan::DUMMY);
        let short_use = cfg.emit(binop(OpCode::IAdd, short, long_vals[8]), TY_I64, DebugSpan::DUMMY);

        // Consume v7 down to v0 so v0 and v1 have the strictly largest `end` points.
        let mut acc = short_use;
        for &v in long_vals[0..8].iter().rev() {
            acc = cfg.emit(binop(OpCode::IAdd, acc, v), TY_I64, DebugSpan::DUMMY);
        }
        cfg.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(4, 1);
        let intervals = compute_live_intervals(&arena);
        let plan = allocate_registers(&arena);

        // `short` receives a register by evicting `long_vals[0]` (`end = 18`) to SpillSlot(0),
        // and `short_use` evicts `long_vals[1]` (`end = 17`) to SpillSlot(1) before `short` expires.
        assert!(matches!(
            plan.locations[short.index()],
            Some(Location::Reg(_))
        ));
        assert_eq!(
            plan.locations[long_vals[0].index()],
            Some(Location::SpillSlot(0))
        );
        assert_eq!(
            plan.locations[long_vals[1].index()],
            Some(Location::SpillSlot(1))
        );
        assert_eq!(plan.spill_slots, 2);
        assert_no_register_conflicts(&intervals, &plan);
    }

    #[test]
    fn loop_back_edge_extends_live_interval_to_loop_end() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        let b1 = cfg.new_block();
        let b2 = cfg.new_block();

        cfg.switch_to_block(b0);
        let inv = cfg.emit(const_i64(7), TY_I64, DebugSpan::DUMMY);
        let cond = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(
                OpCode::Jump,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                b1.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b1);
        let body_add = cfg.emit(binop(OpCode::IAdd, inv, inv), TY_I64, DebugSpan::DUMMY);
        let back_br = cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                cond.raw(),
                b1.raw(),
                b2.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b2);
        cfg.emit(ret_node(body_add), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(5, 1);
        let intervals = compute_live_intervals(&arena);
        let inv_iv = intervals
            .iter()
            .find(|iv| iv.node_id == inv.raw())
            .expect("inv must have a live interval");
        assert!(
            inv_iv.end >= back_br.raw(),
            "loop-invariant interval end ({}) must cover back-edge terminator ({})",
            inv_iv.end,
            back_br.raw()
        );

        let plan = allocate_registers(&arena);
        assert_eq!(plan.spill_slots, 0);
        assert_no_register_conflicts(&intervals, &plan);
    }

    #[test]
    fn dead_erased_and_non_value_nodes_receive_none() {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let nop = cfg.emit(
            UpqNode::new(OpCode::Nop, pure_inline_meta(), NodeFlags::EMPTY, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let dead = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_DEAD_OR_ERASED),
                42,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let live = cfg.emit(const_i64(5), TY_I64, DebugSpan::DUMMY);
        let ret = cfg.emit(ret_node(live), TY_UNIT, DebugSpan::DUMMY);

        let arena = cfg.finish(6, 1);
        let plan = allocate_registers(&arena);

        assert_eq!(plan.total_values, 1);
        assert_eq!(plan.register_assigned, 1);
        assert_eq!(plan.locations[nop.index()], None);
        assert_eq!(plan.locations[dead.index()], None);
        assert!(matches!(
            plan.locations[live.index()],
            Some(Location::Reg(_))
        ));
        assert_eq!(plan.locations[ret.index()], None);
    }
}
