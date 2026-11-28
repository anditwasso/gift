//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_4K: usize = 4_096;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::helpers::{
    default_const_expr_for_rust_ty, map_gift_ty_to_no_std_rust, to_rust_pascal, to_rust_snake,
    unique_name,
};
use super::{EMBEDDED_OUTBOX_CAPACITY, MAX_PTR4_STACK_BYTES, PTR4_BYTES, ParsedDesign};

// ============================================================================
// 3. Embedded `#![no_std]` Rust 2024 Emitter (Cortex-M / RISC-V / PLC)
// ============================================================================

pub(super) fn emit_embedded_no_std_rs(
    project_name: &str,
    primary_design: &ParsedDesign,
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let base_pascal = to_rust_pascal(&primary_design.name, "GiftCore");
    let state_ident = format!("{base_pascal}State");
    let event_ident = format!("{base_pascal}Event");

    let mut normalized_states: Vec<(String, String, i64)> = Vec::new();
    let mut seen_state = BTreeSet::new();
    for (idx, st) in primary_design.states.iter().enumerate() {
        let fallback = format!("field_{idx}");
        let sname = unique_name(&to_rust_snake(&st.name, &fallback), '_', &mut seen_state);
        let rty = map_gift_ty_to_no_std_rust(&st.ty);
        normalized_states.push((sname, rty, st.init_value));
    }
    if seen_state.insert("step_count".to_owned()) {
        normalized_states.push(("step_count".to_owned(), "u64".to_owned(), 0));
    }

    let mut normalized_events: Vec<(String, Option<(String, String)>)> = Vec::new();
    let mut seen_events = BTreeSet::new();
    for (idx, tr) in primary_design.transitions.iter().enumerate() {
        let fallback = format!("Cmd{idx}");
        let ename = unique_name(
            &to_rust_pascal(&tr.cmd_name, &fallback),
            '_',
            &mut seen_events,
        );
        let param = match (&tr.param_name, &tr.param_ty) {
            (Some(pn), Some(pt)) => {
                Some((to_rust_snake(pn, "arg"), map_gift_ty_to_no_std_rust(pt)))
            }
            (None, Some(pt)) => Some(("arg".to_owned(), map_gift_ty_to_no_std_rust(pt))),
            _ => None,
        };
        normalized_events.push((ename, param));
    }

    // Identify the first signed integer state field (if any) for deterministic checked update.
    let first_i64_field = normalized_states
        .iter()
        .find(|(_, ty, _)| ty == "i64")
        .map(|(name, _, _)| name.clone());

    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-emitted Gift v1.0 Embedded `#![no_std]` Module for `{project_name}`."
    );
    let _ = writeln!(
        out,
        "//! Targets: ARM Cortex-M (`thumbv6m`/`thumbv7em`/`thumbv8m`), RISC-V (`riscv32imac`), Industrial PLC."
    );
    let _ = writeln!(
        out,
        "//! Zero heap allocator, zero `std`, `PTR=4` stack budget: {ptr4_stack_bytes}/{MAX_PTR4_STACK_BYTES} bytes."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// 32-bit pointer width used for stack-bound verification."
    );
    let _ = writeln!(out, "pub const PTR_BYTES: usize = {PTR4_BYTES};");
    let _ = writeln!(
        out,
        "/// Hard worst-case stack budget in bytes (`core_m0` / embedded)."
    );
    let _ = writeln!(
        out,
        "pub const MAX_STACK_BYTES: usize = {MAX_PTR4_STACK_BYTES};"
    );
    let _ = writeln!(out, "/// Statically verified `PTR=4` stack usage in bytes.");
    let _ = writeln!(
        out,
        "pub const ESTIMATED_PTR4_STACK_BYTES: usize = {ptr4_stack_bytes};"
    );
    let _ = writeln!(out, "/// Deterministic GFI1 schema fingerprint.");
    let _ = writeln!(
        out,
        "pub const SCHEMA_FINGERPRINT: u64 = 0x{schema_fp:016x};"
    );
    let _ = writeln!(out, "/// Fixed outbox capacity (zero heap allocation).");
    let _ = writeln!(
        out,
        "pub const OUTBOX_CAPACITY: usize = {EMBEDDED_OUTBOX_CAPACITY};"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES);"
    );
    let _ = writeln!(out);

    // StepCtx
    let _ = writeln!(
        out,
        "/// Deterministic execution context passed into `step_in_place`."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StepCtx {{");
    let _ = writeln!(out, "    pub logical_mono_ns: u64,");
    let _ = writeln!(out, "    pub wall_clock_sec: u64,");
    let _ = writeln!(out, "    pub sequence_no: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // OutboxItem & FixedOutbox
    let _ = writeln!(
        out,
        "/// Fixed-size telemetry or actuator command emitted by a step."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct OutboxItem {{");
    let _ = writeln!(out, "    pub tag: u32,");
    let _ = writeln!(out, "    pub payload: i64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl OutboxItem {{");
    let _ = writeln!(out, "    pub const fn empty() -> Self {{");
    let _ = writeln!(out, "        Self {{ tag: 0, payload: 0 }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Static fixed-capacity outbox buffer (zero allocator)."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct FixedOutbox {{");
    let _ = writeln!(out, "    items: [OutboxItem; OUTBOX_CAPACITY],");
    let _ = writeln!(out, "    len: usize,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl FixedOutbox {{");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(
        out,
        "            items: [OutboxItem::empty(); OUTBOX_CAPACITY],"
    );
    let _ = writeln!(out, "            len: 0,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn push(&mut self, item: OutboxItem) -> Result<(), StepError> {{"
    );
    let _ = writeln!(out, "        if self.len >= OUTBOX_CAPACITY {{");
    let _ = writeln!(out, "            return Err(StepError::OutboxFull);");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        self.items[self.len] = item;");
    let _ = writeln!(out, "        self.len += 1;");
    let _ = writeln!(out, "        Ok(())");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn as_slice(&self) -> &[OutboxItem] {{");
    let _ = writeln!(out, "        &self.items[..self.len]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn clear(&mut self) {{");
    let _ = writeln!(out, "        self.len = 0;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // StepError & StepDecision
    let _ = writeln!(out, "/// Panic-free step rejection reason.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepError {{");
    let _ = writeln!(out, "    GuardRejected,");
    let _ = writeln!(out, "    ArithmeticOverflow,");
    let _ = writeln!(out, "    InvariantViolation,");
    let _ = writeln!(out, "    OutboxFull,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Atomic outcome of `step_in_place`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepDecision {{");
    let _ = writeln!(out, "    Applied {{ emitted: usize }},");
    let _ = writeln!(out, "    Rejected(StepError),");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Fixed-size State struct
    let _ = writeln!(
        out,
        "/// Fixed-size `#[repr(C)]` embedded state struct suitable for static `.bss` placement."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {state_ident} {{");
    for (fname, fty, _) in &normalized_states {
        let _ = writeln!(out, "    pub {fname}: {fty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl {state_ident} {{");
    let _ = writeln!(out, "    pub const fn initial() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for (fname, fty, init_val) in &normalized_states {
        let init_expr = default_const_expr_for_rust_ty(fty, *init_val);
        let _ = writeln!(out, "            {fname}: {init_expr},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Verifies state invariants prior to in-place commit."
    );
    let _ = writeln!(out, "    pub const fn check_invariants(&self) -> bool {{");
    if let Some(ref field) = first_i64_field {
        let _ = writeln!(out, "        self.{field} >= 0");
    } else {
        let _ = writeln!(out, "        true");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // StaticStateHolder
    let _ = writeln!(
        out,
        "/// Zero-heap static state holder for Cortex-M / RISC-V / PLC `.bss` storage."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StaticStateHolder {{");
    let _ = writeln!(out, "    state: {state_ident},");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl StaticStateHolder {{");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            state: {state_ident}::initial(),");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub const fn state(&self) -> &{state_ident} {{");
    let _ = writeln!(out, "        &self.state");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn state_mut(&mut self) -> &mut {state_ident} {{"
    );
    let _ = writeln!(out, "        &mut self.state");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Event enum
    let _ = writeln!(
        out,
        "/// Fixed-size command/event enum for `step_in_place`."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {event_ident} {{");
    for (ename, param) in &normalized_events {
        match param {
            Some((pname, pty)) => {
                let _ = writeln!(out, "    {ename} {{ {pname}: {pty} }},");
            }
            None => {
                let _ = writeln!(out, "    {ename},");
            }
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // step_in_place
    let _ = writeln!(
        out,
        "/// Atomic 2-phase `step_in_place` engine (zero heap, zero panics, 0 bytes mutated on reject)."
    );
    let _ = writeln!(out, "pub fn step_in_place(");
    let _ = writeln!(out, "    state: &mut {state_ident},");
    let _ = writeln!(out, "    event: &{event_ident},");
    let _ = writeln!(out, "    ctx: &StepCtx,");
    let _ = writeln!(out, "    outbox: &mut FixedOutbox,");
    let _ = writeln!(out, ") -> StepDecision {{");
    let _ = writeln!(out, "    let _ = ctx.logical_mono_ns;");
    let _ = writeln!(
        out,
        "    // Phase 1 (Read-Only): stage candidate state without mutating `state`."
    );
    let _ = writeln!(out, "    let mut candidate = *state;");
    let _ = writeln!(
        out,
        "    let Some(next_step_count) = candidate.step_count.checked_add(1) else {{"
    );
    let _ = writeln!(
        out,
        "        return StepDecision::Rejected(StepError::ArithmeticOverflow);"
    );
    let _ = writeln!(out, "    }};");
    let _ = writeln!(out, "    candidate.step_count = next_step_count;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    let (event_tag, event_payload): (u32, i64) = match *event {{"
    );
    for (idx, (ename, param)) in normalized_events.iter().enumerate() {
        let tag_u32 = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        match param {
            Some((pname, pty)) => {
                let _ = writeln!(out, "        {event_ident}::{ename} {{ {pname} }} => {{");
                if pty == "i64" {
                    let _ = writeln!(out, "            if {pname} < 0 {{");
                    let _ = writeln!(
                        out,
                        "                return StepDecision::Rejected(StepError::GuardRejected);"
                    );
                    let _ = writeln!(out, "            }}");
                    if let Some(ref field) = first_i64_field {
                        let is_withdraw = ename.to_ascii_lowercase().contains("withdraw")
                            || ename.to_ascii_lowercase().contains("debit")
                            || ename.to_ascii_lowercase().contains("sub");
                        let checked_op = if is_withdraw {
                            "checked_sub"
                        } else {
                            "checked_add"
                        };
                        let _ = writeln!(
                            out,
                            "            let Some(updated) = candidate.{field}.{checked_op}({pname}) else {{"
                        );
                        let _ = writeln!(
                            out,
                            "                return StepDecision::Rejected(StepError::ArithmeticOverflow);"
                        );
                        let _ = writeln!(out, "            }};");
                        let _ = writeln!(out, "            candidate.{field} = updated;");
                    }
                    let _ = writeln!(out, "            ({tag_u32}, {pname})");
                } else {
                    let _ = writeln!(out, "            let _ = {pname};");
                    let _ = writeln!(out, "            ({tag_u32}, 0)");
                }
                let _ = writeln!(out, "        }}");
            }
            None => {
                let _ = writeln!(out, "        {event_ident}::{ename} => ({tag_u32}, 0),");
            }
        }
    }
    let _ = writeln!(out, "    }};");
    let _ = writeln!(out);
    let _ = writeln!(out, "    if !candidate.check_invariants() {{");
    let _ = writeln!(
        out,
        "        return StepDecision::Rejected(StepError::InvariantViolation);"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    // Phase 2 (Commit): write verified candidate state in-place."
    );
    let _ = writeln!(out, "    if let Err(err) = outbox.push(OutboxItem {{");
    let _ = writeln!(out, "        tag: event_tag,");
    let _ = writeln!(out, "        payload: event_payload,");
    let _ = writeln!(out, "    }}) {{");
    let _ = writeln!(out, "        return StepDecision::Rejected(err);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    *state = candidate;");
    let _ = writeln!(out, "    StepDecision::Applied {{ emitted: 1 }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Returns `true` when the verified `PTR=4` stack usage fits the 16 KiB limit."
    );
    let _ = writeln!(out, "pub const fn verify_ptr4_stack_budget() -> bool {{");
    let _ = writeln!(out, "    ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES");
    let _ = writeln!(out, "}}");

    out
}
