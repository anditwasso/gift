#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Register Allocation Facade for `GPQ-SSA` (`UpqFunctionArena`).
//!
//! Defines the canonical x86-64 allocatable register sets (`rbx`, `r12`–`r15`,
//! `r8`–`r11`), storage location types, and live-interval projection while
//! delegating allocation to the George & Appel Iterated Register Coalescing
//! (IRC) graph-coloring allocator in [`crate::ssa_graph_color::allocate_registers_irc`].
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use gift_ir::liveness_layout::compute_liveness_and_last_uses;
use gift_ir::upq::UpqFunctionArena;

use crate::ssa_graph_color::{allocate_registers_irc, build_interference_graph};

/// The 9 allocatable x86-64 general-purpose registers in deterministic allocation order:
/// `rbx (3)`, `r12 (12)`, `r13 (13)`, `r14 (14)`, `r15 (15)`, `r8 (8)`, `r9 (9)`,
/// `r10 (10)`, `r11 (11)`.
pub const ALLOCATABLE_REGS: [u8; 9] = [3, 12, 13, 14, 15, 8, 9, 10, 11];

/// Subset of [`ALLOCATABLE_REGS`] that are callee-saved under both System V AMD64
/// and Windows x64 ABIs (`rbx`, `r12`, `r13`, `r14`, `r15`).
pub const CALLEE_SAVED_REGS: [u8; 5] = [3, 12, 13, 14, 15];

/// Physical storage location assigned to an SSA node by register allocation.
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

/// Computes sorted `[start, end]` live intervals for every live, value-producing
/// node in `arena` from exact backward CFG liveness and last-use analysis.
///
/// Intervals are sorted by increasing `(start, end, node_id)`. Non-loop-carried
/// uses end immediately before the consuming instruction to match exact SSA
/// interference; values live out of a block (including across loop back-edges)
/// extend through that block's last instruction.
#[must_use]
pub fn compute_live_intervals(arena: &UpqFunctionArena) -> Vec<LiveInterval> {
    if arena.nodes.is_empty() {
        return Vec::new();
    }

    let graph = build_interference_graph(arena);
    let liveness = compute_liveness_and_last_uses(arena);
    let mut end_pos: Vec<u32> = (0..arena.nodes.len())
        .map(|idx| u32::try_from(idx).unwrap_or(u32::MAX))
        .collect();

    for (&val, &last_use) in &liveness.last_use_nodes {
        let exclusive_end = last_use.saturating_sub(1);
        if let Some(slot) = end_pos.get_mut(val as usize)
            && exclusive_end > *slot
        {
            *slot = exclusive_end;
        }
    }

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        if span.node_len == 0 {
            continue;
        }
        let block_end = span.node_start.saturating_add(span.node_len - 1);
        if let Some(live_out) = liveness.live_out.get(b_idx) {
            for &val in live_out {
                if let Some(slot) = end_pos.get_mut(val as usize)
                    && block_end > *slot
                {
                    *slot = block_end;
                }
            }
        }
    }

    let mut intervals: Vec<LiveInterval> = graph
        .nodes
        .iter()
        .map(|&node_id| LiveInterval {
            node_id,
            start: node_id,
            end: end_pos
                .get(node_id as usize)
                .copied()
                .unwrap_or(node_id)
                .max(node_id),
        })
        .collect();
    intervals.sort_by_key(|iv| (iv.start, iv.end, iv.node_id));
    intervals
}

/// Runs George & Appel Iterated Register Coalescing (IRC) graph-coloring register
/// allocation over `arena` using [`ALLOCATABLE_REGS`] and projects the result into
/// a [`RegAllocPlan`].
#[must_use]
pub fn allocate_registers(arena: &UpqFunctionArena) -> RegAllocPlan {
    let irc = allocate_registers_irc(arena, ALLOCATABLE_REGS.len());
    RegAllocPlan {
        locations: irc.locations,
        spill_slots: irc.spill_slots,
        used_callee_saved: irc.used_callee_saved,
        register_assigned: irc.register_assigned,
        total_values: irc.total_values,
    }
}

#[cfg(test)]
#[path = "regalloc_tests.rs"]
mod tests;
