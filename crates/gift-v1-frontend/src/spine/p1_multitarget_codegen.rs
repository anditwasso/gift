// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! P-1 Stage 6 Multi-Target Thin Emission Backends (`p1_multitarget_codegen`).
//!
//! Deterministically lowers verified [`crate::Program`] IR (and Stage 5->6
//! [`crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan`]) into three
//! synchronized deployment targets without AST re-parsing or runtime drift:
//!
//!
//!   **Embedded `#![no_std]` (16 KiB Static Stack Budget)**:
//!    [`emit_p1_nostd_embedded`] emits standalone `#![no_std]` +
//!    `#![forbid(unsafe_code)]` Rust 2024 code with compile-time 16 KiB stack
//!    assertions (`const _: () = assert!(...)`), zero-heap `StaticDoubleBuf<T>`,
//!    atomic 2-phase `step_in_place` ABI, zero-padding struct layouts from
//!    `P1ErasureAndLayoutPlan`, and proof-erased pure helpers.
//!
//!   **Wasm Component Model (`wasm32-wasip2` WIT + Host Bridge Glue)**:
//!    [`emit_p1_wasm_wit_component`] emits standard Component Model `.wit`
//!    interfaces (`types`, per-port `port-*`, `service`, and `world`) paired
//!    with `#![forbid(unsafe_code)]` `wasm32-wasip2` host bridge glue.
//!
//!   **Zero-Drift Polyglot Client SDKs (TypeScript, Python, Go)**:
//!    [`emit_p1_polyglot_sdks`] emits synchronized `.ts` (`interface` + runtime
//!    type-guard validators), `.py` (`@dataclass(frozen=True)` + guards +
//!    `Protocol` ports), and `.go` (`struct` + `Validate() error` + port
//!    interfaces) sharing an identical FNV-1a64 schema fingerprint.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` (zero `unsafe` in both compiler and emitted code)
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (ordered B-tree maps and sets exclusively)
//!
//!   Never emits `todo!()` or `unimplemented!()` in any generated output
//!
//!   Rust 2024 clean (no `gen` identifiers)

use crate::p1_proof_erasure_layout::{InlineHint, P1ErasureAndLayoutPlan, StructLayoutPlan};
use crate::{
    BinOp, Block, DesignDecl, DesignSpecItem, EffectDecl, EnumDecl, Expr, FnDecl, Program,
    RecordDecl, Stmt, Type,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Hard 16 KiB static stack budget for `#![no_std]` embedded targets (`PTR = 4`).
pub const P1_NOSTD_STACK_BUDGET_BYTES: usize = 16_384;

/// 32-bit pointer width (`PTR = 4`) used for embedded Cortex-M / RISC-V stack analysis.
pub const P1_NOSTD_PTR_BYTES: usize = 4;

/// Fixed outbox capacity emitted in zero-heap `#![no_std]` embedded modules.
pub const P1_NOSTD_OUTBOX_CAPACITY: usize = 16;

/// Base static frame overhead (StepCtx + FixedOutbox + return registers) in bytes.
const BASE_STEP_FRAME_BYTES: usize = 320;

/// FNV-1a 64-bit offset basis for deterministic schema fingerprinting.
const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime for deterministic schema fingerprinting.
const FNV1A64_PRIME: u64 = 0x0100_0000_01b3;

// ============================================================================
// Public Output Artifacts
// ============================================================================

/// Artifact emitted by [`emit_p1_nostd_embedded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1NoStdArtifact {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Standalone `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 source.
    pub rust_source: String,
    /// Conservative `PTR=4` worst-case static stack estimate in bytes.
    pub estimated_stack_bytes: usize,
    /// Hard static stack budget in bytes (`16_384`).
    pub stack_budget_bytes: usize,
    /// `true` iff `estimated_stack_bytes <= stack_budget_bytes`.
    pub fits_stack_budget: bool,
    /// Total interior padding bytes saved by `P1ErasureAndLayoutPlan`.
    pub total_padding_bytes_saved: usize,
    /// Whether Wall 2 verification certified proof erasure in `plan`.
    pub wall2_verified: bool,
    /// Wall 2 GFC1 certificate tag propagated from `plan`.
    pub wall2_gfc1_tag: String,
    /// Number of emitted embedded enums, records, and state structs.
    pub emitted_types: usize,
    /// Number of emitted embedded functions (`step_in_place` + pure helpers).
    pub emitted_fns: usize,
    /// Deterministic FNV-1a64 schema fingerprint.
    pub schema_fingerprint: u64,
}

/// Artifact emitted by [`emit_p1_wasm_wit_component`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1WasmWitArtifact {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Canonical WIT package header (`gift:<pkg>@1.0.0`).
    pub wit_package: String,
    /// Canonical WIT world name (`<pkg>-component`).
    pub wit_world: String,
    /// Standard WebAssembly Component Model `.wit` interface definition.
    pub wit_source: String,
    /// `wasm32-wasip2` `#![forbid(unsafe_code)]` host bridge glue in Rust 2024.
    pub rust_host_glue: String,
    /// Exported WIT interface names.
    pub exported_interfaces: Vec<String>,
    /// Imported WIT port interface names (from P-1 `effect`/`port` declarations).
    pub imported_ports: Vec<String>,
    /// Deterministic FNV-1a64 schema fingerprint.
    pub schema_fingerprint: u64,
}

/// Synchronized zero-drift polyglot SDK bundle emitted by [`emit_p1_polyglot_sdks`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1PolyglotSdkBundle {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Shared deterministic FNV-1a64 schema fingerprint embedded in all 3 SDKs.
    pub schema_fingerprint: u64,
    /// TypeScript (`.ts`) interfaces, discriminated unions, port clients, and runtime validators.
    pub typescript_ts: String,
    /// Python 3.11+ (`.py`) `@dataclass(frozen=True)` models, `Enum`s, runtime guards, and `Protocol` ports.
    pub python_py: String,
    /// Go (`.go`) structs with JSON tags, typed enums, `Validate() error` methods, and port interfaces.
    pub go_go: String,
    /// Total number of domain types emitted (records + enums + design state/command types).
    pub type_count: usize,
    /// Total number of P-1 `port`/`effect` interfaces emitted.
    pub port_count: usize,
}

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

    let mut out = String::with_capacity(4096);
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
enum NostdDivMode {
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

fn lower_expr_nostd(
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

// ============================================================================
// 2. Wasm Component Model WIT + `wasm32-wasip2` Host Bridge Glue Backend
// ============================================================================

/// Emits a standard WebAssembly Component Model `.wit` interface definition and
/// `wasm32-wasip2` host bridge glue in Rust 2024 from a P-1 [`Program`].
#[must_use]
pub fn emit_p1_wasm_wit_component(module_name: &str, program: &Program) -> P1WasmWitArtifact {
    let clean_module = sanitize_module_name(module_name);
    let pkg_kebab = to_wit_kebab(&clean_module, "gift-module");
    let wit_package = format!("gift:{pkg_kebab}@1.0.0");
    let wit_world = format!("{pkg_kebab}-component");
    let schema_fp = compute_program_fingerprint(&clean_module, program);

    let known_types = collect_wit_known_types(program);
    let mut imported_ports: Vec<String> = Vec::new();
    let mut wit = String::with_capacity(4096);

    let _ = writeln!(
        wit,
        "// Auto-emitted P-1 Stage 6 WebAssembly Component Model WIT (`wasm32-wasip2`)"
    );
    let _ = writeln!(
        wit,
        "// Module: {clean_module} | Schema-FP: 0x{schema_fp:016x}"
    );
    let _ = writeln!(wit, "package {wit_package};");
    let _ = writeln!(wit);

    // Interface: `types`
    let _ = writeln!(wit, "interface types {{");
    let _ = writeln!(wit, "    record step-ctx {{");
    let _ = writeln!(wit, "        logical-mono-ns: u64,");
    let _ = writeln!(wit, "        wall-clock-sec: u64,");
    let _ = writeln!(wit, "        sequence-no: u64,");
    let _ = writeln!(wit, "        schema-fp: u64,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    record core-error {{");
    let _ = writeln!(wit, "        code: string,");
    let _ = writeln!(wit, "        detail: string,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    enum step-status {{");
    let _ = writeln!(wit, "        accepted,");
    let _ = writeln!(wit, "        rejected,");
    let _ = writeln!(wit, "    }}");
    let _ = writeln!(wit);

    let mut emitted_wit_types: BTreeSet<String> = BTreeSet::new();
    emitted_wit_types.insert("step-ctx".to_owned());
    emitted_wit_types.insert("core-error".to_owned());
    emitted_wit_types.insert("step-status".to_owned());

    // Enums
    for en in &program.enums {
        let ekebab = unique_ident(
            &to_wit_kebab(&en.name, "enum-type"),
            '-',
            &mut emitted_wit_types,
        );
        let _ = writeln!(wit, "    enum {ekebab} {{");
        let mut seen_vars = BTreeSet::new();
        if en.variants.is_empty() {
            let _ = writeln!(wit, "        default-variant,");
        } else {
            for (idx, var) in en.variants.iter().enumerate() {
                let vkebab = unique_ident(
                    &to_wit_kebab(var, &format!("variant-{idx}")),
                    '-',
                    &mut seen_vars,
                );
                let _ = writeln!(wit, "        {vkebab},");
            }
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    // Records
    for rec in &program.records {
        let rkebab = unique_ident(
            &to_wit_kebab(&rec.name, "record-type"),
            '-',
            &mut emitted_wit_types,
        );
        let _ = writeln!(wit, "    record {rkebab} {{");
        let mut seen_fields = BTreeSet::new();
        for (idx, f) in rec.fields.iter().enumerate() {
            let fkebab = unique_ident(
                &to_wit_kebab(&f.name, &format!("field-{idx}")),
                '-',
                &mut seen_fields,
            );
            let wty = map_type_to_wit(&f.ty, &known_types);
            let _ = writeln!(wit, "        {fkebab}: {wty},");
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    // Design state snapshots and commands
    for design in &program.designs {
        let dkebab = to_wit_kebab(&design.name, "design");
        let state_kebab = unique_ident(&format!("{dkebab}-state"), '-', &mut emitted_wit_types);
        let _ = writeln!(wit, "    record {state_kebab} {{");
        let mut seen_sf = BTreeSet::new();
        for (idx, st) in design.states.iter().enumerate() {
            let sk = unique_ident(
                &to_wit_kebab(&st.name, &format!("state-{idx}")),
                '-',
                &mut seen_sf,
            );
            let wty = map_type_to_wit(&st.ty, &known_types);
            let _ = writeln!(wit, "        {sk}: {wty},");
        }
        if seen_sf.insert("step-count".to_owned()) {
            let _ = writeln!(wit, "        step-count: u64,");
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);

        let cmd_kebab = unique_ident(&format!("{dkebab}-command"), '-', &mut emitted_wit_types);
        let _ = writeln!(wit, "    variant {cmd_kebab} {{");
        let mut seen_cmd = BTreeSet::new();
        if design.transitions.is_empty() {
            let _ = writeln!(wit, "        tick,");
        } else {
            for (idx, tr) in design.transitions.iter().enumerate() {
                let ck = unique_ident(
                    &to_wit_kebab(&tr.cmd_name, &format!("cmd-{idx}")),
                    '-',
                    &mut seen_cmd,
                );
                let pty = map_type_to_wit(&tr.param_ty, &known_types);
                let _ = writeln!(wit, "        {ck}({pty}),");
            }
        }
        let _ = writeln!(wit, "    }}");
        let _ = writeln!(wit);
    }

    let _ = writeln!(wit, "}}");
    let _ = writeln!(wit);

    // Port interfaces (from P-1 `effect`/`port` declarations)
    let mut seen_ports = BTreeSet::new();
    for eff in &program.effects {
        let pkebab = unique_ident(
            &format!("port-{}", to_wit_kebab(&eff.name, "port")),
            '-',
            &mut seen_ports,
        );
        imported_ports.push(pkebab.clone());
        let _ = writeln!(wit, "interface {pkebab} {{");
        let _ = writeln!(wit, "    use types.{{core-error}};");
        let mut seen_ops = BTreeSet::new();
        if eff.ops.is_empty() {
            let _ = writeln!(wit, "    ping: func() -> result<bool, core-error>;");
        } else {
            for (idx, op) in eff.ops.iter().enumerate() {
                let okebab = unique_ident(
                    &to_wit_kebab(&op.name, &format!("op-{idx}")),
                    '-',
                    &mut seen_ops,
                );
                let mut seen_p = BTreeSet::new();
                let params: Vec<String> = op
                    .params
                    .iter()
                    .enumerate()
                    .map(|(pi, p)| {
                        let pk = unique_ident(
                            &to_wit_kebab(&p.name, &format!("arg-{pi}")),
                            '-',
                            &mut seen_p,
                        );
                        let wt = map_type_to_wit(&p.ty, &known_types);
                        format!("{pk}: {wt}")
                    })
                    .collect();
                let ret = map_type_to_wit(&op.ret_ty, &known_types);
                let _ = writeln!(
                    wit,
                    "    {okebab}: func({}) -> result<{ret}, core-error>;",
                    params.join(", ")
                );
            }
        }
        let _ = writeln!(wit, "}}");
        let _ = writeln!(wit);
    }

    // Exported `service` interface
    let _ = writeln!(wit, "interface service {{");
    let mut use_list = vec!["step-ctx".to_owned(), "core-error".to_owned()];
    for name in &emitted_wit_types {
        if name != "step-ctx" && name != "core-error" && name != "step-status" {
            use_list.push(name.clone());
        }
    }
    let _ = writeln!(wit, "    use types.{{{}}};", use_list.join(", "));
    let _ = writeln!(wit);
    let _ = writeln!(wit, "    schema-fingerprint: func() -> u64;");

    let mut emitted_service_fns = BTreeSet::new();
    emitted_service_fns.insert("schema-fingerprint".to_owned());

    for design in &program.designs {
        let dkebab = to_wit_kebab(&design.name, "design");
        let init_fn = unique_ident(
            &format!("{dkebab}-initial-state"),
            '-',
            &mut emitted_service_fns,
        );
        let step_fn = unique_ident(&format!("{dkebab}-step"), '-', &mut emitted_service_fns);
        let _ = writeln!(wit, "    {init_fn}: func() -> {dkebab}-state;");
        let _ = writeln!(
            wit,
            "    {step_fn}: func(state: {dkebab}-state, cmd: {dkebab}-command, ctx: step-ctx) -> result<{dkebab}-state, core-error>;"
        );
    }

    for func in &program.functions {
        let fkebab = unique_ident(
            &to_wit_kebab(&func.name, "op"),
            '-',
            &mut emitted_service_fns,
        );
        let mut seen_p = BTreeSet::new();
        let params: Vec<String> = func
            .params
            .iter()
            .enumerate()
            .map(|(pi, p)| {
                let pk = unique_ident(
                    &to_wit_kebab(&p.name, &format!("arg-{pi}")),
                    '-',
                    &mut seen_p,
                );
                let wt = map_type_to_wit(&p.ty, &known_types);
                format!("{pk}: {wt}")
            })
            .collect();
        let ret = map_type_to_wit(&func.ret_ty, &known_types);
        let _ = writeln!(
            wit,
            "    {fkebab}: func({}) -> result<{ret}, core-error>;",
            params.join(", ")
        );
    }
    let _ = writeln!(wit, "}}");
    let _ = writeln!(wit);

    // Component world
    let _ = writeln!(wit, "world {wit_world} {{");
    for port in &imported_ports {
        let _ = writeln!(wit, "    import {port};");
    }
    let _ = writeln!(wit, "    export types;");
    let _ = writeln!(wit, "    export service;");
    let _ = writeln!(wit, "}}");

    let rust_host_glue =
        emit_wasip2_host_glue(&clean_module, &wit_package, &wit_world, schema_fp, program);

    P1WasmWitArtifact {
        module_name: clean_module,
        wit_package,
        wit_world,
        wit_source: wit,
        rust_host_glue,
        exported_interfaces: vec!["types".to_owned(), "service".to_owned()],
        imported_ports,
        schema_fingerprint: schema_fp,
    }
}

fn emit_wasip2_host_glue(
    module_name: &str,
    wit_package: &str,
    wit_world: &str,
    schema_fp: u64,
    program: &Program,
) -> String {
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-emitted `wasm32-wasip2` Component Model host bridge glue for `{module_name}`."
    );
    let _ = writeln!(
        out,
        "//! WIT Package: `{wit_package}` | World: `{wit_world}`"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub const WIT_PACKAGE: &str = \"{wit_package}\";");
    let _ = writeln!(out, "pub const WIT_WORLD: &str = \"{wit_world}\";");
    let _ = writeln!(
        out,
        "pub const SCHEMA_FINGERPRINT: u64 = 0x{schema_fp:016x};"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct HostCoreError {{");
    let _ = writeln!(out, "    pub code: String,");
    let _ = writeln!(out, "    pub detail: String,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct HostStepCtx {{");
    let _ = writeln!(out, "    pub logical_mono_ns: u64,");
    let _ = writeln!(out, "    pub wall_clock_sec: u64,");
    let _ = writeln!(out, "    pub sequence_no: u64,");
    let _ = writeln!(out, "    pub schema_fp: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Typed host port traits for each P-1 effect/port.
    for eff in &program.effects {
        let trait_name = format!("{}HostPort", to_rust_pascal(&eff.name, "Effect"));
        let _ = writeln!(
            out,
            "/// Typed `wasm32-wasip2` host capability bridge for P-1 port `{}`.",
            eff.name
        );
        let _ = writeln!(out, "pub trait {trait_name} {{");
        if eff.ops.is_empty() {
            let _ = writeln!(
                out,
                "    fn ping(&mut self) -> Result<bool, HostCoreError>;"
            );
        } else {
            let mut seen_ops = BTreeSet::new();
            for (idx, op) in eff.ops.iter().enumerate() {
                let oname = unique_ident(
                    &to_rust_snake(&op.name, &format!("op_{idx}")),
                    '_',
                    &mut seen_ops,
                );
                let mut seen_p = BTreeSet::new();
                let params: Vec<String> = op
                    .params
                    .iter()
                    .enumerate()
                    .map(|(pi, p)| {
                        let pn = unique_ident(
                            &to_rust_snake(&p.name, &format!("arg_{pi}")),
                            '_',
                            &mut seen_p,
                        );
                        let pt = map_type_to_host_rust(&p.ty);
                        format!("{pn}: {pt}")
                    })
                    .collect();
                let ret = map_type_to_host_rust(&op.ret_ty);
                if params.is_empty() {
                    let _ = writeln!(
                        out,
                        "    fn {oname}(&mut self) -> Result<{ret}, HostCoreError>;"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "    fn {oname}(&mut self, {}) -> Result<{ret}, HostCoreError>;",
                        params.join(", ")
                    );
                }
            }
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Host bridge dispatcher struct (100% concrete, zero `todo!()` / `unimplemented!()`).
    let bridge_name = format!("{}WasmHostBridge", to_rust_pascal(module_name, "Gift"));
    let _ = writeln!(
        out,
        "/// Deterministic `wasm32-wasip2` host bridge verifying schema parity on every call."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {bridge_name} {{");
    let _ = writeln!(out, "    expected_schema_fp: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Default for {bridge_name} {{");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {bridge_name} {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(
        out,
        "        Self {{ expected_schema_fp: SCHEMA_FINGERPRINT }}"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn schema_fingerprint(&self) -> u64 {{");
    let _ = writeln!(out, "        self.expected_schema_fp");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn verify_ctx(&self, ctx: &HostStepCtx) -> Result<(), HostCoreError> {{"
    );
    let _ = writeln!(
        out,
        "        if ctx.schema_fp != self.expected_schema_fp {{"
    );
    let _ = writeln!(out, "            return Err(HostCoreError {{");
    let _ = writeln!(
        out,
        "                code: \"E-WASM-SCHEMA-DRIFT\".to_owned(),"
    );
    let _ = writeln!(
        out,
        "                detail: format!(\"expected 0x{{:016x}}, got 0x{{:016x}}\", self.expected_schema_fp, ctx.schema_fp),"
    );
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        Ok(())");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

fn collect_wit_known_types(program: &Program) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for en in &program.enums {
        map.insert(en.name.clone(), to_wit_kebab(&en.name, "enum-type"));
    }
    for rec in &program.records {
        map.insert(rec.name.clone(), to_wit_kebab(&rec.name, "record-type"));
    }
    map
}

fn map_type_to_wit(ty: &Type, known: &BTreeMap<String, String>) -> String {
    match ty {
        Type::Int => "s64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if let Some(kebab) = known.get(name) {
                return kebab.clone();
            }
            match name.as_str() {
                "Unit" | "()" => "bool".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "U8" | "u8" => "u8".to_owned(),
                "I8" | "i8" => "s8".to_owned(),
                "U16" | "u16" => "u16".to_owned(),
                "I16" | "i16" => "s16".to_owned(),
                "U32" | "u32" => "u32".to_owned(),
                "I32" | "i32" => "s32".to_owned(),
                "U64" | "u64" => "u64".to_owned(),
                "I64" | "i64" | "Int" | "Decimal" | "Duration" | "Timestamp" => "s64".to_owned(),
                "Str" | "String" | "Text" => "string".to_owned(),
                "Bytes" => "list<u8>".to_owned(),
                other => to_wit_kebab(other, "opaque-value"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => format!("option<{}>", map_type_to_wit(inner, known)),
            ("Vec", [inner]) => format!("list<{}>", map_type_to_wit(inner, known)),
            ("Result", [ok, err]) => format!(
                "result<{}, {}>",
                map_type_to_wit(ok, known),
                map_type_to_wit(err, known)
            ),
            ("Decimal", _) => "s64".to_owned(),
            _ => "string".to_owned(),
        },
    }
}

fn map_type_to_host_rust(ty: &Type) -> String {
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
            "Str" | "String" | "Text" => "String".to_owned(),
            "Bytes" => "Vec<u8>".to_owned(),
            _ => "String".to_owned(),
        },
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => format!("Option<{}>", map_type_to_host_rust(inner)),
            ("Vec", [inner]) => format!("Vec<{}>", map_type_to_host_rust(inner)),
            _ => "String".to_owned(),
        },
    }
}

// ============================================================================
// 3. Zero-Drift Polyglot Client SDK Backend (TypeScript, Python, Go)
// ============================================================================

/// Deterministically emits synchronized TypeScript (`.ts`), Python (`.py`), and
/// Go (`.go`) client SDKs with runtime validators/guards from P-1 `type`/`port`
/// declarations in [`Program`].
#[must_use]
pub fn emit_p1_polyglot_sdks(module_name: &str, program: &Program) -> P1PolyglotSdkBundle {
    let clean_module = sanitize_module_name(module_name);
    let schema_fp = compute_program_fingerprint(&clean_module, program);

    let known_enums: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let known_records: BTreeSet<String> = program.records.iter().map(|r| r.name.clone()).collect();

    let typescript_ts = emit_typescript_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );
    let python_py = emit_python_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );
    let go_go = emit_go_sdk(
        &clean_module,
        schema_fp,
        program,
        &known_enums,
        &known_records,
    );

    let type_count = program
        .records
        .len()
        .saturating_add(program.enums.len())
        .saturating_add(program.designs.len().saturating_mul(2));
    let port_count = program.effects.len();

    P1PolyglotSdkBundle {
        module_name: clean_module,
        schema_fingerprint: schema_fp,
        typescript_ts,
        python_py,
        go_go,
        type_count,
        port_count,
    }
}

// --- 3A. TypeScript SDK (.ts: interface + runtime validator + port client) ---

fn emit_typescript_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "// Auto-emitted P-1 Stage 6 Zero-Drift TypeScript SDK for `{module_name}`"
    );
    let _ = writeln!(
        out,
        "export const SCHEMA_FINGERPRINT = \"0x{schema_fp:016x}\" as const;"
    );
    let _ = writeln!(out);

    // Enums + validators
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let variants: Vec<String> = if en.variants.is_empty() {
            vec!["DefaultVariant".to_owned()]
        } else {
            en.variants.clone()
        };
        let union_str: Vec<String> = variants
            .iter()
            .map(|v| format!("\"{}\"", escape_string_lit(v)))
            .collect();
        let _ = writeln!(out, "export type {ename} = {};", union_str.join(" | "));
        let _ = writeln!(
            out,
            "export const {ename}_VALUES: ReadonlySet<string> = new Set([{}]);",
            union_str.join(", ")
        );
        let _ = writeln!(
            out,
            "export function validate{ename}(value: unknown): value is {ename} {{"
        );
        let _ = writeln!(
            out,
            "  return typeof value === \"string\" && {ename}_VALUES.has(value);"
        );
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Records + validators
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let _ = writeln!(out, "export interface {rname} {{");
        for f in &rec.fields {
            let fname = to_ts_ident(&f.name, "field");
            let fty = map_type_to_ts(&f.ty, known_enums, known_records);
            let _ = writeln!(out, "  readonly {fname}: {fty};");
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);

        let _ = writeln!(
            out,
            "export function validate{rname}(value: unknown): value is {rname} {{"
        );
        let _ = writeln!(
            out,
            "  if (typeof value !== \"object\" || value === null) {{"
        );
        let _ = writeln!(out, "    return false;");
        let _ = writeln!(out, "  }}");
        let _ = writeln!(out, "  const rec = value as Record<string, unknown>;");
        for f in &rec.fields {
            let fname = to_ts_ident(&f.name, "field");
            let check = ts_field_validator(
                &format!("rec[\"{fname}\"]"),
                &f.ty,
                known_enums,
                known_records,
            );
            let _ = writeln!(out, "  if (!({check})) {{ return false; }}");
        }
        let _ = writeln!(out, "  return true;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Design state interfaces + validators
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let _ = writeln!(out, "export interface {sname} {{");
        for st in &design.states {
            let fnm = to_ts_ident(&st.name, "state");
            let fty = map_type_to_ts(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "  readonly {fnm}: {fty};");
        }
        let _ = writeln!(out, "  readonly step_count: number;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);

        let _ = writeln!(
            out,
            "export function validate{sname}(value: unknown): value is {sname} {{"
        );
        let _ = writeln!(
            out,
            "  if (typeof value !== \"object\" || value === null) {{"
        );
        let _ = writeln!(out, "    return false;");
        let _ = writeln!(out, "  }}");
        let _ = writeln!(out, "  const rec = value as Record<string, unknown>;");
        for st in &design.states {
            let fnm = to_ts_ident(&st.name, "state");
            let check = ts_field_validator(
                &format!("rec[\"{fnm}\"]"),
                &st.ty,
                known_enums,
                known_records,
            );
            let _ = writeln!(out, "  if (!({check})) {{ return false; }}");
        }
        let _ = writeln!(
            out,
            "  if (!(typeof rec[\"step_count\"] === \"number\" && Number.isSafeInteger(rec[\"step_count\"]) && (rec[\"step_count\"] as number) >= 0)) {{ return false; }}"
        );
        let _ = writeln!(out, "  return true;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Port interfaces (P-1 `effect`/`port`)
    for eff in &program.effects {
        emit_ts_port(&mut out, eff, known_enums, known_records);
    }

    out
}

fn emit_ts_port(
    out: &mut String,
    eff: &EffectDecl,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) {
    let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
    let _ = writeln!(out, "export interface {pname} {{");
    if eff.ops.is_empty() {
        let _ = writeln!(out, "  ping(): Promise<boolean>;");
    } else {
        for op in &eff.ops {
            let oname = to_ts_ident(&op.name, "op");
            let params: Vec<String> = op
                .params
                .iter()
                .map(|p| {
                    let pn = to_ts_ident(&p.name, "arg");
                    let pt = map_type_to_ts(&p.ty, known_enums, known_records);
                    format!("{pn}: {pt}")
                })
                .collect();
            let ret = map_type_to_ts(&op.ret_ty, known_enums, known_records);
            let _ = writeln!(out, "  {oname}({}): Promise<{ret}>;", params.join(", "));
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn map_type_to_ts(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "number".to_owned(),
        Type::Bool => "boolean".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "void".to_owned(),
                "Bool" | "bool" => "boolean".to_owned(),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "Duration"
                | "Timestamp" => "number".to_owned(),
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    "string".to_owned()
                }
                "Bytes" => "Uint8Array".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!(
                    "{} | null",
                    map_type_to_ts(inner, known_enums, known_records)
                )
            }
            ("Vec", [inner]) => {
                format!(
                    "readonly ({})[]",
                    map_type_to_ts(inner, known_enums, known_records)
                )
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "Record<{}, {}>",
                map_type_to_ts(k, known_enums, known_records),
                map_type_to_ts(v, known_enums, known_records)
            ),
            ("Decimal", _) => "string".to_owned(),
            _ => "unknown".to_owned(),
        },
    }
}

fn ts_field_validator(
    expr: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => format!("typeof {expr} === \"number\" && Number.isSafeInteger({expr})"),
        Type::Bool => format!("typeof {expr} === \"boolean\""),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return format!("validate{}({expr})", to_pascal(name, "Type"));
            }
            match name.as_str() {
                "Bool" | "bool" => format!("typeof {expr} === \"boolean\""),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "Duration"
                | "Timestamp" => {
                    format!("typeof {expr} === \"number\" && Number.isSafeInteger({expr})")
                }
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    format!("typeof {expr} === \"string\"")
                }
                "Bytes" => format!("{expr} instanceof Uint8Array"),
                _ => format!("{expr} !== undefined"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                let inner_v = ts_field_validator(expr, inner, known_enums, known_records);
                format!("({expr} === null || ({inner_v}))")
            }
            ("Vec", [inner]) => {
                let elem_v = ts_field_validator("item", inner, known_enums, known_records);
                format!(
                    "(Array.isArray({expr}) && ({expr} as unknown[]).every((item) => {elem_v}))"
                )
            }
            _ => format!("{expr} !== undefined"),
        },
    }
}

// --- 3B. Python SDK (.py: @dataclass(frozen=True) + guard + Protocol port) ---

fn emit_python_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "# Auto-emitted P-1 Stage 6 Zero-Drift Python SDK for `{module_name}`"
    );
    let _ = writeln!(out, "from __future__ import annotations");
    let _ = writeln!(out, "from dataclasses import dataclass");
    let _ = writeln!(out, "from enum import Enum");
    let _ = writeln!(out, "from typing import Optional, Protocol");
    let _ = writeln!(out);
    let _ = writeln!(out, "SCHEMA_FINGERPRINT: str = \"0x{schema_fp:016x}\"");
    let _ = writeln!(out);

    // Enums + guards
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let snake = to_py_snake(&en.name, "enum_type");
        let _ = writeln!(out, "class {ename}(str, Enum):");
        if en.variants.is_empty() {
            let _ = writeln!(out, "    DEFAULT_VARIANT = \"DefaultVariant\"");
        } else {
            let mut seen = BTreeSet::new();
            for (idx, var) in en.variants.iter().enumerate() {
                let member = unique_ident(
                    &to_py_snake(var, &format!("variant_{idx}")).to_ascii_uppercase(),
                    '_',
                    &mut seen,
                );
                let _ = writeln!(out, "    {member} = \"{}\"", escape_string_lit(var));
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {ename}:");
        let _ = writeln!(out, "    if isinstance(value, {ename}):");
        let _ = writeln!(out, "        return value");
        let _ = writeln!(out, "    if isinstance(value, str):");
        let _ = writeln!(out, "        return {ename}(value)");
        let _ = writeln!(
            out,
            "    raise TypeError(f\"expected {ename}, got {{type(value).__name__}}\")"
        );
        let _ = writeln!(out);
    }

    // Records + guards
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let snake = to_py_snake(&rec.name, "record_type");
        let _ = writeln!(out, "@dataclass(frozen=True)");
        let _ = writeln!(out, "class {rname}:");
        if rec.fields.is_empty() {
            let _ = writeln!(out, "    pass");
        } else {
            for f in &rec.fields {
                let fnm = to_py_snake(&f.name, "field");
                let fty = map_type_to_py(&f.ty, known_enums, known_records);
                let _ = writeln!(out, "    {fnm}: {fty}");
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {rname}:");
        let _ = writeln!(out, "    if not isinstance(value, {rname}):");
        let _ = writeln!(
            out,
            "        raise TypeError(f\"expected {rname}, got {{type(value).__name__}}\")"
        );
        for f in &rec.fields {
            let fnm = to_py_snake(&f.name, "field");
            let cond = py_field_guard(&format!("value.{fnm}"), &f.ty, known_enums, known_records);
            let _ = writeln!(out, "    if not ({cond}):");
            let _ = writeln!(
                out,
                "        raise ValueError(\"invalid field `{fnm}` on `{rname}`\")"
            );
        }
        let _ = writeln!(out, "    return value");
        let _ = writeln!(out);
    }

    // Design state dataclasses + guards
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let snake = format!("{}_state", to_py_snake(&design.name, "design"));
        let _ = writeln!(out, "@dataclass(frozen=True)");
        let _ = writeln!(out, "class {sname}:");
        for st in &design.states {
            let fnm = to_py_snake(&st.name, "state");
            let fty = map_type_to_py(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "    {fnm}: {fty}");
        }
        let _ = writeln!(out, "    step_count: int = 0");
        let _ = writeln!(out);
        let _ = writeln!(out, "def guard_{snake}(value: object) -> {sname}:");
        let _ = writeln!(out, "    if not isinstance(value, {sname}):");
        let _ = writeln!(
            out,
            "        raise TypeError(f\"expected {sname}, got {{type(value).__name__}}\")"
        );
        for st in &design.states {
            let fnm = to_py_snake(&st.name, "state");
            let cond = py_field_guard(&format!("value.{fnm}"), &st.ty, known_enums, known_records);
            let _ = writeln!(out, "    if not ({cond}):");
            let _ = writeln!(
                out,
                "        raise ValueError(\"invalid state field `{fnm}` on `{sname}`\")"
            );
        }
        let _ = writeln!(
            out,
            "    if not (isinstance(value.step_count, int) and not isinstance(value.step_count, bool) and value.step_count >= 0):"
        );
        let _ = writeln!(
            out,
            "        raise ValueError(\"invalid `step_count` on `{sname}`\")"
        );
        let _ = writeln!(out, "    return value");
        let _ = writeln!(out);
    }

    // Port Protocols
    for eff in &program.effects {
        let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
        let _ = writeln!(out, "class {pname}(Protocol):");
        if eff.ops.is_empty() {
            let _ = writeln!(out, "    def ping(self) -> bool: ...");
        } else {
            for op in &eff.ops {
                let oname = to_py_snake(&op.name, "op");
                let mut params = vec!["self".to_owned()];
                for p in &op.params {
                    let pn = to_py_snake(&p.name, "arg");
                    let pt = map_type_to_py(&p.ty, known_enums, known_records);
                    params.push(format!("{pn}: {pt}"));
                }
                let ret = map_type_to_py(&op.ret_ty, known_enums, known_records);
                let _ = writeln!(out, "    def {oname}({}) -> {ret}: ...", params.join(", "));
            }
        }
        let _ = writeln!(out);
    }

    out
}

fn map_type_to_py(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "int".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "None".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "I128" | "i128"
                | "U128" | "u128" | "Duration" | "Timestamp" => "int".to_owned(),
                "Decimal" | "Str" | "String" | "Text" => "str".to_owned(),
                "Bytes" => "bytes".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!(
                    "Optional[{}]",
                    map_type_to_py(inner, known_enums, known_records)
                )
            }
            ("Vec", [inner]) => {
                format!(
                    "tuple[{}, ...]",
                    map_type_to_py(inner, known_enums, known_records)
                )
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "dict[{}, {}]",
                map_type_to_py(k, known_enums, known_records),
                map_type_to_py(v, known_enums, known_records)
            ),
            ("Decimal", _) => "str".to_owned(),
            _ => "object".to_owned(),
        },
    }
}

fn py_field_guard(
    expr: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => format!("isinstance({expr}, int) and not isinstance({expr}, bool)"),
        Type::Bool => format!("isinstance({expr}, bool)"),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return format!("isinstance({expr}, {})", to_pascal(name, "Type"));
            }
            match name.as_str() {
                "Bool" | "bool" => format!("isinstance({expr}, bool)"),
                "Int" | "I8" | "i8" | "U8" | "u8" | "I16" | "i16" | "U16" | "u16" | "I32"
                | "i32" | "U32" | "u32" | "I64" | "i64" | "U64" | "u64" | "I128" | "i128"
                | "U128" | "u128" | "Duration" | "Timestamp" => {
                    format!("isinstance({expr}, int) and not isinstance({expr}, bool)")
                }
                "Decimal" | "Str" | "String" | "Text" => format!("isinstance({expr}, str)"),
                "Bytes" => format!("isinstance({expr}, bytes)"),
                _ => format!("{expr} is not None"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                let inner_g = py_field_guard(expr, inner, known_enums, known_records);
                format!("({expr} is None or ({inner_g}))")
            }
            ("Vec", [inner]) => {
                let elem_g = py_field_guard("item", inner, known_enums, known_records);
                format!(
                    "(isinstance({expr}, (list, tuple)) and all(({elem_g}) for item in {expr}))"
                )
            }
            _ => "True".to_owned(),
        },
    }
}

// --- 3C. Go SDK (.go: struct + Validate() error + port interface) ---

fn emit_go_sdk(
    module_name: &str,
    schema_fp: u64,
    program: &Program,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    let pkg = to_go_pkg(module_name);
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "// Auto-emitted P-1 Stage 6 Zero-Drift Go SDK for `{module_name}`"
    );
    let _ = writeln!(out, "package {pkg}");
    let _ = writeln!(out);
    let _ = writeln!(out, "import \"errors\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "const SchemaFingerprint = \"0x{schema_fp:016x}\"");
    let _ = writeln!(out);

    // Enums + Validate()
    for en in &program.enums {
        let ename = to_pascal(&en.name, "EnumType");
        let _ = writeln!(out, "type {ename} string");
        let _ = writeln!(out);
        let _ = writeln!(out, "const (");
        let variants: Vec<String> = if en.variants.is_empty() {
            vec!["DefaultVariant".to_owned()]
        } else {
            en.variants.clone()
        };
        let mut const_names = Vec::with_capacity(variants.len());
        let mut seen = BTreeSet::new();
        for (idx, var) in variants.iter().enumerate() {
            let cname = unique_ident(
                &format!("{ename}{}", to_pascal(var, &format!("Variant{idx}"))),
                '_',
                &mut seen,
            );
            let _ = writeln!(out, "\t{cname} {ename} = \"{}\"", escape_string_lit(var));
            const_names.push(cname);
        }
        let _ = writeln!(out, ")");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {ename}) Validate() error {{");
        let _ = writeln!(out, "\tswitch v {{");
        let _ = writeln!(out, "\tcase {}:", const_names.join(", "));
        let _ = writeln!(out, "\t\treturn nil");
        let _ = writeln!(out, "\tdefault:");
        let _ = writeln!(out, "\t\treturn errors.New(\"invalid {ename} variant\")");
        let _ = writeln!(out, "\t}}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Records + Validate()
    for rec in &program.records {
        let rname = to_pascal(&rec.name, "RecordType");
        let _ = writeln!(out, "type {rname} struct {{");
        for f in &rec.fields {
            let fname = to_pascal(&f.name, "Field");
            let jname = to_py_snake(&f.name, "field");
            let fty = map_type_to_go(&f.ty, known_enums, known_records);
            let _ = writeln!(out, "\t{fname} {fty} `json:\"{jname}\"`");
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {rname}) Validate() error {{");
        for f in &rec.fields {
            let fname = to_pascal(&f.name, "Field");
            emit_go_field_validation(&mut out, &fname, &f.ty, known_enums, known_records);
        }
        let _ = writeln!(out, "\treturn nil");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Design state structs + Validate()
    for design in &program.designs {
        let dname = to_pascal(&design.name, "Design");
        let sname = format!("{dname}State");
        let _ = writeln!(out, "type {sname} struct {{");
        for st in &design.states {
            let fname = to_pascal(&st.name, "State");
            let jname = to_py_snake(&st.name, "state");
            let fty = map_type_to_go(&st.ty, known_enums, known_records);
            let _ = writeln!(out, "\t{fname} {fty} `json:\"{jname}\"`");
        }
        let _ = writeln!(out, "\tStepCount uint64 `json:\"step_count\"`");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "func (v {sname}) Validate() error {{");
        for st in &design.states {
            let fname = to_pascal(&st.name, "State");
            emit_go_field_validation(&mut out, &fname, &st.ty, known_enums, known_records);
        }
        let _ = writeln!(out, "\treturn nil");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    // Port interfaces
    for eff in &program.effects {
        let pname = format!("{}Port", to_pascal(&eff.name, "Service"));
        let _ = writeln!(out, "type {pname} interface {{");
        if eff.ops.is_empty() {
            let _ = writeln!(out, "\tPing() (bool, error)");
        } else {
            for op in &eff.ops {
                let oname = to_pascal(&op.name, "Op");
                let params: Vec<String> = op
                    .params
                    .iter()
                    .map(|p| {
                        let pn = to_go_param(&p.name, "arg");
                        let pt = map_type_to_go(&p.ty, known_enums, known_records);
                        format!("{pn} {pt}")
                    })
                    .collect();
                let ret = map_type_to_go(&op.ret_ty, known_enums, known_records);
                let _ = writeln!(out, "\t{oname}({}) ({ret}, error)", params.join(", "));
            }
        }
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    out
}

fn emit_go_field_validation(
    out: &mut String,
    field_pascal: &str,
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) {
    match ty {
        Type::Named(name) if known_enums.contains(name) || known_records.contains(name) => {
            let _ = writeln!(
                out,
                "\tif err := v.{field_pascal}.Validate(); err != nil {{"
            );
            let _ = writeln!(out, "\t\treturn err");
            let _ = writeln!(out, "\t}}");
        }
        Type::Named(name) if matches!(name.as_str(), "Str" | "String" | "Text" | "Decimal") => {
            let _ = writeln!(out, "\tif v.{field_pascal} == \"\" {{");
            let _ = writeln!(
                out,
                "\t\treturn errors.New(\"field {field_pascal} must be non-empty\")"
            );
            let _ = writeln!(out, "\t}}");
        }
        Type::Generic { name, args } if name == "Option" => {
            if let Some(Type::Named(inner)) = args.first()
                && (known_enums.contains(inner) || known_records.contains(inner))
            {
                let _ = writeln!(out, "\tif v.{field_pascal} != nil {{");
                let _ = writeln!(
                    out,
                    "\t\tif err := v.{field_pascal}.Validate(); err != nil {{"
                );
                let _ = writeln!(out, "\t\t\treturn err");
                let _ = writeln!(out, "\t\t}}");
                let _ = writeln!(out, "\t}}");
            }
        }
        Type::Generic { name, args } if name == "Vec" => {
            if let Some(Type::Named(inner)) = args.first()
                && (known_enums.contains(inner) || known_records.contains(inner))
            {
                let _ = writeln!(out, "\tfor _, item := range v.{field_pascal} {{");
                let _ = writeln!(out, "\t\tif err := item.Validate(); err != nil {{");
                let _ = writeln!(out, "\t\t\treturn err");
                let _ = writeln!(out, "\t\t}}");
                let _ = writeln!(out, "\t}}");
            }
        }
        _ => {}
    }
}

fn map_type_to_go(
    ty: &Type,
    known_enums: &BTreeSet<String>,
    known_records: &BTreeSet<String>,
) -> String {
    match ty {
        Type::Int => "int64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Named(name) => {
            if known_enums.contains(name) || known_records.contains(name) {
                return to_pascal(name, "Type");
            }
            match name.as_str() {
                "Unit" | "()" => "struct{}".to_owned(),
                "Bool" | "bool" => "bool".to_owned(),
                "U8" | "u8" => "uint8".to_owned(),
                "I8" | "i8" => "int8".to_owned(),
                "U16" | "u16" => "uint16".to_owned(),
                "I16" | "i16" => "int16".to_owned(),
                "U32" | "u32" => "uint32".to_owned(),
                "I32" | "i32" => "int32".to_owned(),
                "U64" | "u64" => "uint64".to_owned(),
                "I64" | "i64" | "Int" | "Duration" | "Timestamp" => "int64".to_owned(),
                "Decimal" | "Str" | "String" | "Text" | "I128" | "i128" | "U128" | "u128" => {
                    "string".to_owned()
                }
                "Bytes" => "[]byte".to_owned(),
                other => to_pascal(other, "Record"),
            }
        }
        Type::Generic { name, args } => match (name.as_str(), args.as_slice()) {
            ("Option", [inner]) => {
                format!("*{}", map_type_to_go(inner, known_enums, known_records))
            }
            ("Vec", [inner]) => {
                format!("[]{}", map_type_to_go(inner, known_enums, known_records))
            }
            ("BTreeMap" | "Map", [k, v]) => format!(
                "map[{}]{}",
                map_type_to_go(k, known_enums, known_records),
                map_type_to_go(v, known_enums, known_records)
            ),
            ("Decimal", _) => "string".to_owned(),
            _ => "any".to_owned(),
        },
    }
}

// ============================================================================
// Deterministic Fingerprinting & Identifier Sanitization Utilities
// ============================================================================

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A64_PRIME);
    }
    hash
}

fn compute_program_fingerprint(module_name: &str, program: &Program) -> u64 {
    let mut h = FNV1A64_OFFSET_BASIS;
    h = fnv1a_update(h, b"P1-MULTITARGET-V1:");
    h = fnv1a_update(h, module_name.as_bytes());
    h = fnv1a_update(h, b"|enums:");
    for en in &program.enums {
        h = fnv1a_update(h, en.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for v in &en.variants {
            h = fnv1a_update(h, v.as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|records:");
    for rec in &program.records {
        h = fnv1a_update(h, rec.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for f in &rec.fields {
            h = fnv1a_update(h, f.name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, f.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|effects:");
    for eff in &program.effects {
        h = fnv1a_update(h, eff.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for op in &eff.ops {
            h = fnv1a_update(h, op.name.as_bytes());
            h = fnv1a_update(h, b"(");
            for p in &op.params {
                h = fnv1a_update(h, p.name.as_bytes());
                h = fnv1a_update(h, b":");
                h = fnv1a_update(h, p.ty.to_gift_string().as_bytes());
                h = fnv1a_update(h, b",");
            }
            h = fnv1a_update(h, b")->");
            h = fnv1a_update(h, op.ret_ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b";");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|designs:");
    for d in &program.designs {
        h = fnv1a_update(h, d.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for st in &d.states {
            h = fnv1a_update(h, st.name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, st.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        for tr in &d.transitions {
            h = fnv1a_update(h, tr.cmd_name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, tr.param_ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b";");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|fns:");
    for f in &program.functions {
        h = fnv1a_update(h, f.name.as_bytes());
        h = fnv1a_update(h, b"(");
        for p in &f.params {
            h = fnv1a_update(h, p.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b")->");
        h = fnv1a_update(h, f.ret_ty.to_gift_string().as_bytes());
        h = fnv1a_update(h, b";");
    }
    h
}

fn sanitize_module_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
        "gift_module".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn split_words(raw: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;

    for ch in raw.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(ch.to_ascii_lowercase());
        prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn to_pascal(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = String::new();
    for w in words {
        let mut chars = w.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'T');
    }
    out
}

fn to_rust_pascal(raw: &str, fallback: &str) -> String {
    let candidate = to_pascal(raw, fallback);
    if is_rust_keyword(&candidate) {
        format!("{candidate}Ty")
    } else {
        candidate
    }
}

fn to_rust_snake(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'v');
        out.insert(1, '_');
    }
    if is_rust_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_wit_kebab(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("-");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v-");
    }
    if is_wit_keyword(&out) {
        out.push_str("-item");
    }
    out
}

fn to_ts_ident(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v_");
    }
    if is_ts_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_py_snake(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v_");
    }
    if is_py_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_go_pkg(raw: &str) -> String {
    let words = split_words(raw);
    let mut out: String = words.into_iter().collect();
    if out.is_empty() {
        out.push_str("giftsdk");
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "pkg");
    }
    if is_go_keyword(&out) {
        out.push_str("sdk");
    }
    out
}

fn to_go_param(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = String::new();
    for (idx, w) in words.into_iter().enumerate() {
        if idx == 0 {
            out.push_str(&w);
        } else {
            let mut chars = w.chars();
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
                out.push_str(chars.as_str());
            }
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'p');
    }
    if is_go_keyword(&out) {
        out.push_str("Val");
    }
    out
}

fn unique_ident(base: &str, sep: char, seen: &mut BTreeSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut suffix: usize = 2;
    loop {
        let candidate = format!("{base}{sep}{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn clamp_i128_to_i64(v: i128) -> i64 {
    if v > i128::from(i64::MAX) {
        i64::MAX
    } else if v < i128::from(i64::MIN) {
        i64::MIN
    } else {
        v as i64
    }
}

fn escape_string_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

fn is_wit_keyword(s: &str) -> bool {
    matches!(
        s,
        "use"
            | "type"
            | "func"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "s8"
            | "s16"
            | "s32"
            | "s64"
            | "f32"
            | "f64"
            | "char"
            | "record"
            | "resource"
            | "own"
            | "borrow"
            | "flags"
            | "variant"
            | "enum"
            | "union"
            | "bool"
            | "string"
            | "option"
            | "result"
            | "list"
            | "tuple"
            | "interface"
            | "world"
            | "import"
            | "export"
            | "package"
            | "include"
            | "with"
            | "as"
            | "from"
            | "static"
            | "constructor"
    )
}

fn is_ts_keyword(s: &str) -> bool {
    matches!(
        s,
        "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "false"
            | "finally"
            | "for"
            | "function"
            | "if"
            | "import"
            | "in"
            | "instanceof"
            | "interface"
            | "let"
            | "new"
            | "null"
            | "return"
            | "super"
            | "switch"
            | "this"
            | "throw"
            | "true"
            | "try"
            | "type"
            | "typeof"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_py_keyword(s: &str) -> bool {
    matches!(
        s,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_go_keyword(s: &str) -> bool {
    matches!(
        s,
        "break"
            | "case"
            | "chan"
            | "const"
            | "continue"
            | "default"
            | "defer"
            | "else"
            | "fallthrough"
            | "for"
            | "func"
            | "go"
            | "goto"
            | "if"
            | "import"
            | "interface"
            | "map"
            | "package"
            | "range"
            | "return"
            | "select"
            | "struct"
            | "switch"
            | "type"
            | "var"
    )
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::p1_proof_erasure_layout::build_p1_proof_erasure_and_layout;
    use crate::spine_stage5_verify::P1VerificationCertificate;
    use crate::{DesignOnDecl, DesignStateDecl, EffectOp, Param, RecordField, Span};

    fn sample_verified_cert() -> P1VerificationCertificate {
        P1VerificationCertificate {
            always_obligations: 2,
            keep_obligations: 1,
            never_obligations: 1,
            check_obligations: 2,
            by_evidence_links: 2,
            wall2_gfc1_tag: "GFC1-V2-P1:verified-multitarget".to_owned(),
            verified: true,
        }
    }

    fn sample_program() -> Program {
        Program {
            module: None,
            uses: Vec::new(),
            enums: vec![EnumDecl {
                name: "TxKind".to_owned(),
                variants: vec!["Transfer".to_owned(), "Fee".to_owned(), "Refund".to_owned()],
                span: Span::zero(),
            }],
            records: vec![RecordDecl {
                name: "LedgerEntry".to_owned(),
                fields: vec![
                    RecordField {
                        name: "active".to_owned(),
                        ty: Type::Bool,
                        span: Span::zero(),
                    },
                    RecordField {
                        name: "amount".to_owned(),
                        ty: Type::Int,
                        span: Span::zero(),
                    },
                    RecordField {
                        name: "kind".to_owned(),
                        ty: Type::Named("TxKind".to_owned()),
                        span: Span::zero(),
                    },
                    RecordField {
                        name: "memo".to_owned(),
                        ty: Type::Named("String".to_owned()),
                        span: Span::zero(),
                    },
                ],
                span: Span::zero(),
            }],
            specs: Vec::new(),
            effects: vec![EffectDecl {
                name: "LedgerStore".to_owned(),
                ops: vec![
                    EffectOp {
                        name: "append_entry".to_owned(),
                        params: vec![Param {
                            name: "entry".to_owned(),
                            ty: Type::Named("LedgerEntry".to_owned()),
                            span: Span::zero(),
                        }],
                        ret_ty: Type::Bool,
                        span: Span::zero(),
                    },
                    EffectOp {
                        name: "load_balance".to_owned(),
                        params: vec![Param {
                            name: "account_id".to_owned(),
                            ty: Type::Named("String".to_owned()),
                            span: Span::zero(),
                        }],
                        ret_ty: Type::Int,
                        span: Span::zero(),
                    },
                ],
                span: Span::zero(),
            }],
            designs: vec![DesignDecl {
                name: "Vault".to_owned(),
                states: vec![
                    DesignStateDecl {
                        name: "locked".to_owned(),
                        ty: Type::Bool,
                        init: 0,
                        span: Span::zero(),
                    },
                    DesignStateDecl {
                        name: "balance".to_owned(),
                        ty: Type::Int,
                        init: 100,
                        span: Span::zero(),
                    },
                ],
                transitions: vec![DesignOnDecl {
                    cmd_name: "Deposit".to_owned(),
                    param_name: "amt".to_owned(),
                    param_ty: Type::Int,
                    guard: Some(Expr::BinOp {
                        op: BinOp::Gt,
                        lhs: Box::new(Expr::Var("amt".to_owned())),
                        rhs: Box::new(Expr::IntLit(0)),
                    }),
                    updates: vec![(
                        "balance".to_owned(),
                        Expr::BinOp {
                            op: BinOp::CheckedAdd,
                            lhs: Box::new(Expr::Var("balance".to_owned())),
                            rhs: Box::new(Expr::Var("amt".to_owned())),
                        },
                    )],
                    span: Span::zero(),
                }],
                specs: vec![DesignSpecItem::Must(Expr::BinOp {
                    op: BinOp::Ge,
                    lhs: Box::new(Expr::Var("balance".to_owned())),
                    rhs: Box::new(Expr::IntLit(0)),
                })],
                span: Span::zero(),
            }],
            functions: vec![FnDecl {
                name: "add_fee".to_owned(),
                type_params: Vec::new(),
                params: vec![
                    Param {
                        name: "base".to_owned(),
                        ty: Type::Int,
                        span: Span::zero(),
                    },
                    Param {
                        name: "fee".to_owned(),
                        ty: Type::Int,
                        span: Span::zero(),
                    },
                ],
                ret_ty: Type::Int,
                effects: BTreeSet::new(),
                body: Block {
                    stmts: Vec::new(),
                    tail: Some(Box::new(Expr::BinOp {
                        op: BinOp::CheckedAdd,
                        lhs: Box::new(Expr::Var("base".to_owned())),
                        rhs: Box::new(Expr::Var("fee".to_owned())),
                    })),
                    span: Span::zero(),
                },
                span: Span::zero(),
            }],
        }
    }

    #[test]
    fn test_nostd_embedded_emits_budget_assertions_double_buf_and_step_in_place() {
        let program = sample_program();
        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
        let artifact = emit_p1_nostd_embedded("ledger_core", &program, &plan);

        assert_eq!(artifact.module_name, "ledger_core");
        assert_eq!(artifact.stack_budget_bytes, P1_NOSTD_STACK_BUDGET_BYTES);
        assert!(artifact.fits_stack_budget);
        assert!(artifact.estimated_stack_bytes <= P1_NOSTD_STACK_BUDGET_BYTES);
        assert!(artifact.wall2_verified);

        let src = &artifact.rust_source;
        assert!(src.contains("#![no_std]"));
        assert!(src.contains("#![forbid(unsafe_code)]"));
        assert!(src.contains("const _: () = assert!(ESTIMATED_STACK_BYTES <= MAX_STACK_BYTES);"));
        assert!(src.contains("pub struct StaticDoubleBuf<T: Copy>"));
        assert!(src.contains("pub fn step_in_place("));
        assert!(src.contains("pub struct VaultState"));
        assert!(src.contains("pub enum VaultEvent"));
        assert!(src.contains("pub fn add_fee("));
        assert!(src.contains("#[repr(transparent)]"));
        assert!(src.contains("pub struct LogicalNanos(pub u64);"));
        assert!(src.contains("pub struct DurationMillis(pub i64);"));
        assert!(src.contains("pub struct FixedDecimal(pub i64);"));
        assert!(src.contains("#[must_use]"));
        assert!(!src.contains("#[allow("));
    }

    #[test]
    fn test_nostd_embedded_respects_zero_padding_layout_order() {
        let program = sample_program();
        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
        let artifact = emit_p1_nostd_embedded("ledger_core", &program, &plan);

        // In VaultState, `balance` (align 8) must precede `locked` (align 1) after layout opt.
        let vault_pos = artifact
            .rust_source
            .find("pub struct VaultState")
            .expect("VaultState struct must be emitted");
        let vault_slice = &artifact.rust_source[vault_pos..];
        let bal_pos = vault_slice
            .find("pub balance: i64")
            .expect("balance field must exist");
        let lock_pos = vault_slice
            .find("pub locked: bool")
            .expect("locked field must exist");
        assert!(
            bal_pos < lock_pos,
            "alignment-descending layout must place 8-byte `balance` before 1-byte `locked`"
        );
    }

    #[test]
    fn test_nostd_embedded_empty_program_fallback_is_complete() {
        let empty = Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        };
        let plan = build_p1_proof_erasure_and_layout(&empty, &sample_verified_cert());
        let artifact = emit_p1_nostd_embedded("   ", &empty, &plan);

        assert_eq!(artifact.module_name, "gift_module");
        assert!(artifact.fits_stack_budget);
        assert!(artifact.rust_source.contains("pub struct GiftModuleState"));
        assert!(artifact.rust_source.contains("pub enum GiftModuleEvent"));
        assert!(artifact.rust_source.contains("Tick,"));
        assert!(artifact.rust_source.contains("pub fn step_in_place("));
    }

    #[test]
    fn test_wasm_wit_component_emits_standard_wit_and_wasip2_host_glue() {
        let program = sample_program();
        let artifact = emit_p1_wasm_wit_component("ledger_core", &program);

        assert_eq!(artifact.wit_package, "gift:ledger-core@1.0.0");
        assert_eq!(artifact.wit_world, "ledger-core-component");
        assert_eq!(
            artifact.exported_interfaces,
            vec!["types".to_owned(), "service".to_owned()]
        );
        assert_eq!(
            artifact.imported_ports,
            vec!["port-ledger-store".to_owned()]
        );

        assert!(
            artifact
                .wit_source
                .contains("package gift:ledger-core@1.0.0;")
        );
        assert!(artifact.wit_source.contains("interface types {"));
        assert!(artifact.wit_source.contains("enum tx-kind {"));
        assert!(artifact.wit_source.contains("record ledger-entry {"));
        assert!(
            artifact
                .wit_source
                .contains("interface port-ledger-store {")
        );
        assert!(artifact.wit_source.contains("append-entry: func("));
        assert!(artifact.wit_source.contains("interface service {"));
        assert!(
            artifact
                .wit_source
                .contains("world ledger-core-component {")
        );
        assert!(artifact.wit_source.contains("import port-ledger-store;"));
        assert!(artifact.wit_source.contains("export service;"));

        assert!(artifact.rust_host_glue.contains("#![forbid(unsafe_code)]"));
        assert!(
            artifact
                .rust_host_glue
                .contains("pub trait LedgerStoreHostPort")
        );
        assert!(
            artifact
                .rust_host_glue
                .contains("pub struct LedgerCoreWasmHostBridge")
        );
        assert!(artifact.rust_host_glue.contains("E-WASM-SCHEMA-DRIFT"));
    }

    #[test]
    fn test_polyglot_sdks_emit_zero_drift_ts_py_go_with_shared_fingerprint() {
        let program = sample_program();
        let bundle = emit_p1_polyglot_sdks("ledger_core", &program);

        let fp_hex = format!("0x{:016x}", bundle.schema_fingerprint);
        assert_eq!(bundle.port_count, 1);
        assert_eq!(bundle.type_count, 4); // 1 record + 1 enum + 2 design types

        // TypeScript
        assert!(bundle.typescript_ts.contains(&fp_hex));
        assert!(bundle.typescript_ts.contains("export type TxKind ="));
        assert!(
            bundle
                .typescript_ts
                .contains("export function validateTxKind(")
        );
        assert!(
            bundle
                .typescript_ts
                .contains("export interface LedgerEntry {")
        );
        assert!(
            bundle
                .typescript_ts
                .contains("export function validateLedgerEntry(")
        );
        assert!(
            bundle
                .typescript_ts
                .contains("export interface LedgerStorePort {")
        );

        // Python
        assert!(bundle.python_py.contains(&fp_hex));
        assert!(bundle.python_py.contains("class TxKind(str, Enum):"));
        assert!(bundle.python_py.contains("def guard_tx_kind("));
        assert!(bundle.python_py.contains("@dataclass(frozen=True)"));
        assert!(bundle.python_py.contains("class LedgerEntry:"));
        assert!(bundle.python_py.contains("def guard_ledger_entry("));
        assert!(
            bundle
                .python_py
                .contains("class LedgerStorePort(Protocol):")
        );

        // Go
        assert!(bundle.go_go.contains(&fp_hex));
        assert!(bundle.go_go.contains("package ledgercore"));
        assert!(bundle.go_go.contains("type TxKind string"));
        assert!(bundle.go_go.contains("func (v TxKind) Validate() error"));
        assert!(bundle.go_go.contains("type LedgerEntry struct {"));
        assert!(
            bundle
                .go_go
                .contains("func (v LedgerEntry) Validate() error")
        );
        assert!(bundle.go_go.contains("type LedgerStorePort interface {"));
    }

    #[test]
    fn test_all_backends_are_byte_for_byte_deterministic_and_share_fingerprint() {
        let program = sample_program();
        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

        let nostd_a = emit_p1_nostd_embedded("ledger_core", &program, &plan);
        let nostd_b = emit_p1_nostd_embedded("ledger_core", &program, &plan);
        assert_eq!(nostd_a, nostd_b);

        let wit_a = emit_p1_wasm_wit_component("ledger_core", &program);
        let wit_b = emit_p1_wasm_wit_component("ledger_core", &program);
        assert_eq!(wit_a, wit_b);

        let sdk_a = emit_p1_polyglot_sdks("ledger_core", &program);
        let sdk_b = emit_p1_polyglot_sdks("ledger_core", &program);
        assert_eq!(sdk_a, sdk_b);

        // Zero-drift fingerprint parity across all three targets.
        assert_eq!(nostd_a.schema_fingerprint, wit_a.schema_fingerprint);
        assert_eq!(wit_a.schema_fingerprint, sdk_a.schema_fingerprint);
    }

    #[test]
    fn test_zero_todo_unimplemented_or_unsafe_in_all_generated_outputs() {
        let program = sample_program();
        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

        let nostd = emit_p1_nostd_embedded("ledger_core", &program, &plan);
        let wit = emit_p1_wasm_wit_component("ledger_core", &program);
        let sdks = emit_p1_polyglot_sdks("ledger_core", &program);

        let all_outputs = [
            nostd.rust_source.as_str(),
            wit.wit_source.as_str(),
            wit.rust_host_glue.as_str(),
            sdks.typescript_ts.as_str(),
            sdks.python_py.as_str(),
            sdks.go_go.as_str(),
        ];

        let forbidden_hash_map = concat!("Hash", "Map");
        let forbidden_hash_set = concat!("Hash", "Set");
        for output in all_outputs {
            assert!(
                !output.contains("todo!("),
                "emitted output must never contain todo!()"
            );
            assert!(
                !output.contains("unimplemented!("),
                "emitted output must never contain unimplemented!()"
            );
            assert!(
                !output.contains("#[allow("),
                "emitted output must never contain #[allow(...)]"
            );
            assert!(
                !output.contains(forbidden_hash_map),
                "emitted output must never contain unordered hash map"
            );
            assert!(
                !output.contains(forbidden_hash_set),
                "emitted output must never contain unordered hash set"
            );
        }

        // Only `#![forbid(unsafe_code)]` is permitted to mention `unsafe` in Rust outputs.
        let stripped_nostd = nostd.rust_source.replace("#![forbid(unsafe_code)]", "");
        let stripped_glue = wit.rust_host_glue.replace("#![forbid(unsafe_code)]", "");
        assert!(!stripped_nostd.contains("unsafe"));
        assert!(!stripped_glue.contains("unsafe"));
    }

    #[test]
    fn test_keyword_sanitization_handles_rust2024_gen_and_polyglot_keywords() {
        let program = Program {
            module: None,
            uses: Vec::new(),
            enums: Vec::new(),
            records: vec![RecordDecl {
                name: "Payload".to_owned(),
                fields: vec![
                    RecordField {
                        name: "gen".to_owned(),
                        ty: Type::Int,
                        span: Span::zero(),
                    },
                    RecordField {
                        name: "class".to_owned(),
                        ty: Type::Bool,
                        span: Span::zero(),
                    },
                    RecordField {
                        name: "type".to_owned(),
                        ty: Type::Generic {
                            name: "Option".to_owned(),
                            args: vec![Type::Named("String".to_owned())],
                        },
                        span: Span::zero(),
                    },
                ],
                span: Span::zero(),
            }],
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: Vec::new(),
        };
        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());

        let nostd = emit_p1_nostd_embedded("gen", &program, &plan);
        assert!(nostd.rust_source.contains("pub gen_val: i64"));
        assert!(nostd.rust_source.contains("pub type_val: Option<[u8; 64]>"));

        let sdks = emit_p1_polyglot_sdks("type", &program);
        assert!(sdks.typescript_ts.contains("readonly class_val: boolean;"));
        assert!(
            sdks.typescript_ts
                .contains("readonly type_val: string | null;")
        );
        assert!(sdks.python_py.contains("class_val: bool"));
        assert!(sdks.go_go.contains("package typesdk"));
    }

    #[test]
    fn test_nostd_explicit_checked_div_error_perform_dispatch_and_str_consistency() {
        let mut program = sample_program();
        program.functions.push(FnDecl {
            name: "safe_ratio".to_owned(),
            type_params: Vec::new(),
            params: vec![
                Param {
                    name: "num".to_owned(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
                Param {
                    name: "den".to_owned(),
                    ty: Type::Int,
                    span: Span::zero(),
                },
            ],
            ret_ty: Type::Int,
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::BinOp {
                    op: BinOp::CheckedDiv,
                    lhs: Box::new(Expr::Var("num".to_owned())),
                    rhs: Box::new(Expr::Var("den".to_owned())),
                })),
                span: Span::zero(),
            },
            span: Span::zero(),
        });
        program.functions.push(FnDecl {
            name: "default_tag".to_owned(),
            type_params: Vec::new(),
            params: Vec::new(),
            ret_ty: Type::Named("Str".to_owned()),
            effects: BTreeSet::new(),
            body: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::StrLit("vip".to_owned()))),
                span: Span::zero(),
            },
            span: Span::zero(),
        });

        let plan = build_p1_proof_erasure_and_layout(&program, &sample_verified_cert());
        let nostd = emit_p1_nostd_embedded("ledger_core", &program, &plan);

        assert!(nostd.rust_source.contains("DivisionByZero,"));
        assert!(
            nostd
                .rust_source
                .contains("pub fn safe_ratio(num: i64, den: i64) -> Result<i64, StepError>")
        );
        assert!(
            nostd
                .rust_source
                .contains(".checked_div(den).ok_or(StepError::DivisionByZero)?")
        );
        assert!(!nostd.rust_source.contains("if _d == 0 { 0_i64 }"));
        assert!(
            nostd
                .rust_source
                .contains("pub fn default_tag() -> [u8; 64]")
        );
        assert!(nostd.rust_source.contains(r#"fixed_bytes_from_str("vip")"#));
        assert!(nostd.rust_source.contains("pub trait LedgerStorePort"));

        let perf_expr = Expr::Perform {
            effect_name: "LedgerStore".to_owned(),
            op: "load_balance".to_owned(),
            args: vec![Expr::StrLit("acct-1".to_owned())],
        };
        let lowered_perf = lower_expr_nostd(
            &perf_expr,
            "candidate",
            &BTreeMap::new(),
            false,
            NostdDivMode::StepDecision,
        );
        assert_eq!(
            lowered_perf,
            r#"<E as LedgerStorePort>::load_balance(eff, fixed_bytes_from_str("acct-1"))"#
        );
    }
}
