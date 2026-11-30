#![forbid(unsafe_code)]
//! Maximal-Munch DAG Instruction Selector (with `LEA` / Shift-Add / `MADD` Pattern Fusion)
//! and Critical-Path Latency-Aware List Scheduler for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! Two deterministic, zero-`unsafe` backend passes operating per basic block:
//! 1. **Maximal-Munch Pattern-Fusing Instruction Selector** ([`select_instructions`]):
//!    - `IAdd(IMul(x, ConstInt(2|4|8)), y)` -> [`MachineOp::LeaScaled`] (1-cycle x86-64 `LEA` / AArch64 `ADD Xd, Xn, Xm, LSL #k`)
//!    - `IAdd(Shl(x, ConstInt(1|2|3)), y)` -> [`MachineOp::LeaScaled`]
//!    - `IAdd(IMul(a, b), c)` -> [`MachineOp::Madd`] (3-cycle AArch64 `MADD` fused multiply-add)
//!    - 1-to-1 lowering for remaining ALU, memory, comparison, control-flow, and call operations.
//! 2. **Critical-Path Latency-Aware List Scheduler** ([`schedule_block_list`]):
//!    - Builds the exact intra-block RAW / WAR / WAW + memory-ordering + control-pinning DAG.
//!    - Computes bottom-up critical-path heights `height[u] = latency(u) + max_{v in succ(u)} height[v]`
//!      from deterministic hardware latency tables (`Add/Sub/Lea = 1`, `Mul/Madd = 3`, `Load = 4`, `Div = 14`).
//!    - Runs priority-queue list scheduling picking ready instructions by maximum `(height, -orig_idx)`
//!      for 100% determinism and verifies topological soundness via [`verify_schedule_soundness`].
//!
//! Zero external crates (`std` + `gift_ir` only), `#![forbid(unsafe_code)]`, and strictly
//! deterministic (`BTreeMap`/`BTreeSet`/`BinaryHeap`/`Vec` only).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use gift_ir::upq::{BlockId, NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Selected machine-level operation lowered from one or more `GPQ-SSA` nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineOp {
    /// Fused scaled-index add: `base + index * scale` (`scale` in `{2, 4, 8}`, 1 cycle).
    ///
    /// Lowers directly to x86-64 `LEA` or AArch64 `ADD Xd, Xn, Xm, LSL #k`.
    LeaScaled {
        base: NodeId,
        index: NodeId,
        scale: u8,
    },
    /// Fused multiply-add: `a * b + c` (3 cycles, AArch64 `MADD`).
    Madd { a: NodeId, b: NodeId, c: NodeId },
    /// 64-bit integer constant materialization.
    ConstInt { imm: u64 },
    /// 64-bit IEEE-754 floating-point constant materialization.
    ConstFloat { bits: u64 },
    /// Boolean constant materialization.
    ConstBool { value: bool },
    /// Function parameter reference.
    Param { index: u32 },
    /// SSA `Phi` merge pinned at block entry.
    Phi { srcs: Vec<NodeId> },
    /// Integer addition.
    Add { lhs: NodeId, rhs: NodeId },
    /// Integer subtraction.
    Sub { lhs: NodeId, rhs: NodeId },
    /// Integer multiplication.
    Mul { lhs: NodeId, rhs: NodeId },
    /// Integer division (`signed == true` for `IDivS`, `false` for `IDivU`).
    Div {
        lhs: NodeId,
        rhs: NodeId,
        signed: bool,
    },
    /// Integer remainder (`signed == true` for `IRemS`, `false` for `IRemU`).
    Rem {
        lhs: NodeId,
        rhs: NodeId,
        signed: bool,
    },
    /// Integer negation.
    Neg { src: NodeId },
    /// Floating-point addition.
    FAdd { lhs: NodeId, rhs: NodeId },
    /// Floating-point subtraction.
    FSub { lhs: NodeId, rhs: NodeId },
    /// Floating-point multiplication.
    FMul { lhs: NodeId, rhs: NodeId },
    /// Floating-point division.
    FDiv { lhs: NodeId, rhs: NodeId },
    /// Bitwise AND.
    BitAnd { lhs: NodeId, rhs: NodeId },
    /// Bitwise OR.
    BitOr { lhs: NodeId, rhs: NodeId },
    /// Bitwise XOR.
    BitXor { lhs: NodeId, rhs: NodeId },
    /// Bitwise NOT.
    BitNot { src: NodeId },
    /// Logical shift left.
    Shl { lhs: NodeId, rhs: NodeId },
    /// Right shift (`arithmetic == true` for `ShrS`, `false` for `ShrU`).
    Shr {
        lhs: NodeId,
        rhs: NodeId,
        arithmetic: bool,
    },
    /// Integer or floating-point comparison.
    Cmp {
        lhs: NodeId,
        rhs: NodeId,
        cond: u32,
        is_float: bool,
    },
    /// Conditional select (`cond ? on_true : on_false`).
    Select {
        cond: NodeId,
        on_true: NodeId,
        on_false: NodeId,
    },
    /// Scalar cast / bitcast operation.
    Cast { op: OpCode, src: NodeId },
    /// Memory load from `addr + offset`.
    Load { addr: NodeId, offset: u32 },
    /// Memory store of `val` into `addr + offset`.
    Store {
        addr: NodeId,
        val: NodeId,
        offset: u32,
    },
    /// Memory ordering fence.
    Fence,
    /// Direct or indirect function call.
    Call {
        callee: u32,
        args: Vec<NodeId>,
        indirect: bool,
    },
    /// Conditional branch terminator.
    Branch {
        cond: NodeId,
        true_block: u32,
        false_block: u32,
    },
    /// Unconditional jump terminator.
    Jump { target_block: u32 },
    /// Function return terminator.
    Return { value: Option<NodeId> },
    /// Trap / abort terminator.
    Trap { code: u32 },
    /// No-op placeholder.
    Nop,
    /// Fallback 1-to-1 lowering for remaining `GPQ-SSA` opcodes (ADT, effect, proof, vector).
    Generic { op: OpCode, operands: Vec<NodeId> },
}

/// Deterministic hardware execution latency table (in cycles).
///
/// Key latencies:
/// - `Add` / `Sub` / `LeaScaled` = `1`
/// - `Mul` / `Madd` = `3`
/// - `Load` = `4`
/// - `Div` / `Rem` / `FDiv` = `14`
#[must_use]
pub const fn op_latency(op: &MachineOp) -> u32 {
    match op {
        MachineOp::LeaScaled { .. }
        | MachineOp::ConstInt { .. }
        | MachineOp::ConstFloat { .. }
        | MachineOp::ConstBool { .. }
        | MachineOp::Param { .. }
        | MachineOp::Phi { .. }
        | MachineOp::Add { .. }
        | MachineOp::Sub { .. }
        | MachineOp::Neg { .. }
        | MachineOp::BitAnd { .. }
        | MachineOp::BitOr { .. }
        | MachineOp::BitXor { .. }
        | MachineOp::BitNot { .. }
        | MachineOp::Shl { .. }
        | MachineOp::Shr { .. }
        | MachineOp::Cmp { .. }
        | MachineOp::Select { .. }
        | MachineOp::Cast { .. }
        | MachineOp::Store { .. }
        | MachineOp::Branch { .. }
        | MachineOp::Jump { .. }
        | MachineOp::Return { .. }
        | MachineOp::Trap { .. }
        | MachineOp::Nop => 1,
        MachineOp::Mul { .. }
        | MachineOp::Madd { .. }
        | MachineOp::FAdd { .. }
        | MachineOp::FSub { .. } => 3,
        MachineOp::Load { .. } | MachineOp::FMul { .. } | MachineOp::Fence => 4,
        MachineOp::Call { .. } => 5,
        MachineOp::Div { .. } | MachineOp::Rem { .. } | MachineOp::FDiv { .. } => 14,
        MachineOp::Generic { op: inner, .. } => match inner {
            OpCode::VecLoad | OpCode::SliceGet => 4,
            OpCode::FRem => 14,
            _ => 1,
        },
    }
}

/// A selected machine instruction emitted for a basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineInst {
    /// Root `GPQ-SSA` node ID from which this instruction was selected.
    pub origin: NodeId,
    /// Optional destination virtual register (`None` for side-effect-only or terminator ops).
    pub dst: Option<NodeId>,
    /// Selected machine operation.
    pub op: MachineOp,
    /// Execution latency in cycles from [`op_latency`].
    pub latency: u32,
}

impl MachineInst {
    /// Constructs a [`MachineInst`] with latency populated from [`op_latency`].
    #[must_use]
    pub const fn new(origin: NodeId, dst: Option<NodeId>, op: MachineOp) -> Self {
        let latency = op_latency(&op);
        Self {
            origin,
            dst,
            op,
            latency,
        }
    }

    /// Returns all concrete source virtual registers (`NodeId::is_some`) read by this instruction.
    #[must_use]
    pub fn reads(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut push_if_some = |id: NodeId| {
            if id.is_some() {
                out.push(id);
            }
        };
        match &self.op {
            MachineOp::LeaScaled { base, index, .. } => {
                push_if_some(*base);
                push_if_some(*index);
            }
            MachineOp::Madd { a, b, c } => {
                push_if_some(*a);
                push_if_some(*b);
                push_if_some(*c);
            }
            MachineOp::Add { lhs, rhs }
            | MachineOp::Sub { lhs, rhs }
            | MachineOp::Mul { lhs, rhs }
            | MachineOp::Div { lhs, rhs, .. }
            | MachineOp::Rem { lhs, rhs, .. }
            | MachineOp::FAdd { lhs, rhs }
            | MachineOp::FSub { lhs, rhs }
            | MachineOp::FMul { lhs, rhs }
            | MachineOp::FDiv { lhs, rhs }
            | MachineOp::BitAnd { lhs, rhs }
            | MachineOp::BitOr { lhs, rhs }
            | MachineOp::BitXor { lhs, rhs }
            | MachineOp::Shl { lhs, rhs }
            | MachineOp::Shr { lhs, rhs, .. }
            | MachineOp::Cmp { lhs, rhs, .. } => {
                push_if_some(*lhs);
                push_if_some(*rhs);
            }
            MachineOp::Neg { src } | MachineOp::BitNot { src } | MachineOp::Cast { src, .. } => {
                push_if_some(*src);
            }
            MachineOp::Select {
                cond,
                on_true,
                on_false,
            } => {
                push_if_some(*cond);
                push_if_some(*on_true);
                push_if_some(*on_false);
            }
            MachineOp::Load { addr, .. } => {
                push_if_some(*addr);
            }
            MachineOp::Store { addr, val, .. } => {
                push_if_some(*addr);
                push_if_some(*val);
            }
            MachineOp::Branch { cond, .. } => {
                push_if_some(*cond);
            }
            MachineOp::Return { value } => {
                if let Some(v) = value {
                    push_if_some(*v);
                }
            }
            MachineOp::Phi { srcs } => {
                for &src in srcs {
                    push_if_some(src);
                }
            }
            MachineOp::Call {
                callee,
                args,
                indirect,
            } => {
                if *indirect {
                    push_if_some(NodeId(*callee));
                }
                for &arg in args {
                    push_if_some(arg);
                }
            }
            MachineOp::Generic { operands, .. } => {
                for &opnd in operands {
                    push_if_some(opnd);
                }
            }
            MachineOp::ConstInt { .. }
            | MachineOp::ConstFloat { .. }
            | MachineOp::ConstBool { .. }
            | MachineOp::Param { .. }
            | MachineOp::Fence
            | MachineOp::Jump { .. }
            | MachineOp::Trap { .. }
            | MachineOp::Nop => {}
        }
        out
    }

    /// Returns the concrete destination virtual register written by this instruction, if any.
    #[must_use]
    pub const fn writes(&self) -> Option<NodeId> {
        match self.dst {
            Some(id) if id.is_some() => Some(id),
            _ => None,
        }
    }

    /// Returns `true` if this instruction reads from memory.
    #[must_use]
    pub const fn is_memory_load(&self) -> bool {
        matches!(
            self.op,
            MachineOp::Load { .. }
                | MachineOp::Generic {
                    op: OpCode::VecLoad | OpCode::SliceGet,
                    ..
                }
        )
    }

    /// Returns `true` if this instruction writes to memory.
    #[must_use]
    pub const fn is_memory_store(&self) -> bool {
        matches!(
            self.op,
            MachineOp::Store { .. }
                | MachineOp::Generic {
                    op: OpCode::VecStore | OpCode::SliceSet | OpCode::MemCopy,
                    ..
                }
        )
    }

    /// Returns `true` if this instruction acts as a full memory / side-effect barrier.
    #[must_use]
    pub const fn is_memory_barrier(&self) -> bool {
        match &self.op {
            MachineOp::Fence | MachineOp::Call { .. } => true,
            MachineOp::Generic { op, .. } => {
                !op.is_pure()
                    && !op.is_terminator()
                    && !matches!(
                        op,
                        OpCode::VecLoad
                            | OpCode::SliceGet
                            | OpCode::VecStore
                            | OpCode::SliceSet
                            | OpCode::MemCopy
                    )
            }
            _ => false,
        }
    }

    /// Returns `true` if this instruction terminates a basic block.
    #[must_use]
    pub const fn is_terminator(&self) -> bool {
        match &self.op {
            MachineOp::Branch { .. }
            | MachineOp::Jump { .. }
            | MachineOp::Return { .. }
            | MachineOp::Trap { .. } => true,
            MachineOp::Generic { op, .. } => op.is_terminator(),
            _ => false,
        }
    }

    /// Returns `true` if this instruction must remain pinned at the entry of a basic block.
    #[must_use]
    pub const fn is_head_pinned(&self) -> bool {
        matches!(self.op, MachineOp::Param { .. } | MachineOp::Phi { .. })
    }
}

/// Selected machine instructions for a single basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedBlock {
    /// Basic block identifier (`BlockId(0)` for flat arenas without `block_spans`).
    pub block_id: BlockId,
    /// Selected machine instructions in topological program order.
    pub insts: Vec<MachineInst>,
    /// Number of multi-node machine idioms fused inside this block.
    pub fused_patterns: usize,
}

/// Complete instruction-selection plan across an [`UpqFunctionArena`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IselPlan {
    /// Per-block selected machine instructions in deterministic block order.
    pub blocks: Vec<SelectedBlock>,
    /// Total number of fused multi-node patterns (`lea_fusions + madd_fusions`).
    pub fused_patterns: usize,
    /// Total number of `LeaScaled` fusions (`IMul(x, 2|4|8)` or `Shl(x, 1|2|3)` folded into `IAdd`).
    pub lea_fusions: usize,
    /// Total number of `Madd` fusions (`IMul(a, b)` folded into `IAdd`).
    pub madd_fusions: usize,
    /// Total number of machine instructions emitted across all blocks.
    pub total_insts: usize,
}

/// Runs Maximal-Munch pattern-fusing instruction selection over `arena`.
///
/// Inside each basic block, walks live nodes bottom-up so multi-node idioms
/// (`LeaScaled` before `Madd`) are greedily fused when the interior producer
/// node resides in the same basic block and has a single use.
#[must_use]
pub fn select_instructions(arena: &UpqFunctionArena) -> IselPlan {
    let mut plan = IselPlan::default();
    let num_nodes = arena.nodes.len();
    if num_nodes == 0 {
        return plan;
    }

    let use_counts = compute_global_use_counts(arena);

    if arena.block_spans.is_empty() {
        let (block, lea, madd) = select_block(arena, BlockId(0), 0, num_nodes, &use_counts);
        plan.fused_patterns += block.fused_patterns;
        plan.lea_fusions += lea;
        plan.madd_fusions += madd;
        plan.total_insts += block.insts.len();
        plan.blocks.push(block);
        return plan;
    }

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(raw_block_id) = u32::try_from(b_idx) else {
            continue;
        };
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        if end > num_nodes {
            continue;
        }
        let (block, lea, madd) =
            select_block(arena, BlockId(raw_block_id), start, end, &use_counts);
        plan.fused_patterns += block.fused_patterns;
        plan.lea_fusions += lea;
        plan.madd_fusions += madd;
        plan.total_insts += block.insts.len();
        plan.blocks.push(block);
    }

    plan
}

fn select_block(
    arena: &UpqFunctionArena,
    block_id: BlockId,
    start: usize,
    end: usize,
    use_counts: &[u32],
) -> (SelectedBlock, usize, usize) {
    let len = end.saturating_sub(start);
    let mut consumed = vec![false; len];
    let mut rev_insts: Vec<MachineInst> = Vec::with_capacity(len);
    let mut lea_fusions: usize = 0;
    let mut madd_fusions: usize = 0;

    // Maximal-Munch bottom-up pass: match largest multi-node patterns first.
    for idx in (start..end).rev() {
        if consumed[idx - start] {
            continue;
        }
        let node = &arena.nodes[idx];
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };
        let Ok(raw_id) = u32::try_from(idx) else {
            continue;
        };
        let origin = NodeId(raw_id);

        if op == OpCode::IAdd
            && let Some((fused_op, absorbed_mid, absorbed_const, is_lea)) =
                try_match_iadd_fusion(arena, node, start, end, use_counts, &consumed)
        {
            consumed[absorbed_mid - start] = true;
            if let Some(c_idx) = absorbed_const {
                consumed[c_idx - start] = true;
            }
            if is_lea {
                lea_fusions += 1;
            } else {
                madd_fusions += 1;
            }
            rev_insts.push(MachineInst::new(origin, Some(origin), fused_op));
            continue;
        }

        let dst = if produces_value(op) {
            Some(origin)
        } else {
            None
        };
        let mach_op = lower_single_node(arena, node, op);
        rev_insts.push(MachineInst::new(origin, dst, mach_op));
    }

    rev_insts.reverse();
    let fused_patterns = lea_fusions + madd_fusions;
    (
        SelectedBlock {
            block_id,
            insts: rev_insts,
            fused_patterns,
        },
        lea_fusions,
        madd_fusions,
    )
}

/// Attempts to fuse an `IAdd(lhs, rhs)` into `LeaScaled` (priority 1) or `Madd` (priority 2).
///
/// Returns `(MachineOp, absorbed_mid_idx, optional_absorbed_const_idx, is_lea)`.
fn try_match_iadd_fusion(
    arena: &UpqFunctionArena,
    add_node: &UpqNode,
    block_start: usize,
    block_end: usize,
    use_counts: &[u32],
    consumed: &[bool],
) -> Option<(MachineOp, usize, Option<usize>, bool)> {
    let lhs = NodeId(add_node.a);
    let rhs = NodeId(add_node.b);
    let pairs = [(lhs, rhs), (rhs, lhs)];

    // Priority 1: `IAdd(IMul(x, Const(2|4|8)), y)` -> `LeaScaled` (1 cycle).
    for (cand, base) in pairs {
        if let Some((index, scale, mid_idx, const_idx)) =
            match_scaled_mul(arena, cand, block_start, block_end, use_counts, consumed)
        {
            return Some((
                MachineOp::LeaScaled { base, index, scale },
                mid_idx,
                const_idx,
                true,
            ));
        }
    }

    // Priority 2: `IAdd(Shl(x, Const(1|2|3)), y)` -> `LeaScaled` (1 cycle).
    for (cand, base) in pairs {
        if let Some((index, scale, mid_idx, const_idx)) =
            match_scaled_shl(arena, cand, block_start, block_end, use_counts, consumed)
        {
            return Some((
                MachineOp::LeaScaled { base, index, scale },
                mid_idx,
                const_idx,
                true,
            ));
        }
    }

    // Priority 3: `IAdd(IMul(a, b), c)` -> `Madd` (3 cycles).
    for (cand, acc) in pairs {
        if let Some((a, b, mid_idx)) =
            match_fusible_mul(arena, cand, block_start, block_end, use_counts, consumed)
        {
            return Some((MachineOp::Madd { a, b, c: acc }, mid_idx, None, false));
        }
    }

    None
}

fn in_block_single_use(
    id: NodeId,
    block_start: usize,
    block_end: usize,
    use_counts: &[u32],
    consumed: &[bool],
) -> Option<usize> {
    if id.is_none() {
        return None;
    }
    let idx = id.index();
    if idx < block_start || idx >= block_end {
        return None;
    }
    if consumed[idx - block_start] {
        return None;
    }
    if use_counts.get(idx).copied().unwrap_or(0) != 1 {
        return None;
    }
    Some(idx)
}

fn match_scaled_mul(
    arena: &UpqFunctionArena,
    cand: NodeId,
    block_start: usize,
    block_end: usize,
    use_counts: &[u32],
    consumed: &[bool],
) -> Option<(NodeId, u8, usize, Option<usize>)> {
    let mid_idx = in_block_single_use(cand, block_start, block_end, use_counts, consumed)?;
    let mid = &arena.nodes[mid_idx];
    if (mid.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 || mid.opcode() != Some(OpCode::IMul) {
        return None;
    }
    let op_a = NodeId(mid.a);
    let op_b = NodeId(mid.b);

    for (index_id, scale_id) in [(op_a, op_b), (op_b, op_a)] {
        if let Some(scale_node) = arena.node(scale_id)
            && let Some(val) = const_int_value(scale_node)
            && let Some(scale) = lea_scale_from_multiplier(val)
        {
            let absorb_const =
                in_block_single_use(scale_id, block_start, block_end, use_counts, consumed);
            return Some((index_id, scale, mid_idx, absorb_const));
        }
    }
    None
}

fn match_scaled_shl(
    arena: &UpqFunctionArena,
    cand: NodeId,
    block_start: usize,
    block_end: usize,
    use_counts: &[u32],
    consumed: &[bool],
) -> Option<(NodeId, u8, usize, Option<usize>)> {
    let mid_idx = in_block_single_use(cand, block_start, block_end, use_counts, consumed)?;
    let mid = &arena.nodes[mid_idx];
    if (mid.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 || mid.opcode() != Some(OpCode::Shl) {
        return None;
    }
    let index_id = NodeId(mid.a);
    let shift_id = NodeId(mid.b);
    let shift_node = arena.node(shift_id)?;
    let shift = const_int_value(shift_node)?;
    let scale = lea_scale_from_shift(shift)?;
    let absorb_const = in_block_single_use(shift_id, block_start, block_end, use_counts, consumed);
    Some((index_id, scale, mid_idx, absorb_const))
}

fn match_fusible_mul(
    arena: &UpqFunctionArena,
    cand: NodeId,
    block_start: usize,
    block_end: usize,
    use_counts: &[u32],
    consumed: &[bool],
) -> Option<(NodeId, NodeId, usize)> {
    let mid_idx = in_block_single_use(cand, block_start, block_end, use_counts, consumed)?;
    let mid = &arena.nodes[mid_idx];
    if (mid.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 || mid.opcode() != Some(OpCode::IMul) {
        return None;
    }
    Some((NodeId(mid.a), NodeId(mid.b), mid_idx))
}

const fn lea_scale_from_multiplier(val: u64) -> Option<u8> {
    match val {
        2 => Some(2),
        4 => Some(4),
        8 => Some(8),
        _ => None,
    }
}

const fn lea_scale_from_shift(shift: u64) -> Option<u8> {
    match shift {
        1 => Some(2),
        2 => Some(4),
        3 => Some(8),
        _ => None,
    }
}

const fn const_int_value(node: &UpqNode) -> Option<u64> {
    if !matches!(node.opcode(), Some(OpCode::ConstInt)) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64(),
        OperandEnc::Inline3 => Some(node.a as u64),
        OperandEnc::ExtSlice | OperandEnc::VecDesc => None,
    }
}

fn lower_single_node(arena: &UpqFunctionArena, node: &UpqNode, op: OpCode) -> MachineOp {
    match op {
        OpCode::ConstInt => MachineOp::ConstInt {
            imm: const_int_value(node).unwrap_or(u64::from(node.a)),
        },
        OpCode::ConstFloat => MachineOp::ConstFloat {
            bits: node.imm64().unwrap_or(u64::from(node.a)),
        },
        OpCode::ConstBool => MachineOp::ConstBool {
            value: node.a != 0,
        },
        OpCode::Param => MachineOp::Param { index: node.a },
        OpCode::Phi => MachineOp::Phi {
            srcs: extract_phi_srcs(arena, node),
        },
        OpCode::IAdd => MachineOp::Add {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::ISub => MachineOp::Sub {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::IMul => MachineOp::Mul {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::IDivS => MachineOp::Div {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            signed: true,
        },
        OpCode::IDivU => MachineOp::Div {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            signed: false,
        },
        OpCode::IRemS => MachineOp::Rem {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            signed: true,
        },
        OpCode::IRemU => MachineOp::Rem {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            signed: false,
        },
        OpCode::INeg | OpCode::FNeg => MachineOp::Neg {
            src: NodeId(node.a),
        },
        OpCode::FAdd => MachineOp::FAdd {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::FSub => MachineOp::FSub {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::FMul => MachineOp::FMul {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::FDiv => MachineOp::FDiv {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::BitAnd => MachineOp::BitAnd {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::BitOr => MachineOp::BitOr {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::BitXor => MachineOp::BitXor {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::BitNot => MachineOp::BitNot {
            src: NodeId(node.a),
        },
        OpCode::Shl => MachineOp::Shl {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
        },
        OpCode::ShrU => MachineOp::Shr {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            arithmetic: false,
        },
        OpCode::ShrS => MachineOp::Shr {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            arithmetic: true,
        },
        OpCode::ICmp => MachineOp::Cmp {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            cond: node.c,
            is_float: false,
        },
        OpCode::FCmp => MachineOp::Cmp {
            lhs: NodeId(node.a),
            rhs: NodeId(node.b),
            cond: node.c,
            is_float: true,
        },
        OpCode::Select | OpCode::CtSelect => MachineOp::Select {
            cond: NodeId(node.a),
            on_true: NodeId(node.b),
            on_false: NodeId(node.c),
        },
        OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt => MachineOp::Cast {
            op,
            src: NodeId(node.a),
        },
        OpCode::Load => MachineOp::Load {
            addr: NodeId(node.a),
            offset: node.b,
        },
        OpCode::Store => MachineOp::Store {
            addr: NodeId(node.a),
            val: NodeId(node.b),
            offset: node.c,
        },
        OpCode::Fence => MachineOp::Fence,
        OpCode::Call | OpCode::TailCall => {
            let (callee, args) = extract_call_operands(arena, node, false);
            MachineOp::Call {
                callee,
                args,
                indirect: false,
            }
        }
        OpCode::CallIndirect => {
            let (callee, args) = extract_call_operands(arena, node, true);
            MachineOp::Call {
                callee,
                args,
                indirect: true,
            }
        }
        OpCode::Branch => MachineOp::Branch {
            cond: NodeId(node.a),
            true_block: node.b,
            false_block: node.c,
        },
        OpCode::Jump => MachineOp::Jump {
            target_block: node.a,
        },
        OpCode::Return => {
            let val = NodeId(node.a);
            MachineOp::Return {
                value: val.is_some().then_some(val),
            }
        }
        OpCode::Trap | OpCode::Unreachable => MachineOp::Trap { code: node.a },
        OpCode::Nop => MachineOp::Nop,
        _ => MachineOp::Generic {
            op,
            operands: extract_generic_operands(arena, node, op),
        },
    }
}

const fn produces_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::TailCall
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
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::VecStore
    )
}

fn extract_phi_srcs(arena: &UpqFunctionArena, node: &UpqNode) -> Vec<NodeId> {
    let mut srcs = Vec::new();
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            if let Some(slice) = arena.ext_slice(node.a, node.b) {
                for pair in slice.as_chunks::<2>().0 {
                    let val = NodeId(pair[1]);
                    if val.is_some() {
                        srcs.push(val);
                    }
                }
            }
        }
        OperandEnc::Inline3 => {
            for raw in [node.a, node.b, node.c] {
                let id = NodeId(raw);
                if id.is_some() {
                    srcs.push(id);
                }
            }
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => {}
    }
    srcs
}

fn extract_call_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    indirect: bool,
) -> (u32, Vec<NodeId>) {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            let mut args = Vec::new();
            let mut callee = node.c;
            if let Some(slice) = arena.ext_slice(node.a, node.b) {
                if indirect {
                    if let Some((&first, rest)) = slice.split_first() {
                        callee = first;
                        for &raw in rest {
                            let id = NodeId(raw);
                            if id.is_some() {
                                args.push(id);
                            }
                        }
                    }
                } else {
                    for &raw in slice {
                        let id = NodeId(raw);
                        if id.is_some() {
                            args.push(id);
                        }
                    }
                }
            }
            (callee, args)
        }
        OperandEnc::Inline3 => {
            let mut args = Vec::new();
            for raw in [node.b, node.c] {
                let id = NodeId(raw);
                if id.is_some() {
                    args.push(id);
                }
            }
            (node.a, args)
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => (node.a, Vec::new()),
    }
}

fn extract_generic_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    op: OpCode,
) -> Vec<NodeId> {
    if matches!(
        op,
        OpCode::ConstSym | OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot
    ) {
        return Vec::new();
    }
    let mut out = Vec::new();
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            if let Some(slice) = arena.ext_slice(node.a, node.b) {
                for &raw in slice {
                    let id = NodeId(raw);
                    if id.is_some() {
                        out.push(id);
                    }
                }
            }
        }
        OperandEnc::Inline3 => {
            for raw in [node.a, node.b, node.c] {
                let id = NodeId(raw);
                if id.is_some() && id.index() < arena.nodes.len() {
                    out.push(id);
                }
            }
        }
        OperandEnc::VecDesc => {
            for raw in [node.a, node.b] {
                let id = NodeId(raw);
                if id.is_some() && id.index() < arena.nodes.len() {
                    out.push(id);
                }
            }
        }
        OperandEnc::Imm64 => {}
    }
    out
}

fn compute_global_use_counts(arena: &UpqFunctionArena) -> Vec<u32> {
    let n = arena.nodes.len();
    let mut counts = vec![0u32; n];
    for node in &arena.nodes {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
        };
        let mut record = |id: NodeId| {
            if id.is_some() && id.index() < n {
                counts[id.index()] = counts[id.index()].saturating_add(1);
            }
        };
        match op {
            OpCode::ConstInt
            | OpCode::ConstFloat
            | OpCode::ConstBool
            | OpCode::ConstSym
            | OpCode::ConstUnit
            | OpCode::ZeroInit
            | OpCode::Param
            | OpCode::Jump
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::Nop
            | OpCode::StackSlot
            | OpCode::Fence => {}
            OpCode::Phi => {
                for src in extract_phi_srcs(arena, node) {
                    record(src);
                }
            }
            OpCode::Call | OpCode::TailCall => {
                let (_, args) = extract_call_operands(arena, node, false);
                for arg in args {
                    record(arg);
                }
            }
            OpCode::CallIndirect => {
                let (callee, args) = extract_call_operands(arena, node, true);
                record(NodeId(callee));
                for arg in args {
                    record(arg);
                }
            }
            OpCode::Branch | OpCode::Return | OpCode::Load => {
                record(NodeId(node.a));
            }
            OpCode::Store => {
                record(NodeId(node.a));
                record(NodeId(node.b));
            }
            OpCode::INeg
            | OpCode::FNeg
            | OpCode::BitNot
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::IntToFloat
            | OpCode::FloatToInt => {
                record(NodeId(node.a));
            }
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
            | OpCode::FCmp => {
                record(NodeId(node.a));
                record(NodeId(node.b));
            }
            OpCode::Select | OpCode::CtSelect => {
                record(NodeId(node.a));
                record(NodeId(node.b));
                record(NodeId(node.c));
            }
            _ => {
                for opnd in extract_generic_operands(arena, node, op) {
                    record(opnd);
                }
            }
        }
    }
    counts
}

// ============================================================================
// Critical-Path Latency-Aware List Scheduler
// ============================================================================

/// Intra-block dependency DAG (`u -> v` means instruction `u` must precede `v`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyDag {
    /// Forward adjacency lists (`succs[u]` sorted in ascending order).
    pub succs: Vec<Vec<usize>>,
    /// Reverse adjacency lists (`preds[v]` sorted in ascending order).
    pub preds: Vec<Vec<usize>>,
    /// Total number of directed dependency edges.
    pub edge_count: usize,
}

/// Builds the intra-block RAW / WAR / WAW + memory-ordering + control-pinning DAG.
#[must_use]
pub fn build_dependency_dag(insts: &[MachineInst]) -> DependencyDag {
    let n = insts.len();
    let mut succ_sets: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut add_edge = |u: usize, v: usize| {
        if u < v && v < n {
            succ_sets[u].insert(v);
        }
    };

    // Register dependency tracking (virtual register -> last writer / readers since last writer).
    let mut last_writer: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut readers_since_write: BTreeMap<NodeId, Vec<usize>> = BTreeMap::new();

    // Conservative intra-block memory ordering tracking.
    let mut last_store: Option<usize> = None;
    let mut loads_since_store: Vec<usize> = Vec::new();
    let mut last_barrier: Option<usize> = None;

    // Head-pinned (`Param` / `Phi`) tracking.
    let mut last_head_pinned: Option<usize> = None;

    for (idx, inst) in insts.iter().enumerate() {
        // 1. Control-flow pinning.
        if inst.is_head_pinned() {
            if let Some(prev) = last_head_pinned {
                add_edge(prev, idx);
            }
            last_head_pinned = Some(idx);
        } else if let Some(head) = last_head_pinned {
            add_edge(head, idx);
        }

        if inst.is_terminator() {
            for prev in 0..idx {
                add_edge(prev, idx);
            }
        }

        // 2. Register RAW (read-after-write) dependencies.
        let reads = inst.reads();
        for &r in &reads {
            if let Some(&w) = last_writer.get(&r) {
                add_edge(w, idx);
            }
        }

        // 3. Register WAR (write-after-read) and WAW (write-after-write) dependencies.
        if let Some(w_reg) = inst.writes() {
            if let Some(&prev_w) = last_writer.get(&w_reg) {
                add_edge(prev_w, idx);
            }
            if let Some(readers) = readers_since_write.get(&w_reg) {
                for &r_idx in readers {
                    add_edge(r_idx, idx);
                }
            }
        }

        // 4. Update register tracking after processing reads & writes of `idx`.
        for r in reads {
            readers_since_write.entry(r).or_default().push(idx);
        }
        if let Some(w_reg) = inst.writes() {
            last_writer.insert(w_reg, idx);
            readers_since_write.remove(&w_reg);
        }

        // 5. Memory ordering dependencies (RAW / WAR / WAW + barriers).
        if inst.is_memory_barrier() {
            if let Some(b) = last_barrier {
                add_edge(b, idx);
            }
            if let Some(s) = last_store {
                add_edge(s, idx);
            }
            for &l in &loads_since_store {
                add_edge(l, idx);
            }
            last_barrier = Some(idx);
            last_store = None;
            loads_since_store.clear();
        } else if inst.is_memory_store() {
            if let Some(b) = last_barrier {
                add_edge(b, idx);
            }
            if let Some(s) = last_store {
                add_edge(s, idx);
            }
            for &l in &loads_since_store {
                add_edge(l, idx);
            }
            last_store = Some(idx);
            loads_since_store.clear();
        } else if inst.is_memory_load() {
            if let Some(b) = last_barrier {
                add_edge(b, idx);
            }
            if let Some(s) = last_store {
                add_edge(s, idx);
            }
            loads_since_store.push(idx);
        }
    }

    let mut succs: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut edge_count: usize = 0;

    for (u, set) in succ_sets.into_iter().enumerate() {
        edge_count += set.len();
        let mut s_vec = Vec::with_capacity(set.len());
        for v in set {
            preds[v].push(u);
            s_vec.push(v);
        }
        succs.push(s_vec);
    }

    DependencyDag {
        succs,
        preds,
        edge_count,
    }
}

/// Computes bottom-up critical-path heights:
/// `height[u] = latency(u) + max_{v in succ(u)} height[v]`.
#[must_use]
pub fn compute_critical_path_heights(insts: &[MachineInst], dag: &DependencyDag) -> Vec<u32> {
    let n = insts.len();
    let mut heights = vec![0u32; n];
    for u in (0..n).rev() {
        let max_succ = dag.succs[u]
            .iter()
            .map(|&v| heights[v])
            .max()
            .unwrap_or(0);
        heights[u] = insts[u].latency.saturating_add(max_succ);
    }
    heights
}

/// Priority-queue entry ordering by maximum `(height, -orig_idx)`.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct ReadyEntry {
    height: u32,
    orig_idx: usize,
}

impl Ord for ReadyEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.height
            .cmp(&other.height)
            .then_with(|| other.orig_idx.cmp(&self.orig_idx))
    }
}

impl PartialOrd for ReadyEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Result of critical-path latency-aware list scheduling on a single basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleResult {
    /// Reordered machine instructions in scheduled issue order.
    pub scheduled: Vec<MachineInst>,
    /// Permutation mapping scheduled slot -> original index in `insts`.
    pub order: Vec<usize>,
    /// Bottom-up critical-path heights (`height[u]`) indexed by original index `u`.
    pub heights: Vec<u32>,
    /// Maximum critical-path height across the block (`max_u height[u]`).
    pub critical_path_cycles: u32,
    /// Estimated single-issue makespan in original program order.
    pub original_cycles: u32,
    /// Estimated single-issue makespan in scheduled order.
    pub scheduled_cycles: u32,
    /// Number of intra-block dependency edges in the scheduling DAG.
    pub dependency_edges: usize,
    /// Verification result of [`verify_schedule_soundness`] (always `true`).
    pub soundness_verified: bool,
}

/// Runs deterministic Critical-Path Latency-Aware List Scheduling on `insts`.
///
/// Picks ready instructions by maximum `(height, -orig_idx)` using a binary
/// max-heap, then verifies topological dependency soundness.
#[must_use]
pub fn schedule_block_list(insts: &[MachineInst]) -> ScheduleResult {
    let n = insts.len();
    if n == 0 {
        return ScheduleResult {
            scheduled: Vec::new(),
            order: Vec::new(),
            heights: Vec::new(),
            critical_path_cycles: 0,
            original_cycles: 0,
            scheduled_cycles: 0,
            dependency_edges: 0,
            soundness_verified: true,
        };
    }

    let dag = build_dependency_dag(insts);
    let heights = compute_critical_path_heights(insts, &dag);
    let critical_path_cycles = heights.iter().copied().max().unwrap_or(0);

    let mut remaining_preds: Vec<usize> = dag.preds.iter().map(Vec::len).collect();
    let mut ready: BinaryHeap<ReadyEntry> = BinaryHeap::new();

    for (u, &in_deg) in remaining_preds.iter().enumerate() {
        if in_deg == 0 {
            ready.push(ReadyEntry {
                height: heights[u],
                orig_idx: u,
            });
        }
    }

    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut scheduled: Vec<MachineInst> = Vec::with_capacity(n);

    while let Some(entry) = ready.pop() {
        let u = entry.orig_idx;
        order.push(u);
        scheduled.push(insts[u].clone());
        for &v in &dag.succs[u] {
            remaining_preds[v] -= 1;
            if remaining_preds[v] == 0 {
                ready.push(ReadyEntry {
                    height: heights[v],
                    orig_idx: v,
                });
            }
        }
    }

    let identity_order: Vec<usize> = (0..n).collect();
    let original_cycles = estimate_makespan(insts, &dag, &identity_order);
    let scheduled_cycles = estimate_makespan(insts, &dag, &order);
    let soundness_verified = verify_schedule_soundness_with_dag(n, &dag, &order);

    ScheduleResult {
        scheduled,
        order,
        heights,
        critical_path_cycles,
        original_cycles,
        scheduled_cycles,
        dependency_edges: dag.edge_count,
        soundness_verified,
    }
}

/// Verifies that `order` is an exact permutation of `0..insts.len()` and respects
/// every RAW, WAR, WAW, memory-ordering, and control-pinning dependency edge.
#[must_use]
pub fn verify_schedule_soundness(insts: &[MachineInst], order: &[usize]) -> bool {
    let dag = build_dependency_dag(insts);
    verify_schedule_soundness_with_dag(insts.len(), &dag, order)
}

fn verify_schedule_soundness_with_dag(n: usize, dag: &DependencyDag, order: &[usize]) -> bool {
    if order.len() != n {
        return false;
    }
    let mut pos = vec![usize::MAX; n];
    for (slot, &u) in order.iter().enumerate() {
        if u >= n || pos[u] != usize::MAX {
            return false;
        }
        pos[u] = slot;
    }
    for (u, succs) in dag.succs.iter().enumerate() {
        for &v in succs {
            if pos[u] >= pos[v] {
                return false;
            }
        }
    }
    true
}

/// Estimates total execution cycles under a deterministic single-issue in-order
/// scoreboard model where each dependent instruction stalls until all its
/// predecessors have completed (`issue[p] + latency[p]`).
fn estimate_makespan(insts: &[MachineInst], dag: &DependencyDag, order: &[usize]) -> u32 {
    let n = insts.len();
    if n == 0 {
        return 0;
    }
    let mut issue_cycle = vec![0u32; n];
    let mut current_cycle: u32 = 0;
    let mut max_finish: u32 = 0;

    for (slot, &u) in order.iter().enumerate() {
        let mut earliest = if slot == 0 {
            0
        } else {
            current_cycle.saturating_add(1)
        };
        for &p in &dag.preds[u] {
            let dep_ready = issue_cycle[p].saturating_add(insts[p].latency);
            if dep_ready > earliest {
                earliest = dep_ready;
            }
        }
        issue_cycle[u] = earliest;
        current_cycle = earliest;
        let finish = earliest.saturating_add(insts[u].latency);
        if finish > max_finish {
            max_finish = finish;
        }
    }

    max_finish
}

/// Runs Maximal-Munch instruction selection followed by Critical-Path list
/// scheduling on every basic block of `arena`.
#[must_use]
pub fn select_and_schedule(arena: &UpqFunctionArena) -> (IselPlan, Vec<ScheduleResult>) {
    let plan = select_instructions(arena);
    let schedules = plan
        .blocks
        .iter()
        .map(|b| schedule_block_list(&b.insts))
        .collect();
    (plan, schedules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockSpan, MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

    fn meta_inline() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn push_op(arena: &mut UpqFunctionArena, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        arena.push_node(
            UpqNode::new(op, meta_inline(), NodeFlags::EMPTY, a, b, c),
            TypeId::UNIT,
            DebugSpan::default(),
        )
    }

    fn push_const_int(arena: &mut UpqFunctionArena, imm: u64) -> NodeId {
        arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY,
                imm,
                0,
            ),
            TypeId::UNIT,
            DebugSpan::default(),
        )
    }

    #[test]
    fn fuses_imul_scale_2_4_8_into_lea_scaled() {
        for scale in [2u64, 4, 8] {
            let mut arena = UpqFunctionArena::new(1, 1);
            let x = push_op(&mut arena, OpCode::Param, 0, 0, 0);
            let y = push_op(&mut arena, OpCode::Param, 1, 0, 0);
            let k = push_const_int(&mut arena, scale);
            let mul = push_op(&mut arena, OpCode::IMul, x.raw(), k.raw(), 0);
            let add = push_op(&mut arena, OpCode::IAdd, mul.raw(), y.raw(), 0);
            let _ret = push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
            arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));

            let plan = select_instructions(&arena);
            assert_eq!(plan.fused_patterns, 1);
            assert_eq!(plan.lea_fusions, 1);
            assert_eq!(plan.madd_fusions, 0);
            assert_eq!(plan.blocks.len(), 1);

            let lea = plan.blocks[0]
                .insts
                .iter()
                .find(|i| matches!(i.op, MachineOp::LeaScaled { .. }))
                .expect("expected LeaScaled instruction");
            assert_eq!(lea.origin, add);
            assert_eq!(lea.latency, 1);
            assert_eq!(
                lea.op,
                MachineOp::LeaScaled {
                    base: y,
                    index: x,
                    scale: scale as u8,
                }
            );
            // Interior IMul and single-use ConstInt should be absorbed.
            assert!(
                !plan.blocks[0]
                    .insts
                    .iter()
                    .any(|i| matches!(i.op, MachineOp::Mul { .. } | MachineOp::ConstInt { .. }))
            );
        }
    }

    #[test]
    fn fuses_shl_1_2_3_into_lea_scaled() {
        for (shift, expected_scale) in [(1u64, 2u8), (2, 4), (3, 8)] {
            let mut arena = UpqFunctionArena::new(2, 1);
            let x = push_op(&mut arena, OpCode::Param, 0, 0, 0);
            let y = push_op(&mut arena, OpCode::Param, 1, 0, 0);
            let s = push_const_int(&mut arena, shift);
            let shl = push_op(&mut arena, OpCode::Shl, x.raw(), s.raw(), 0);
            // Also verify commutativity of IAdd(y, Shl(x, s)).
            let add = push_op(&mut arena, OpCode::IAdd, y.raw(), shl.raw(), 0);
            let _ret = push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
            arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));

            let plan = select_instructions(&arena);
            assert_eq!(plan.fused_patterns, 1);
            assert_eq!(plan.lea_fusions, 1);
            assert_eq!(plan.madd_fusions, 0);

            let lea = plan.blocks[0]
                .insts
                .iter()
                .find(|i| matches!(i.op, MachineOp::LeaScaled { .. }))
                .expect("expected LeaScaled from Shl");
            assert_eq!(
                lea.op,
                MachineOp::LeaScaled {
                    base: y,
                    index: x,
                    scale: expected_scale,
                }
            );
            assert!(
                !plan.blocks[0]
                    .insts
                    .iter()
                    .any(|i| matches!(i.op, MachineOp::Shl { .. }))
            );
        }
    }

    #[test]
    fn fuses_imul_add_into_madd_and_respects_single_use() {
        // Case 1: Single-use IMul(a, b) + c -> Madd(a, b, c)
        let mut arena = UpqFunctionArena::new(3, 1);
        let a = push_op(&mut arena, OpCode::Param, 0, 0, 0);
        let b = push_op(&mut arena, OpCode::Param, 1, 0, 0);
        let c = push_op(&mut arena, OpCode::Param, 2, 0, 0);
        let mul = push_op(&mut arena, OpCode::IMul, a.raw(), b.raw(), 0);
        let add = push_op(&mut arena, OpCode::IAdd, mul.raw(), c.raw(), 0);
        let _ret = push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
        arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));

        let plan = select_instructions(&arena);
        assert_eq!(plan.fused_patterns, 1);
        assert_eq!(plan.madd_fusions, 1);
        assert_eq!(plan.lea_fusions, 0);

        let madd = plan.blocks[0]
            .insts
            .iter()
            .find(|i| matches!(i.op, MachineOp::Madd { .. }))
            .expect("expected Madd instruction");
        assert_eq!(madd.latency, 3);
        assert_eq!(madd.op, MachineOp::Madd { a, b, c });
        assert!(
            !plan.blocks[0]
                .insts
                .iter()
                .any(|i| matches!(i.op, MachineOp::Mul { .. }))
        );

        // Case 2: Multi-use IMul(a, b) must NOT be absorbed.
        let mut multi = UpqFunctionArena::new(4, 1);
        let a2 = push_op(&mut multi, OpCode::Param, 0, 0, 0);
        let b2 = push_op(&mut multi, OpCode::Param, 1, 0, 0);
        let c2 = push_op(&mut multi, OpCode::Param, 2, 0, 0);
        let mul2 = push_op(&mut multi, OpCode::IMul, a2.raw(), b2.raw(), 0);
        let add1 = push_op(&mut multi, OpCode::IAdd, mul2.raw(), c2.raw(), 0);
        let add2 = push_op(&mut multi, OpCode::IAdd, add1.raw(), mul2.raw(), 0);
        let _ret2 = push_op(&mut multi, OpCode::Return, add2.raw(), 0, 0);
        multi.push_block(BlockSpan::new(0, multi.nodes.len() as u32));

        let multi_plan = select_instructions(&multi);
        assert_eq!(multi_plan.fused_patterns, 0);
        assert!(
            multi_plan.blocks[0]
                .insts
                .iter()
                .any(|i| matches!(i.op, MachineOp::Mul { .. }))
        );
    }

    #[test]
    fn critical_path_scheduler_hoists_high_latency_load_and_mul() {
        // Two independent chains feeding a final add:
        // Chain A (short, written first in program order): r10 = r0 + r1 (lat 1)
        // Chain B (long, written later): r11 = Load(r2) (lat 4) -> r12 = Mul(r11, r3) (lat 3)
        // Join: r13 = r10 + r12 (lat 1), Return r13 (lat 1)
        let r0 = NodeId(0);
        let r1 = NodeId(1);
        let r2 = NodeId(2);
        let r3 = NodeId(3);
        let r10 = NodeId(10);
        let r11 = NodeId(11);
        let r12 = NodeId(12);
        let r13 = NodeId(13);

        let insts = vec![
            MachineInst::new(r10, Some(r10), MachineOp::Add { lhs: r0, rhs: r1 }), // idx 0, height = 1+1+1 = 3
            MachineInst::new(
                r11,
                Some(r11),
                MachineOp::Load {
                    addr: r2,
                    offset: 0,
                },
            ), // idx 1, height = 4+3+1+1 = 9
            MachineInst::new(r12, Some(r12), MachineOp::Mul { lhs: r11, rhs: r3 }), // idx 2, height = 3+1+1 = 5
            MachineInst::new(
                r13,
                Some(r13),
                MachineOp::Add {
                    lhs: r10,
                    rhs: r12,
                },
            ), // idx 3, height = 1+1 = 2
            MachineInst::new(NodeId(14), None, MachineOp::Return { value: Some(r13) }), // idx 4, height = 1
        ];

        let res = schedule_block_list(&insts);
        assert!(res.soundness_verified);
        assert!(verify_schedule_soundness(&insts, &res.order));

        // Verify exact critical-path heights.
        assert_eq!(res.heights, vec![3, 9, 5, 2, 1]);
        assert_eq!(res.critical_path_cycles, 9);

        // Load (idx 1, height 9) must be scheduled FIRST, before Add (idx 0, height 3)!
        assert_eq!(res.order[0], 1);
        // Mul (idx 2, height 5) must precede Join Add (idx 3) and Return (idx 4).
        let pos_load = res.order.iter().position(|&x| x == 1).unwrap();
        let pos_mul = res.order.iter().position(|&x| x == 2).unwrap();
        let pos_join = res.order.iter().position(|&x| x == 3).unwrap();
        let pos_ret = res.order.iter().position(|&x| x == 4).unwrap();
        assert!(pos_load < pos_mul);
        assert!(pos_mul < pos_join);
        assert_eq!(pos_ret, 4);

        // Latency hiding: scheduled makespan must improve over original order!
        assert!(res.scheduled_cycles < res.original_cycles);
    }

    #[test]
    fn scheduler_preserves_memory_raw_war_waw_and_detects_violations() {
        let addr = NodeId(0);
        let v1 = NodeId(1);
        let v2 = NodeId(2);
        let r_load = NodeId(10);
        let r_div = NodeId(11);
        let r_load2 = NodeId(12);

        // Store -> Load (RAW mem) -> Store (WAR + WAW mem) -> Load (RAW mem),
        // alongside an independent high-latency Div (lat 14).
        let insts = vec![
            MachineInst::new(
                NodeId(20),
                None,
                MachineOp::Store {
                    addr,
                    val: v1,
                    offset: 0,
                },
            ), // idx 0
            MachineInst::new(
                r_load,
                Some(r_load),
                MachineOp::Load { addr, offset: 0 },
            ), // idx 1
            MachineInst::new(
                NodeId(21),
                None,
                MachineOp::Store {
                    addr,
                    val: v2,
                    offset: 0,
                },
            ), // idx 2
            MachineInst::new(
                r_load2,
                Some(r_load2),
                MachineOp::Load { addr, offset: 0 },
            ), // idx 3
            MachineInst::new(
                r_div,
                Some(r_div),
                MachineOp::Div {
                    lhs: v1,
                    rhs: v2,
                    signed: true,
                },
            ), // idx 4 (lat 14, independent!)
        ];

        let res = schedule_block_list(&insts);
        assert!(res.soundness_verified);
        assert!(verify_schedule_soundness(&insts, &res.order));

        // High-latency independent Div (height 14) is hoisted to slot 0.
        assert_eq!(res.order[0], 4);

        // Memory operations MUST preserve strict relative order 0 < 1 < 2 < 3.
        let p0 = res.order.iter().position(|&x| x == 0).unwrap();
        let p1 = res.order.iter().position(|&x| x == 1).unwrap();
        let p2 = res.order.iter().position(|&x| x == 2).unwrap();
        let p3 = res.order.iter().position(|&x| x == 3).unwrap();
        assert!(p0 < p1 && p1 < p2 && p2 < p3);

        // Swapping Store (0) and Load (1) MUST be rejected by verify_schedule_soundness.
        let invalid_order = vec![4, 1, 0, 2, 3];
        assert!(!verify_schedule_soundness(&insts, &invalid_order));
    }

    #[test]
    fn end_to_end_select_and_schedule_deterministic() {
        let mut arena = UpqFunctionArena::new(42, 1);
        let p0 = push_op(&mut arena, OpCode::Param, 0, 0, 0);
        let p1 = push_op(&mut arena, OpCode::Param, 1, 0, 0);
        let p2 = push_op(&mut arena, OpCode::Param, 2, 0, 0);
        let c8 = push_const_int(&mut arena, 8);
        let scaled = push_op(&mut arena, OpCode::IMul, p1.raw(), c8.raw(), 0);
        let addr = push_op(&mut arena, OpCode::IAdd, scaled.raw(), p0.raw(), 0); // LeaScaled
        let loaded = push_op(&mut arena, OpCode::Load, addr.raw(), 0, 0); // Load (4c)
        let prod = push_op(&mut arena, OpCode::IMul, loaded.raw(), p2.raw(), 0);
        let res_val = push_op(&mut arena, OpCode::IAdd, prod.raw(), p1.raw(), 0); // Madd (3c)
        let _ret = push_op(&mut arena, OpCode::Return, res_val.raw(), 0, 0);
        arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));

        let (plan_a, sched_a) = select_and_schedule(&arena);
        let (plan_b, sched_b) = select_and_schedule(&arena);

        assert_eq!(plan_a, plan_b);
        assert_eq!(sched_a, sched_b);
        assert_eq!(plan_a.lea_fusions, 1);
        assert_eq!(plan_a.madd_fusions, 1);
        assert_eq!(plan_a.fused_patterns, 2);
        assert_eq!(sched_a.len(), 1);
        assert!(sched_a[0].soundness_verified);
    }
}
