//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const BUF_CAP_4K: usize = 4_096;
use super::*;
use crate::proof_erasure_layout::{InlineHint, P1ErasureAndLayoutPlan, StructLayoutPlan};
use crate::{
    BinOp, Block, DesignDecl, DesignSpecItem, EffectDecl, EnumDecl, Expr, FnDecl, RecordDecl, Stmt,
    Type,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

// ============================================================================
// 1. Embedded `#![no_std]` 16 KiB Backend
// ============================================================================

/// Emits a standalone `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 embedded
/// module with static 16 KiB stack budget assertions, zero-heap `StaticDoubleBuf`,
/// and atomic 2-phase `step_in_place` ABI from a P-1 [`Program`] and
/// [`P1ErasureAndLayoutPlan`].
#[must_use]
pub fn emit_p1_nostd_embedded(
    module_name: &str,
    program: &Program,
    plan: &P1ErasureAndLayoutPlan,
) -> P1NoStdArtifact {
    let clean_module = sanitize_module_name(module_name);
    let schema_fp = compute_program_fingerprint(&clean_module, program);
    let layout_by_name = index_struct_layouts(plan);

    let estimated_stack_bytes = compute_nostd_stack_bytes(program, plan);
    let fits_stack_budget = estimated_stack_bytes <= P1_NOSTD_STACK_BUDGET_BYTES;

    let primary_design = program.designs.first();
    let (state_ident, event_ident) = match primary_design {
        Some(design) => {
            let base = to_rust_pascal(&design.name, "Core");
            (format!("{base}State"), format!("{base}Event"))
        }
        None => {
            let base = to_rust_pascal(&clean_module, "Core");
            (format!("{base}State"), format!("{base}Event"))
        }
    };

    let mut out = String::with_capacity(BUF_CAP_4K);
    let mut emitted_types: usize = 0;
    let mut emitted_fns: usize = 0;

    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-emitted P-1 Stage 6 Embedded `#![no_std]` Target for `{clean_module}`."
    );
    let _ = writeln!(
        out,
        "//! Targets: ARM Cortex-M (`thumbv6m`/`thumbv7em`/`thumbv8m`), RISC-V (`riscv32imac`), PLC."
    );
    let _ = writeln!(
        out,
        "//! Zero heap allocator | Wall 2 Verified: {} | Padding Saved: {} bytes.",
        plan.wall2_verified, plan.total_padding_bytes_saved
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub const PTR_BYTES: usize = {P1_NOSTD_PTR_BYTES};");
    let _ = writeln!(
        out,
        "pub const MAX_STACK_BYTES: usize = {P1_NOSTD_STACK_BUDGET_BYTES};"
    );
    let _ = writeln!(
        out,
        "pub const ESTIMATED_STACK_BYTES: usize = {estimated_stack_bytes};"
    );
    let _ = writeln!(
        out,
        "pub const OUTBOX_CAPACITY: usize = {P1_NOSTD_OUTBOX_CAPACITY};"
    );
    let _ = writeln!(
        out,
        "pub const SCHEMA_FINGERPRINT: u64 = 0x{schema_fp:016x};"
    );
    let _ = writeln!(
        out,
        "pub const WALL2_VERIFIED: bool = {};",
        plan.wall2_verified
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(ESTIMATED_STACK_BYTES <= MAX_STACK_BYTES);"
    );
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::size_of::<StaticDoubleBuf<{state_ident}>>() <= MAX_STACK_BYTES);"
    );
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::size_of::<FixedOutbox>() + core::mem::size_of::<StepCtx>() <= MAX_STACK_BYTES);"
    );
    let _ = writeln!(out);

    // Zero-heap core runtime types: StepCtx, OutboxItem, FixedOutbox, StepError, StepDecision, StaticDoubleBuf.
    emit_nostd_core_runtime(&mut out);

    // Zero-heap static effect port traits from Program.
    let mut emitted_ports: BTreeSet<String> = BTreeSet::new();
    for eff in &program.effects {
        let port_trait = unique_ident(
            &format!("{}Port", to_rust_pascal(&eff.name, "Effect")),
            '_',
            &mut emitted_ports,
        );
        emit_nostd_effect_port_trait(&mut out, &port_trait, eff);
    }

    // Enums from Program.
    let mut emitted_type_names: BTreeSet<String> = BTreeSet::new();
    for en in &program.enums {
        let ename = unique_ident(
            &to_rust_pascal(&en.name, "Enum"),
            '_',
            &mut emitted_type_names,
        );
        emit_nostd_enum(&mut out, &ename, en);
        emitted_types += 1;
    }

    // Records from Program, using zero-padding field order from P1ErasureAndLayoutPlan.
    for rec in &program.records {
        let rname = unique_ident(
            &to_rust_pascal(&rec.name, "Record"),
            '_',
            &mut emitted_type_names,
        );
        let opt_layout = layout_by_name.get(rec.name.as_str()).copied();
        emit_nostd_record(&mut out, &rname, rec, opt_layout);
        let _ = writeln!(
            out,
            "const _: () = assert!(core::mem::size_of::<{rname}>() <= MAX_STACK_BYTES);"
        );
        let _ = writeln!(out);
        emitted_types += 1;
    }

    // Primary state struct, event enum, and atomic 2-phase `step_in_place`.
    let state_layout_key = primary_design
        .map(|d| format!("{}State", d.name))
        .unwrap_or_else(|| state_ident.clone());
    let state_opt_layout = layout_by_name.get(state_layout_key.as_str()).copied();
    let erasure_active = plan.wall2_verified && plan.erasure_plan.total_erased_checks > 0;

    emit_nostd_state_and_step(
        &mut out,
        &state_ident,
        &event_ident,
        primary_design,
        state_opt_layout,
        erasure_active,
    );
    emitted_types += 2; // State + Event
    emitted_fns += 1; // step_in_place

    // Pure top-level helper functions (effects.is_empty()).
    let mut emitted_fn_names: BTreeSet<String> = BTreeSet::new();
    emitted_fn_names.insert("step_in_place".to_owned());
    for func in &program.functions {
        if !func.effects.is_empty() {
            continue;
        }
        let fname = unique_ident(
            &to_rust_snake(&func.name, "helper"),
            '_',
            &mut emitted_fn_names,
        );
        let hint = plan
            .erasure_plan
            .fn_inline_hints
            .get(&func.name)
            .copied()
            .unwrap_or(InlineHint::None);
        emit_nostd_pure_fn(&mut out, &fname, func, hint, erasure_active);
        emitted_fns += 1;
    }

    P1NoStdArtifact {
        module_name: clean_module,
        rust_source: out,
        estimated_stack_bytes,
        stack_budget_bytes: P1_NOSTD_STACK_BUDGET_BYTES,
        fits_stack_budget,
        total_padding_bytes_saved: plan.total_padding_bytes_saved,
        wall2_verified: plan.wall2_verified,
        wall2_gfc1_tag: plan.wall2_gfc1_tag.clone(),
        emitted_types,
        emitted_fns,
        schema_fingerprint: schema_fp,
    }
}

fn index_struct_layouts(plan: &P1ErasureAndLayoutPlan) -> BTreeMap<&str, &StructLayoutPlan> {
    let mut map = BTreeMap::new();
    for layout in &plan.struct_layouts {
        map.insert(layout.struct_name.as_str(), layout);
    }
    for layout in &plan.design_state_layouts {
        map.insert(layout.struct_name.as_str(), layout);
    }
    map
}

fn compute_nostd_stack_bytes(program: &Program, plan: &P1ErasureAndLayoutPlan) -> usize {
    let mut max_state_bytes: usize = 16;
    for layout in &plan.design_state_layouts {
        max_state_bytes = max_state_bytes.max(layout.optimized_size.max(8));
    }
    for design in &program.designs {
        let fallback_size = design.states.len().saturating_mul(8).saturating_add(8);
        max_state_bytes = max_state_bytes.max(fallback_size);
    }

    let mut max_record_bytes: usize = 0;
    for layout in &plan.struct_layouts {
        max_record_bytes = max_record_bytes.max(layout.optimized_size);
    }
    for rec in &program.records {
        let fallback_size = rec.fields.len().saturating_mul(8);
        max_record_bytes = max_record_bytes.max(fallback_size);
    }

    // StaticDoubleBuf holds 2 copies of State plus 1 active index word, plus candidate staging.
    let double_buf_bytes = max_state_bytes
        .saturating_mul(3)
        .saturating_add(P1_NOSTD_PTR_BYTES);

    // Outbox: 16 * 16 bytes = 256 bytes, plus pure helper stack depth estimate.
    let pure_fn_depth_bytes = program
        .functions
        .iter()
        .filter(|f| f.effects.is_empty())
        .map(|f| {
            let param_bytes = f.params.len().saturating_mul(8);
            let local_bytes = f.body.stmts.len().saturating_mul(8);
            param_bytes.saturating_add(local_bytes).saturating_add(24)
        })
        .max()
        .unwrap_or(0);

    BASE_STEP_FRAME_BYTES
        .saturating_add(double_buf_bytes)
        .saturating_add(max_record_bytes)
        .saturating_add(pure_fn_depth_bytes)
}

fn emit_nostd_core_runtime(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Zero-cost dimensional newtype for monotonic logical nanoseconds."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]"
    );
    let _ = writeln!(out, "pub struct LogicalNanos(pub u64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl LogicalNanos {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(raw: u64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn raw(self) -> u64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Zero-cost dimensional newtype for wall-clock seconds."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]"
    );
    let _ = writeln!(out, "pub struct WallClockSecs(pub u64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl WallClockSecs {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(raw: u64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn raw(self) -> u64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Zero-cost dimensional newtype for millisecond durations."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]"
    );
    let _ = writeln!(out, "pub struct DurationMillis(pub i64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl DurationMillis {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(raw: i64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn raw(self) -> i64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Zero-cost dimensional newtype for fixed-point decimal mantissas."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]"
    );
    let _ = writeln!(out, "pub struct FixedDecimal(pub i64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl FixedDecimal {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(raw: i64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn raw(self) -> i64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Deterministic execution context for `step_in_place`."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StepCtx {{");
    let _ = writeln!(out, "    pub logical_mono_ns: LogicalNanos,");
    let _ = writeln!(out, "    pub wall_clock_sec: WallClockSecs,");
    let _ = writeln!(out, "    pub sequence_no: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Fixed-size telemetry or actuator record emitted by a step."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct OutboxItem {{");
    let _ = writeln!(out, "    pub tag: u32,");
    let _ = writeln!(out, "    pub payload: i64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl OutboxItem {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn empty() -> Self {{");
    let _ = writeln!(out, "        Self {{ tag: 0, payload: 0 }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "/// Zero-heap static fixed-capacity outbox buffer.");
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct FixedOutbox {{");
    let _ = writeln!(out, "    items: [OutboxItem; OUTBOX_CAPACITY],");
    let _ = writeln!(out, "    len: usize,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl FixedOutbox {{");
    let _ = writeln!(out, "    #[must_use]");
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
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub fn as_slice(&self) -> &[OutboxItem] {{");
    let _ = writeln!(out, "        &self.items[..self.len]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn clear(&mut self) {{");
    let _ = writeln!(out, "        self.len = 0;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Encodes a static UTF-8 string slice into a fixed-size `[u8; 64]` buffer (zero heap)."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub const fn fixed_bytes_from_str(s: &str) -> [u8; 64] {{"
    );
    let _ = writeln!(out, "    let bytes = s.as_bytes();");
    let _ = writeln!(out, "    let mut buf = [0_u8; 64];");
    let _ = writeln!(
        out,
        "    let limit = if bytes.len() < 64 {{ bytes.len() }} else {{ 64 }};"
    );
    let _ = writeln!(out, "    let mut i = 0;");
    let _ = writeln!(out, "    while i < limit {{");
    let _ = writeln!(out, "        buf[i] = bytes[i];");
    let _ = writeln!(out, "        i += 1;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    buf");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "/// Panic-free step rejection reason.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepError {{");
    let _ = writeln!(out, "    GuardRejected,");
    let _ = writeln!(out, "    ArithmeticOverflow,");
    let _ = writeln!(out, "    DivisionByZero,");
    let _ = writeln!(out, "    InvariantViolation,");
    let _ = writeln!(out, "    OutboxFull,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "/// Atomic 2-phase commit outcome of `step_in_place`.");
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepDecision {{");
    let _ = writeln!(out, "    Applied {{ emitted: usize }},");
    let _ = writeln!(out, "    Rejected(StepError),");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Zero-heap static double buffer guaranteeing atomic swap with zero partial writes."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StaticDoubleBuf<T: Copy> {{");
    let _ = writeln!(out, "    slots: [T; 2],");
    let _ = writeln!(out, "    active: usize,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl<T: Copy> StaticDoubleBuf<T> {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(initial: T) -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            slots: [initial, initial],");
    let _ = writeln!(out, "            active: 0,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn active(&self) -> &T {{");
    let _ = writeln!(out, "        &self.slots[self.active]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn stage_from_active(&mut self) -> &mut T {{");
    let _ = writeln!(out, "        let next = self.active ^ 1;");
    let _ = writeln!(out, "        self.slots[next] = self.slots[self.active];");
    let _ = writeln!(out, "        &mut self.slots[next]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn commit_swap(&mut self) {{");
    let _ = writeln!(out, "        self.active ^= 1;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_nostd_effect_port_trait(out: &mut String, port_trait: &str, eff: &EffectDecl) {
    let _ = writeln!(
        out,
        "/// Zero-heap static `#![no_std]` effect port trait for `{}`.",
        eff.name
    );
    let _ = writeln!(out, "pub trait {port_trait} {{");
    let mut seen_ops = BTreeSet::new();
    for (idx, op) in eff.ops.iter().enumerate() {
        let op_fn = unique_ident(
            &to_rust_snake(&op.name, &format!("op_{idx}")),
            '_',
            &mut seen_ops,
        );
        let mut seen_p = BTreeSet::new();
        let mut params = vec!["&mut self".to_owned()];
        for (pi, p) in op.params.iter().enumerate() {
            let pname = unique_ident(
                &to_rust_snake(&p.name, &format!("arg_{pi}")),
                '_',
                &mut seen_p,
            );
            let pty = map_type_to_nostd_rust(&p.ty);
            params.push(format!("{pname}: {pty}"));
        }
        let ret_ty = map_type_to_nostd_rust(&op.ret_ty);
        if ret_ty == "()" {
            let _ = writeln!(out, "    fn {op_fn}({});", params.join(", "));
        } else {
            let _ = writeln!(out, "    fn {op_fn}({}) -> {ret_ty};", params.join(", "));
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_nostd_enum(out: &mut String, ename: &str, en: &EnumDecl) {
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {ename} {{");
    let mut seen = BTreeSet::new();
    if en.variants.is_empty() {
        let _ = writeln!(out, "    DefaultVariant = 0,");
    } else {
        for (idx, var) in en.variants.iter().enumerate() {
            let vname = unique_ident(
                &to_rust_pascal(var, &format!("Variant{idx}")),
                '_',
                &mut seen,
            );
            let _ = writeln!(out, "    {vname} = {},", idx % 256);
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_nostd_record(
    out: &mut String,
    rname: &str,
    rec: &RecordDecl,
    opt_layout: Option<&StructLayoutPlan>,
) {
    let field_map: BTreeMap<&str, &Type> = rec
        .fields
        .iter()
        .map(|f| (f.name.as_str(), &f.ty))
        .collect();

    let ordered_fields: Vec<(String, String)> = if let Some(layout) = opt_layout {
        let mut seen = BTreeSet::new();
        let mut list = Vec::with_capacity(layout.optimized_fields.len());
        for fl in &layout.optimized_fields {
            if let Some(ty) = field_map.get(fl.name.as_str()) {
                let fname = unique_ident(&to_rust_snake(&fl.name, "field"), '_', &mut seen);
                list.push((fname, map_type_to_nostd_rust(ty)));
            }
        }
        list
    } else {
        let mut seen = BTreeSet::new();
        rec.fields
            .iter()
            .enumerate()
            .map(|(idx, f)| {
                let fname = unique_ident(
                    &to_rust_snake(&f.name, &format!("field_{idx}")),
                    '_',
                    &mut seen,
                );
                (fname, map_type_to_nostd_rust(&f.ty))
            })
            .collect()
    };

    if let Some(layout) = opt_layout {
        let _ = writeln!(
            out,
            "/// Zero-padding layout: {} B -> {} B (saved {} B, align {} B).",
            layout.original_size,
            layout.optimized_size,
            layout.padding_bytes_saved,
            layout.struct_align
        );
    }
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {rname} {{");
    for (fname, fty) in &ordered_fields {
        let _ = writeln!(out, "    pub {fname}: {fty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_nostd_state_and_step(
    out: &mut String,
    state_ident: &str,
    event_ident: &str,
    primary_design: Option<&DesignDecl>,
    opt_layout: Option<&StructLayoutPlan>,
    erasure_active: bool,
) {
    // Collect normalized state fields: (original_name, rust_name, rust_ty, init_val).
    let mut state_fields: Vec<(String, String, String, i64)> = Vec::new();
    let mut orig_to_rust: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_fields = BTreeSet::new();

    if let Some(design) = primary_design {
        let by_name: BTreeMap<&str, (&Type, i128)> = design
            .states
            .iter()
            .map(|s| (s.name.as_str(), (&s.ty, s.init)))
            .collect();

        if let Some(layout) = opt_layout {
            for fl in &layout.optimized_fields {
                if let Some((ty, init)) = by_name.get(fl.name.as_str()) {
                    let rname =
                        unique_ident(&to_rust_snake(&fl.name, "state"), '_', &mut seen_fields);
                    let rty = map_type_to_nostd_rust(ty);
                    orig_to_rust.insert(fl.name.clone(), rname.clone());
                    state_fields.push((fl.name.clone(), rname, rty, clamp_i128_to_i64(*init)));
                }
            }
        }
        // Append any remaining states not in opt_layout.
        for (idx, st) in design.states.iter().enumerate() {
            if orig_to_rust.contains_key(&st.name) {
                continue;
            }
            let rname = unique_ident(
                &to_rust_snake(&st.name, &format!("state_{idx}")),
                '_',
                &mut seen_fields,
            );
            let rty = map_type_to_nostd_rust(&st.ty);
            orig_to_rust.insert(st.name.clone(), rname.clone());
            state_fields.push((st.name.clone(), rname, rty, clamp_i128_to_i64(st.init)));
        }
    }

    if seen_fields.insert("step_count".to_owned()) {
        state_fields.push((
            "step_count".to_owned(),
            "step_count".to_owned(),
            "u64".to_owned(),
            0,
        ));
    }

    // Emit State struct.
    let _ = writeln!(
        out,
        "/// Fixed-size `#[repr(C)]` state struct placed in `.bss` via `StaticDoubleBuf`."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {state_ident} {{");
    for (_, rname, rty, _) in &state_fields {
        let _ = writeln!(out, "    pub {rname}: {rty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl {state_ident} {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn initial() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for (_, rname, rty, init) in &state_fields {
        let lit = default_nostd_const_init(rty, *init);
        let _ = writeln!(out, "            {rname}: {lit},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "    /// Verifies state invariants prior to atomic double-buffer swap."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub fn check_invariants(&self) -> bool {{");
    let mut invariant_checks: Vec<String> = Vec::new();
    if let Some(design) = primary_design {
        for spec in &design.specs {
            match spec {
                DesignSpecItem::Must(expr) => {
                    invariant_checks.push(lower_expr_nostd(
                        expr,
                        "self",
                        &orig_to_rust,
                        false,
                        NostdDivMode::BoolInvariant,
                    ));
                }
                DesignSpecItem::ConservesSingle(field) => {
                    if let Some(rf) = orig_to_rust.get(field) {
                        invariant_checks.push(format!("self.{rf} >= 0"));
                    }
                }
                DesignSpecItem::ConservesPair(a, b) => {
                    if let (Some(ra), Some(rb)) = (orig_to_rust.get(a), orig_to_rust.get(b)) {
                        invariant_checks
                            .push(format!("self.{ra}.checked_add(self.{rb}).is_some()"));
                    }
                }
            }
        }
    }
    if invariant_checks.is_empty() {
        let _ = writeln!(out, "        true");
    } else {
        let _ = writeln!(out, "        {}", invariant_checks.join(" && "));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Emit Event enum.
    let mut events: Vec<(
        String,
        Option<(String, String)>,
        Option<&crate::DesignOnDecl>,
    )> = Vec::new();
    let mut seen_events = BTreeSet::new();
    if let Some(design) = primary_design {
        for (idx, tr) in design.transitions.iter().enumerate() {
            let ename = unique_ident(
                &to_rust_pascal(&tr.cmd_name, &format!("Cmd{idx}")),
                '_',
                &mut seen_events,
            );
            let pname = to_rust_snake(&tr.param_name, "arg");
            let pty = map_type_to_nostd_rust(&tr.param_ty);
            events.push((ename, Some((pname, pty)), Some(tr)));
        }
    }
    if events.is_empty() {
        events.push(("Tick".to_owned(), None, None));
    }

    let _ = writeln!(
        out,
        "/// Fixed-size command/event enum for `step_in_place`."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {event_ident} {{");
    for (ename, param, _) in &events {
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

    // Emit atomic 2-phase `step_in_place`.
    let _ = writeln!(
        out,
        "/// Atomic 2-phase `step_in_place` ABI over `StaticDoubleBuf` (zero heap, zero panics)."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "pub fn step_in_place(");
    let _ = writeln!(out, "    buf: &mut StaticDoubleBuf<{state_ident}>,");
    let _ = writeln!(out, "    event: &{event_ident},");
    let _ = writeln!(out, "    ctx: &StepCtx,");
    let _ = writeln!(out, "    outbox: &mut FixedOutbox,");
    let _ = writeln!(out, ") -> StepDecision {{");
    let _ = writeln!(
        out,
        "    let _ = (ctx.logical_mono_ns, ctx.wall_clock_sec, ctx.sequence_no);"
    );
    let _ = writeln!(out, "    let candidate = buf.stage_from_active();");
    let _ = writeln!(
        out,
        "    let Some(next_step) = candidate.step_count.checked_add(1) else {{"
    );
    let _ = writeln!(
        out,
        "        return StepDecision::Rejected(StepError::ArithmeticOverflow);"
    );
    let _ = writeln!(out, "    }};");
    let _ = writeln!(out, "    candidate.step_count = next_step;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    let (event_tag, event_payload): (u32, i64) = match *event {{"
    );

    for (idx, (ename, param, tr_opt)) in events.iter().enumerate() {
        let tag_u32 = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        match (param, tr_opt) {
            (Some((pname, pty)), Some(tr)) => {
                let _ = writeln!(out, "        {event_ident}::{ename} {{ {pname} }} => {{");
                if let Some(guard) = &tr.guard {
                    let mut local_map = orig_to_rust.clone();
                    local_map.remove(&tr.param_name);
                    let guard_code = lower_expr_nostd(
                        guard,
                        "candidate",
                        &local_map,
                        erasure_active,
                        NostdDivMode::StepDecision,
                    );
                    let _ = writeln!(out, "            if !({guard_code}) {{");
                    let _ = writeln!(
                        out,
                        "                return StepDecision::Rejected(StepError::GuardRejected);"
                    );
                    let _ = writeln!(out, "            }}");
                }
                for (target_field, rhs) in &tr.updates {
                    if let Some(rust_target) = orig_to_rust.get(target_field) {
                        let mut local_map = orig_to_rust.clone();
                        local_map.remove(&tr.param_name);
                        let rhs_code = lower_expr_nostd(
                            rhs,
                            "candidate",
                            &local_map,
                            erasure_active,
                            NostdDivMode::StepDecision,
                        );
                        let _ = writeln!(out, "            candidate.{rust_target} = {rhs_code};");
                    }
                }
                let payload_expr = match pty.as_str() {
                    "i64" => pname.clone(),
                    "bool" => format!("if {pname} {{ 1_i64 }} else {{ 0_i64 }}"),
                    "u8" | "u16" | "u32" | "i8" | "i16" | "i32" => format!("{pname} as i64"),
                    _ => "0_i64".to_owned(),
                };
                let _ = writeln!(out, "            ({tag_u32}_u32, {payload_expr})");
                let _ = writeln!(out, "        }}");
            }
            _ => {
                let _ = writeln!(
                    out,
                    "        {event_ident}::{ename} => ({tag_u32}_u32, 0_i64),"
                );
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
    let _ = writeln!(
        out,
        "    if let Err(err) = outbox.push(OutboxItem {{ tag: event_tag, payload: event_payload }}) {{"
    );
    let _ = writeln!(out, "        return StepDecision::Rejected(err);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    buf.commit_swap();");
    let _ = writeln!(out, "    StepDecision::Applied {{ emitted: 1 }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NostdDivMode {
    StepDecision,
    BoolInvariant,
    PureResult,
}

fn block_uses_checked_div_mod(block: &Block) -> bool {
    block.stmts.iter().any(stmt_uses_checked_div_mod)
        || block.tail.as_deref().is_some_and(expr_uses_checked_div_mod)
}

fn stmt_uses_checked_div_mod(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Let { value, .. }
        | Stmt::Var { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::Return { value, .. } => expr_uses_checked_div_mod(value),
        Stmt::For {
            start, end, body, ..
        } => {
            expr_uses_checked_div_mod(start)
                || expr_uses_checked_div_mod(end)
                || block_uses_checked_div_mod(body)
        }
        Stmt::Expr { expr, .. } => expr_uses_checked_div_mod(expr),
    }
}

fn expr_uses_checked_div_mod(expr: &Expr) -> bool {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) | Expr::FieldAccess { target: inner, .. } => {
            expr_uses_checked_div_mod(inner)
        }
        Expr::BinOp { op, lhs, rhs } => {
            matches!(op, BinOp::CheckedDiv | BinOp::CheckedMod)
                || expr_uses_checked_div_mod(lhs)
                || expr_uses_checked_div_mod(rhs)
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            expr_uses_checked_div_mod(cond)
                || expr_uses_checked_div_mod(then_expr)
                || expr_uses_checked_div_mod(else_expr)
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            args.iter().any(expr_uses_checked_div_mod)
        }
        Expr::RecordLit { fields, .. } => fields.iter().any(|(_, v)| expr_uses_checked_div_mod(v)),
        Expr::Match { scrutinee, arms } => {
            expr_uses_checked_div_mod(scrutinee)
                || arms.iter().any(|arm| expr_uses_checked_div_mod(&arm.body))
        }
        Expr::Block(block) => block_uses_checked_div_mod(block),
    }
}

fn emit_nostd_pure_fn(
    out: &mut String,
    fname: &str,
    func: &FnDecl,
    hint: InlineHint,
    erasure_active: bool,
) {
    if let Some(attr) = hint.as_rust_attr() {
        let _ = writeln!(out, "{attr}");
    }
    let mut seen_params = BTreeSet::new();
    let params_rendered: Vec<String> = func
        .params
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let pname = unique_ident(
                &to_rust_snake(&p.name, &format!("arg_{idx}")),
                '_',
                &mut seen_params,
            );
            let pty = map_type_to_nostd_rust(&p.ty);
            format!("{pname}: {pty}")
        })
        .collect();
    let base_ret_ty = map_type_to_nostd_rust(&func.ret_ty);
    let returns_result = block_uses_checked_div_mod(&func.body);
    let sig_ret_ty = if returns_result {
        format!("Result<{base_ret_ty}, StepError>")
    } else {
        base_ret_ty.clone()
    };
    if sig_ret_ty != "()" {
        let _ = writeln!(out, "#[must_use]");
    }
    let _ = writeln!(
        out,
        "pub fn {fname}({}) -> {sig_ret_ty} {{",
        params_rendered.join(", ")
    );
    let empty_state_map = BTreeMap::new();
    emit_nostd_block_body(
        out,
        &func.body,
        &empty_state_map,
        erasure_active,
        1,
        &base_ret_ty,
        NostdDivMode::PureResult,
        returns_result,
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_nostd_block_body(
    out: &mut String,
    block: &Block,
    state_map: &BTreeMap<String, String>,
    erasure_active: bool,
    indent: usize,
    expected_ret_ty: &str,
    div_mode: NostdDivMode,
    wrap_return_ok: bool,
) {
    let pad = "    ".repeat(indent);
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let lname = to_rust_snake(name, "local");
                let expr =
                    lower_expr_nostd(value, "candidate", state_map, erasure_active, div_mode);
                if let Some(t) = ty {
                    let rty = map_type_to_nostd_rust(t);
                    let _ = writeln!(out, "{pad}let {lname}: {rty} = {expr};");
                } else {
                    let _ = writeln!(out, "{pad}let {lname} = {expr};");
                }
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                let lname = to_rust_snake(name, "local");
                let expr =
                    lower_expr_nostd(value, "candidate", state_map, erasure_active, div_mode);
                if let Some(t) = ty {
                    let rty = map_type_to_nostd_rust(t);
                    let _ = writeln!(out, "{pad}let mut {lname}: {rty} = {expr};");
                } else {
                    let _ = writeln!(out, "{pad}let mut {lname} = {expr};");
                }
            }
            Stmt::Assign { name, value, .. } => {
                let lname = to_rust_snake(name, "local");
                let expr =
                    lower_expr_nostd(value, "candidate", state_map, erasure_active, div_mode);
                let _ = writeln!(out, "{pad}{lname} = {expr};");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                let vname = to_rust_snake(var, "idx");
                let s_expr =
                    lower_expr_nostd(start, "candidate", state_map, erasure_active, div_mode);
                let e_expr =
                    lower_expr_nostd(end, "candidate", state_map, erasure_active, div_mode);
                let _ = writeln!(out, "{pad}for {vname} in ({s_expr})..({e_expr}) {{");
                emit_nostd_block_body(
                    out,
                    body,
                    state_map,
                    erasure_active,
                    indent + 1,
                    "()",
                    div_mode,
                    false,
                );
                let _ = writeln!(out, "{pad}}}");
            }
            Stmt::Return { value, .. } => {
                let expr =
                    lower_expr_nostd(value, "candidate", state_map, erasure_active, div_mode);
                if wrap_return_ok {
                    let _ = writeln!(out, "{pad}return Ok({expr});");
                } else {
                    let _ = writeln!(out, "{pad}return {expr};");
                }
            }
            Stmt::Expr { expr, .. } => {
                let code = lower_expr_nostd(expr, "candidate", state_map, erasure_active, div_mode);
                let _ = writeln!(out, "{pad}let _ = {code};");
            }
        }
    }

    if let Some(tail) = &block.tail {
        let expr = lower_expr_nostd(tail, "candidate", state_map, erasure_active, div_mode);
        if wrap_return_ok {
            let _ = writeln!(out, "{pad}Ok({expr})");
        } else {
            let _ = writeln!(out, "{pad}{expr}");
        }
    } else if !matches!(block.stmts.last(), Some(Stmt::Return { .. })) && expected_ret_ty != "()" {
        let fallback = default_nostd_const_init(expected_ret_ty, 0);
        if wrap_return_ok {
            let _ = writeln!(out, "{pad}Ok({fallback})");
        } else {
            let _ = writeln!(out, "{pad}{fallback}");
        }
    }
}

pub(super) fn lower_expr_nostd(
    expr: &Expr,
    state_receiver: &str,
    state_map: &BTreeMap<String, String>,
    erasure_active: bool,
    div_mode: NostdDivMode,
) -> String {
    match expr {
        Expr::IntLit(v) => format!("{}_i64", clamp_i128_to_i64(*v)),
        Expr::DecimalLit { mantissa, .. } => format!("{}_i64", clamp_i128_to_i64(*mantissa)),
        Expr::DurationLit { millis, .. } => format!("{}_i64", clamp_i128_to_i64(*millis)),
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.to_owned(),
        Expr::StrLit(s) => format!("fixed_bytes_from_str(\"{}\")", escape_string_lit(s)),
        Expr::Var(name) => {
            if let Some(rust_field) = state_map.get(name) {
                format!("{state_receiver}.{rust_field}")
            } else {
                to_rust_snake(name, "v")
            }
        }
        Expr::UnaryNeg(inner) => {
            let sub = lower_expr_nostd(inner, state_receiver, state_map, erasure_active, div_mode);
            format!("({sub}).saturating_neg()")
        }
        Expr::UnaryNot(inner) => {
            let sub = lower_expr_nostd(inner, state_receiver, state_map, erasure_active, div_mode);
            format!("(!({sub}))")
        }
        Expr::BinOp { op, lhs, rhs } => {
            let l = lower_expr_nostd(lhs, state_receiver, state_map, erasure_active, div_mode);
            let r = lower_expr_nostd(rhs, state_receiver, state_map, erasure_active, div_mode);
            match op {
                BinOp::CheckedAdd | BinOp::Add => {
                    if erasure_active {
                        format!("({l}).wrapping_add({r})")
                    } else {
                        format!("({l}).saturating_add({r})")
                    }
                }
                BinOp::CheckedSub | BinOp::Sub => {
                    if erasure_active {
                        format!("({l}).wrapping_sub({r})")
                    } else {
                        format!("({l}).saturating_sub({r})")
                    }
                }
                BinOp::CheckedMul | BinOp::Mul => {
                    if erasure_active {
                        format!("({l}).wrapping_mul({r})")
                    } else {
                        format!("({l}).saturating_mul({r})")
                    }
                }
                BinOp::CheckedDiv => match div_mode {
                    NostdDivMode::StepDecision => format!(
                        "match ({l}).checked_div({r}) {{ Some(_q) => _q, None => return StepDecision::Rejected(StepError::DivisionByZero) }}"
                    ),
                    NostdDivMode::BoolInvariant => format!(
                        "match ({l}).checked_div({r}) {{ Some(_q) => _q, None => return false }}"
                    ),
                    NostdDivMode::PureResult => {
                        format!("({l}).checked_div({r}).ok_or(StepError::DivisionByZero)?")
                    }
                },
                BinOp::CheckedMod => match div_mode {
                    NostdDivMode::StepDecision => format!(
                        "match ({l}).checked_rem({r}) {{ Some(_q) => _q, None => return StepDecision::Rejected(StepError::DivisionByZero) }}"
                    ),
                    NostdDivMode::BoolInvariant => format!(
                        "match ({l}).checked_rem({r}) {{ Some(_q) => _q, None => return false }}"
                    ),
                    NostdDivMode::PureResult => {
                        format!("({l}).checked_rem({r}).ok_or(StepError::DivisionByZero)?")
                    }
                },
                BinOp::Eq => format!("(({l}) == ({r}))"),
                BinOp::Ne => format!("(({l}) != ({r}))"),
                BinOp::Lt => format!("(({l}) < ({r}))"),
                BinOp::Le => format!("(({l}) <= ({r}))"),
                BinOp::Gt => format!("(({l}) > ({r}))"),
                BinOp::Ge => format!("(({l}) >= ({r}))"),
                BinOp::And => format!("(({l}) && ({r}))"),
                BinOp::Or => format!("(({l}) || ({r}))"),
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let c = lower_expr_nostd(cond, state_receiver, state_map, erasure_active, div_mode);
            let t = lower_expr_nostd(
                then_expr,
                state_receiver,
                state_map,
                erasure_active,
                div_mode,
            );
            let e = lower_expr_nostd(
                else_expr,
                state_receiver,
                state_map,
                erasure_active,
                div_mode,
            );
            format!("(if {c} {{ {t} }} else {{ {e} }})")
        }
        Expr::Call { name, args } => {
            let fname = to_rust_snake(name, "call");
            let rendered: Vec<String> = args
                .iter()
                .map(|a| lower_expr_nostd(a, state_receiver, state_map, erasure_active, div_mode))
                .collect();
            format!("{fname}({})", rendered.join(", "))
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            let port_trait = format!("{}Port", to_rust_pascal(effect_name, "Effect"));
            let op_fn = to_rust_snake(op, "op");
            let rendered: Vec<String> = args
                .iter()
                .map(|a| lower_expr_nostd(a, state_receiver, state_map, erasure_active, div_mode))
                .collect();
            if rendered.is_empty() {
                format!("<E as {port_trait}>::{op_fn}(eff)")
            } else {
                format!("<E as {port_trait}>::{op_fn}(eff, {})", rendered.join(", "))
            }
        }
        Expr::RecordLit { type_name, fields } => {
            let rname = to_rust_pascal(type_name, "Record");
            let rendered: Vec<String> = fields
                .iter()
                .map(|(k, v)| {
                    let fk = to_rust_snake(k, "field");
                    let fv =
                        lower_expr_nostd(v, state_receiver, state_map, erasure_active, div_mode);
                    format!("{fk}: {fv}")
                })
                .collect();
            format!("{rname} {{ {} }}", rendered.join(", "))
        }
        Expr::FieldAccess { target, field } => {
            let t = lower_expr_nostd(target, state_receiver, state_map, erasure_active, div_mode);
            let f = to_rust_snake(field, "field");
            format!("({t}).{f}")
        }
        Expr::EnumVariant { enum_name, variant } => {
            let en = to_rust_pascal(enum_name, "Enum");
            let vr = to_rust_pascal(variant, "Variant");
            format!("{en}::{vr}")
        }
        Expr::Match { scrutinee, arms } => {
            let sc = lower_expr_nostd(
                scrutinee,
                state_receiver,
                state_map,
                erasure_active,
                div_mode,
            );
            let mut rendered_arms = Vec::with_capacity(arms.len());
            for arm in arms {
                let en = to_rust_pascal(&arm.enum_name, "Enum");
                let vr = to_rust_pascal(&arm.variant, "Variant");
                let body = lower_expr_nostd(
                    &arm.body,
                    state_receiver,
                    state_map,
                    erasure_active,
                    div_mode,
                );
                rendered_arms.push(format!("{en}::{vr} => {body}"));
            }
            if rendered_arms.is_empty() {
                "0_i64".to_owned()
            } else {
                format!("match {sc} {{ {} }}", rendered_arms.join(", "))
            }
        }
        Expr::Block(block) => {
            let mut buf = String::from("{ ");
            emit_nostd_block_body(
                &mut buf,
                block,
                state_map,
                erasure_active,
                0,
                "i64",
                div_mode,
                false,
            );
            buf.push('}');
            buf
        }
    }
}

fn map_type_to_nostd_rust(ty: &Type) -> String {
    match ty {
        Type::Int => "i64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => match name.as_str() {
            "Unit" | "()" => "()".to_owned(),
            "Bool" | "bool" => "bool".to_owned(),
            "U8" | "u8" => "u8".to_owned(),
            "I8" | "i8" => "i8".to_owned(),
            "U16" | "u16" => "u16".to_owned(),
            "I16" | "i16" => "i16".to_owned(),
            "U32" | "u32" => "u32".to_owned(),
            "I32" | "i32" => "i32".to_owned(),
            "U64" | "u64" => "u64".to_owned(),
            "I64" | "i64" | "Int" | "Decimal" | "Duration" | "Timestamp" => "i64".to_owned(),
            "I128" | "i128" => "i128".to_owned(),
            "U128" | "u128" => "u128".to_owned(),
            "Str" | "String" | "Text" | "Bytes" => "[u8; 64]".to_owned(),
            other => to_rust_pascal(other, "Record"),
        },
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => format!("Option<{}>", map_type_to_nostd_rust(inner)),
            ("Vec", [inner]) => format!("[{}; 8]", map_type_to_nostd_rust(inner)),
            ("Decimal", _) => "i64".to_owned(),
            _ => "i64".to_owned(),
        },
        Type::Fn { params, ret } => {
            let rendered: Vec<String> = params.iter().map(map_type_to_nostd_rust).collect();
            format!(
                "fn({}) -> {}",
                rendered.join(", "),
                map_type_to_nostd_rust(ret)
            )
        }
    }
}

fn default_nostd_const_init(rust_ty: &str, init_val: i64) -> String {
    match rust_ty {
        "bool" => if init_val != 0 { "true" } else { "false" }.to_owned(),
        "u8" => format!("{}_u8", u8::try_from(init_val.max(0)).unwrap_or(0)),
        "i8" => format!("{}_i8", i8::try_from(init_val).unwrap_or(0)),
        "u16" => format!("{}_u16", u16::try_from(init_val.max(0)).unwrap_or(0)),
        "i16" => format!("{}_i16", i16::try_from(init_val).unwrap_or(0)),
        "u32" => format!("{}_u32", u32::try_from(init_val.max(0)).unwrap_or(0)),
        "i32" => format!("{}_i32", i32::try_from(init_val).unwrap_or(0)),
        "u64" => format!("{}_u64", u64::try_from(init_val.max(0)).unwrap_or(0)),
        "i64" => format!("{init_val}_i64"),
        "i128" => format!("{init_val}_i128"),
        "u128" => format!("{}_u128", u128::try_from(init_val.max(0)).unwrap_or(0)),
        "[u8; 64]" => "[0_u8; 64]".to_owned(),
        "()" => "()".to_owned(),
        other if other.starts_with("Option<") => "None".to_owned(),
        _ => "0_i64".to_owned(),
    }
}
